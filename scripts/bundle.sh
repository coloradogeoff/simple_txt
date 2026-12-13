#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
profile=${1:-release}
app="dist/txt.app"
mkdir -p "$app/Contents/MacOS"
mkdir -p "$app/Contents/Resources" dist/txt.iconset
if [ ! -f "$app/Contents/Resources/TxtApp.icns" ] || [ scripts/icon.swift -nt "$app/Contents/Resources/TxtApp.icns" ]; then
    swift -module-cache-path dist/swift-cache scripts/icon.swift
    iconutil -c icns dist/txt.iconset -o "$app/Contents/Resources/TxtApp.icns"
fi
cp "target/$profile/txt" "$app/Contents/MacOS/txt"
cat > "$app/Contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleName</key><string>txt</string>
<key>CFBundleDisplayName</key><string>txt</string>
<key>CFBundleIdentifier</key><string>local.txt.editor</string>
<key>CFBundleExecutable</key><string>txt</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>0.1.0</string>
<key>CFBundleVersion</key><string>3</string>
<key>CFBundleIconFile</key><string>TxtApp.icns</string>
<key>CFBundleDocumentTypes</key><array>
<dict>
<key>CFBundleTypeName</key><string>Plain Text</string>
<key>CFBundleTypeRole</key><string>Editor</string>
<key>LSHandlerRank</key><string>Alternate</string>
<key>LSItemContentTypes</key><array><string>public.plain-text</string></array>
</dict>
<dict>
<key>CFBundleTypeName</key><string>Markdown</string>
<key>CFBundleTypeRole</key><string>Editor</string>
<key>LSHandlerRank</key><string>Alternate</string>
<key>LSItemContentTypes</key><array><string>net.daringfireball.markdown</string></array>
</dict></array>
<key>UTImportedTypeDeclarations</key><array><dict>
<key>UTTypeIdentifier</key><string>net.daringfireball.markdown</string>
<key>UTTypeDescription</key><string>Markdown</string>
<key>UTTypeConformsTo</key><array><string>public.plain-text</string></array>
<key>UTTypeTagSpecification</key><dict>
<key>public.filename-extension</key><array><string>md</string><string>markdown</string></array>
</dict></dict></array>
<key>NSHighResolutionCapable</key><true/>
<key>LSMinimumSystemVersion</key><string>12.0</string>
</dict></plist>
PLIST
codesign --force --sign - "$app"
printf 'Built %s\n' "$app"
