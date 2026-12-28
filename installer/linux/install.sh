#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
if [[ $(uname -s) != Linux || $(uname -m) != "$(cat architecture)" ]]; then
    echo "Нужна Linux-сборка для архитектуры $(uname -m)." >&2
    exit 1
fi
root=${OCS_PLUGINS_DIR:-${XDG_CONFIG_HOME:-$HOME/.config}/OpenCADStudio/plugins}
dest="$root/local.spds"
if [[ "$root" != /* || -L "$dest" || -L "$dest/plugin.toml" || -L "$dest/libspds.so" ]]; then
    echo "Проверьте путь к плагинам: $dest" >&2
    exit 1
fi
if [[ -f "$dest/plugin.toml" || -e "$dest/libspds.so" ]]; then
    if ! grep -Eq '^id[[:space:]]*=[[:space:]]*"local\.spds"[[:space:]]*$' "$dest/plugin.toml"; then
        echo "Не удалось подтвердить, что в $dest установлен Open SPDS." >&2
        exit 1
    fi
fi
sha256sum -c SHA256SUMS
mkdir -p "$dest"
work=$(mktemp -d "$dest/.setup.XXXXXXXX")
trap 'rm -rf -- "$work"' EXIT
install -m 755 local.spds/libspds.so "$work/libspds.so"
install -m 644 local.spds/plugin.toml "$work/plugin.toml"
if [[ -f "$dest/libspds.so" ]]; then cp -p "$dest/libspds.so" "$work/previous"; fi
mv -fT "$work/libspds.so" "$dest/libspds.so"
if ! mv -fT "$work/plugin.toml" "$dest/plugin.toml"; then
    if [[ -f "$work/previous" ]]; then mv -fT "$work/previous" "$dest/libspds.so"
    else rm -f -- "$dest/libspds.so"; fi
    exit 1
fi
echo "Open SPDS установлен в $dest"
echo "В Open CAD Studio 2026.53 подтвердите загрузку плагина в PLUGINS и перезапустите редактор."
