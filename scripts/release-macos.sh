#!/usr/bin/env bash
# Build and verify a Developer ID distribution on an Apple Silicon Mac.
set -euo pipefail
cd "$(dirname "$0")/.."
[[ "$(uname -sm)" == 'Darwin arm64' ]]
version=$(awk -F '"' '/^version = /{ print $2; exit }' Cargo.toml)
dest=${1:-"$PWD/target/dist"}
mkdir -p "$dest"
dest=$(cd "$dest" && pwd)
work=$(mktemp -d "$dest/.package.XXXXXX")
mount="$work/mount"
cleanup() { if mount | grep -Fq " on $mount ("; then hdiutil detach "$mount" -quiet; fi; }
trap cleanup EXIT
if [[ -n ${NOTARY_PROFILE:-} ]]; then
  auth=(--keychain-profile "$NOTARY_PROFILE")
else
  auth=(--key "${APPLE_API_KEY_PATH:?}" --key-id "${APPLE_API_KEY:?}" --issuer "${APPLE_API_ISSUER:?}")
fi
identity=${SIGNING_IDENTITY:-$(security find-identity -v -p codesigning | awk -F '"' '/"Developer ID Application:/ { print $2; exit }')}
[[ -n "$identity" ]]
cargo build --locked --release
bash scripts/generate_license_file.sh
cargo packager --release --formats app --out-dir "$work/bundle"
app="$work/bundle/Fun Editor.app"
plist="$app/Contents/Info.plist"
plutil -replace CFBundleDevelopmentRegion -string en "$plist"
plutil -replace CFBundleLocalizations -json '["en","ko"]' "$plist"
test "$(plutil -extract CFBundleIdentifier raw "$plist")" = com.funiz.editor
test "$(lipo -archs "$app/Contents/MacOS/funiz-editor")" = arm64
for notice in LICENCE NOTICE THIRD-PARTY-LICENSES; do
    cmp "$notice" "$app/Contents/Resources/$notice"
done
codesign --force --sign "$identity" --options runtime --timestamp "$app"
codesign --verify --deep --strict "$app"
notarize() {
  xcrun notarytool submit "$1" "${auth[@]}" --wait --output-format json > "$2"
  test "$(plutil -extract status raw "$2")" = Accepted
}
ditto -c -k --keepParent "$app" "$work/app.zip"
notarize "$work/app.zip" "$work/app-notary.json"
xcrun stapler staple "$app"
xcrun stapler validate "$app"
mkdir "$work/stage" "$mount"
ditto "$app" "$work/stage/Fun Editor.app"
ln -s /Applications "$work/stage/Applications"
name="Fun-Editor-$version-macos-arm64.dmg"
hdiutil create -quiet -volname 'Fun Editor' -srcfolder "$work/stage" -fs HFS+ -format UDZO "$work/$name"
codesign --sign "$identity" --timestamp "$work/$name"
notarize "$work/$name" "$work/dmg-notary.json"
xcrun stapler staple "$work/$name"
xcrun stapler validate "$work/$name"
spctl --assess --type open --context context:primary-signature "$work/$name"
hdiutil attach -quiet -readonly -nobrowse -mountpoint "$mount" "$work/$name"
codesign --verify --deep --strict "$mount/Fun Editor.app"
spctl --assess -vv --type execute "$mount/Fun Editor.app"
hdiutil detach "$mount" -quiet
cp "$work/$name" "$dest/$name"
(cd "$dest" && shasum -a 256 "$name" > "$name.sha256")
echo "$dest/$name"
