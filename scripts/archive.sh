#!/bin/sh
# Prépare l'archive Linux et sa somme de contrôle dans target/dist, sans rien publier. Demande cargo-about.
set -eu
cd "$(dirname "$0")/.."

version=$(cargo pkgid --locked | sed 's/.*[#@]//')
name="rip-ost-$version-linux-$(uname -m)"
dist=target/dist

cargo xtask bundle rip-ost --release --locked

rm -rf "$dist"
mkdir -p "$dist/$name"
cp -r target/bundled/RIP-ost.clap target/bundled/RIP-ost.vst3 LICENSE README.md "$dist/$name/"
cp fonts/OFL.txt "$dist/$name/LICENCE-BARLOW.txt"
cp fonts/OFL-Logo.txt "$dist/$name/LICENCE-LOGO.txt"
cargo about generate --locked --fail about.hbs -o "$dist/$name/LICENCES-TIERCES.txt"

# Ordre, dates et propriétaires fixes : les mêmes fichiers donnent la même archive.
tar --sort=name --mtime="@$(git log -1 --format=%ct)" --owner=0 --group=0 --numeric-owner \
    -C "$dist" -c "$name" | gzip -n > "$dist/$name.tar.gz"
cd "$dist"
sha256sum "$name.tar.gz" > SHA256SUMS
cat SHA256SUMS
