//! Native browser windows whose page WebView uses the selected Proxy Exit.

use crate::{
    i18n::{self, tr},
    proxy_apps::{check_app_proxy, BROWSER_IP_URL},
    proxy_exit::ProxyExit,
    proxy_finder::{public_ip, ProxyCheck, ProxyEndpoint, ProxyProtocol},
};
use serde::Deserialize;
use std::net::IpAddr;
use tauri::{
    ipc::Channel,
    webview::{NewWindowResponse, PageLoadEvent, WebviewBuilder},
    window::WindowBuilder,
    AppHandle, Emitter, EventTarget, LogicalPosition, LogicalSize, Manager, State, Url, Webview,
    WebviewUrl, Window,
};

const WINDOW_PREFIX: &str = "proxy-browser-";
const TOOLBAR_HEIGHT: f64 = 76.0;
const LOCATION_EVENT: &str = "proxy-browser-location";

pub(crate) fn allows_app_command(webview: &str, command: &str) -> bool {
    if crate::browser_webview::is_agent_browser(webview) {
        return false;
    }
    !webview.starts_with(WINDOW_PREFIX)
        || (webview.ends_with("-toolbar") && command == "proxy_browser_control")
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

fn public_page(url: &Url) -> bool {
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

fn page_address(text: &str) -> Result<Url, String> {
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

    let label = format!("{WINDOW_PREFIX}{}", uuid::Uuid::new_v4());
    let title = tr("Browser Vanta", "Vanta Browser");
    let window = WindowBuilder::new(&app, label)
        .title(format!("{title} · Proxy Exit"))
        .inner_size(1050., 760.)
        .min_inner_size(480., 360.)
        .visible(false)
        .build()
        .map_err(|e| e.to_string())?;
    if let Err(error) = attach_browser(&window, &proxy).await {
        let _ = window.destroy();
        return Err(error);
    }
    Ok(())
}

async fn attach_browser(window: &Window, proxy: &str) -> Result<(), String> {
    let toolbar_label = format!("{}-toolbar", window.label());
    let page_label = format!("{}-page", window.label());
    let size = window
        .inner_size()
        .map_err(|e| e.to_string())?
        .to_logical::<f64>(window.scale_factor().map_err(|e| e.to_string())?);
    let lang = if i18n::en() { "en" } else { "id" };

    let address_bar = WebviewBuilder::new(
        toolbar_label.clone(),
        WebviewUrl::App(format!("index.html?proxy-browser={lang}").into()),
    );
    let report_to = toolbar_label.clone();
    let page = WebviewBuilder::new(
        page_label.clone(),
        WebviewUrl::External(Url::parse("about:blank").unwrap()),
    )
    .incognito(true)
    .devtools(false)
    .on_navigation(|url| url.as_str() == "about:blank" || public_page(url))
    .on_new_window(|_, _| NewWindowResponse::Deny)
    .on_page_load(move |webview, payload| {
        if payload.event() == PageLoadEvent::Finished {
            let _ = webview.emit_to(
                EventTarget::webview(&report_to),
                LOCATION_EVENT,
                payload.url().as_str(),
            );
        }
    });

    // WebView2 processes must have separate data folders when their arguments differ.
    #[cfg(target_os = "windows")]
    let page = {
        use sha2::{Digest, Sha256};
        let key = format!("{:x}", Sha256::digest(proxy.as_bytes()));
        let data = window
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
    let page = window
        .add_child(
            page,
            LogicalPosition::new(0., TOOLBAR_HEIGHT),
            LogicalSize::new(size.width, size.height - TOOLBAR_HEIGHT),
        )
        .map_err(|e| e.to_string())?;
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

    let toolbar = window
        .add_child(
            address_bar,
            LogicalPosition::new(0., 0.),
            LogicalSize::new(size.width, TOOLBAR_HEIGHT),
        )
        .map_err(|e| e.to_string())?;
    #[cfg(target_os = "linux")]
    {
        use gtk::{prelude::*, PackType};

        // Wry packs both children into the window's GtkBox on Linux.
        let (send, receive) = tokio::sync::oneshot::channel();
        toolbar
            .with_webview(move |view| {
                let view = view.inner();
                let container = view
                    .parent()
                    .and_then(|parent| parent.downcast::<gtk::Box>().ok());
                if let Some(container) = &container {
                    view.set_size_request(-1, TOOLBAR_HEIGHT as i32);
                    container.set_child_packing(&view, false, true, 0, PackType::Start);
                    container.reorder_child(&view, 0);
                }
                let _ = send.send(container.is_some());
            })
            .map_err(|e| e.to_string())?;
        if !receive.await.unwrap_or(false) {
            return Err(tr(
                "Bilah alamat Browser Vanta gagal disiapkan.",
                "Could not configure the Vanta Browser address bar.",
            )
            .into());
        }
    }
    #[cfg(target_os = "windows")]
    {
        use tauri::{Rect, WindowEvent};

        let resize_handle = window.clone();
        let resize_page = page.clone();
        window.on_window_event(move |event| {
            let size = match event {
                WindowEvent::Resized(size) => *size,
                WindowEvent::ScaleFactorChanged { new_inner_size, .. } => *new_inner_size,
                _ => return,
            };
            if let Ok(scale) = resize_handle.scale_factor() {
                let size = size.to_logical::<f64>(scale);
                let _ = toolbar.set_bounds(Rect {
                    position: LogicalPosition::new(0., 0.).into(),
                    size: LogicalSize::new(size.width, TOOLBAR_HEIGHT).into(),
                });
                let _ = resize_page.set_bounds(Rect {
                    position: LogicalPosition::new(0., TOOLBAR_HEIGHT).into(),
                    size: LogicalSize::new(size.width, (size.height - TOOLBAR_HEIGHT).max(1.))
                        .into(),
                });
            }
        });
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    let _ = (proxy, toolbar);
    page.navigate(Url::parse(BROWSER_IP_URL).unwrap())
        .map_err(|e| e.to_string())?;
    window.show().map_err(|e| e.to_string())
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum BrowserAction {
    Location,
    Navigate { address: String },
    Back,
    Forward,
    Reload,
}

#[tauri::command]
pub(crate) fn proxy_browser_control(
    webview: Webview,
    action: BrowserAction,
) -> Result<Option<String>, String> {
    let label = webview.window().label().to_owned();
    if !label.starts_with(WINDOW_PREFIX) || webview.label() != format!("{label}-toolbar") {
        return Err(tr(
            "Kontrol browser tidak tersedia di sini.",
            "Browser controls are unavailable here.",
        )
        .into());
    }
    let page = webview
        .get_webview(&format!("{label}-page"))
        .ok_or_else(|| {
            tr(
                "Jendela browser sudah ditutup.",
                "The browser window is closed.",
            )
        })?;
    let result = match action {
        BrowserAction::Location => {
            return page
                .url()
                .map(|url| Some(url.into()))
                .map_err(|e| e.to_string())
        }
        BrowserAction::Navigate { address } => page.navigate(page_address(&address)?),
        BrowserAction::Back => page.eval("history.back()"),
        BrowserAction::Forward => page.eval("history.forward()"),
        BrowserAction::Reload => page.reload(),
    };
    result.map(|_| None).map_err(|e| e.to_string())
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
    fn page_webview_has_no_app_commands() {
        assert!(allows_app_command("main", "proxy_open_vanta_browser"));
        assert!(allows_app_command(
            "proxy-browser-a-toolbar",
            "proxy_browser_control"
        ));
        assert!(!allows_app_command("proxy-browser-a-toolbar", "kv_get"));
        assert!(!allows_app_command(
            "proxy-browser-a-page",
            "proxy_browser_control"
        ));
        assert!(!allows_app_command("proxy-browser-a-page", "kv_get"));
        assert!(!allows_app_command("agent-browser-tab1", "kv_get"));
        assert!(!allows_app_command("agent-browser-tab1", "agent_browser_exec"));
        assert!(!allows_app_command("agent-browser-tab1", "proxy_browser_control"));
    }
}
