#!/usr/bin/env bash
# Produce the Mac App Store package using the existing distribution identities.
set -euo pipefail
cd "$(dirname "$0")/.."
[[ "$(uname -sm)" == 'Darwin arm64' ]]
build_number=${1:?Usage: release-mac-app-store.sh BUILD_NUMBER PROFILE [OUTPUT_DIRECTORY]}
profile=${2:?A Mac App Store provisioning profile is required}
[[ "$build_number" =~ ^[1-9][0-9]*$ ]]
dest=${3:-"$PWD/target/app-store"}
mkdir -p "$dest"
dest=$(cd "$dest" && pwd)
work=$(mktemp -d "$dest/.store-build.XXXXXX")
security cms -D -i "$profile" > "$work/profile.plist"
team=$(plutil -extract TeamIdentifier.0 raw "$work/profile.plist")
app_id=$(plutil -extract 'Entitlements.com\.apple\.application-identifier' raw "$work/profile.plist")
[[ "$app_id" = "$team.com.funiz.editor" ]]
app_identity=$(python3 - "$work/profile.plist" <<'PY'
import datetime
import hashlib
import plistlib
import subprocess
import sys

with open(sys.argv[1], "rb") as f:
    p = plistlib.load(f)
if p["ExpirationDate"].replace(tzinfo=datetime.timezone.utc) <= datetime.datetime.now(datetime.timezone.utc):
    sys.exit("The provisioning profile has expired")
if p.get("ProvisionedDevices") or p.get("ProvisionsAllDevices") or p["Entitlements"].get("com.apple.security.get-task-allow"):
    sys.exit("The profile is not for Mac App Store distribution")
identities = subprocess.check_output(["security", "find-identity", "-v", "-p", "codesigning"], text=True)
certs = [hashlib.sha1(c).hexdigest().upper() for c in p["DeveloperCertificates"]]
for line in identities.splitlines():
    if "Apple Distribution:" in line:
        match = next((cert for cert in certs if cert in line), None)
        if match:
            print(match)
            break
else:
    sys.exit("The profile does not match an installed Apple Distribution identity")
PY
)
installer_identity=$(security find-identity -v -p basic |
    awk -v team="($team)" '/"3rd Party Mac Developer Installer:/ && index($0, team) { print $2; exit }')
[[ -n "$installer_identity" ]]

cargo build --locked --release --features mac-app-store
bash scripts/generate_license_file.sh
binary_dir=$(cargo metadata --locked --no-deps --format-version 1 |
    python3 -c 'import json,sys; print(json.load(sys.stdin)["target_directory"])')/release
cp "$binary_dir/funiz-editor" "$work/funiz-editor"

python3 - "$work" "$team" "$app_id" <<'PY'
import json
import plistlib
from pathlib import Path
import sys
import tomllib

work, team, app_id = sys.argv[1:]
work = Path(work)
root = Path.cwd()
package = tomllib.loads((root / "Cargo.toml").read_text())["package"]
packager = package["metadata"]["packager"]
packager.pop("before-packaging-command", None)
packager["macos"].pop("entitlements", None)
for platform in ("linux", "nsis", "deb", "appimage"):
    packager.pop(platform, None)
packager.update(name=package["name"], version=package["version"],
                binaries=[{"path": str(work / package["name"]), "main": True}])
for key in ("icons", "resources"):
    packager[key] = [str(root / path) for path in packager[key]]
(work / "packager.json").write_text(json.dumps(packager))
entitlements = {
    "com.apple.application-identifier": app_id,
    "com.apple.developer.team-identifier": team,
    "com.apple.security.app-sandbox": True,
    "com.apple.security.network.client": True,
    "com.apple.security.files.user-selected.read-write": True,
    "com.apple.security.files.bookmarks.app-scope": True,
}
(work / "entitlements.plist").write_bytes(plistlib.dumps(entitlements))
PY
cargo packager --config "$work/packager.json" --formats app --out-dir "$work"
app="$work/Fun Editor.app"
plist="$app/Contents/Info.plist"
version=$(plutil -extract CFBundleShortVersionString raw "$plist")
test "$(plutil -extract CFBundleIdentifier raw "$plist")" = com.funiz.editor
test "$(lipo -archs "$app/Contents/MacOS/funiz-editor")" = arm64
plutil -replace CFBundleVersion -string "$build_number" "$plist"
plutil -replace CFBundleDevelopmentRegion -string en "$plist"
plutil -replace CFBundleLocalizations -json '["en","ko"]' "$plist"
plutil -replace LSApplicationCategoryType -string public.app-category.developer-tools "$plist"
plutil -replace LSMinimumSystemVersion -string 12.0 "$plist"
python3 - "$plist" <<'PY'
import plistlib
from pathlib import Path
import sys

path = Path(sys.argv[1])
info = plistlib.loads(path.read_bytes())
for document_type in info.get("CFBundleDocumentTypes", []):
    document_type.setdefault("LSHandlerRank", "Alternate")
path.write_bytes(plistlib.dumps(info))
PY
# Copy the signed profile bytes without the browser's download metadata.
cat "$profile" > "$app/Contents/embedded.provisionprofile"
cp -X resources/macos/PrivacyInfo.xcprivacy "$app/Contents/Resources/"
if xattr -r "$app" | grep -F 'com.apple.quarantine' >/dev/null; then
    echo "The App Store bundle contains quarantined files" >&2
    exit 1
fi
plutil -lint "$plist" "$app/Contents/Resources/PrivacyInfo.xcprivacy"
for notice in LICENCE NOTICE THIRD-PARTY-LICENSES; do
    cmp "$notice" "$app/Contents/Resources/$notice"
done
codesign --force --sign "$app_identity" --options runtime --timestamp \
    --entitlements "$work/entitlements.plist" "$app"
codesign --verify --deep --strict "$app"

package="$dest/Fun-Editor-$version-$build_number-mac-app-store.pkg"
productbuild --component "$app" /Applications --sign "$installer_identity" "$package"
pkgutil --check-signature "$package"
shasum -a 256 "$package" > "$package.sha256"
printf 'Application: %s\nPackage: %s\n' "$app" "$package"
