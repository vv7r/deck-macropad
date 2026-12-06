#!/bin/sh
# Builds Deck.app (icon, Info.plist, ad-hoc signature) and packs it in a .dmg with an "Applications" shortcut,
# so macOS users install it by drag and drop. Runs on macOS only (sips, iconutil, codesign, hdiutil).
# Usage: tools/macos_bundle.sh <Deck binary> <version> <output .dmg>
#
# Construit Deck.app (icône, Info.plist, signature ad hoc) et le range dans un .dmg avec un raccourci
# « Applications », pour une installation par glisser-déposer. macOS uniquement (sips, iconutil, codesign, hdiutil).
# Utilisation : tools/macos_bundle.sh <binaire Deck> <version> <fichier .dmg>
set -eu

BIN=$1
VERSION=$2
OUT=$3
ROOT=$(cd "$(dirname "$0")/.." && pwd)
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT

STAGE="$WORK/dmg"
APP="$STAGE/Deck.app"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp "$BIN" "$APP/Contents/MacOS/Deck"
chmod +x "$APP/Contents/MacOS/Deck"

# Icon from the app's 256 px PNG / Icône à partir du PNG 256 px de l'appli.
SRC="$ROOT/crates/deck-app/assets/icon-256.png"
ICONSET="$WORK/Deck.iconset"
mkdir "$ICONSET"
for s in 16 32 128 256; do
    sips -z "$s" "$s" "$SRC" --out "$ICONSET/icon_${s}x${s}.png" >/dev/null
done
for s in 16 32 128; do
    d=$((s * 2))
    sips -z "$d" "$d" "$SRC" --out "$ICONSET/icon_${s}x${s}@2x.png" >/dev/null
done
iconutil -c icns "$ICONSET" -o "$APP/Contents/Resources/Deck.icns"

# LSUIElement: menu bar app, no Dock icon for the background daemon (the settings window still gets one).
# LSUIElement : appli de barre des menus, sans icône dans le Dock pour le démon (la fenêtre de réglages en a une).
cat > "$APP/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>Deck</string>
  <key>CFBundleDisplayName</key><string>Deck</string>
  <key>CFBundleIdentifier</key><string>com.deck.controller</string>
  <key>CFBundleExecutable</key><string>Deck</string>
  <key>CFBundleIconFile</key><string>Deck</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$VERSION</string>
  <key>CFBundleVersion</key><string>$VERSION</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>LSUIElement</key><true/>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSAudioCaptureUsageDescription</key><string>Deck règle le volume de chaque application en captant son son. / Deck sets each app's volume by capturing its sound.</string>
</dict>
</plist>
EOF

# Ad-hoc signature (no Apple developer account): required to run on Apple Silicon.
# Signature ad hoc (sans compte développeur Apple) : obligatoire pour s'exécuter sur Apple Silicon.
codesign --force --sign - "$APP"

ln -s /Applications "$STAGE/Applications"
rm -f "$OUT"
hdiutil create -volname "Deck" -srcfolder "$STAGE" -ov -format UDZO "$OUT"
echo "$OUT"
