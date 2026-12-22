//! Standalone Agent and Proxy Exit windows. Only the native page receives the proxy.

use crate::{
    i18n::{self, tr},
    proxy_apps::{check_app_proxy, BROWSER_IP_URL},
    proxy_exit::ProxyExit,
    proxy_finder::{public_ip, ProxyCheck, ProxyEndpoint, ProxyProtocol},
};
use serde_json::{json, Value};
use std::{collections::HashMap, net::IpAddr, sync::Mutex};
use tauri::{
    ipc::Channel, webview::WebviewBuilder, AppHandle, Emitter, Manager, State, Url, Webview,
    WebviewUrl, WebviewWindowBuilder, Wry,
};

pub(crate) const WINDOW_PREFIX: &str = "proxy-browser-";
pub(crate) const DETACHED: &str = "detached-browser-";

struct Session {
    proxy: Option<String>,
    tabs: Value,
}
#[derive(Default)]
pub(crate) struct BrowserWindows(Mutex<HashMap<String, Session>>);

pub(crate) fn allows_app_command(webview: &str, command: &str) -> bool {
    if crate::browser_webview::is_agent_browser(webview) {
        return false;
    }
    if webview.starts_with(WINDOW_PREFIX) || webview.starts_with(DETACHED) {
        if webview.ends_with("-page") {
            return false;
        }
        return matches!(
            command,
            "browser_window_tabs"
                | "agent_browser_available"
                | "agent_browser_open"
                | "agent_browser_close"
                | "agent_browser_set_bounds"
                | "agent_browser_set_zoom"
                | "agent_browser_reload"
                | "agent_browser_exec"
                | "agent_browser_drain_events"
        ) || (webview.starts_with(DETACHED)
            && matches!(
                command,
                "browser_tool_result"
                    | "agent_browser_devtools"
                    | "agent_browser_set_pick"
                    | "agent_browser_crop_screenshot"
                    | "agent_browser_screenshot"
            ));
    }
    true
}

#[tauri::command]
pub(crate) fn proxy_browser_available() -> bool {
    cfg!(any(target_os = "linux", target_os = "windows"))
}

fn browser_proxy_url(endpoint: &ProxyEndpoint) -> Result<String, String> {
    if endpoint.protocol == ProxyProtocol::Https {
        return Err(tr(
            "Browser Vanta memerlukan proxy HTTP atau SOCKS5.",
            "Vanta Browser requires an HTTP or SOCKS5 proxy.",
        )
        .into());
    }
    Ok(endpoint.url()?.replacen("socks5h://", "socks5://", 1))
}

pub(crate) fn public_page(url: &Url) -> bool {
    if !matches!(url.scheme(), "http" | "https")
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return false;
    }
    let Some(host) = url.host_str() else {
        return false;
    };
    let host = host.trim_matches(['[', ']']).trim_end_matches('.');
    match host.parse::<IpAddr>() {
        Ok(ip) => public_ip(ip),
        Err(_) => host.contains('.') && !host.ends_with(".localhost") && !host.ends_with(".local"),
    }
}

pub(crate) fn page_address(text: &str) -> Result<Url, String> {
    let text = text.trim();
    let url = if text.contains("://") {
        Url::parse(text)
    } else {
        Url::parse(&format!("https://{text}"))
    };
    url.ok().filter(public_page).ok_or_else(|| {
        tr(
            "Masukkan alamat situs publik HTTP atau HTTPS.",
            "Enter a public HTTP or HTTPS address.",
        )
        .into()
    })
}

#[tauri::command]
pub(crate) async fn proxy_open_vanta_browser(
    app: AppHandle,
    exit: State<'_, ProxyExit>,
    progress: Channel<ProxyCheck>,
) -> Result<(), String> {
    if !proxy_browser_available() {
        return Err(tr(
            "Proxy Exit di Browser Vanta belum tersedia pada sistem ini.",
            "Proxy Exit in Vanta Browser is unavailable on this system.",
        )
        .into());
    }
    let endpoint = exit.active_endpoint()?.ok_or_else(|| {
        tr(
            "Aktifkan Proxy Exit terlebih dahulu.",
            "Activate Proxy Exit first.",
        )
    })?;
    let proxy = browser_proxy_url(&endpoint)?;
    if !check_app_proxy(&endpoint, progress).await? {
        return Err(tr(
            "Browser Vanta lewat Exit memerlukan koneksi HTTPS.",
            "Vanta Browser through Exit requires HTTPS.",
        )
        .into());
    }
    if exit.active_endpoint()?.as_ref() != Some(&endpoint) {
        return Err(tr(
            "Proxy Exit berubah. Buka kembali Browser Vanta.",
            "Proxy Exit changed. Open Vanta Browser again.",
        )
        .into());
    }

    open_window(
        &app,
        format!("{WINDOW_PREFIX}{}", uuid::Uuid::new_v4()),
        Some(proxy),
        json!({"urls":[BROWSER_IP_URL],"active":0}),
    )
}

#[tauri::command]
pub(crate) async fn detach_browser(app: AppHandle, id: String, tabs: Value) -> Result<(), String> {
    let id = uuid::Uuid::parse_str(&id).map_err(|e| e.to_string())?;
    open_window(&app, format!("{DETACHED}{id}"), None, tabs)
}

fn open_window(
    app: &AppHandle,
    label: String,
    proxy: Option<String>,
    tabs: Value,
) -> Result<(), String> {
    let title = tr("Browser Vanta", "Vanta Browser");
    let mode = if proxy.is_some() {
        "Proxy Exit"
    } else {
        "Agent"
    };
    let lang = if i18n::en() { "en" } else { "id" };
    let dev_url = app.config().build.dev_url.clone();
    let windows = app.state::<BrowserWindows>();
    windows
        .0
        .lock()
        .unwrap()
        .insert(label.clone(), Session { proxy, tabs });
    if let Err(error) = WebviewWindowBuilder::new(
        app,
        &label,
        WebviewUrl::App(format!("index.html?browser-window={lang}").into()),
    )
    .title(format!("{title} · {mode}"))
    .decorations(false)
    .transparent(true)
    .inner_size(1050., 760.)
    .min_inner_size(640., 360.)
    .on_navigation(move |url| {
        matches!(
            (url.scheme(), url.host_str()),
            ("tauri", Some("localhost")) | ("http" | "https", Some("tauri.localhost"))
        ) || (cfg!(debug_assertions)
            && dev_url
                .as_ref()
                .is_some_and(|dev| dev.origin() == url.origin()))
    })
    .build()
    .map(|window| {
        #[cfg(target_os = "linux")]
        let _ = window.with_webview(|view| {
            use webkit2gtk::WebViewExt;
            let webview = view.inner();
            if let Some(settings) = webview.settings() {
                crate::webkit_refresh::follow_display(&settings);
            }
            crate::window_resize::attach(&webview);
        });
        #[cfg(not(target_os = "linux"))]
        let _ = window;
    }) {
        windows.0.lock().unwrap().remove(&label);
        return Err(error.to_string());
    }
    Ok(())
}

#[tauri::command]
pub(crate) fn browser_window_tabs(
    webview: Webview,
    state: State<BrowserWindows>,
) -> Result<Value, String> {
    state
        .0
        .lock()
        .unwrap()
        .get(webview.label())
        .map(|s| s.tabs.clone())
        .ok_or("Browser closed".into())
}

pub(crate) fn proxy_for(webview: &Webview) -> Result<Option<String>, String> {
    if webview.label() == "main" {
        return Ok(None);
    }
    webview
        .state::<BrowserWindows>()
        .0
        .lock()
        .unwrap()
        .get(webview.label())
        .map(|s| s.proxy.clone())
        .ok_or("Browser closed".into())
}

pub(crate) fn destroyed(app: &AppHandle, label: &str) {
    if app
        .state::<BrowserWindows>()
        .0
        .lock()
        .unwrap()
        .remove(label)
        .is_some()
    {
        crate::browser_webview::forget_window(app, label);
        let _ = app.emit_to("main", "browser-window-closed", label);
    }
}

pub(crate) fn proxy_builder(
    app: &AppHandle,
    page: WebviewBuilder<Wry>,
    proxy: &str,
) -> Result<WebviewBuilder<Wry>, String> {
    let page = page.incognito(true).devtools(false);
    let _ = (app, proxy);
    // WebView2 processes must have separate data folders when their arguments differ.
    #[cfg(target_os = "windows")]
    let page = {
        use sha2::{Digest, Sha256};
        let key = format!("{:x}", Sha256::digest(proxy.as_bytes()));
        let data = app
            .path()
            .app_local_data_dir()
            .map_err(|e| e.to_string())?
            .join("proxy-webview")
            .join(key);
        let host = Url::parse(proxy)
            .map_err(|e| e.to_string())?
            .host_str()
            .unwrap_or_default()
            .to_owned();
        page.data_directory(data).additional_browser_args(&format!(
            "--proxy-server={proxy} --proxy-bypass-list=<-loopback> \
             \"--host-resolver-rules=MAP * ~NOTFOUND, EXCLUDE {host}\" \
             --force-webrtc-ip-handling-policy=disable_non_proxied_udp --disable-quic"
        ))
    };
    Ok(page)
}

pub(crate) async fn configure_proxy(page: &Webview, proxy: &str) -> Result<(), String> {
    let _ = (page, proxy);
    #[cfg(target_os = "linux")]
    {
        use webkit2gtk::{
            NetworkProxyMode, NetworkProxySettings, SettingsExt, WebContextExt, WebViewExt,
            WebsiteDataManagerExt,
        };

        let (send, receive) = tokio::sync::oneshot::channel();
        let proxy = proxy.to_owned();
        page.with_webview(move |view| {
            let view = view.inner();
            let context = view.context().filter(|context| context.is_ephemeral());
            let configured = context
                .and_then(|context| context.website_data_manager())
                .zip(view.settings())
                .map(|(data, settings)| {
                    settings.set_enable_webrtc(false);
                    let mut config = NetworkProxySettings::new(Some(&proxy), &[]);
                    data.set_network_proxy_settings(NetworkProxyMode::Custom, Some(&mut config));
                })
                .is_some();
            let _ = send.send(configured);
        })
        .map_err(|e| e.to_string())?;
        if !receive.await.unwrap_or(false) {
            return Err(tr(
                "Sesi proxy Browser Vanta gagal disiapkan.",
                "Could not configure the Vanta Browser proxy session.",
            )
            .into());
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn address_bar_targets_public_http_and_https_sites() {
        assert_eq!(
            page_address(" example.com:8080/path ").unwrap().as_str(),
            "https://example.com:8080/path"
        );
        assert!(page_address("http://ifconfig.io/").is_ok());
        for input in [
            "localhost:1420",
            "https://tauri.localhost",
            "tauri://localhost/",
            "http://127.1/",
            "http://[::1]/",
            "https://10.0.0.8/",
            "https://user:password@example.com/",
            "file:///tmp/test.html",
        ] {
            assert!(page_address(input).is_err(), "accepted {input}");
        }
    }

    #[test]
    fn separate_windows_limit_agent_access() {
        for label in ["proxy-browser-a", "detached-browser-b"] {
            assert!(allows_app_command(label, "agent_browser_set_bounds"));
            assert!(allows_app_command(label, "agent_browser_set_zoom"));
            assert!(!allows_app_command(
                &format!("{label}-page"),
                "agent_browser_set_zoom"
            ));
            assert!(!allows_app_command(label, "agent_browser_close_all"));
            assert!(!allows_app_command(label, "detach_browser"));
        }
        for command in [
            "agent_browser_set_pick",
            "browser_tool_result",
            "agent_browser_devtools",
        ] {
            assert!(allows_app_command("detached-browser-b", command));
            assert!(!allows_app_command("proxy-browser-a", command));
        }
    }

    #[test]
    fn page_webview_has_no_app_commands() {
        assert!(allows_app_command("main", "proxy_open_vanta_browser"));
        assert!(allows_app_command("proxy-browser-a", "agent_browser_open"));
        assert!(!allows_app_command("proxy-browser-a", "kv_get"));
        assert!(!allows_app_command(
            "proxy-browser-a-page",
            "agent_browser_open"
        ));
        assert!(!allows_app_command("proxy-browser-a-page", "kv_get"));
        assert!(!allows_app_command("agent-browser-tab1", "kv_get"));
        assert!(!allows_app_command(
            "agent-browser-tab1",
            "agent_browser_set_zoom"
        ));
        assert!(!allows_app_command(
            "agent-browser-tab1",
            "agent_browser_exec"
        ));
        assert!(!allows_app_command(
            "agent-browser-tab1",
            "agent_browser_open"
        ));
    }
}
