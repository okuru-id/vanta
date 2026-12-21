//! An opt-in phone interface, behind private Tailscale Serve. No Tauri IPC on HTTP.
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use http_body_util::{BodyExt, Full, Limited};
use hyper::{
    body::{Bytes, Incoming},
    header,
    server::conn::http1,
    service::service_fn,
    Method, Request, Response, StatusCode,
};
use hyper_util::rt::{TokioIo, TokioTimer};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tokio::{net::TcpListener, sync::{oneshot, Semaphore}};
use url::Url;

const PORT: u16 = 48731;
const PAIR_TTL: Duration = Duration::from_secs(120);
const SESSION_TTL: Duration = Duration::from_secs(8 * 3600);
const RPC_TTL: Duration = Duration::from_secs(4);
const MAX_CALLS: usize = 12;
const MAX_BODY: usize = 16_384;
const MAX_RESPONSE: usize = 384_000;
type Reply = Response<Full<Bytes>>;

#[derive(Clone, Default)]
pub struct RemoteAccess(Arc<Mutex<Option<Run>>>);
struct Run {
    id: String,
    origin: String,
    host: String,
    pairing: Option<([u8; 32], Instant)>,
    session: Option<Phone>,
    pending: HashMap<String, Call>,
    stop: oneshot::Sender<()>,
}
struct Phone {
    digest: [u8; 32],
    login: String,
    expires: Instant,
}
struct Call {
    claimed: bool,
    result: oneshot::Sender<Value>,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum Action {
    List,
    // Keep Telegram-only actions off the browser API.
    #[serde(skip_deserializing)]
    Agent { choice: String },
    #[serde(skip_deserializing)]
    Account { choice: String },
    #[serde(skip_deserializing)]
    Model {
        choice: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        thread: Option<String>,
    },
    #[serde(skip_deserializing)]
    New {
        text: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        project: Option<String>,
    },
    #[serde(skip_deserializing)]
    Use { thread: String },
    Read { thread: String },
    Reply { thread: String, text: String },
    Approve { thread: String, proposal: String },
    Reject { thread: String, proposal: String },
    Cancel { thread: String, operation: String },
}
impl Action {
    pub(crate) fn valid(&self) -> bool {
        fn id(s: &str) -> bool {
            !s.is_empty() && s.len() <= 80 && s.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
        }
        match self {
            Self::List => true,
            Self::Agent { choice } | Self::Account { choice } => choice.len() <= 256 && !choice.chars().any(char::is_control),
            Self::Model { choice, thread } => choice.len() <= 256 && !choice.chars().any(char::is_control) && thread.as_deref().is_none_or(id),
            Self::New { text, project } => text.len() <= 8192 && !text.trim_start().starts_with('/')
                && project.as_deref().is_none_or(id),
            Self::Use { thread } | Self::Read { thread } => id(thread),
            Self::Cancel { thread, operation } => id(thread) && id(operation),
            Self::Reply { thread, text } => id(thread) && text.len() <= 8192 && !text.trim().is_empty() && !text.trim_start().starts_with('/'),
            Self::Approve { thread, proposal } | Self::Reject { thread, proposal } => id(thread) && id(proposal),
        }
    }
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PairRequest { code: String }
#[derive(Serialize)]
pub struct Setup { pub url: String, pub qr: String }
#[derive(Serialize)]
pub struct Status { pub enabled: bool, pub paired: bool }

fn token() -> Result<String, String> {
    let mut bytes = [0u8; 32];
    getrandom::getrandom(&mut bytes).map_err(|_| "Secure randomness unavailable".to_string())?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}
fn digest(secret: &str) -> [u8; 32] { Sha256::digest(secret.as_bytes()).into() }
fn matches(candidate: &str, expected: &[u8; 32]) -> bool {
    candidate.len() == 43 && digest(candidate).iter().zip(expected).fold(0u8, |diff, (a, b)| diff | (a ^ b)) == 0
}
fn parse_origin(raw: &str) -> Result<(String, String), String> {
    let bad = || "Use the HTTPS URL from Tailscale Serve (the .ts.net host, port 8443).".to_string();
    let url = Url::parse(raw.trim()).map_err(|_| bad())?;
    let host = url.host_str().ok_or_else(bad)?;
    if url.scheme() != "https" || !host.ends_with(".ts.net") || url.port() != Some(8443)
        || url.path() != "/" || url.query().is_some() || url.fragment().is_some()
        || !url.username().is_empty() || url.password().is_some() {
        return Err(bad());
    }
    Ok((url.origin().ascii_serialization(), format!("{host}:8443")))
}

type Dispatch = Arc<dyn Fn(String, Action) -> bool + Send + Sync>;

impl RemoteAccess {
    pub fn disable(&self) {
        if let Some(old) = self.0.lock().unwrap().take() { let _ = old.stop.send(()); }
    }
    pub async fn start(&self, origin: &str, ready: impl FnOnce() -> Result<(), String>, dispatch: Dispatch) -> Result<(), String> {
        let (origin, host) = parse_origin(origin)?;
        let id = token()?;
        let listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, PORT)).await
            .map_err(|_| "Could not open the private loopback port 48731.".to_string())?;
        let (stop, closed) = oneshot::channel();
        {
            let mut current = self.0.lock().unwrap();
            ready()?;
            if current.is_some() { return Err("Remote access is already enabled.".into()); }
            *current = Some(Run { id: id.clone(), origin, host, pairing: None, session: None, pending: HashMap::new(), stop });
        }
        tokio::spawn(serve(listener, closed, self.clone(), dispatch, id));
        Ok(())
    }
    pub fn status(&self) -> Status {
        let current = self.0.lock().unwrap();
        Status { enabled: current.is_some(), paired: current.as_ref().and_then(|r| r.session.as_ref()).is_some_and(|s| s.expires > Instant::now()) }
    }
    pub fn pairing(&self) -> Result<Setup, String> {
        let code = token()?;
        let mut current = self.0.lock().unwrap();
        let run = current.as_mut().ok_or("Remote access is off")?;
        let url = format!("{}/#pair={code}", run.origin);
        let qr = qrcode::QrCode::new(url.as_bytes()).map_err(|_| "Could not generate pairing QR")?
            .render::<qrcode::render::svg::Color<'_>>().min_dimensions(240, 240).build();
        // Creating a new code invalidates the previous phone and pending commands.
        run.session = None;
        run.pending.clear();
        run.pairing = Some((digest(&code), Instant::now() + PAIR_TTL));
        Ok(Setup { url, qr })
    }
    pub fn claim(&self, id: &str) -> bool {
        let mut current = self.0.lock().unwrap();
        let Some(call) = current.as_mut().and_then(|r| r.pending.get_mut(id)) else { return false; };
        if call.claimed { return false; }
        call.claimed = true;
        true
    }
    pub fn complete(&self, id: &str, result: Value) {
        let mut current = self.0.lock().unwrap();
        if let Some(run) = current.as_mut() {
            if run.pending.get(id).is_some_and(|call| call.claimed) {
                if let Some(call) = run.pending.remove(id) { let _ = call.result.send(result); }
            }
        }
    }
}

async fn serve(listener: TcpListener, mut closed: oneshot::Receiver<()>, state: RemoteAccess, dispatch: Dispatch, id: String) {
    let slots = Arc::new(Semaphore::new(16));
    let mut connections = tokio::task::JoinSet::new();
    loop {
        tokio::select! {
            biased;
            _ = &mut closed => break,
            _ = connections.join_next(), if !connections.is_empty() => {},
            incoming = listener.accept() => {
                let Ok((stream, _)) = incoming else { break; };
                let Ok(slot) = slots.clone().try_acquire_owned() else { continue; };
                let (state, dispatch, id) = (state.clone(), dispatch.clone(), id.clone());
                connections.spawn(async move {
                    let _slot = slot;
                    let conn = http1::Builder::new().timer(TokioTimer::new())
                        .header_read_timeout(Duration::from_secs(3)).keep_alive(false)
                        .max_buf_size(16_384)
                        .serve_connection(TokioIo::new(stream), service_fn(move |req| {
                            let (state, dispatch, id) = (state.clone(), dispatch.clone(), id.clone());
                            async move { Ok::<_, std::convert::Infallible>(route(req, state, dispatch, &id).await) }
                        }));
                    let _ = tokio::time::timeout(Duration::from_secs(9), conn).await;
                });
            }
        }
    }
    connections.abort_all();
    let mut current = state.0.lock().unwrap();
    if current.as_ref().is_some_and(|r| r.id == id) { current.take(); }
}

fn response(status: StatusCode, ty: &'static str, data: impl Into<Bytes>) -> Reply {
    Response::builder().status(status)
        .header(header::CONTENT_TYPE, ty)
        .header(header::CACHE_CONTROL, "no-store")
        .header("X-Content-Type-Options", "nosniff")
        .header("X-Frame-Options", "DENY")
        .header("Referrer-Policy", "no-referrer")
        .header("Content-Security-Policy", "default-src 'none'; script-src 'self'; style-src 'self'; connect-src 'self'; base-uri 'none'; frame-ancestors 'none'; form-action 'none'")
        .body(Full::new(data.into())).unwrap()
}
fn json_reply(status: StatusCode, data: Value) -> Reply {
    let bytes = serde_json::to_vec(&data).unwrap_or_default();
    if bytes.len() > MAX_RESPONSE { return error(StatusCode::PAYLOAD_TOO_LARGE); }
    response(status, "application/json; charset=utf-8", bytes)
}
fn error(status: StatusCode) -> Reply {
    response(status, "application/json; charset=utf-8", format!("{{\"error\":{}}}", status.as_u16()))
}
fn one<'a>(headers: &'a header::HeaderMap, name: &str) -> Option<&'a str> {
    let values = headers.get_all(name);
    let mut values = values.iter();
    let value = values.next()?.to_str().ok()?;
    if values.next().is_some() { return None; }
    Some(value)
}
async fn route(req: Request<Incoming>, state: RemoteAccess, dispatch: Dispatch, run_id: &str) -> Reply {
    let headers = req.headers();
    // Serve strips these identity headers from incoming requests, and adds them only
    // for authenticated tailnet users (not Funnel visitors or tagged devices).
    let Some(login) = one(headers, "tailscale-user-login").filter(|s| !s.is_empty() && s.len() <= 255 && !s.contains(',')).map(str::to_owned)
        else { return error(StatusCode::FORBIDDEN); };
    {
        let current = state.0.lock().unwrap();
        let Some(run) = current.as_ref().filter(|r| r.id == run_id) else { return error(StatusCode::SERVICE_UNAVAILABLE); };
        if !one(headers, "host").is_some_and(|h| h.eq_ignore_ascii_case(&run.host) || h == "127.0.0.1:48731") {
            return error(StatusCode::FORBIDDEN);
        }
        if req.method() == Method::POST && one(headers, "origin") != Some(&run.origin) {
            return error(StatusCode::FORBIDDEN);
        }
    }
    let path = req.uri().path();
    if req.uri().query().is_some() { return error(StatusCode::NOT_FOUND); }
    if req.method() == Method::GET {
        return match path {
            "/" => response(StatusCode::OK, "text/html; charset=utf-8", include_str!("remote_web/index.html")),
            "/remote.js" => response(StatusCode::OK, "text/javascript; charset=utf-8", include_str!("remote_web/remote.js")),
            "/remote.css" => response(StatusCode::OK, "text/css; charset=utf-8", include_str!("remote_web/remote.css")),
            _ => error(StatusCode::NOT_FOUND),
        };
    }
    let path = match path { "/pair" => "/pair", "/action" => "/action", "/disconnect" => "/disconnect", _ => return error(StatusCode::NOT_FOUND) };
    if req.method() != Method::POST || one(headers, "content-type") != Some("application/json") {
        return error(StatusCode::UNSUPPORTED_MEDIA_TYPE);
    }
    let auth = one(headers, "authorization").and_then(|h| h.strip_prefix("Bearer ")).filter(|s| s.len() == 43).map(str::to_owned);
    let Ok(Ok(body)) = tokio::time::timeout(Duration::from_secs(2), Limited::new(req.into_body(), MAX_BODY).collect()).await
        else { return error(StatusCode::PAYLOAD_TOO_LARGE); };
    let body = body.to_bytes();
    if path == "/pair" {
        let Ok(pair) = serde_json::from_slice::<PairRequest>(&body) else { return error(StatusCode::BAD_REQUEST); };
        let mut current = state.0.lock().unwrap();
        let Some(run) = current.as_mut().filter(|r| r.id == run_id) else { return error(StatusCode::SERVICE_UNAVAILABLE); };
        if !run.pairing.as_ref().is_some_and(|(key, expires)| *expires > Instant::now() && matches(&pair.code, key)) {
            return error(StatusCode::UNAUTHORIZED);
        }
        let Ok(secret) = token() else { return error(StatusCode::SERVICE_UNAVAILABLE); };
        run.pairing = None;
        run.session = Some(Phone { digest: digest(&secret), login, expires: Instant::now() + SESSION_TTL });
        return json_reply(StatusCode::OK, json!({ "token": secret }));
    }
    let action = if path == "/disconnect" { None } else {
        let Ok(action) = serde_json::from_slice::<Action>(&body) else { return error(StatusCode::BAD_REQUEST); };
        if !action.valid() { return error(StatusCode::BAD_REQUEST); }
        Some(action)
    };
    let Ok(id) = token() else { return error(StatusCode::SERVICE_UNAVAILABLE); };
    let (tx, rx) = oneshot::channel();
    {
        let mut current = state.0.lock().unwrap();
        let Some(run) = current.as_mut().filter(|r| r.id == run_id) else { return error(StatusCode::SERVICE_UNAVAILABLE); };
        if !run.session.as_ref().is_some_and(|s| s.login == login && s.expires > Instant::now() && auth.as_deref().is_some_and(|a| matches(a, &s.digest))) {
            return error(StatusCode::UNAUTHORIZED);
        }
        if action.is_none() {
            run.session = None;
            run.pending.clear();
            return json_reply(StatusCode::OK, json!({ "ok": true }));
        }
        if run.pending.len() >= MAX_CALLS { return error(StatusCode::TOO_MANY_REQUESTS); }
        run.pending.insert(id.clone(), Call { claimed: false, result: tx });
    }
    let emitted = dispatch(id.clone(), action.expect("checked before dispatch"));
    let result = if emitted { tokio::time::timeout(RPC_TTL, rx).await.ok().and_then(Result::ok) } else { None };
    let mut current = state.0.lock().unwrap();
    if let Some(run) = current.as_mut().filter(|r| r.id == run_id) { run.pending.remove(&id); }
    match result {
        Some(value) => json_reply(StatusCode::OK, value),
        None => error(StatusCode::SERVICE_UNAVAILABLE),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::{io::{AsyncReadExt, AsyncWriteExt}, net::TcpStream};
    const ORIGIN: &str = "https://vanta.example.ts.net:8443";

    async fn request(method: &str, path: &str, login: Option<&str>, origin: &str, bearer: &str, body: &str) -> (u16, String) {
        let mut tcp = TcpStream::connect(("127.0.0.1", PORT)).await.unwrap();
        let login = login.map(|v| format!("Tailscale-User-Login: {v}\r\n")).unwrap_or_default();
        let msg = format!("{method} {path} HTTP/1.1\r\nHost: vanta.example.ts.net:8443\r\n{login}Origin: {origin}\r\nAuthorization: Bearer {bearer}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
        tcp.write_all(msg.as_bytes()).await.unwrap();
        let mut response = String::new();
        tcp.read_to_string(&mut response).await.unwrap();
        let (headers, body) = response.split_once("\r\n\r\n").unwrap();
        assert!(headers.contains("cache-control: no-store"));
        (headers.split_whitespace().nth(1).unwrap().parse().unwrap(), body.to_string())
    }

    #[test]
    fn strict_origin_and_actions() {
        assert!(parse_origin(ORIGIN).is_ok());
        for bad in ["http://vanta.example.ts.net:8443", "https://example.com:8443", "https://vanta.ts.net:8443/path",
            "https://vanta.ts.net:8443/#secret", "https://vanta.ts.net:8443/?a=b", "https://user@vanta.ts.net:8443", "https://vanta.ts.net"] {
            assert!(parse_origin(bad).is_err(), "{bad}");
        }
        for bad in [r#"{"action":"shell","thread":"a"}"#, r#"{"action":"read","thread":"a","extra":"b"}"#, r#"{"action":"approve","thread":"a"}"#, r#"{"action":"cancel","thread":"a"}"#] {
            assert!(serde_json::from_str::<Action>(bad).is_err(), "{bad}");
        }
        assert!(serde_json::from_str::<Action>(r#"{"action":"new","text":"hello"}"#).is_err());
        assert!(serde_json::from_str::<Action>(r#"{"action":"agent","choice":"1"}"#).is_err());
        assert!(serde_json::from_str::<Action>(r#"{"action":"use","thread":"abc"}"#).is_err());
        assert!(!Action::Read { thread: "../outside".into() }.valid());
        assert!(!Action::Reply { thread: "a".into(), text: "/shell".into() }.valid());
    }

    #[tokio::test(flavor = "current_thread")]
    async fn private_http_pairing_dispatch_and_revoke() {
        let state = RemoteAccess::default();
        assert!(!state.status().enabled);
        assert!(state.pairing().is_err());
        let bridge = state.clone();
        state.start(ORIGIN, || Ok(()), Arc::new(move |ticket, action| {
            assert!(bridge.claim(&ticket));
            assert!(!bridge.claim(&ticket));
            bridge.complete(&ticket, json!({ "delivered": action }));
            true
        })).await.unwrap();
        let who = Some("owner@example.test");
        assert_eq!(request("GET", "/", None, "", "", "").await.0, 403);
        assert_eq!(request("GET", "/", who, "", "", "").await.0, 200);
        for path in ["/api", "/terminal", "/files", "/remote.js?token=x"] {
            assert_eq!(request("GET", path, who, "", "", "").await.0, 404);
        }
        let setup = state.pairing().unwrap();
        assert!(setup.qr.contains("<svg"));
        let body = json!({ "code": setup.url.split("#pair=").nth(1).unwrap() }).to_string();
        {
            let mut current = state.0.lock().unwrap();
            current.as_mut().unwrap().pairing.as_mut().unwrap().1 = Instant::now();
        }
        assert_eq!(request("POST", "/pair", who, ORIGIN, "", &body).await.0, 401);
        let setup = state.pairing().unwrap();
        let body = json!({ "code": setup.url.split("#pair=").nth(1).unwrap() }).to_string();
        assert_eq!(request("POST", "/pair", who, "https://other.ts.net:8443", "", &body).await.0, 403);
        let (status, response) = request("POST", "/pair", who, ORIGIN, "", &body).await;
        assert_eq!(status, 200);
        let bearer = serde_json::from_str::<Value>(&response).unwrap()["token"].as_str().unwrap().to_owned();
        assert_eq!(request("POST", "/pair", who, ORIGIN, "", &body).await.0, 401);
        assert_eq!(request("POST", "/action", Some("other@example.test"), ORIGIN, &bearer, r#"{"action":"list"}"#).await.0, 401);
        assert_eq!(request("POST", "/action", who, "", &bearer, r#"{"action":"list"}"#).await.0, 403);
        let (status, response) = request("POST", "/action", who, ORIGIN, &bearer, r#"{"action":"reply","thread":"one","text":"hello"}"#).await;
        assert_eq!(status, 200);
        assert_eq!(serde_json::from_str::<Value>(&response).unwrap()["delivered"]["text"], "hello");
        assert_eq!(request("POST", "/action", who, ORIGIN, &bearer, r#"{"action":"file_read","path":"/secret"}"#).await.0, 400);
        assert!(state.status().paired);
        assert_eq!(request("POST", "/disconnect", who, ORIGIN, &bearer, "{}").await.0, 200);
        assert!(!state.status().paired);
        assert_eq!(request("POST", "/action", who, ORIGIN, &bearer, r#"{"action":"list"}"#).await.0, 401);
        state.disable();
        assert!(!state.status().enabled);
        assert!(!state.claim("stale-ticket"));
    }
}
