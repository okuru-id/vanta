//! Native child WebView manager for the Agent Browser panel.
//!
//! Each browser tab owns a real OS WebView (`agent-browser-<id>`) attached as a child of its
//! host window:
//! - Linux: reparented into a `gtk::Overlay` wrapping the host WebView so arbitrary `(x, y, w, h)`
//!   bounds work without splitting the window's `GtkBox`.
//! - Windows / macOS: positioned directly via Tauri's `Window::add_child` + `Webview::set_bounds`.
//!
//! Security: `agent-browser-*` WebViews are blocked from invoking ANY Tauri app command in
//! `allows_app_command`. Communication from Vanta to the page goes through `webview.eval` /
//! `eval_with_callback` targeting an unguessable per-tab closure property installed via
//! `initialization_script`.

use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
#[cfg(not(target_os = "linux"))]
use tauri::Rect;
use tauri::{
    webview::{NewWindowResponse, PageLoadEvent, WebviewBuilder},
    AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, State, Url, Webview, WebviewUrl,
};

pub(crate) const WEBVIEW_PREFIX: &str = "agent-browser-";
const EVENT_NAME: &str = "agent-browser-event";
const PICKER_SCRIPT: &str = include_str!("browser_picker.js");
const SHOT_SCRIPT: &str = include_str!("modern_screenshot.js");

pub(crate) fn is_agent_browser(label: &str) -> bool {
    label.starts_with(WEBVIEW_PREFIX)
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub(crate) struct LogicalBounds {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl LogicalBounds {
    pub(crate) fn sanitized(self) -> Self {
        let finite = |v: f64| if v.is_finite() { v } else { 0.0 };
        Self {
            x: finite(self.x).max(0.0),
            y: finite(self.y).max(0.0),
            width: finite(self.width).max(1.0),
            height: finite(self.height).max(1.0),
        }
    }

    #[cfg(not(target_os = "linux"))]
    fn to_rect(self) -> Rect {
        let b = self.sanitized();
        Rect {
            position: LogicalPosition::new(b.x, b.y).into(),
            size: LogicalSize::new(b.width, b.height).into(),
        }
    }
}

#[derive(Debug, Clone)]
struct TabWebview {
    owner: String,
    label: String,
    bridge_key: String,
    bounds: LogicalBounds,
    visible: bool,
    devtools_open: bool,
}

#[derive(Default)]
pub(crate) struct AgentBrowsers {
    tabs: Mutex<HashMap<String, TabWebview>>,
}

/// Sanitize a tab ID into a safe Tauri webview label (`agent-browser-<id>`).
pub(crate) fn webview_label(tab_id: &str) -> Result<String, String> {
    let clean: String = tab_id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .take(64)
        .collect();
    if clean.is_empty() {
        return Err("Invalid browser tab id.".into());
    }
    Ok(format!("{WEBVIEW_PREFIX}{clean}"))
}

/// Normalize and validate an address bar or MCP navigation URL.
/// Allows `http://` and `https://` for both local dev servers and public sites, while rejecting
/// Tauri's own app origins (`tauri://`, `https://tauri.localhost`, `http://tauri.localhost`)
/// and non-HTTP schemes (`file://`, `javascript:`, `data:`).
pub(crate) fn normalize_url(raw: &str) -> Result<Url, String> {
    let text = raw.trim();
    if text.is_empty() {
        return Err("Alamat tidak valid.".into());
    }
    let with_scheme = if text.contains("://") {
        text.to_string()
    } else if text.starts_with("localhost")
        || text.starts_with("127.")
        || text.starts_with("0.0.0.0")
        || text.starts_with("[::1]")
    {
        format!("http://{text}")
    } else {
        format!("https://{text}")
    };
    let url = Url::parse(&with_scheme).map_err(|_| "Alamat tidak valid.".to_string())?;
    if !is_allowed_navigation(&url) {
        return Err("Alamat ini tidak diizinkan di browser Vanta.".into());
    }
    Ok(url)
}

/// Allowed top-level navigation targets inside an agent browser tab.
pub(crate) fn is_allowed_navigation(url: &Url) -> bool {
    if url.as_str() == "about:blank" {
        return true;
    }
    if !matches!(url.scheme(), "http" | "https") {
        return false;
    }
    let Some(host) = url.host_str() else {
        return false;
    };
    // Never allow loading Vanta's own Tauri origin inside an untrusted agent browser tab.
    !(host.eq_ignore_ascii_case("tauri.localhost")
        || host.to_ascii_lowercase().ends_with(".tauri.localhost"))
}

fn generate_bridge_key() -> String {
    format!("__vb_{}", uuid::Uuid::new_v4().simple())
}

/// Build the initialization script injected before any page script in child WebViews.
pub(crate) fn build_init_script(bridge_key: &str) -> String {
    let key_json = serde_json::to_string(bridge_key).unwrap_or_else(|_| "\"__vb\"".into());
    format!(
        "(()=>{{if(window[{key_json}])return;\
         var __vantaShotMod=(function(){{var module={{exports:{{}}}},exports=module.exports;{SHOT_SCRIPT};return module.exports;}})();\
         var __vantaBridgeKey={key_json};\
         {PICKER_SCRIPT}\
         }})();"
    )
}

fn clamp_zoom(zoom: f64) -> f64 {
    if !zoom.is_finite() {
        1.0
    } else {
        zoom.clamp(0.25, 3.0)
    }
}

/// Batas gambar untuk agent: terbaca, tetapi tetap ringan bagi model kecil.
#[cfg(target_os = "linux")]
const AGENT_IMAGE_MAX: (i32, i32) = (1280, 4000);

/// Ukuran baru agar `(w, h)` muat di `max`, atau None bila sudah muat.
#[cfg(any(target_os = "linux", test))]
fn fit_size(w: i32, h: i32, max: (i32, i32)) -> Option<(i32, i32)> {
    let scale = (max.0 as f64 / w as f64).min(max.1 as f64 / h as f64);
    (scale < 1.0).then(|| {
        (
            ((w as f64 * scale).round() as i32).max(1),
            ((h as f64 * scale).round() as i32).max(1),
        )
    })
}

/// Compute pixel crop rectangle on a captured surface `(surface_w, surface_h)` from CSS logical
/// coordinates `(crop)` within a viewport `(viewport_w, viewport_h)`.
pub(crate) fn compute_crop_rect(
    surface_w: i32,
    surface_h: i32,
    crop: LogicalBounds,
    viewport_w: f64,
    viewport_h: f64,
) -> Option<(i32, i32, i32, i32)> {
    if surface_w <= 0 || surface_h <= 0 || !viewport_w.is_finite() || !viewport_h.is_finite() {
        return None;
    }
    let vw = viewport_w.max(1.0);
    let vh = viewport_h.max(1.0);
    let b = crop.sanitized();
    let sx = surface_w as f64 / vw;
    let sy = surface_h as f64 / vh;
    let max_x = (surface_w - 1).max(0) as f64;
    let max_y = (surface_h - 1).max(0) as f64;
    let x = (b.x * sx).floor().clamp(0.0, max_x) as i32;
    let y = (b.y * sy).floor().clamp(0.0, max_y) as i32;
    let right = ((b.x + b.width) * sx)
        .ceil()
        .clamp((x + 1) as f64, surface_w as f64) as i32;
    let bottom = ((b.y + b.height) * sy)
        .ceil()
        .clamp((y + 1) as f64, surface_h as f64) as i32;
    let w = (right - x).max(1).min(surface_w - x);
    let h = (bottom - y).max(1).min(surface_h - y);
    if w <= 0 || h <= 0 {
        return None;
    }
    Some((x, y, w, h))
}

#[cfg(target_os = "linux")]
mod linux_overlay {
    use super::{compute_crop_rect, LogicalBounds};
    use gtk::prelude::*;
    use std::cell::RefCell;
    use std::collections::HashMap;
    use tauri::{AppHandle, Manager, Webview};

    thread_local! {
        static BOUNDS: RefCell<HashMap<String, gtk::gdk::Rectangle>> = RefCell::new(HashMap::new());
        static OVERLAYS: RefCell<HashMap<String,gtk::glib::WeakRef<gtk::Overlay>>> = RefCell::new(HashMap::new());
    }

    fn to_gdk_rect(bounds: LogicalBounds) -> gtk::gdk::Rectangle {
        let b = bounds.sanitized();
        gtk::gdk::Rectangle::new(
            b.x.round() as i32,
            b.y.round() as i32,
            b.width.round().max(1.0) as i32,
            b.height.round().max(1.0) as i32,
        )
    }

    /// Ensure the host WebView sits as the base child of a `gtk::Overlay` so child browser
    /// WebViews can be positioned at exact logical coordinates over it.
    fn ensure_overlay(main_wv: &webkit2gtk::WebView) -> Option<gtk::Overlay> {
        let parent = main_wv.parent()?;
        if let Ok(overlay) = parent.clone().downcast::<gtk::Overlay>() {
            return Some(overlay);
        }
        let vbox = parent.downcast::<gtk::Box>().ok()?;
        let overlay = gtk::Overlay::new();
        overlay.set_widget_name("vanta-browser-overlay");
        overlay.set_hexpand(true);
        overlay.set_vexpand(true);
        overlay.connect_get_child_position(|_overlay, widget| {
            let name = widget.widget_name();
            BOUNDS.with(|map| map.borrow().get(name.as_str()).copied())
        });
        vbox.remove(main_wv);
        overlay.add(main_wv);
        vbox.pack_start(&overlay, true, true, 0);
        vbox.reorder_child(&overlay, 0);
        overlay.show();
        Some(overlay)
    }

    pub(super) async fn attach_child(
        app: &AppHandle,
        child: &Webview,
        label: String,
        bounds: LogicalBounds,
        visible: bool,
    ) -> Result<(), String> {
        let owner = child.window().label().to_owned();
        let key = owner.clone();
        let Some(main_webview) = app.get_webview(&owner) else {
            return Err("Jendela utama Vanta tidak tersedia.".into());
        };
        let (tx_main, rx_main) = tokio::sync::oneshot::channel();
        main_webview
            .with_webview(move |main_platform| {
                let main_wv = main_platform.inner();
                let ok = ensure_overlay(&main_wv)
                    .map(|overlay| {
                        OVERLAYS.with(|map| map.borrow_mut().insert(key, overlay.downgrade()))
                    })
                    .is_some();
                let _ = tx_main.send(ok);
            })
            .map_err(|e| e.to_string())?;
        if !rx_main.await.unwrap_or(false) {
            return Err("Gagal menyiapkan layer overlay browser.".into());
        }

        let rect = to_gdk_rect(bounds);
        let (tx_child, rx_child) = tokio::sync::oneshot::channel();
        child
            .with_webview(move |child_platform| {
                use webkit2gtk::{
                    SettingsExt, UserContentInjectedFrames, UserContentManagerExt, UserStyleLevel,
                    UserStyleSheet, WebViewExt,
                };
                let overlay =
                    OVERLAYS.with(|slot| slot.borrow().get(&owner).and_then(|w| w.upgrade()));
                let Some(overlay) = overlay else {
                    let _ = tx_child.send(Err("Layer overlay browser tidak tersedia.".into()));
                    return;
                };
                let child_wv = child_platform.inner();
                if let Some(settings) = WebViewExt::settings(&child_wv) {
                    crate::webkit_refresh::follow_display(&settings);
                    settings.set_enable_developer_extras(
                        !owner.starts_with(crate::proxy_browser::WINDOW_PREFIX),
                    );
                }
                // Use grayscale smoothing like Chrome on Linux. A user-level default
                // lets the page override it and leaves font weights and metrics intact.
                if let Some(manager) = WebViewExt::user_content_manager(&child_wv) {
                    manager.add_style_sheet(&UserStyleSheet::new(
                        ":root { -webkit-font-smoothing: antialiased; }",
                        UserContentInjectedFrames::AllFrames,
                        UserStyleLevel::User,
                        &[],
                        &[],
                    ));
                }
                crate::window_resize::attach(&child_wv);
                child_wv.set_widget_name(&label);
                if let Some(prev_parent) = child_wv
                    .parent()
                    .and_then(|p| p.downcast::<gtk::Container>().ok())
                {
                    prev_parent.remove(&child_wv);
                }
                BOUNDS.with(|map| {
                    map.borrow_mut().insert(label.clone(), rect);
                });
                child_wv.set_halign(gtk::Align::Fill);
                child_wv.set_valign(gtk::Align::Fill);
                child_wv.set_size_request(1, 1);
                overlay.add_overlay(&child_wv);
                if visible {
                    child_wv.show();
                } else {
                    child_wv.hide();
                }
                overlay.queue_resize();
                let _ = tx_child.send(Ok(()));
            })
            .map_err(|e| e.to_string())?;
        rx_child
            .await
            .map_err(|_| "GTK main thread closed.".to_string())?
    }

    pub(super) fn update_bounds(
        child: &Webview,
        label: String,
        bounds: LogicalBounds,
        visible: bool,
    ) -> Result<(), String> {
        let rect = to_gdk_rect(bounds);
        child
            .with_webview(move |platform| {
                let child_wv = platform.inner();
                BOUNDS.with(|map| {
                    map.borrow_mut().insert(label, rect);
                });
                if visible {
                    child_wv.show();
                } else {
                    child_wv.hide();
                }
                child_wv.queue_resize();
                if let Some(parent) = child_wv.parent() {
                    parent.queue_resize();
                }
            })
            .map_err(|e| e.to_string())
    }

    pub(super) fn detach_child(child: &Webview, label: String) {
        let _ = child.with_webview(move |platform| {
            BOUNDS.with(|map| {
                map.borrow_mut().remove(&label);
            });
            let child_wv = platform.inner();
            if let Some(parent) = child_wv
                .parent()
                .and_then(|p| p.downcast::<gtk::Container>().ok())
            {
                parent.remove(&child_wv);
                parent.queue_resize();
            }
        });
    }

    pub(super) fn forget(owner: &str, labels: Vec<String>) {
        OVERLAYS.with(|map| {
            map.borrow_mut().remove(owner);
        });
        BOUNDS.with(|map| map.borrow_mut().retain(|label, _| !labels.contains(label)));
    }

    pub(super) fn clear_all_bounds(app: &AppHandle) {
        let _ = app.run_on_main_thread(|| {
            BOUNDS.with(|map| map.borrow_mut().clear());
        });
    }

    /// Capture a native PNG screenshot of the visible WebKitGTK viewport, optionally cropped to
    /// a CSS logical rectangle `(rect, viewport_w, viewport_h)`. `max_size` shrinks the result;
    /// `full_page` captures the whole document instead of the viewport.
    pub(super) async fn native_png_snapshot(
        child: &Webview,
        crop: Option<(LogicalBounds, f64, f64)>,
        max_size: Option<(i32, i32)>,
        full_page: bool,
    ) -> Result<Vec<u8>, String> {
        use webkit2gtk::{SnapshotOptions, SnapshotRegion, WebViewExt};
        let (tx, rx) = tokio::sync::oneshot::channel();
        let tx = std::sync::Arc::new(std::sync::Mutex::new(Some(tx)));
        let tx_err = tx.clone();
        child
            .with_webview(move |platform| {
                let child_wv = platform.inner();
                let tx_cb = tx.clone();
                child_wv.snapshot(
                    if full_page {
                        SnapshotRegion::FullDocument
                    } else {
                        SnapshotRegion::Visible
                    },
                    SnapshotOptions::NONE,
                    gtk::gio::Cancellable::NONE,
                    move |result| {
                        let out = result.map_err(|e| e.to_string()).and_then(|surface| {
                            let (w, h) = {
                                let mapped =
                                    surface.map_to_image(None).map_err(|e| e.to_string())?;
                                (mapped.width(), mapped.height())
                            };
                            if w <= 0 || h <= 0 {
                                return Err("Ukuran tangkapan layar kosong.".into());
                            }
                            let (cx, cy, cw, ch) = match crop {
                                Some((rect, vw, vh)) => compute_crop_rect(w, h, rect, vw, vh)
                                    .ok_or_else(|| {
                                        "Wilayah tangkapan layar tidak valid.".to_string()
                                    })?,
                                None => (0, 0, w, h),
                            };
                            let pixbuf =
                                gtk::gdk::pixbuf_get_from_surface(&surface, cx, cy, cw, ch)
                                    .ok_or_else(|| {
                                        "Gagal mengonversi tangkapan layar.".to_string()
                                    })?;
                            let pixbuf = match max_size.and_then(|max| super::fit_size(cw, ch, max)) {
                                Some((w, h)) => pixbuf
                                    .scale_simple(w, h, gtk::gdk_pixbuf::InterpType::Bilinear)
                                    .ok_or_else(|| {
                                        "Gagal mengecilkan tangkapan layar.".to_string()
                                    })?,
                                None => pixbuf,
                            };
                            pixbuf
                                .save_to_bufferv("png", &[])
                                .map_err(|e| e.to_string())
                        });
                        if let Some(sender) = tx_cb.lock().unwrap().take() {
                            let _ = sender.send(out);
                        }
                    },
                );
            })
            .map_err(|e| e.to_string())?;
        match tokio::time::timeout(std::time::Duration::from_secs(10), rx).await {
            Ok(Ok(res)) => res,
            Ok(Err(_)) => Err("Gagal menangkap tangkapan layar WebView.".into()),
            Err(_) => {
                let _ = tx_err.lock().unwrap().take();
                Err("Tangkapan layar WebView melebihi batas waktu.".into())
            }
        }
    }
}

/// Evaluate a JS expression in `webview` and parse the JSON string returned by wry's callback.
async fn eval_json(webview: &Webview, js: String, timeout: Duration) -> Result<Value, String> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    let tx = Arc::new(Mutex::new(Some(tx)));
    webview
        .eval_with_callback(js, move |raw| {
            if let Some(sender) = tx.lock().unwrap().take() {
                let _ = sender.send(raw);
            }
        })
        .map_err(|e| e.to_string())?;
    let raw = tokio::time::timeout(timeout, rx)
        .await
        .map_err(|_| "Halaman tidak menjawab.".to_string())?
        .map_err(|_| "Halaman ditutup saat perintah berjalan.".to_string())?;
    if raw.trim().is_empty() {
        return Ok(Value::Null);
    }
    serde_json::from_str(&raw).map_err(|_| format!("Respons halaman tidak valid: {raw}"))
}

fn get_tab_and_webview(
    caller: &Webview,
    state: &AgentBrowsers,
    tab_id: &str,
) -> Result<(TabWebview, Webview), String> {
    let entry = state
        .tabs
        .lock()
        .unwrap()
        .get(tab_id)
        .filter(|entry| entry.owner == caller.label())
        .cloned()
        .ok_or_else(|| "Tab browser belum dibuka.".to_string())?;
    let webview = caller
        .get_webview(&entry.label)
        .ok_or_else(|| "WebView tab browser tidak tersedia.".to_string())?;
    Ok((entry, webview))
}

#[tauri::command]
pub(crate) fn agent_browser_available() -> bool {
    cfg!(any(
        target_os = "linux",
        target_os = "windows",
        target_os = "macos"
    ))
}

#[tauri::command]
pub(crate) async fn agent_browser_open(
    webview: Webview,
    app: AppHandle,
    state: State<'_, AgentBrowsers>,
    tab_id: String,
    url: String,
    bounds: LogicalBounds,
    visible: bool,
) -> Result<String, String> {
    let proxy = crate::proxy_browser::proxy_for(&webview)?;
    let proxied = proxy.is_some();
    let parsed = if proxied {
        crate::proxy_browser::page_address(&url)?
    } else {
        normalize_url(&url)?
    };
    let label = webview_label(&tab_id)?;
    let bounds = bounds.sanitized();

    // Reuse existing child WebView if this tab already has one.
    if let Some(existing) = app.get_webview(&label) {
        if existing.window().label() != webview.label()
            || !state.tabs.lock().unwrap().contains_key(&tab_id)
        {
            return Err("Different browser window".into());
        }
        existing
            .navigate(parsed.clone())
            .map_err(|e| e.to_string())?;
        apply_bounds(&existing, &label, bounds, visible)?;
        if let Some(entry) = state.tabs.lock().unwrap().get_mut(&tab_id) {
            entry.bounds = bounds;
            entry.visible = visible;
        }
        return Ok(parsed.to_string());
    }

    let window = webview.window();
    let owner = webview.label().to_owned();
    let popup_owner = owner.clone();
    let title_owner = owner.clone();
    let load_owner = owner.clone();

    let bridge_key = generate_bridge_key();
    let init_script = build_init_script(&bridge_key);

    let load_app = app.clone();
    let load_tab = tab_id.clone();
    let title_app = app.clone();
    let title_tab = tab_id.clone();
    let popup_app = app.clone();
    let popup_tab = tab_id.clone();

    let builder = WebviewBuilder::new(
        label.clone(),
        WebviewUrl::External(if proxied {
            Url::parse("about:blank").unwrap()
        } else {
            parsed.clone()
        }),
    )
    .devtools(true)
    .initialization_script(&init_script)
    .on_navigation(move |url| {
        if proxied {
            url.as_str() == "about:blank" || crate::proxy_browser::public_page(url)
        } else {
            is_allowed_navigation(url)
        }
    })
    .on_new_window(move |target, _| {
        if (!proxied || crate::proxy_browser::public_page(&target))
            && is_allowed_navigation(&target)
            && target.as_str() != "about:blank"
        {
            let _ = popup_app.emit_to(
                tauri::EventTarget::webview(&popup_owner),
                EVENT_NAME,
                json!({
                    "tabId": popup_tab,
                    "type": "new-tab",
                    "url": target.as_str(),
                }),
            );
        }
        NewWindowResponse::Deny
    })
    .on_page_load(move |_wv, payload| {
        let phase = match payload.event() {
            PageLoadEvent::Started => "started",
            PageLoadEvent::Finished => "finished",
        };
        let _ = load_app.emit_to(
            tauri::EventTarget::webview(&load_owner),
            EVENT_NAME,
            json!({
                "tabId": load_tab,
                "type": "load",
                "event": phase,
                "url": payload.url().as_str(),
            }),
        );
    })
    .on_document_title_changed(move |_wv, title| {
        let _ = title_app.emit_to(
            tauri::EventTarget::webview(&title_owner),
            EVENT_NAME,
            json!({
                "tabId": title_tab,
                "type": "title",
                "title": title,
            }),
        );
    });

    let builder = if let Some(proxy) = &proxy {
        crate::proxy_browser::proxy_builder(&app, builder, proxy)?
    } else {
        builder
    };
    let child = window
        .add_child(
            builder,
            LogicalPosition::new(bounds.x, bounds.y),
            LogicalSize::new(bounds.width, bounds.height),
        )
        .map_err(|e| e.to_string())?;

    #[cfg(target_os = "linux")]
    {
        if let Err(err) =
            linux_overlay::attach_child(&app, &child, label.clone(), bounds, visible).await
        {
            let _ = child.close();
            return Err(err);
        }
    }
    #[cfg(not(target_os = "linux"))]
    {
        if !visible {
            let _ = child.hide();
        }
    }

    if let Some(proxy) = proxy {
        if let Err(error) = crate::proxy_browser::configure_proxy(&child, &proxy)
            .await
            .and_then(|_| child.navigate(parsed.clone()).map_err(|e| e.to_string()))
        {
            #[cfg(target_os = "linux")]
            linux_overlay::detach_child(&child, label.clone());
            let _ = child.close();
            return Err(error);
        }
    }
    state.tabs.lock().unwrap().insert(
        tab_id,
        TabWebview {
            owner,
            label,
            bridge_key,
            bounds,
            visible,
            devtools_open: false,
        },
    );

    Ok(parsed.to_string())
}

fn apply_bounds(
    webview: &Webview,
    label: &str,
    bounds: LogicalBounds,
    visible: bool,
) -> Result<(), String> {
    let bounds = bounds.sanitized();
    #[cfg(target_os = "linux")]
    {
        linux_overlay::update_bounds(webview, label.to_string(), bounds, visible)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = label;
        webview
            .set_bounds(bounds.to_rect())
            .map_err(|e| e.to_string())?;
        if visible {
            webview.show().map_err(|e| e.to_string())
        } else {
            webview.hide().map_err(|e| e.to_string())
        }
    }
}

#[tauri::command]
pub(crate) fn agent_browser_navigate(
    caller: Webview,
    state: State<'_, AgentBrowsers>,
    tab_id: String,
    url: String,
) -> Result<String, String> {
    let parsed = normalize_url(&url)?;
    let (_, webview) = get_tab_and_webview(&caller, &state, &tab_id)?;
    webview
        .navigate(parsed.clone())
        .map_err(|e| e.to_string())?;
    Ok(parsed.to_string())
}

#[tauri::command]
pub(crate) fn agent_browser_set_bounds(
    caller: Webview,
    state: State<'_, AgentBrowsers>,
    tab_id: String,
    bounds: LogicalBounds,
    visible: bool,
) -> Result<(), String> {
    let bounds = bounds.sanitized();
    let label = {
        let mut tabs = state.tabs.lock().unwrap();
        let Some(entry) = tabs
            .get_mut(&tab_id)
            .filter(|entry| entry.owner == caller.label())
        else {
            return Ok(());
        };
        if entry.bounds == bounds && entry.visible == visible {
            return Ok(());
        }
        entry.bounds = bounds;
        entry.visible = visible;
        entry.label.clone()
    };
    if let Some(webview) = caller.get_webview(&label) {
        apply_bounds(&webview, &label, bounds, visible)?;
    }
    Ok(())
}

#[tauri::command]
pub(crate) fn agent_browser_reload(
    caller: Webview,
    state: State<'_, AgentBrowsers>,
    tab_id: String,
) -> Result<(), String> {
    let (_, webview) = get_tab_and_webview(&caller, &state, &tab_id)?;
    webview.reload().map_err(|e| e.to_string())
}

#[tauri::command]
pub(crate) fn agent_browser_close(
    caller: Webview,
    state: State<'_, AgentBrowsers>,
    tab_id: String,
) -> Result<(), String> {
    let entry = {
        let mut tabs = state.tabs.lock().unwrap();
        if !tabs
            .get(&tab_id)
            .is_some_and(|entry| entry.owner == caller.label())
        {
            return Ok(());
        }
        tabs.remove(&tab_id)
    };
    if let Some(entry) = entry {
        if let Some(webview) = caller.get_webview(&entry.label) {
            #[cfg(target_os = "linux")]
            linux_overlay::detach_child(&webview, entry.label.clone());
            let _ = webview.close();
        }
    }
    Ok(())
}

pub(crate) fn forget_window(app: &AppHandle, owner: &str) {
    let mut labels = Vec::new();
    app.state::<AgentBrowsers>()
        .tabs
        .lock()
        .unwrap()
        .retain(|_, tab| {
            if tab.owner == owner {
                labels.push(tab.label.clone());
                false
            } else {
                true
            }
        });
    #[cfg(target_os = "linux")]
    linux_overlay::forget(owner, labels);
}

pub(crate) fn close_all(app: &AppHandle) {
    for (label, window) in app.windows() {
        if label.starts_with(crate::proxy_browser::DETACHED)
            || label.starts_with(crate::proxy_browser::WINDOW_PREFIX)
        {
            let _ = window.destroy();
        }
    }
    let entries: Vec<TabWebview> = app
        .state::<AgentBrowsers>()
        .tabs
        .lock()
        .unwrap()
        .drain()
        .map(|(_, entry)| entry)
        .collect();
    for entry in entries {
        if let Some(webview) = app.get_webview(&entry.label) {
            #[cfg(target_os = "linux")]
            linux_overlay::detach_child(&webview, entry.label.clone());
            let _ = webview.close();
        }
    }
    #[cfg(target_os = "linux")]
    linux_overlay::clear_all_bounds(app);
}

#[tauri::command]
pub(crate) fn agent_browser_close_all(app: AppHandle) -> Result<(), String> {
    close_all(&app);
    Ok(())
}

#[tauri::command]
pub(crate) fn agent_browser_devtools(
    caller: Webview,
    state: State<'_, AgentBrowsers>,
    tab_id: String,
    open: Option<bool>,
) -> Result<bool, String> {
    let (entry, webview) = get_tab_and_webview(&caller, &state, &tab_id)?;
    let next = open.unwrap_or(!entry.devtools_open);
    if next {
        webview.open_devtools();
    } else {
        webview.close_devtools();
    }
    if let Some(tab) = state.tabs.lock().unwrap().get_mut(&tab_id) {
        tab.devtools_open = next;
    }
    Ok(next)
}

#[tauri::command]
pub(crate) fn agent_browser_set_zoom(
    caller: Webview,
    state: State<'_, AgentBrowsers>,
    tab_id: String,
    zoom: f64,
) -> Result<(), String> {
    let (_, webview) = get_tab_and_webview(&caller, &state, &tab_id)?;
    webview
        .set_zoom(clamp_zoom(zoom))
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub(crate) fn agent_browser_set_pick(
    caller: Webview,
    state: State<'_, AgentBrowsers>,
    tab_id: String,
    mode: Option<String>,
    cancel_keys: Vec<String>,
) -> Result<(), String> {
    let (entry, webview) = get_tab_and_webview(&caller, &state, &tab_id)?;
    let key = serde_json::to_string(&entry.bridge_key).unwrap();
    let mode_js = serde_json::to_string(&mode).unwrap();
    let keys_js = serde_json::to_string(&cancel_keys).unwrap();
    let js = format!(
        "(()=>{{\
          const b=window[{key}];\
          if(b&&b.setPick)b.setPick({mode_js},{keys_js});\
        }})();"
    );
    webview.eval(js).map_err(|e| e.to_string())
}

#[tauri::command]
pub(crate) async fn agent_browser_drain_events(
    caller: Webview,
    state: State<'_, AgentBrowsers>,
    tab_id: String,
) -> Result<Value, String> {
    let (entry, webview) = get_tab_and_webview(&caller, &state, &tab_id)?;
    let key = serde_json::to_string(&entry.bridge_key).unwrap();
    let js = format!(
        "(()=>{{\
          const b=window[{key}];\
          return b&&b.drainEvents?b.drainEvents():{{url:location.href,title:document.title,events:[]}};\
        }})()"
    );
    eval_json(&webview, js, Duration::from_secs(3)).await
}

#[tauri::command]
pub(crate) async fn agent_browser_exec(
    caller: Webview,
    state: State<'_, AgentBrowsers>,
    tab_id: String,
    name: String,
    args: Value,
) -> Result<Value, String> {
    let (entry, webview) = get_tab_and_webview(&caller, &state, &tab_id)?;
    let key = serde_json::to_string(&entry.bridge_key).unwrap();
    let name_js = serde_json::to_string(&name).unwrap();
    let args_js = serde_json::to_string(&args).unwrap();
    let call_id = uuid::Uuid::new_v4().simple().to_string();
    let call_id_js = serde_json::to_string(&call_id).unwrap();

    let start_js = format!(
        "(()=>{{\
          const b=window[{key}];\
          if(!b||!b.startCmd)return {{done:true,ok:false,result:'Bridge browser belum siap di halaman ini.'}};\
          return b.startCmd({call_id_js},{name_js},{args_js});\
        }})()"
    );
    let mut reply = eval_json(&webview, start_js, Duration::from_secs(10)).await?;
    let deadline = Instant::now() + Duration::from_secs(32);

    while reply.get("done").and_then(Value::as_bool) == Some(false) {
        if Instant::now() >= deadline {
            return Err("Perintah browser melebihi batas waktu.".into());
        }
        tokio::time::sleep(Duration::from_millis(45)).await;
        let poll_js = format!(
            "(()=>{{\
              const b=window[{key}];\
              return b&&b.pollCmd?b.pollCmd({call_id_js}):{{done:true,ok:false,result:'Halaman dimuat ulang saat perintah berjalan.'}};\
            }})()"
        );
        reply = eval_json(&webview, poll_js, Duration::from_secs(5)).await?;
    }

    if reply.get("ok").and_then(Value::as_bool) == Some(true) {
        Ok(reply.get("result").cloned().unwrap_or(Value::Null))
    } else {
        let msg = reply
            .get("result")
            .and_then(Value::as_str)
            .unwrap_or("Perintah browser gagal.");
        Err(msg.to_string())
    }
}

#[tauri::command]
pub(crate) async fn agent_browser_screenshot(
    caller: Webview,
    state: State<'_, AgentBrowsers>,
    tab_id: String,
    selector: Option<String>,
    full_page: Option<bool>,
) -> Result<Value, String> {
    let full_page = full_page.unwrap_or(false);
    let has_selector = selector.as_deref().is_some_and(|s| !s.trim().is_empty());

    // On Linux, use WebKitGTK's native snapshot. The DOM renderer below is much slower and only
    // handles elements larger than the viewport.
    #[cfg(target_os = "linux")]
    {
        let (_, webview) = get_tab_and_webview(&caller, &state, &tab_id)?;
        let crop = if has_selector {
            let found = agent_browser_exec(
                caller.clone(),
                state.clone(),
                tab_id.clone(),
                "elementRect".into(),
                json!({ "selector": selector }),
            )
            .await?;
            let rect = serde_json::from_value::<LogicalBounds>(found["rect"].clone()).ok();
            rect.filter(|_| found["fits"] == true).map(|rect| {
                (
                    rect,
                    found["width"].as_f64().unwrap_or(1.0),
                    found["height"].as_f64().unwrap_or(1.0),
                )
            })
        } else {
            None
        };
        if !has_selector || crop.is_some() {
            let url = webview.url().map(|u| u.to_string()).unwrap_or_default();
            let caption = match selector.as_deref().filter(|_| has_selector) {
                Some(selector) => format!("Screenshot elemen {selector} ({url})"),
                None if full_page => format!("Screenshot halaman penuh ({url})"),
                None => format!("Screenshot viewport ({url})"),
            };
            let full = full_page && !has_selector;
            if let Ok(png) =
                linux_overlay::native_png_snapshot(&webview, crop, Some(AGENT_IMAGE_MAX), full)
                    .await
            {
                if !png.is_empty() {
                    return Ok(json!({
                        "__mcp_image": {
                            "data": BASE64.encode(&png),
                            "mimeType": "image/png",
                            "caption": caption,
                        }
                    }));
                }
            }
        }
    }

    // Fallback (non-Linux, oversized element, or failed native capture): capture via in-page modern-screenshot.
    let result = agent_browser_exec(
        caller,
        state,
        tab_id,
        "screenshot".into(),
        json!({
            "selector": selector,
            "fullPage": full_page,
        }),
    )
    .await?;

    let data_url = result
        .get("dataUrl")
        .and_then(Value::as_str)
        .ok_or_else(|| "Gagal mengambil tangkapan layar halaman.".to_string())?;
    let (mime, b64) = parse_data_url(data_url)
        .ok_or_else(|| "Format gambar tangkapan layar tidak valid.".to_string())?;
    let caption = result
        .get("caption")
        .and_then(Value::as_str)
        .unwrap_or("Screenshot halaman");
    Ok(json!({
        "__mcp_image": {
            "data": b64,
            "mimeType": mime,
            "caption": caption,
        }
    }))
}

#[tauri::command]
pub(crate) async fn agent_browser_crop_screenshot(
    caller: Webview,
    state: State<'_, AgentBrowsers>,
    tab_id: String,
    rect: LogicalBounds,
    viewport_width: f64,
    viewport_height: f64,
) -> Result<Option<String>, String> {
    #[cfg(target_os = "linux")]
    {
        let (_, webview) = get_tab_and_webview(&caller, &state, &tab_id)?;
        let png = linux_overlay::native_png_snapshot(
            &webview,
            Some((rect, viewport_width, viewport_height)),
            None,
            false,
        )
        .await?;
        if png.is_empty() {
            return Ok(None);
        }
        Ok(Some(format!(
            "data:image/png;base64,{}",
            BASE64.encode(&png)
        )))
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (caller, state, tab_id, rect, viewport_width, viewport_height);
        Ok(None)
    }
}

pub(crate) fn parse_data_url(url: &str) -> Option<(&str, &str)> {
    let rest = url.strip_prefix("data:")?;
    let (meta, data) = rest.split_once(',')?;
    let mime = meta.strip_suffix(";base64")?;
    if mime.is_empty() || data.is_empty() {
        return None;
    }
    Some((mime, data))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn agent_images_shrink_but_never_grow() {
        assert_eq!(fit_size(1920, 1000, (1280, 4000)), Some((1280, 667)));
        assert_eq!(fit_size(1280, 8000, (1280, 4000)), Some((640, 4000)));
        assert_eq!(fit_size(800, 600, (1280, 4000)), None);
    }

    #[test]
    fn test_normalize_url_accepts_local_and_public_sites() {
        assert_eq!(
            normalize_url("localhost:5173").unwrap().as_str(),
            "http://localhost:5173/"
        );
        assert_eq!(
            normalize_url("127.0.0.1:3000/app").unwrap().as_str(),
            "http://127.0.0.1:3000/app"
        );
        assert_eq!(
            normalize_url("example.com/docs").unwrap().as_str(),
            "https://example.com/docs"
        );
        assert_eq!(
            normalize_url("https://github.com/vercel-labs/agent-browser")
                .unwrap()
                .as_str(),
            "https://github.com/vercel-labs/agent-browser"
        );
    }

    #[test]
    fn test_normalize_url_blocks_tauri_and_non_http_schemes() {
        for bad in [
            "",
            "   ",
            "file:///etc/passwd",
            "javascript:alert(1)",
            "data:text/html,<h1>hi</h1>",
            "tauri://localhost/",
            "https://tauri.localhost/",
            "http://tauri.localhost/index.html",
            "https://sub.tauri.localhost/",
        ] {
            assert!(normalize_url(bad).is_err(), "expected error for {bad}");
        }
    }

    #[test]
    fn test_webview_label_sanitizes_and_prefixes() {
        assert_eq!(
            webview_label("abc-123_XYZ").unwrap(),
            "agent-browser-abc-123_XYZ"
        );
        assert!(is_agent_browser(&webview_label("t1").unwrap()));
        assert!(!is_agent_browser("main"));
        assert!(!is_agent_browser("proxy-browser-1-page"));
        assert!(webview_label("!!!").is_err());
    }

    #[test]
    fn test_bounds_sanitized_clamps_invalid_values() {
        let b = LogicalBounds {
            x: -10.0,
            y: f64::NAN,
            width: 0.0,
            height: -5.0,
        }
        .sanitized();
        assert_eq!(b.x, 0.0);
        assert_eq!(b.y, 0.0);
        assert_eq!(b.width, 1.0);
        assert_eq!(b.height, 1.0);
    }

    #[test]
    fn test_clamp_zoom_bounds() {
        assert_eq!(clamp_zoom(0.1), 0.25);
        assert_eq!(clamp_zoom(5.0), 3.0);
        assert_eq!(clamp_zoom(f64::NAN), 1.0);
        assert_eq!(clamp_zoom(1.25), 1.25);
    }

    #[test]
    fn test_parse_data_url_extracts_mime_and_base64() {
        assert_eq!(
            parse_data_url("data:image/png;base64,iVBORw0KGgo="),
            Some(("image/png", "iVBORw0KGgo="))
        );
        assert_eq!(parse_data_url("data:image/png,raw"), None);
        assert_eq!(parse_data_url("https://example.com/a.png"), None);
    }

    #[test]
    fn test_build_init_script_embeds_unique_key() {
        let script = build_init_script("__vb_deadbeef");
        assert!(script.contains("\"__vb_deadbeef\""));
        assert!(script.contains("__vantaShotMod"));
    }

    #[test]
    fn test_compute_crop_rect_scales_hidpi_and_clamps() {
        // 2x HiDPI surface (2000x1200) for a 1000x600 CSS viewport.
        let crop = LogicalBounds {
            x: 100.0,
            y: 50.0,
            width: 250.0,
            height: 150.0,
        };
        assert_eq!(
            compute_crop_rect(2000, 1200, crop, 1000.0, 600.0),
            Some((200, 100, 500, 300))
        );
        // Oversized crop clamps cleanly within surface bounds.
        let overflow = LogicalBounds {
            x: 900.0,
            y: 550.0,
            width: 400.0,
            height: 300.0,
        };
        assert_eq!(
            compute_crop_rect(1000, 600, overflow, 1000.0, 600.0),
            Some((900, 550, 100, 50))
        );
        // Invalid surface dimensions return None.
        assert_eq!(compute_crop_rect(0, 600, crop, 1000.0, 600.0), None);
    }
}
