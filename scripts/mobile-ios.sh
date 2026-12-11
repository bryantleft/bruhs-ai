#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
mode=${1:-sim}
export IPHONEOS_DEPLOYMENT_TARGET=15.0
target=$(cargo metadata --no-deps --format-version=1 | python3 -c 'import json,sys; print(json.load(sys.stdin)["target_directory"])')
case "$mode" in
    sim) triple=aarch64-apple-ios-sim; profile=debug; bundle="$target/mobile-ios/Bruhs.app"; flags=() ;;
    archive|device) triple=aarch64-apple-ios; profile=release; archive="$target/mobile-device/Bruhs.xcarchive"; bundle="$archive/Products/Applications/Bruhs.app"; flags=(--release) ;;
    *) echo 'usage: scripts/mobile-ios.sh sim|archive|device <device-id>' >&2; exit 2 ;;
esac
if [[ "$mode" != sim ]]; then
    export CARGO_PROFILE_RELEASE_DEBUG=line-tables-only
    export CARGO_PROFILE_RELEASE_SPLIT_DEBUGINFO=packed
    export CARGO_PROFILE_RELEASE_STRIP=none
fi
cargo build --locked -p bruhs-mobile --target "$triple" ${flags[@]+"${flags[@]}"}
mkdir -p "$bundle"
cp "$target/$triple/$profile/bruhs-mobile" "$bundle/"
cp crates/bruhs-mobile/ios/Info.plist "$bundle/"
icon=crates/bruhs-server/src/routes/coordination/icon-512.png
for entry in '120 Icon-60@2x' '180 Icon-60@3x' '152 Icon-76@2x' '167 Icon-83.5@2x'; do
    read -r pixels filename <<< "$entry"
    sips -z "$pixels" "$pixels" "$icon" --out "$bundle/$filename.png" >/dev/null
done
if [[ "$mode" != sim ]]; then
    /usr/libexec/PlistBuddy -c 'Set CFBundleIdentifier dev.bruhs.mobile' "$bundle/Info.plist"
    dsym="$target/$triple/$profile/bruhs-mobile.dSYM"
    mkdir -p "$archive/dSYMs"
    symbols="$archive/dSYMs/Bruhs.app.dSYM"
    staged=$(mktemp -d "$archive/dSYMs/staging.XXXXXX")
    ditto "$dsym" "$staged/Bruhs.app.dSYM"
    resources="$staged/Bruhs.app.dSYM/Contents/Resources"
    dwarf_files=("$resources"/DWARF/*)
    [[ ${#dwarf_files[@]} == 1 && -s "${dwarf_files[0]}" ]]
    dwarf_name=$(basename "${dwarf_files[0]}")
    if [[ "$dwarf_name" != bruhs-mobile ]]; then
        mv "${dwarf_files[0]}" "$resources/DWARF/bruhs-mobile"
        for relocation in "$resources"/Relocations/*/"$dwarf_name.yml"; do
            [[ ! -f "$relocation" ]] || mv "$relocation" "$(dirname "$relocation")/bruhs-mobile.yml"
        done
    fi
    rm -rf "$symbols"
    mv "$staged/Bruhs.app.dSYM" "$symbols"
    rmdir "$staged"
    xcrun strip -x "$bundle/bruhs-mobile"
    notices="$target/mobile-device/THIRD_PARTY_LICENSES.txt"
    cargo about generate --locked --fail --manifest-path crates/bruhs-mobile/Cargo.toml \
        --target "$triple" --config packaging/licenses/about.toml \
        -o "$notices" crates/bruhs-mobile/ios/notices.hbs
    for license in LICENSE third_party/gpui-ios/LICENSE-APACHE crates/bruhs-ui/assets/BRUHS-LICENSE \
        crates/bruhs-ui/assets/icons/LICENSE-LUCIDE crates/bruhs-desktop/assets/fonts/LICENSE; do
        printf '\n%s\n\n' "$license" >>"$notices"
        cat "$license" >>"$notices"
    done
    python3 -m zipfile -c "$bundle/THIRD_PARTY_LICENSES.zip" "$notices"
    python3 crates/bruhs-mobile/ios/sign-local.py "$bundle"
    python3 - "$archive" <<'PYARCHIVE'
from datetime import datetime, timezone
from pathlib import Path
import plistlib, sys
root = Path(sys.argv[1])
app = Path("Applications/Bruhs.app")
info = plistlib.loads((root / "Products" / app / "Info.plist").read_bytes())
properties = {key: info[key] for key in ("CFBundleIdentifier", "CFBundleShortVersionString", "CFBundleVersion")}
properties.update(ApplicationPath=str(app), Architectures=["arm64"])
(root / "Info.plist").write_bytes(plistlib.dumps(dict(ArchiveVersion=2, Name="Bruhs", SchemeName="Bruhs",
    CreationDate=datetime.now(timezone.utc).replace(tzinfo=None), ApplicationProperties=properties)))
PYARCHIVE
    echo "Signed device archive: $archive"
    if [[ "$mode" == device ]]; then
        : "${2:?Specify the paired iPhone identifier from xcrun devicectl list devices}"
        xcrun devicectl device install app --device "$2" "$bundle"
        xcrun devicectl device process launch --device "$2" dev.bruhs.mobile
    fi
    exit 0
fi
codesign --force --sign - "$bundle"
device=${SIMULATOR_UDID:-$(xcrun simctl list devices available -j | python3 -c '
import json,sys
phones=[d for platform,devices in json.load(sys.stdin)["devices"].items() if ".iOS-" in platform for d in devices if "iPhone" in d["name"]]
print(next((d["udid"] for d in phones if d["state"]=="Booted"), phones[0]["udid"] if phones else ""))')}
if [[ -z "$device" ]]; then
    device=$(xcrun simctl create 'Bruhs iPhone' com.apple.CoreSimulator.SimDeviceType.iPhone-17)
fi
xcrun simctl bootstatus "$device" -b
xcrun simctl install "$device" "$bundle"
nonce=$$$(date +%s)
container=$(xcrun simctl get_app_container "$device" dev.bruhs.mobile.development data)
marker="$container/tmp/bruhs-frame-$nonce"
SIMCTL_CHILD_BRUHS_SMOKE_ID=$nonce xcrun simctl launch --terminate-running-process "$device" dev.bruhs.mobile.development
for ((attempt=0; attempt<120; attempt++)); do
    [[ -e "$marker" ]] && break
    sleep 0.5
done
[[ -e "$marker" ]] || { echo "Timed out waiting for the companion's first frame" >&2; exit 1; }
rm -f "$marker"
xcrun simctl io "$device" screenshot "$target/mobile-ios/screenshot.png"
