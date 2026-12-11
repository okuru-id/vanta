//! Bounded, on-demand checks for user-supplied public proxy endpoints.

use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::net::{IpAddr, SocketAddr};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const MAX_IMPORT_BYTES: usize = 64 * 1024;
const MAX_IMPORT_LINES: usize = 256;
const CHECK_URL: &str = "https://api.ipify.org/";
const CHECK_TIMEOUT: Duration = Duration::from_secs(8);
const MAX_RESPONSE_BYTES: usize = 128;
const SOURCE_URL: &str = "https://proxylister.com/api/v1/proxies?limit=100&page=1";
const SOURCE_LIMIT: usize = 100;
const SOURCE_MAX_BYTES: usize = 256 * 1024;
const SOURCE_COOLDOWN: Duration = Duration::from_secs(5 * 60);
static CHECKS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(2);
static NEXT_SOURCE_FETCH: Mutex<Option<Instant>> = Mutex::new(None);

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

fn public_ip(ip: IpAddr) -> bool {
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
}

pub(crate) fn proxy_client(endpoint: &ProxyEndpoint, timeout: Duration) -> Result<reqwest::Client, String> {
    let address = endpoint.validate()?;
    let _ = rustls::crypto::ring::default_provider().install_default();
    let proxy = reqwest::Proxy::all(format!("{}://{address}", endpoint.protocol.proxy_scheme()))
        .map_err(|_| "proxy_invalid_address")?;
    reqwest::Client::builder()
        .no_proxy()
        .proxy(proxy)
        .https_only(true)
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

fn source_import(body: &[u8]) -> Result<ProxyImport, String> {
    let value: serde_json::Value = serde_json::from_slice(body).map_err(|_| "proxy_source_invalid")?;
    let rows = value.get("results").and_then(serde_json::Value::as_array).ok_or("proxy_source_invalid")?;
    let mut seen = HashSet::new();
    let mut result = ProxyImport { entries: Vec::new(), rejected: 0, duplicates: 0 };
    for row in rows.iter().take(SOURCE_LIMIT) {
        let Some(host) = row.get("ip_address").and_then(serde_json::Value::as_str) else { result.rejected += 1; continue; };
        let Some(port) = row.get("port").and_then(serde_json::Value::as_u64).and_then(|n| u16::try_from(n).ok()) else { result.rejected += 1; continue; };
        let Some(protocols) = row.get("protocols").and_then(serde_json::Value::as_array) else { result.rejected += 1; continue; };
        // The source's HTTPS label does not establish TLS to the proxy itself.
        // Import explicitly published HTTP/SOCKS5 transport candidates only.
        let advertised = |name: &str| protocols.iter().any(|item| item.as_str().is_some_and(|value| value.eq_ignore_ascii_case(name)));
        let protocol = if advertised("socks5") { ProxyProtocol::Socks5 } else if advertised("http") { ProxyProtocol::Http } else { result.rejected += 1; continue; };
        match (ProxyEndpoint { protocol, host: host.into(), port }).normalized() {
            Ok(endpoint) if seen.insert(endpoint.clone()) => result.entries.push(endpoint),
            Ok(_) => result.duplicates += 1,
            Err(_) => result.rejected += 1,
        }
    }
    Ok(result)
}

/// One explicit, limited request to the published first-party API. Imported rows
/// stay unverified; this command never connects to any returned endpoint.
#[tauri::command]
pub(crate) async fn proxy_fetch_source() -> Result<ProxyImport, String> {
    {
        let now = Instant::now();
        let mut next = NEXT_SOURCE_FETCH.lock().map_err(|_| "proxy_source_unreachable")?;
        if next.is_some_and(|deadline| deadline > now) {
            return Err("proxy_source_cooldown".into());
        }
        *next = now.checked_add(SOURCE_COOLDOWN);
    }
    let _ = rustls::crypto::ring::default_provider().install_default();
    let client = reqwest::Client::builder()
        .no_proxy()
        .https_only(true)
        .redirect(reqwest::redirect::Policy::none())
        .timeout(CHECK_TIMEOUT)
        .connect_timeout(Duration::from_secs(3))
        .build().map_err(|_| "proxy_source_unreachable")?;
    let mut response = client.get(SOURCE_URL)
        .header(reqwest::header::ACCEPT, "application/json")
        .send().await.map_err(|_| "proxy_source_unreachable")?;
    if response.status() == reqwest::StatusCode::TOO_MANY_REQUESTS {
        if let Ok(mut next) = NEXT_SOURCE_FETCH.lock() {
            // Respect longer numeric Retry-After. For an unsupported value, be conservative.
            let cooldown = response.headers().get(reqwest::header::RETRY_AFTER)
                .and_then(|value| value.to_str().ok()).and_then(|value| value.parse().ok())
                .map(Duration::from_secs).unwrap_or(Duration::from_secs(60 * 60)).max(SOURCE_COOLDOWN);
            *next = Instant::now().checked_add(cooldown).or_else(|| Instant::now().checked_add(Duration::from_secs(24 * 60 * 60)));
        }
        return Err("proxy_source_rate_limited".into());
    }
    if response.status() != reqwest::StatusCode::OK
        || response.content_length().is_some_and(|size| size > SOURCE_MAX_BYTES as u64)
    {
        return Err("proxy_source_invalid".into());
    }
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| "proxy_source_unreachable")? {
        if body.len().saturating_add(chunk.len()) > SOURCE_MAX_BYTES {
            return Err("proxy_source_invalid".into());
        }
        body.extend_from_slice(&chunk);
    }
    source_import(&body)
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ProxyCheck {
    pub(crate) alive: bool,
    pub(crate) latency_ms: u64,
    pub(crate) checked_at: u64,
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

async fn fetch_check(client: &reqwest::Client) -> Result<IpAddr, &'static str> {
    let mut response = client.get(CHECK_URL).send().await.map_err(|e| transport_reason(&e))?;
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
    // One explicit check per click, no scanning, redirects or opt-out of TLS validation.
    let _permit = CHECKS.try_acquire().map_err(|_| "proxy_check_busy")?;
    let client = proxy_client(endpoint, CHECK_TIMEOUT)?;
    let start = Instant::now();
    let result = tokio::time::timeout(CHECK_TIMEOUT, fetch_check(&client)).await.unwrap_or(Err("timeout"));
    let elapsed = duration_ms(start.elapsed());
    let checked_at = duration_ms(SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default());
    let (exit_ip, reason) = match result {
        Ok(ip) => (Some(ip.to_string()), None),
        Err(reason) => (None, Some(reason)),
    };
    Ok(ProxyCheck { alive: exit_ip.is_some(), latency_ms: elapsed, checked_at, reason, exit_ip })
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
          {"ip_address":"1.1.1.1","port":8080,"protocols":["HTTP","HTTPS"]},
          {"ip_address":"1.1.1.1","port":8080,"protocols":["HTTP"]},
          {"ip_address":"2606:4700::1","port":1080,"protocols":["SOCKS5"]},
          {"ip_address":"203.0.113.2","port":80,"protocols":["HTTP"]},
          {"ip_address":"1.1.1.1","port":443,"protocols":["HTTPS"]},
          {"ip_address":"1.1.1.1","port":0,"protocols":["HTTP"]},
          {"ip_address":"malformed"}
        ]}"#;
        let imported = source_import(body).unwrap();
        assert_eq!(imported.entries.len(), 2);
        assert_eq!(imported.entries[1].protocol, ProxyProtocol::Socks5);
        assert_eq!(imported.rejected, 4);
        assert_eq!(imported.duplicates, 1);
        assert!(source_import(br#"{"items":[]}"#).is_err());
        let large = serde_json::json!({ "results": vec![serde_json::json!({"ip_address":"1.1.1.1","port":80,"protocols":["HTTP"]}); SOURCE_LIMIT + 7] });
        assert_eq!(source_import(large.to_string().as_bytes()).unwrap().duplicates, SOURCE_LIMIT - 1);
    }
}
