#!/bin/sh
# Membuat paket .deb; dengan --install (atau `npm run build:linux --install`) sekaligus memasangnya.
set -e
INSTALL=""
for a in "$@"; do [ "$a" = "--install" ] && INSTALL=1; done
[ "$npm_config_install" = "true" ] && INSTALL=1

cargo tauri build --bundles deb

if [ -n "$INSTALL" ]; then
  DEB=$(ls -t src-tauri/target/release/bundle/deb/*.deb | head -1)
  echo "Memasang $DEB"
  sudo apt install -y --reinstall "./$DEB"
fi
