#!/bin/sh
set -eu
cd "$(dirname "$0")"
case "$(uname -sm)" in
  "Darwin arm64") profile="$HOME/.zprofile"; checksum() { shasum -a 256 "$@"; } ;;
  "Linux x86_64") profile="$HOME/.profile"; checksum() { sha256sum "$@"; } ;;
  *) echo "Requires macOS arm64 or Linux x86_64" >&2; exit 1 ;;
esac
bin=${TRELLIS_BIN_DIR:-"$HOME/.local/bin"}
case "$bin" in /*) ;; *) echo "Use an absolute install directory" >&2; exit 1;; esac
target="$bin/trellis"
receipt="$bin/.trellis-sha256"
[ ! -L "$target" ] && [ ! -L "$receipt" ] || { echo "Refusing linked destination" >&2; exit 1; }
if [ -e "$target" ]; then
  [ -f "$receipt" ] && [ "$(checksum "$target" | cut -d' ' -f1)" = "$(cat "$receipt")" ] ||
    { echo "Existing trellis is not owned by this installer" >&2; exit 1; }
fi
case "${1:-install}" in
  uninstall)
    if [ -f "$receipt" ]; then rm -f "$target" "$receipt"; fi
    exit 0;;
  install) ;;
  *) echo "Usage: sh install.sh [install|uninstall]" >&2; exit 1;;
esac
checksum -c SHA256SUMS
mkdir -p "$bin"
tmp=$(mktemp "$bin/.trellis-XXXXXXXX")
trap 'rm -f "$tmp"' EXIT
cp trellis "$tmp"
chmod 755 "$tmp"
"$tmp" --version
sum=$(checksum "$tmp" | cut -d' ' -f1)
mv -f "$tmp" "$target"
printf '%s\n' "$sum" > "$receipt"
if [ -z "${TRELLIS_BIN_DIR:-}" ]; then
  line='export PATH="$HOME/.local/bin:$PATH"'
  if ! grep -qxF "$line" "$profile" 2>/dev/null; then printf '\n%s\n' "$line" >> "$profile"; fi
fi
printf 'Installed %s\nRestart your terminal and editor. For other shells add %s to PATH.\n' "$target" "$bin"
