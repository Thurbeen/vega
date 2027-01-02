#!/usr/bin/env bash
set -euo pipefail

usage="usage: app-for-macos.sh <version> <built vega-window> <output directory>"
version="${1:?$usage}"
window="${2:?$usage}"
out="${3:?$usage}"
root=$(cd "$(dirname "$0")/../.." && pwd)
contents="$out/VEGA.app/Contents"
rm -rf "$out/VEGA.app"
mkdir -p "$contents/MacOS" "$contents/Resources"
cp "$window" "$contents/MacOS/vega-window"
sips -s format icns "$root/brand/icon.png" --out "$contents/Resources/VEGA.icns" >/dev/null
cat >"$contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>CFBundleName</key><string>VEGA</string>
	<key>CFBundleIdentifier</key><string>dev.thurbeen.vega</string>
	<key>CFBundleExecutable</key><string>vega-window</string>
	<key>CFBundleIconFile</key><string>VEGA</string>
	<key>CFBundlePackageType</key><string>APPL</string>
	<key>CFBundleShortVersionString</key><string>${version#v}</string>
	<key>CFBundleVersion</key><string>${version#v}</string>
	<key>LSMinimumSystemVersion</key><string>26.0</string>
	<key>NSHighResolutionCapable</key><true/>
	<key>NSAppTransportSecurity</key>
	<dict>
		<key>NSAllowsLocalNetworking</key><true/>
		<key>NSExceptionDomains</key>
		<dict>
			<key>localhost</key>
			<dict>
				<key>NSIncludesSubdomains</key><true/>
				<key>NSExceptionAllowsInsecureHTTPLoads</key><true/>
			</dict>
		</dict>
	</dict>
</dict>
</plist>
PLIST
codesign --force --sign - "$out/VEGA.app"
