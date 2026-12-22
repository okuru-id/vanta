//! Let WebKit choose the display rate before the first page render.
use dlopen2::wrapper::{Container, WrapperApi};
use gtk::glib::object::ObjectType;
use std::ffi::{c_char, c_void, CStr};
use webkit2gtk::{ffi::WebKitSettings, Settings};

// GTK 3 on Wayland can lose presentation timings with EGL buffers and fall
// back to a 60 Hz clock. Shared buffers restore Wayland frame callbacks, but
// add a copy. Reserve that cost for displays running at 90 Hz or faster.
pub(crate) fn use_shared_memory() -> bool {
    use gtk::prelude::*;

    // Tao also initializes GTK on this thread. WebKit chooses the transport
    // once per process, so we need the monitor list before the first WebView.
    if gtk::init().is_err() {
        return false;
    }
    let Some(display) = gtk::gdk::Display::default() else {
        return false;
    };
    display.type_().name() == "GdkWaylandDisplay"
        && (0..display.n_monitors())
            .filter_map(|i| display.monitor(i))
            .any(|monitor| monitor.refresh_rate() >= 90_000)
}

// webkit2gtk-rs 2.x lacks the feature API. Load it from the linked WebKitGTK
// at runtime so installations older than 2.42 can still start.
#[derive(WrapperApi)]
struct Features {
    webkit_settings_get_all_features: unsafe extern "C" fn() -> *mut c_void,
    webkit_feature_list_get_length: unsafe extern "C" fn(list: *mut c_void) -> usize,
    webkit_feature_list_get: unsafe extern "C" fn(list: *mut c_void, index: usize) -> *mut c_void,
    webkit_feature_get_identifier: unsafe extern "C" fn(feature: *mut c_void) -> *const c_char,
    webkit_settings_set_feature_enabled:
        unsafe extern "C" fn(settings: *mut WebKitSettings, feature: *mut c_void, enabled: i32),
    webkit_feature_list_unref: unsafe extern "C" fn(list: *mut c_void),
}

pub(crate) fn follow_display(settings: &Settings) {
    // SAFETY: Signatures match WebKitSettings.h and WebKitFeature.h. The GTK
    // caller owns settings. Features and their identifiers are borrowed from
    // the list until we release our one reference below.
    unsafe {
        let Ok(api) = Container::<Features>::load_self() else {
            return;
        };
        let list = api.webkit_settings_get_all_features();
        if list.is_null() {
            return;
        }
        for index in 0..api.webkit_feature_list_get_length(list) {
            let feature = api.webkit_feature_list_get(list, index);
            let id = api.webkit_feature_get_identifier(feature);
            if !id.is_null() && CStr::from_ptr(id) == c"PreferPageRenderingUpdatesNear60FPS" {
                api.webkit_settings_set_feature_enabled(settings.as_ptr(), feature, 0);
                break;
            }
        }
        api.webkit_feature_list_unref(list);
    }
}
