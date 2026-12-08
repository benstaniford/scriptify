#!/bin/bash
# Builds dist/Scriptify-<version>-arm64.pkg. Run on a Mac.
# Usage: build-pkg.sh [version]

set -euo pipefail
cd "$(dirname "$0")"
here=$PWD
root=$(cd ../.. && pwd)
version=${1:-0.1.0}
target=aarch64-apple-darwin

rustup target add "$target"
(cd "$root" && MACOSX_DEPLOYMENT_TARGET=11.0 cargo build --release --locked --target "$target" \
    -p scriptify-run -p scriptify-finder-mac)
bin=$root/target/$target/release

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
app=$work/root/Applications/Scriptify.app
appex=$app/Contents/PlugIns/ScriptifyFinder.appex
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources" "$appex/Contents/MacOS" "$work/root/Library/LaunchAgents"

install -m 755 "$bin/scriptify-agent" "$bin/scriptify-run" "$app/Contents/MacOS/"
install -m 755 "$bin/scriptify-finder" "$appex/Contents/MacOS/"
install -m 755 uninstall.sh "$app/Contents/Resources/"
install -m 644 App-Info.plist "$app/Contents/Info.plist"
install -m 644 Extension-Info.plist "$appex/Contents/Info.plist"
install -m 644 io.github.benstaniford.scriptify.agent.plist "$work/root/Library/LaunchAgents/"
for plist in "$app/Contents/Info.plist" "$appex/Contents/Info.plist"; do
    plutil -replace CFBundleShortVersionString -string "$version" "$plist"
    plutil -replace CFBundleVersion -string "$version" "$plist"
done

# Ad-hoc signatures, which Apple silicon insists on. Inner code first.
codesign --force --sign - --entitlements Extension.entitlements "$appex"
codesign --force --sign - --identifier io.github.benstaniford.scriptify.run "$app/Contents/MacOS/scriptify-run"
codesign --force --sign - "$app"
codesign --verify --deep --strict "$app"

pkgbuild --root "$work/root" --component-plist component.plist --scripts scripts \
    --identifier io.github.benstaniford.scriptify --version "$version" --ownership recommended \
    "$work/component.pkg"
mkdir -p "$root/dist"
productbuild --distribution distribution.xml --package-path "$work" \
    "$root/dist/Scriptify-$version-arm64.pkg"
