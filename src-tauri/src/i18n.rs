//! Dua bahasa (id/en) tanpa file terjemahan: teks ditulis berpasangan di tempat dipakai.
use std::sync::atomic::{AtomicBool, Ordering};

static EN: AtomicBool = AtomicBool::new(false);

pub fn init() {
    let lang = std::env::var("LANG").unwrap_or_default();
    EN.store(!lang.starts_with("id"), Ordering::Relaxed);
}

pub fn en() -> bool {
    EN.load(Ordering::Relaxed)
}

pub fn tr(id: &'static str, en: &'static str) -> &'static str {
    if self::en() { en } else { id }
}

/// `trf!("Gagal {e}", "Failed {e}")`: seperti format!, pilih sesuai bahasa.
#[macro_export]
macro_rules! trf {
    ($id:literal, $en:literal $(, $a:expr)* $(,)?) => {
        if $crate::i18n::en() { format!($en $(, $a)*) } else { format!($id $(, $a)*) }
    };
}

#[tauri::command]
pub fn set_locale(app: tauri::AppHandle, lang: String) {
    EN.store(lang == "en", Ordering::Relaxed);
    crate::session::refresh_tray(&app);
}
