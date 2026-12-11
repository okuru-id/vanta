//! Linux host-route prototype. Only builds config: no process launch or OS changes.
//! Keep activation out of IPC until native startup, DNS and failure cleanup are tested.

use crate::proxy_finder::{ProxyEndpoint, ProxyProtocol};
use serde_json::{json, Value};

pub(crate) fn tun_config(endpoint: &ProxyEndpoint, trusted: bool) -> Result<Value, String> {
    if !trusted {
        return Err("proxy_device_requires_trusted_endpoint".into());
    }
    let proxy = endpoint.validate()?;
    let mut outbound = json!({
        "type": match endpoint.protocol {
            ProxyProtocol::Http | ProxyProtocol::Https => "http",
            ProxyProtocol::Socks5 => "socks",
        },
        "server": proxy.ip().to_string(),
        "server_port": proxy.port(),
        "tag": "proxy-exit",
    });
    match endpoint.protocol {
        ProxyProtocol::Https => outbound["tls"] = json!({ "enabled": true }),
        ProxyProtocol::Socks5 => outbound["version"] = json!("5"),
        ProxyProtocol::Http => {}
    }
    Ok(json!({
        // Per-connection logs would reveal destination addresses.
        "log": { "level": "warn" },
        "inbounds": [{
            "type": "tun",
            "tag": "host-tun",
            "interface_name": "vanta-proxy",
            "address": ["198.19.0.1/30", "fd38:776a:6e74:61::1/126"],
            "stack": "gvisor",
            "auto_route": true,
            "strict_route": true,
            "dns_mode": "hijack",
        }],
        "dns": {
            "servers": [{
                "type": "https",
                "tag": "exit-dns",
                "server": "1.1.1.1",
                "server_port": 443,
                "tls": { "enabled": true, "server_name": "cloudflare-dns.com" },
                "detour": "proxy-exit",
            }],
            "final": "exit-dns",
        },
        "outbounds": [outbound],
        "route": {
            "auto_detect_interface": true,
            "rules": [
                { "port": [53], "network": ["tcp", "udp"], "action": "hijack-dns" },
                // Don't send unsupported non-TCP traffic directly. Verify SOCKS5 UDP
                // separately before offering it, even if the protocol can support it.
                { "network": ["udp", "icmp"], "action": "reject" },
            ],
            "final": "proxy-exit",
        }
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::process::{Command, Stdio};

    fn endpoint(protocol: ProxyProtocol) -> ProxyEndpoint {
        // This is never contacted. sing-box check only parses and initializes the configuration.
        ProxyEndpoint { protocol, host: "1.0.0.1".into(), port: 8443 }
    }

    #[test]
    fn refuses_untrusted_or_invalid_candidates() {
        let mut proxy = endpoint(ProxyProtocol::Http);
        assert!(tun_config(&proxy, false).is_err());
        proxy.host = "127.0.0.1".into();
        assert!(tun_config(&proxy, true).is_err());
    }

    #[test]
    fn config_has_only_one_exit_and_dns_uses_it() {
        for protocol in [ProxyProtocol::Http, ProxyProtocol::Https, ProxyProtocol::Socks5] {
            let config = tun_config(&endpoint(protocol), true).unwrap();
            assert_eq!(config["inbounds"][0]["address"].as_array().unwrap().len(), 2);
            assert_eq!(config["inbounds"][0]["strict_route"], true);
            assert_eq!(config["inbounds"][0]["dns_mode"], "hijack");
            assert_eq!(config["outbounds"].as_array().unwrap().len(), 1);
            assert_eq!(config["route"]["final"], "proxy-exit");
            assert_eq!(config["dns"]["servers"][0]["detour"], "proxy-exit");
            assert_eq!(config["route"]["rules"][1]["action"], "reject");
            assert!(config["outbounds"][0]["tls"]["insecure"].is_null());
            assert_eq!(config["outbounds"][0]["tls"]["enabled"].as_bool(), (protocol == ProxyProtocol::Https).then_some(true));
        }
    }

    #[test]
    #[ignore = "requires the pinned sing-box executable; configuration check only"]
    fn sing_box_checks_proxy_device_config() {
        let binary = std::env::var_os("SING_BOX").expect("set SING_BOX to the pinned binary");
        for protocol in [ProxyProtocol::Http, ProxyProtocol::Https, ProxyProtocol::Socks5] {
            let config = tun_config(&endpoint(protocol), true).unwrap().to_string();
            let mut child = Command::new(&binary).args(["check", "-c", "stdin"])
                .stdin(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
            child.stdin.take().unwrap().write_all(config.as_bytes()).unwrap();
            let result = child.wait_with_output().unwrap();
            assert!(result.status.success(), "{protocol:?}: {}", String::from_utf8_lossy(&result.stderr));
        }
    }
}
