#!/usr/bin/env bash
set -euo pipefail
root="$(cd "$(dirname "$0")/../.." && pwd)"
export KLAD_EDITION="${KLAD_EDITION:-full}"
base="$(bash "$root/packaging/edition.sh" "$KLAD_EDITION")"
dist="${1:-$root/dist}"
out="$dist"
[ "$KLAD_EDITION" = full ] || out="$dist/$KLAD_EDITION"
targets="${KLAD_MAC_TARGETS:-aarch64-apple-darwin x86_64-apple-darwin}"
MACOSX_DEPLOYMENT_TARGET="$(grep -A1 LSMinimumSystemVersion "$root/packaging/macos/Info.plist" | sed -n 's/.*<string>\(.*\)<\/string>.*/\1/p')"
export MACOSX_DEPLOYMENT_TARGET
version="$(sed -n 's/^version = "\(.*\)"/\1/p' "$root/Cargo.toml" | head -1)"
build="$(git -C "$root" describe --tags --always 2>/dev/null || echo "$version")"
export KLAD_BUILD="$build"
KLAD_SITE="${KLAD_SITE:-https://klad.studio}"
KLAD_SITE="${KLAD_SITE%/}"
export KLAD_SITE
feed="$KLAD_SITE/api/appcast/${version%%.*}"
samples_from="${KLAD:-}"
if [ "$KLAD_EDITION" = trial ]; then
  feed="$KLAD_SITE/api/appcast/trial/${version%%.*}"
  if [ -z "$samples_from" ]; then
    samples_from="$dist/klad.app/Contents/MacOS/klad"
    [ -x "$samples_from" ] && [ "$("$samples_from" --version)" = "klad $version ($build)" ] ||
      { echo "error: the full app of this commit makes the trial's samples: run just app first" >&2; exit 1; }
  fi
fi
key_file="$root/packaging/macos/sparkle-key.txt"
[ -s "$key_file" ] || { echo "error: packaging/macos/sparkle-key.txt is missing: run just update-key once on this Mac, then commit the file" >&2; exit 1; }
sparkle_key="$(tr -d '[:space:]' <"$key_file")"
sparkle="$(bash "$root/packaging/macos/sparkle.sh")"
if [ "$KLAD_SITE" = "https://klad.studio" ] && [ -z "${KLAD_POSTHOG_TOKEN+x}" ]; then
  KLAD_POSTHOG_TOKEN="$(security find-generic-password -s klad-desktop -a KLAD_POSTHOG_TOKEN -w 2>/dev/null || true)"
fi
if [ "$KLAD_SITE" = "https://klad.studio" ] && [[ "${KLAD_POSTHOG_TOKEN:-}" == phc_?* ]]; then
  export KLAD_POSTHOG_TOKEN
  echo "Desktop diagnostics configured"
else
  unset KLAD_POSTHOG_TOKEN
  echo "Desktop diagnostics disabled for this build"
fi
binaries=()
for target in $targets; do
  rustup target add "$target" >/dev/null 2>&1 || true
  cargo build --profile dist -p klad-cli --target "$target" --manifest-path "$root/Cargo.toml"
  binaries+=("${CARGO_TARGET_DIR:-$root/target}/$target/dist")
done
unset KLAD_POSTHOG_TOKEN
app="$out/klad.app"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
for exe in klad klad-editor; do
  inputs=()
  for dir in "${binaries[@]}"; do inputs+=("$dir/$exe"); done
  if [ "${#inputs[@]}" -gt 1 ]; then
    lipo -create "${inputs[@]}" -output "$app/Contents/MacOS/$exe"
  else
    cp "${inputs[0]}" "$app/Contents/MacOS/$exe"
  fi
done
bash "$root/packaging/edition.sh" "$KLAD_EDITION" "$app/Contents/MacOS/klad" >/dev/null
sed -e "s/@VERSION@/$version/g" -e "s|@FEED@|$feed|" -e "s|@SPARKLE_KEY@|$sparkle_key|" "$root/packaging/macos/Info.plist" > "$app/Contents/Info.plist"
mkdir -p "$app/Contents/Frameworks"
ditto "$sparkle/Sparkle.framework" "$app/Contents/Frameworks/Sparkle.framework"
rm -rf "$app/Contents/Frameworks/Sparkle.framework/Versions/Current/XPCServices" "$app/Contents/Frameworks/Sparkle.framework/XPCServices"
cp "$root/packaging/icon/klad.icns" "$app/Contents/Resources/"
rsync -a --exclude update.py "$root/fonts/" "$app/Contents/Resources/fonts/"
cp "$root/LICENSE" "$root/LICENSE-MIT" "$root/THIRD-PARTY-NOTICES.md" "$app/Contents/Resources/"
mkdir -p "$app/Contents/Resources/skill"
cp "$root/docs/skill/SKILL.md" "$app/Contents/Resources/skill/"
mkdir -p "$app/Contents/Resources/skill/drawing"
cp "$root/docs/skill/drawing/SKILL.md" "$app/Contents/Resources/skill/drawing/"
mkdir -p "$app/Contents/Resources/skill/hands"
cp "$root/docs/skill/hands/SKILL.md" "$app/Contents/Resources/skill/hands/"
mkdir -p "$app/Contents/Resources/skill/pixel"
cp "$root/docs/skill/pixel/SKILL.md" "$app/Contents/Resources/skill/pixel/"
bash "$root/packaging/samples.sh" "${samples_from:-$app/Contents/MacOS/klad}" "$app/Contents/Resources/samples" >/dev/null
signer="$root/packaging/macos/sign.sh"
identity=""
[ "${KLAD_SIGN:-1}" = "1" ] && identity="$(bash "$signer" identity || true)"
if [ -n "$identity" ]; then
  CODESIGN_IDENTITY="$identity" bash "$signer" app "$app"
  archive="$dist/$base-$version-macos.zip"
  rm -f "$archive"
  ditto -c -k --keepParent "$app" "$archive"
  echo "$archive"
else
  codesign --force --deep --sign - "$app" 2>/dev/null || true
  echo "warning: klad.app is signed ad hoc, so other Macs warn before they open it; with a Developer ID Application certificate in the keychain this signs and notarises it" >&2
fi
echo "$app"
if [ "${KLAD_DMG:-1}" = "1" ]; then
  name="${base/-/ } ${version%.*}"
  stage="$(mktemp -d)"
  cp -R "$app" "$stage/"
  ln -s /Applications "$stage/Applications"
  mkdir "$stage/.background"
  tiffutil -cathidpicheck "$root/packaging/macos/background.png" "$root/packaging/macos/background@2x.png" -out "$stage/.background/background.tiff" >/dev/null 2>&1 \
    || cp "$root/packaging/macos/background.png" "$stage/.background/background.tiff"
  cp "$root/packaging/icon/klad.icns" "$stage/.VolumeIcon.icns"
  dmg="$dist/$base-$version-macos.dmg"
  work="$dist/$base-$version-work.dmg"
  rm -f "$dmg" "$work"
  hdiutil create -volname "$name" -srcfolder "$stage" -ov -fs HFS+ -format UDRW "$work" >/dev/null
  rm -rf "$stage"
  mounted="$(hdiutil attach -readwrite -noverify -noautoopen "$work" | sed -n 's|.*\(/Volumes/.*\)|\1|p' | tail -1)"
  if [ -n "$mounted" ]; then
    xattr -wx com.apple.FinderInfo 0000000000000000040000000000000000000000000000000000000000000000 "$mounted" 2>/dev/null || true
    disk="$(basename "$mounted")"
    osascript <<APPLESCRIPT >/dev/null 2>&1 || echo "note: the window's look was not set (allow Terminal to control Finder in System Settings > Privacy & Security > Automation, then run this again)" >&2
tell application "Finder"
  tell disk "$disk"
    open
    set current view of container window to icon view
    set toolbar visible of container window to false
    set statusbar visible of container window to false
    set bounds of container window to {200, 120, 860, 520}
    set opts to the icon view options of container window
    set arrangement of opts to not arranged
    set icon size of opts to 112
    set text size of opts to 13
    set background picture of opts to file ".background:background.tiff"
    set position of item "klad.app" to {170, 190}
    set position of item "Applications" to {490, 190}
    update without registering applications
    delay 1
    close
  end tell
end tell
APPLESCRIPT
    sync
    hdiutil detach "$mounted" -quiet || hdiutil detach "$mounted" -force -quiet
  fi
  hdiutil convert "$work" -format UDZO -imagekey zlib-level=9 -o "$dmg" >/dev/null
  rm -f "$work"
  [ -n "$identity" ] && CODESIGN_IDENTITY="$identity" bash "$signer" dmg "$dmg"
  echo "$dmg"
fi
if [ -n "$identity" ]; then
  echo
  shasum -a 256 "$dist/$base-$version"-macos.*
fi
