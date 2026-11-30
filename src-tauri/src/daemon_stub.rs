//! Pengganti `daemon.rs` di macOS dan Windows, yang belum punya helper root.

use crate::i18n::tr;
use std::process::Command;

pub fn available() -> bool {
    false
}

pub fn privileged_command(_mode: &str) -> Result<Command, String> {
    Err(tr("Tipe koneksi ini baru didukung di Linux", "This connection type is only supported on Linux").into())
}
