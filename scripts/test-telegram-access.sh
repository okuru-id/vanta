#!/usr/bin/env bash
# Telegram and browser-access transport tests without the Tauri desktop dependencies.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
mkdir -p "$tmp/src"
cp "$root/src-tauri/src/"{remote_http.rs,telegram_remote.rs} "$tmp/src/"
cp -r "$root/src-tauri/src/remote_web" "$tmp/src/"
cp "$root/src-tauri/Cargo.lock" "$tmp/Cargo.lock"
printf 'pub mod remote_http;\npub mod telegram_remote;\n' > "$tmp/src/lib.rs"
# Reuse the desktop app dependency declarations, not the GUI packages.
{
    printf '[package]\nname = "vanta-telegram-access-test"\nversion = "0.1.0"\nedition = "2021"\n\n[dependencies]\n'
    grep -E '^(base64|getrandom|http-body-util|hyper|hyper-util|qrcode|reqwest|rustls|serde|serde_json|sha2|url|uuid|zeroize) =' "$root/src-tauri/Cargo.toml"
    printf 'tokio = { version = "1", features = ["rt", "net", "macros", "sync", "time", "io-util"] }\n'
} > "$tmp/Cargo.toml"
cargo test --manifest-path "$tmp/Cargo.toml" "$@"
