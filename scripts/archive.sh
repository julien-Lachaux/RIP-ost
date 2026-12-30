#!/bin/sh
# Prépare l'archive du système courant et sa somme de contrôle dans target/dist, sans rien publier. Demande cargo-about,
# et sous Windows un shell comme Git Bash.
set -eu
cd "$(dirname "$0")/.."

version=$(cargo pkgid --locked | sed 's/.*[#@]//')
dist=target/dist
bundled=target/bundled

case "$(uname -s)" in
Linux)
    system="linux-$(uname -m)"
    targets="$(uname -m)-unknown-linux-gnu"
    cargo xtask bundle rip-ost --release --locked
    ;;
Darwin)
    system=macos-universel
    targets="aarch64-apple-darwin x86_64-apple-darwin"
    cargo xtask bundle-universal rip-ost --release --locked
    # nice-plug-xtask écrit son propre identifiant et la version 1.0.0. Toute retouche demande de signer à nouveau.
    for format in clap vst3; do
        plist="$bundled/RIP-ost.$format/Contents/Info.plist"
        plutil -replace CFBundleIdentifier -string "io.github.julien-lachaux.rip-ost.$format" "$plist"
        plutil -replace CFBundleShortVersionString -string "$version" "$plist"
        plutil -replace CFBundleVersion -string "$version" "$plist"
        codesign --force --sign - "$bundled/RIP-ost.$format"
        codesign --verify --strict "$bundled/RIP-ost.$format"
    done
    ;;
MINGW* | MSYS*)
    system=windows-x86_64
    targets=x86_64-pc-windows-msvc
    cargo xtask bundle rip-ost --release --locked
    ;;
*)
    echo "système inconnu : $(uname -s)" >&2
    exit 1
    ;;
esac

name="rip-ost-$version-$system"
rm -rf "$dist"
mkdir -p "$dist/$name"
cp -r "$bundled/RIP-ost.clap" "$bundled/RIP-ost.vst3" LICENSE README.md "$dist/$name/"
cp fonts/OFL.txt "$dist/$name/LICENCE-BARLOW.txt"
cp fonts/OFL-Logo.txt "$dist/$name/LICENCE-LOGO.txt"
# shellcheck disable=SC2086 # Une option par cible.
cargo about generate --locked --fail $(printf -- '--target %s ' $targets) about.hbs -o "$dist/$name/LICENCES-TIERCES.txt"

cd "$dist"
case "$system" in
linux-*)
    archive="$name.tar.gz"
    # Ordre, dates et propriétaires fixes : les mêmes fichiers donnent la même archive.
    tar --sort=name --mtime="@$(git log -1 --format=%ct)" --owner=0 --group=0 --numeric-owner \
        -c "$name" | gzip -n > "$archive"
    ;;
macos-*)
    archive="$name.zip"
    zip -qrX "$archive" "$name"
    ;;
*)
    archive="$name.zip"
    7z a -bso0 "$archive" "$name"
    ;;
esac
if command -v sha256sum > /dev/null; then
    sha256sum "$archive"
else
    shasum -a 256 "$archive"
fi | sed 's, \*,  ,' > SHA256SUMS
cat SHA256SUMS
