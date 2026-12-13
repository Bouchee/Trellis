#!/bin/sh
set -eu
cd "$(dirname "$0")"
[ "$(uname -sm)" = "Darwin arm64" ] || { echo "Requires macOS arm64" >&2; exit 1; }
bin=${TRELLIS_BIN_DIR:-"$HOME/.local/bin"}
case "$bin" in /*) ;; *) echo "Use an absolute install directory" >&2; exit 1;; esac
target="$bin/trellis"
receipt="$bin/.trellis-sha256"
[ ! -L "$target" ] && [ ! -L "$receipt" ] || { echo "Refusing linked destination" >&2; exit 1; }
if [ -e "$target" ]; then
  [ -f "$receipt" ] && [ "$(shasum -a 256 "$target" | cut -d' ' -f1)" = "$(cat "$receipt")" ] ||
    { echo "Existing trellis is not owned by this installer" >&2; exit 1; }
fi
case "${1:-install}" in
  uninstall)
    if [ -f "$receipt" ]; then rm -f "$target" "$receipt"; fi
    exit 0;;
  install) ;;
  *) echo "Usage: sh install.sh [install|uninstall]" >&2; exit 1;;
esac
shasum -a 256 -c SHA256SUMS
mkdir -p "$bin"
tmp=$(mktemp "$bin/.trellis-XXXXXXXX")
trap 'rm -f "$tmp"' EXIT
cp trellis "$tmp"
chmod 755 "$tmp"
"$tmp" --version
sum=$(shasum -a 256 "$tmp" | cut -d' ' -f1)
mv -f "$tmp" "$target"
printf '%s\n' "$sum" > "$receipt"
if [ -z "${TRELLIS_BIN_DIR:-}" ]; then
  profile="$HOME/.zprofile"
  line='export PATH="$HOME/.local/bin:$PATH"'
  if ! grep -qxF "$line" "$profile" 2>/dev/null; then printf '\n%s\n' "$line" >> "$profile"; fi
fi
printf 'Installed %s\nRestart your terminal and editor. For other shells add %s to PATH.\n' "$target" "$bin"
