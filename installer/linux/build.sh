#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../.."
arch=$(uname -m)
case "$arch" in x86_64|aarch64) ;; *) echo "Unsupported CPU: $arch" >&2; exit 1 ;; esac
version=$(awk -F '"' '/^version = /{print $2; exit}' plugin.toml)
name="Open-SPDS-$version-OpenCADStudio-2026.53-linux-$arch"
cargo build --release --locked
mkdir -p dist
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
pkg="$work/$name"
mkdir -p "$pkg"/{local.spds,assets/ocs,assets/fonts,tests}
install -m 755 target/release/libspds.so "$pkg/local.spds/"
sed 's/^library = "spds.dll"$/library = "libspds.so"/' plugin.toml > "$pkg/local.spds/plugin.toml"
grep -Fqx 'library = "libspds.so"' "$pkg/local.spds/plugin.toml"
install -m 755 installer/linux/install.sh "$pkg/install.sh"
printf '%s\n' "$arch" > "$pkg/architecture"
cp assets/fonts/GOSTTypeB-oSPDS-* "$pkg/assets/fonts/"
cp README.md LICENSE LICENSE-MIT "$pkg/"
cp assets/ocs/{LICENSE,NOTICE.txt} "$pkg/assets/ocs/"
git ls-files -z 'tests/*.md' | xargs -0 cp --parents -t "$pkg/"
cargo metadata --format-version 1 --locked --filter-platform "$arch-unknown-linux-gnu" |
    python3 installer/linux/notices.py "$version" > "$pkg/THIRD-PARTY-NOTICES.txt"
(cd "$pkg" && sha256sum local.spds/{libspds.so,plugin.toml} assets/fonts/GOSTTypeB-oSPDS-* > SHA256SUMS)
tar -C "$work" -czf "dist/$name.tar.gz" "$name"
(cd dist && sha256sum "$name.tar.gz" | tee "$name.tar.gz.sha256")
