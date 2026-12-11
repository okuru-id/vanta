#!/usr/bin/env bash
# Run the actual loopback HTTP server tests without native Tauri GUI libraries.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
mkdir -p "$tmp/src"
cp "$root/src-tauri/src/remote_http.rs" "$tmp/src/lib.rs"
cp -r "$root/src-tauri/src/remote_web" "$tmp/src/"
cp "$root/src-tauri/Cargo.lock" "$tmp/Cargo.lock"
cat > "$tmp/Cargo.toml" <<'TOML'
[package]
name = "vanta-remote-http-test"
version = "0.1.0"
edition = "2021"

[dependencies]
base64 = "0.22"
getrandom = "0.2"
http-body-util = "0.1"
hyper = { version = "1", features = ["server", "http1"] }
hyper-util = { version = "0.1", features = ["tokio"] }
qrcode = { version = "0.14", default-features = false, features = ["svg"] }
serde = { version = "1", features = ["derive"] }
serde_json = "1"
sha2 = "0.10"
tokio = { version = "1", features = ["rt", "net", "macros", "sync", "time", "io-util"] }
url = "2"
TOML
cargo test --manifest-path "$tmp/Cargo.toml" "$@"
