//! Bounded, on-demand checks for imported and fetched public proxy endpoints.

use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::net::{IpAddr, SocketAddr};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::ipc::Channel;
use tokio::task::JoinSet;
use tokio::time::{timeout_at, Instant as TokioInstant};

const MAX_IMPORT_BYTES: usize = 64 * 1024;
const MAX_IMPORT_LINES: usize = 256;
pub(crate) const CHECK_URL: &str = "https://api.ipify.org/";
const CHECK_FALLBACK_URL: &str = "http://api.ipify.org/";
const CHECK_TIMEOUT: Duration = Duration::from_secs(8);
const MAX_RESPONSE_BYTES: usize = 128;
const SOURCE_LIMIT: usize = 100;
const COUNTRY_MIRROR_LINE_LIMIT: usize = 1_000;
const SOURCE_MAX_BYTES: usize = 256 * 1024;
const SOURCE_COOLDOWN: Duration = Duration::from_secs(5 * 60);
const SOURCE_CHECK_BUDGET: Duration = Duration::from_secs(30);
const MAX_CONCURRENT_CHECKS: usize = 2;
static CHECKS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(MAX_CONCURRENT_CHECKS);
static SOURCE_COOLDOWNS: LazyLock<Mutex<SourceCooldowns>> =
    LazyLock::new(|| Mutex::new(SourceCooldowns::default()));

#[derive(Default)]
struct SourceCooldowns {
    searches: HashMap<(ProxySource, Option<String>), Instant>,
    providers: HashMap<ProxySource, Instant>,
}

impl SourceCooldowns {
    fn reserve(&mut self, source: ProxySource, country: Option<String>, now: Instant) -> bool {
        self.searches.retain(|_, deadline| *deadline > now);
        self.providers.retain(|_, deadline| *deadline > now);
        let key = (source, country);
        if self.providers.contains_key(&source) || self.searches.contains_key(&key) {
            return false;
        }
        self.searches.insert(key, now + SOURCE_COOLDOWN);
        true
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, Hash, PartialEq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ProxySource {
    #[default]
    ProxyLister,
    ProxyScrape,
    Proxifly,
}

impl ProxySource {
    fn url(self, country: Option<&str>) -> String {
        match self {
            Self::ProxyLister => {
                let mut url = format!("https://proxylister.com/api/v1/proxies?limit={SOURCE_LIMIT}&page=1&sort=-quality");
                if let Some(code) = country {
                    url.push_str(&format!("&country_code={code}"));
                }
                url
            }
            Self::ProxyScrape => {
                let mut url = format!("https://api.proxyscrape.com/v4/free-proxy-list/get?request=display_proxies&proxy_format=protocolipport&format=text&protocol=http,socks5&limit={SOURCE_LIMIT}");
                if let Some(code) = country {
                    url.push_str(&format!("&country={}", code.to_ascii_lowercase()));
                }
                url
            }
            Self::Proxifly => {
                let path = match country {
                    Some(code) => format!("countries/{code}"),
                    None => "protocols/http".into(),
                };
                format!("https://raw.githubusercontent.com/proxifly/free-proxy-list/main/proxies/{path}/data.txt")
            }
        }
    }

    fn is_text(self) -> bool {
        self != Self::ProxyLister
    }

    fn line_limit(self, country: Option<&str>) -> usize {
        if self == Self::Proxifly && country.is_some() { COUNTRY_MIRROR_LINE_LIMIT } else { SOURCE_LIMIT }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum ProxyProtocol {
    Http,
    Https,
    Socks5,
}

impl ProxyProtocol {
    fn from_prefix(value: &str) -> Option<Self> {
        match value.to_ascii_lowercase().as_str() {
            "http" => Some(Self::Http),
            "https" => Some(Self::Https),
            "socks5" | "socks5h" => Some(Self::Socks5),
            _ => None,
        }
    }

    fn proxy_scheme(self) -> &'static str {
        match self {
            Self::Http => "http",
            Self::Https => "https",
            Self::Socks5 => "socks5h",
        }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, Hash, PartialEq, Serialize)]
pub(crate) struct ProxyEndpoint {
    pub(crate) protocol: ProxyProtocol,
    pub(crate) host: String,
    pub(crate) port: u16,
}

pub(crate) fn public_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            let [a, b, c, _] = v4.octets();
            !matches!((a, b, c),
                (0 | 10 | 127 | 224..=255, _, _) |
                (100, 64..=127, _) | (169, 254, _) | (172, 16..=31, _) |
                (192, 0, 0 | 2) | (192, 88, 99) | (192, 168, _) |
                (198, 18 | 19, _) | (198, 51, 100) | (203, 0, 113))
        }
        IpAddr::V6(v6) => {
            // Only public unicast; exclude protocol assignments, 6to4 and documentation prefixes.
            let [a, b, ..] = v6.segments();
            (a & 0xe000) == 0x2000
                && !(a == 0x2001 && ((b & 0xfe00) == 0 || b == 0x0db8))
                && a != 0x2002
                && !(a == 0x3fff && (b & 0xf000) == 0)
        }
    }
}

impl ProxyEndpoint {
    pub(crate) fn validate(&self) -> Result<SocketAddr, String> {
        let ip: IpAddr = self.host.parse().map_err(|_| "proxy_invalid_address")?;
        if !public_ip(ip) || self.port == 0 {
            return Err("proxy_invalid_address".into());
        }
        Ok(SocketAddr::new(ip, self.port))
    }

    pub(crate) fn normalized(&self) -> Result<Self, String> {
        let addr = self.validate()?;
        Ok(Self { protocol: self.protocol, host: addr.ip().to_string(), port: addr.port() })
    }

    pub(crate) fn url(&self) -> Result<String, String> {
        let address = self.validate()?;
        Ok(format!("{}://{address}", self.protocol.proxy_scheme()))
    }
}

pub(crate) fn proxy_client(endpoint: &ProxyEndpoint, timeout: Duration) -> Result<reqwest::Client, String> {
    proxy_transport_client(endpoint, timeout, true)
}

fn proxy_transport_client(endpoint: &ProxyEndpoint, timeout: Duration, https_only: bool) -> Result<reqwest::Client, String> {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let proxy = reqwest::Proxy::all(endpoint.url()?)
        .map_err(|_| "proxy_invalid_address")?;
    reqwest::Client::builder()
        .no_proxy()
        .proxy(proxy)
        .https_only(https_only)
        .redirect(reqwest::redirect::Policy::none())
        .timeout(timeout)
        .connect_timeout(timeout.min(Duration::from_secs(3)))
        .build()
        .map_err(|_| "proxy_client_failed".into())
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ProxyImport {
    pub(crate) entries: Vec<ProxyEndpoint>,
    pub(crate) duplicates: usize,
    pub(crate) rejected: usize,
}

fn parse_line(line: &str) -> Option<ProxyEndpoint> {
    let (protocol, value) = match line.split_once("://") {
        Some((scheme, value)) => (ProxyProtocol::from_prefix(scheme)?, value),
        None => (ProxyProtocol::Http, line),
    };
    let addr = value.parse::<SocketAddr>().ok()?;
    ProxyEndpoint { protocol, host: addr.ip().to_string(), port: addr.port() }.normalized().ok()
}

#[tauri::command]
pub(crate) fn proxy_import(text: String) -> Result<ProxyImport, String> {
    if text.len() > MAX_IMPORT_BYTES {
        return Err("proxy_import_too_large".into());
    }
    let mut seen = HashSet::new();
    let mut result = ProxyImport { entries: Vec::new(), rejected: 0, duplicates: 0 };
    for (index, line) in text.lines().map(str::trim).filter(|line| !line.is_empty() && !line.starts_with('#')).enumerate() {
        if index >= MAX_IMPORT_LINES {
            return Err("proxy_import_too_many".into());
        }
        match parse_line(line) {
            Some(endpoint) if seen.insert(endpoint.clone()) => result.entries.push(endpoint),
            Some(_) => result.duplicates += 1,
            None => result.rejected += 1,
        }
    }
    Ok(result)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SourceProxy {
    endpoint: ProxyEndpoint,
    #[serde(skip_serializing_if = "Option::is_none")]
    country_code: Option<String>,
}

struct SourceImport {
    entries: Vec<SourceProxy>,
    duplicates: usize,
    rejected: usize,
}

fn country_code(code: &str) -> Option<String> {
    (code.len() == 2 && code.bytes().all(|byte| byte.is_ascii_alphabetic()))
        .then(|| code.to_ascii_uppercase())
}

fn source_import(source: ProxySource, body: &[u8], country: Option<&str>) -> Result<SourceImport, String> {
    if source.is_text() {
        let text = std::str::from_utf8(body).map_err(|_| "proxy_source_invalid")?;
        let mut lines = text.lines().take(source.line_limit(country)).map(str::trim).filter(|line| !line.is_empty()).peekable();
        if lines.peek().is_some_and(|line| line.starts_with('<')) {
            return Err("proxy_source_invalid".into());
        }
        return Ok(collect_source_candidates(lines.map(text_source_proxy)));
    }
    let value: serde_json::Value = serde_json::from_slice(body).map_err(|_| "proxy_source_invalid")?;
    let rows = value.get("results").and_then(serde_json::Value::as_array).ok_or("proxy_source_invalid")?;
    let mut candidates = collect_source_candidates(rows.iter().take(SOURCE_LIMIT).map(proxy_lister_candidate));
    if let Some(code) = country {
        candidates.entries.retain(|proxy| proxy.country_code.as_deref() == Some(code));
    }
    Ok(candidates)
}

fn text_source_proxy(line: &str) -> Option<SourceProxy> {
    // Both text feeds include the transport scheme. An HTTPS capability label
    // from a catalogue does not establish TLS on the connection to the proxy.
    let (scheme, _) = line.split_once("://")?;
    match ProxyProtocol::from_prefix(scheme)? {
        ProxyProtocol::Http | ProxyProtocol::Socks5 => {}
        ProxyProtocol::Https => return None,
    }
    Some(SourceProxy { endpoint: parse_line(line)?, country_code: None })
}

fn proxy_lister_candidate(row: &serde_json::Value) -> Option<SourceProxy> {
    let host = row.get("ip_address")?.as_str()?;
    let port = u16::try_from(row.get("port")?.as_u64()?).ok()?;
    let protocols = row.get("protocols")?.as_array()?;
    let advertised = |name: &str| protocols.iter().any(|item| item.as_str().is_some_and(|value| value.eq_ignore_ascii_case(name)));
    let protocol = if advertised("socks5") {
        ProxyProtocol::Socks5
    } else if advertised("http") {
        ProxyProtocol::Http
    } else {
        return None;
    };
    let endpoint = ProxyEndpoint { protocol, host: host.into(), port }.normalized().ok()?;
    let country_code = row.pointer("/location/country_code")
        .and_then(serde_json::Value::as_str)
        .and_then(country_code);
    Some(SourceProxy { endpoint, country_code })
}

fn collect_source_candidates(candidates: impl Iterator<Item = Option<SourceProxy>>) -> SourceImport {
    let mut seen = HashSet::new();
    let mut result = SourceImport { entries: Vec::new(), rejected: 0, duplicates: 0 };
    for candidate in candidates {
        match candidate {
            Some(proxy) if seen.insert(proxy.endpoint.clone()) => result.entries.push(proxy),
            Some(_) => result.duplicates += 1,
            None => result.rejected += 1,
        }
        if result.entries.len() == SOURCE_LIMIT {
            break;
        }
    }
    result
}

#[derive(Serialize)]
struct SourceProxyCheck {
    #[serde(flatten)]
    proxy: SourceProxy,
    check: ProxyCheck,
}

#[derive(Serialize)]
pub(crate) struct ProxySourceResult {
    checks: Vec<SourceProxyCheck>,
    duplicates: usize,
    rejected: usize,
    unchecked: usize,
}

#[derive(Serialize)]
#[serde(tag = "phase", rename_all = "snake_case")]
pub(crate) enum ProxySourceProgress {
    Checking { total: usize },
    Started { endpoint: ProxyEndpoint },
    Finished { endpoint: ProxyEndpoint, check: ProxyCheck },
}

/// Fetch a bounded page and check its candidates from this machine on demand.
#[tauri::command]
pub(crate) async fn proxy_fetch_source(
    source: Option<ProxySource>,
    country: Option<String>,
    progress: Channel<ProxySourceProgress>,
) -> Result<ProxySourceResult, String> {
    let source = source.unwrap_or_default();
    let country = country.as_deref().map(|code| country_code(code).ok_or("proxy_source_invalid_country")).transpose()?;
    if !SOURCE_COOLDOWNS.lock().map_err(|_| "proxy_source_unreachable")?
        .reserve(source, country.clone(), Instant::now())
    {
        return Err("proxy_source_cooldown".into());
    }
    let country = country.as_deref();
    let _ = rustls::crypto::ring::default_provider().install_default();
    let client = reqwest::Client::builder()
        .no_proxy()
        .https_only(true)
        .redirect(reqwest::redirect::Policy::none())
        .timeout(CHECK_TIMEOUT)
        .connect_timeout(Duration::from_secs(3))
        .build().map_err(|_| "proxy_source_unreachable")?;
    let mut response = client.get(source.url(country))
        .header(reqwest::header::ACCEPT, if source.is_text() { "text/plain" } else { "application/json" })
        .send().await.map_err(|_| "proxy_source_unreachable")?;
    if response.status() == reqwest::StatusCode::TOO_MANY_REQUESTS {
        if let Ok(mut cooldowns) = SOURCE_COOLDOWNS.lock() {
            // Respect longer numeric Retry-After. For an unsupported value, be conservative.
            let cooldown = response.headers().get(reqwest::header::RETRY_AFTER)
                .and_then(|value| value.to_str().ok()).and_then(|value| value.parse().ok())
                .map(Duration::from_secs).unwrap_or(Duration::from_secs(60 * 60)).max(SOURCE_COOLDOWN);
            let now = Instant::now();
            let deadline = now.checked_add(cooldown).unwrap_or_else(|| now + Duration::from_secs(24 * 60 * 60));
            cooldowns.providers.insert(source, deadline);
        }
        return Err("proxy_source_rate_limited".into());
    }
    if response.status() == reqwest::StatusCode::FORBIDDEN {
        return Err("proxy_source_forbidden".into());
    }
    if source == ProxySource::Proxifly && country.is_some() && response.status() == reqwest::StatusCode::NOT_FOUND {
        let _ = progress.send(ProxySourceProgress::Checking { total: 0 });
        return Ok(ProxySourceResult { checks: Vec::new(), duplicates: 0, rejected: 0, unchecked: 0 });
    }
    if response.status() != reqwest::StatusCode::OK
        || (!source.is_text() && response.content_length().is_some_and(|size| size > SOURCE_MAX_BYTES as u64))
    {
        return Err("proxy_source_invalid".into());
    }
    let mut body = Vec::new();
    let mut remaining_lines = source.line_limit(country);
    while let Some(chunk) = response.chunk().await.map_err(|_| "proxy_source_unreachable")? {
        // The text mirrors can be much larger than the candidate batch.
        let mut end = None;
        if source.is_text() {
            for (index, byte) in chunk.iter().enumerate() {
                if *byte == b'\n' {
                    remaining_lines -= 1;
                    if remaining_lines == 0 {
                        end = Some(index + 1);
                        break;
                    }
                }
            }
        }
        let bytes = &chunk[..end.unwrap_or(chunk.len())];
        if body.len().saturating_add(bytes.len()) > SOURCE_MAX_BYTES {
            return Err("proxy_source_invalid".into());
        }
        body.extend_from_slice(bytes);
        if end.is_some() {
            break;
        }
    }
    let deadline = TokioInstant::now() + SOURCE_CHECK_BUDGET;
    let candidates = source_import(source, &body, country)?;
    Ok(check_source_candidates(
        candidates,
        deadline,
        |endpoint| async move { probe_proxy(&endpoint).await },
        move |event| { let _ = progress.send(event); },
    ).await)
}

async fn check_source_candidates<F, Fut, P>(
    candidates: SourceImport,
    deadline: TokioInstant,
    check: F,
    report: P,
) -> ProxySourceResult
where
    F: Fn(ProxyEndpoint) -> Fut,
    Fut: Future<Output = Result<ProxyCheck, String>> + Send + 'static,
    P: Fn(ProxySourceProgress) + Clone + Send + 'static,
{
    let total = candidates.entries.len();
    report(ProxySourceProgress::Checking { total });
    let mut waiting = candidates.entries.into_iter().enumerate();
    let mut running = JoinSet::new();
    let mut completed = Vec::new();

    loop {
        while running.len() < MAX_CONCURRENT_CHECKS && TokioInstant::now() < deadline {
            let Some((index, proxy)) = waiting.next() else { break };
            let probe = check(proxy.endpoint.clone());
            let report = report.clone();
            running.spawn(async move {
                let checking_endpoint = proxy.endpoint.clone();
                let result = timeout_at(deadline, async move {
                    let _permit = CHECKS.acquire().await.ok()?;
                    report(ProxySourceProgress::Started { endpoint: checking_endpoint });
                    probe.await.ok()
                }).await.ok()??;
                Some((index, SourceProxyCheck { proxy, check: result }))
            });
        }

        match timeout_at(deadline, running.join_next()).await {
            Ok(Some(Ok(Some((index, result))))) => {
                report(ProxySourceProgress::Finished {
                    endpoint: result.proxy.endpoint.clone(),
                    check: result.check.clone(),
                });
                completed.push((index, result));
            }
            Ok(Some(_)) => continue,
            Ok(None) | Err(_) => break,
        }
    }

    completed.sort_by_key(|(index, _)| *index);
    ProxySourceResult {
        unchecked: total - completed.len(),
        checks: completed.into_iter().map(|(_, result)| result).collect(),
        duplicates: candidates.duplicates,
        rejected: candidates.rejected,
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ProxyCheck {
    pub(crate) alive: bool,
    pub(crate) latency_ms: u64,
    pub(crate) checked_at: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) supports_https: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) reason: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) exit_ip: Option<String>,
}

fn duration_ms(duration: Duration) -> u64 {
    u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
}

fn parse_check_body(body: &[u8]) -> Option<IpAddr> {
    let ip = std::str::from_utf8(body).ok()?.trim().parse().ok()?;
    public_ip(ip).then_some(ip)
}

fn transport_reason(error: &reqwest::Error) -> &'static str {
    if error.is_timeout() { "timeout" } else { "unreachable" }
}

async fn fetch_check(client: &reqwest::Client, url: &str) -> Result<IpAddr, &'static str> {
    let mut response = client.get(url).send().await.map_err(|e| transport_reason(&e))?;
    if response.status() != reqwest::StatusCode::OK
        || response.content_length().is_some_and(|size| size > MAX_RESPONSE_BYTES as u64)
    {
        return Err("unexpected_response");
    }
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|e| transport_reason(&e))? {
        if body.len().saturating_add(chunk.len()) > MAX_RESPONSE_BYTES {
            return Err("unexpected_response");
        }
        body.extend_from_slice(&chunk);
    }
    parse_check_body(&body).ok_or("unexpected_response")
}

pub(crate) async fn check_proxy(endpoint: &ProxyEndpoint) -> Result<ProxyCheck, String> {
    let _permit = CHECKS.try_acquire().map_err(|_| "proxy_check_busy")?;
    probe_proxy(endpoint).await
}

async fn timed_fetch(client: &reqwest::Client, url: &str) -> Result<IpAddr, &'static str> {
    tokio::time::timeout(CHECK_TIMEOUT, fetch_check(client, url)).await.unwrap_or(Err("timeout"))
}

async fn probe_proxy(endpoint: &ProxyEndpoint) -> Result<ProxyCheck, String> {
    let client = proxy_transport_client(endpoint, CHECK_TIMEOUT, false)?;
    Ok(probe_ip(&client).await)
}

async fn probe_ip(client: &reqwest::Client) -> ProxyCheck {
    let start = Instant::now();
    // Public lists are full of forwarders that refuse CONNECT tunnels with an
    // immediate error. Retry those once as plain HTTP forwarding; a timeout
    // means the candidate never answered, so the second attempt is skipped.
    let result = match timed_fetch(client, CHECK_URL).await {
        Ok(ip) => Ok((ip, true)),
        Err("timeout") => Err("timeout"),
        Err(_) => timed_fetch(client, CHECK_FALLBACK_URL).await.map(|ip| (ip, false)),
    };
    let latency_ms = duration_ms(start.elapsed());
    let checked_at = duration_ms(SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default());
    let (exit_ip, supports_https, reason) = match result {
        Ok((ip, https)) => (Some(ip.to_string()), Some(https), None),
        Err(reason) => (None, None, Some(reason)),
    };
    ProxyCheck { alive: exit_ip.is_some(), latency_ms, checked_at, supports_https, reason, exit_ip }
}

#[tauri::command]
pub(crate) async fn proxy_check(endpoint: ProxyEndpoint) -> Result<ProxyCheck, String> {
    check_proxy(&endpoint).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn imports_and_deduplicates_only_literal_public_endpoints() {
        let result = proxy_import("# local fixture\nhttp://1.1.1.1:3128\n1.1.1.1:3128\nhttps://1.1.1.1:3128\nsocks5://[2606:4700::1]:1080\nsocks5h://[2606:4700:0:0::1]:1080\nuser:password@1.1.1.1:3128\nhttps://example.com:443\n1.1.1.1:0\nhttps://1.1.1.1:443/path\nhttp://1.1.1.1:443?query\n127.0.0.1:80".into()).unwrap();
        assert_eq!(result.entries.len(), 3);
        assert_eq!(result.duplicates, 2);
        assert_eq!(result.rejected, 6);
        assert_eq!(result.entries[2].host, "2606:4700::1");
    }

    #[test]
    fn rejects_local_and_reserved_endpoints_and_response_ips() {
        for ip in ["0.0.0.0", "10.0.0.1", "100.64.0.1", "127.0.0.1", "169.254.169.254", "172.31.0.1", "192.168.1.1", "192.0.2.2", "198.18.0.1", "198.51.100.2", "203.0.113.2", "224.0.1.1", "240.0.0.1", "::1", "::ffff:1.1.1.1", "fc00::1", "fe80::1", "2001:db8::1", "2002:c000:201::1", "3fff::1"] {
            assert!(!public_ip(ip.parse().unwrap()), "accepted {ip}");
            assert!(parse_check_body(ip.as_bytes()).is_none(), "accepted response {ip}");
        }
        assert_eq!(parse_check_body(b"1.1.1.1\n"), Some("1.1.1.1".parse().unwrap()));
        assert!(parse_check_body(b"<html>1.1.1.1</html>").is_none());
    }

    #[test]
    fn limits_import_without_attempting_requests() {
        assert!(proxy_import(" ".repeat(MAX_IMPORT_BYTES + 1)).is_err());
        assert!(proxy_import("1.1.1.1:80\n".repeat(MAX_IMPORT_LINES + 1)).is_err());
        for text in ["http://1.1.1.1:8080", "https://1.1.1.1:443", "socks5://[2606:4700::1]:1080"] {
            let endpoint = parse_line(text).unwrap();
            assert!(proxy_client(&endpoint, CHECK_TIMEOUT).is_ok(), "invalid client {text}");
        }
    }

    #[test]
    fn parses_bounded_first_party_feed_without_contacting_listed_addresses() {
        let body = br#"{"results":[
          {"ip_address":"1.1.1.1","port":8080,"protocols":["HTTP","HTTPS"],"location":{"country_code":"id"}},
          {"ip_address":"1.1.1.1","port":8080,"protocols":["HTTP"]},
          {"ip_address":"2606:4700::1","port":1080,"protocols":["SOCKS5"],"location":{"country_code":"123"}},
          {"ip_address":"203.0.113.2","port":80,"protocols":["HTTP"]},
          {"ip_address":"1.1.1.1","port":443,"protocols":["HTTPS"]},
          {"ip_address":"1.1.1.1","port":0,"protocols":["HTTP"]},
          {"ip_address":"malformed"}
        ]}"#;
        let imported = source_import(ProxySource::ProxyLister, body, None).unwrap();
        assert_eq!(imported.entries.len(), 2);
        assert_eq!(imported.entries[0].country_code.as_deref(), Some("ID"));
        assert_eq!(imported.entries[1].endpoint.protocol, ProxyProtocol::Socks5);
        assert_eq!(imported.entries[1].country_code, None);
        assert_eq!(imported.rejected, 4);
        assert_eq!(imported.duplicates, 1);
        assert_eq!(source_import(ProxySource::ProxyLister, body, Some("ID")).unwrap().entries.len(), 1);
        assert!(source_import(ProxySource::ProxyLister, body, Some("SG")).unwrap().entries.is_empty());
        assert!(source_import(ProxySource::ProxyLister, br#"{"items":[]}"#, None).is_err());
        let large = serde_json::json!({ "results": vec![serde_json::json!({"ip_address":"1.1.1.1","port":80,"protocols":["HTTP"]}); SOURCE_LIMIT + 7] });
        assert_eq!(source_import(ProxySource::ProxyLister, large.to_string().as_bytes(), None).unwrap().duplicates, SOURCE_LIMIT - 1);
    }

    #[test]
    fn text_sources_require_supported_public_proxy_addresses_and_cap_the_batch() {
        let body = b"http://1.1.1.1:8080\r\nhttp://1.1.1.1:8080\r\nsocks5://[2606:4700::1]:1080\r\n\
            socks4://1.1.1.1:1080\r\nhttps://1.1.1.1:443\r\nhttp://127.0.0.1:80\r\n\
            http://user:pass@1.1.1.1:80\r\n8.8.8.8:80\r\n";
        for source in [ProxySource::ProxyScrape, ProxySource::Proxifly] {
            let imported = source_import(source, body, None).unwrap();
            assert_eq!(imported.entries.len(), 2);
            assert_eq!(imported.entries[0].endpoint.protocol, ProxyProtocol::Http);
            assert_eq!(imported.entries[1].endpoint.protocol, ProxyProtocol::Socks5);
            assert_eq!(imported.duplicates, 1);
            assert_eq!(imported.rejected, 5);
            assert!(source_import(source, b"\n<html>blocked</html>", None).is_err());
            let large = "http://1.1.1.1:80\n".repeat(SOURCE_LIMIT + 7);
            assert_eq!(source_import(source, large.as_bytes(), None).unwrap().duplicates, SOURCE_LIMIT - 1);
        }
    }

    #[test]
    fn country_queries_use_the_provider_filter_and_scan_past_unsupported_mirror_records() {
        assert_eq!(country_code("sG").as_deref(), Some("SG"));
        for invalid in ["", "../SG", "EU/JP", "01", "Ç"] {
            assert!(country_code(invalid).is_none());
        }
        let lister = ProxySource::ProxyLister.url(Some("SG"));
        assert!(lister.contains("sort=-quality") && lister.ends_with("&country_code=SG"));
        assert!(ProxySource::ProxyScrape.url(Some("SG")).ends_with("&country=sg"));
        assert!(ProxySource::Proxifly.url(Some("SG")).ends_with("/countries/SG/data.txt"));
        assert!(ProxySource::Proxifly.url(None).ends_with("/protocols/http/data.txt"));

        let mut body = "socks4://1.1.1.1:80\n".repeat(SOURCE_LIMIT);
        for port in 8080..8181 {
            body.push_str(&format!("socks5://1.1.1.1:{port}\n"));
        }
        let imported = source_import(ProxySource::Proxifly, body.as_bytes(), Some("SG")).unwrap();
        assert_eq!(imported.entries.len(), SOURCE_LIMIT);
        assert_eq!(imported.rejected, SOURCE_LIMIT);
    }

    #[test]
    fn search_cooldowns_are_per_country_and_provider_rate_limits_apply_to_all() {
        let now = Instant::now();
        let source = ProxySource::ProxyScrape;
        let mut cooldowns = SourceCooldowns::default();
        assert!(cooldowns.reserve(source, None, now));
        assert!(cooldowns.reserve(source, Some("SG".into()), now));
        assert!(!cooldowns.reserve(source, Some("SG".into()), now));
        let deadline = now + SOURCE_COOLDOWN * 2;
        cooldowns.providers.insert(source, deadline);
        assert!(!cooldowns.reserve(source, Some("JP".into()), now + SOURCE_COOLDOWN));
        assert!(cooldowns.reserve(ProxySource::Proxifly, Some("JP".into()), now));
        assert!(cooldowns.reserve(source, Some("SG".into()), deadline));
    }

    #[test]
    fn source_checks_return_completed_results_within_the_batch_budget() {
        let entries = (8080..8085).map(|port| SourceProxy {
            endpoint: ProxyEndpoint { protocol: ProxyProtocol::Http, host: "1.1.1.1".into(), port },
            country_code: Some("ID".into()),
        }).collect();
        let candidates = SourceImport { entries, duplicates: 1, rejected: 2 };
        let events = std::sync::Arc::new(Mutex::new(Vec::new()));
        let progress = events.clone();
        let runtime = tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap();
        let result = runtime.block_on(async {
            let deadline = TokioInstant::now() + Duration::from_millis(100);
            check_source_candidates(
                candidates,
                deadline,
                |endpoint| async move {
                    if endpoint.port >= 8082 {
                        return std::future::pending().await;
                    }
                    let alive = endpoint.port == 8080;
                    Ok(ProxyCheck {
                        alive,
                        latency_ms: 42,
                        checked_at: 1_800_000_000_000,
                        supports_https: alive.then_some(true),
                        reason: (!alive).then_some("unreachable"),
                        exit_ip: alive.then(|| "1.0.0.1".into()),
                    })
                },
                move |event| progress.lock().unwrap().push(event),
            ).await
        });

        let events = events.lock().unwrap();
        assert!(matches!(events.first(), Some(ProxySourceProgress::Checking { total: 5 })));
        let mut started = HashSet::new();
        let mut finished = HashSet::new();
        for event in &events[1..] {
            match event {
                ProxySourceProgress::Started { endpoint } => assert!(started.insert(endpoint.port)),
                ProxySourceProgress::Finished { endpoint, check } => {
                    assert!(started.contains(&endpoint.port));
                    assert!(finished.insert(endpoint.port));
                    assert_eq!(check.alive, endpoint.port == 8080);
                }
                ProxySourceProgress::Checking { .. } => panic!("duplicate checking event"),
            }
        }
        assert_eq!(started, HashSet::from([8080, 8081, 8082, 8083]));
        assert_eq!(finished, HashSet::from([8080, 8081]));
        assert_eq!(result.checks.len(), 2);
        let first = serde_json::to_value(&result.checks[0]).unwrap();
        assert_eq!(first["endpoint"]["port"], 8080);
        assert_eq!(first["countryCode"], "ID");
        assert!(result.checks[0].check.alive);
        assert_eq!(result.checks[1].proxy.endpoint.port, 8081);
        assert_eq!(result.checks[1].check.reason, Some("unreachable"));
        assert_eq!(result.unchecked, 3);
        assert_eq!(result.duplicates, 1);
        assert_eq!(result.rejected, 2);
    }

    #[test]
    fn rejecting_connect_and_forwarding_http_is_reported_as_http_only() {
        use std::io::{BufRead, BufReader, Write};
        use std::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let server = std::thread::spawn(move || {
            for (expected, response) in [
                ("CONNECT api.ipify.org:443 HTTP/1.1", "HTTP/1.1 403 Forbidden\r\nConnection: close\r\nContent-Length: 0\r\n\r\n"),
                ("GET http://api.ipify.org/ HTTP/1.1", "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: 7\r\n\r\n1.1.1.1"),
            ] {
                let (mut stream, _) = listener.accept().unwrap();
                stream.set_read_timeout(Some(CHECK_TIMEOUT)).unwrap();
                let mut lines = BufReader::new(&stream).lines();
                assert_eq!(lines.next().unwrap().unwrap(), expected);
                for line in lines {
                    if line.unwrap().is_empty() {
                        break;
                    }
                }
                stream.write_all(response.as_bytes()).unwrap();
            }
        });
        let _ = rustls::crypto::ring::default_provider().install_default();
        let client = reqwest::Client::builder()
            .no_proxy()
            .proxy(reqwest::Proxy::all(format!("http://{address}")).unwrap())
            .timeout(CHECK_TIMEOUT)
            .build()
            .unwrap();
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let check = runtime.block_on(probe_ip(&client));
        assert!(check.alive, "{check:?}");
        assert_eq!(check.supports_https, Some(false));
        assert_eq!(check.exit_ip.as_deref(), Some("1.1.1.1"));
        server.join().unwrap();
    }

    #[test]
    #[ignore = "memerlukan jaringan"]
    fn forwarders_that_refuse_connect_pass_via_plain_http_fallback() {
        let endpoint = ProxyEndpoint { protocol: ProxyProtocol::Http, host: "45.131.5.45".into(), port: 80 };
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let check = runtime.block_on(check_proxy(&endpoint)).unwrap();
        assert!(check.alive, "uji gagal: {check:?}");
        assert!(check.exit_ip.is_some());
    }
}
