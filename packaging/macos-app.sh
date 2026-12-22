#!/usr/bin/env bash
# Builds dist/MapCraft-macos.zip: a universal (Apple Silicon and Intel) MapCraft.app; SDKs install from the SDK Manager.
# Needs the aarch64-apple-darwin and x86_64-apple-darwin Rust targets; off a Mac also osxcross (OSXCROSS is its target folder) and rcodesign.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$root"
version="${MAPCRAFT_VERSION:-$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)}"

target_dir="${CARGO_TARGET_DIR:-target}"
if [[ "$(uname)" != Darwin ]]; then
	osxcross="${OSXCROSS:-$root/../osxcross/target}"
	if [[ ! -x "$osxcross/bin/osxcross-conf" ]]; then
		echo "macOS builds off a Mac need osxcross; set OSXCROSS to its target folder" >&2
		exit 2
	fi
	eval "$("$osxcross/bin/osxcross-conf")"
	export PATH="$osxcross/bin:$PATH"
	for arch in aarch64 x86_64; do
		tool="$arch-apple-$OSXCROSS_TARGET"
		export "CC_${arch}_apple_darwin=$tool-clang" "AR_${arch}_apple_darwin=$tool-ar"
		export "CARGO_TARGET_${arch^^}_APPLE_DARWIN_LINKER=$tool-clang"
	done
fi

cargo build --release -p mapcraft --target aarch64-apple-darwin --target x86_64-apple-darwin

app=dist/MapCraft.app
rm -rf "$app" dist/MapCraft-macos.zip
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
lipo -create -output "$app/Contents/MacOS/mapcraft" "$target_dir/aarch64-apple-darwin/release/mapcraft" "$target_dir/x86_64-apple-darwin/release/mapcraft"
cp LICENSE "$app/Contents/Resources/LICENSE.txt"
cp apps/mapcraft/assets/mapcraft.icns "$app/Contents/Resources/MapCraft.icns"

cat > "$app/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>CFBundleName</key><string>MapCraft</string>
	<key>CFBundleDisplayName</key><string>MapCraft</string>
	<key>CFBundleIdentifier</key><string>io.github.bearlikelion.mapcraft</string>
	<key>CFBundleExecutable</key><string>mapcraft</string>
	<key>CFBundleIconFile</key><string>MapCraft.icns</string>
	<key>CFBundlePackageType</key><string>APPL</string>
	<key>CFBundleShortVersionString</key><string>${version}</string>
	<key>CFBundleVersion</key><string>${version}</string>
	<key>LSMinimumSystemVersion</key><string>11.0</string>
	<key>NSHighResolutionCapable</key><true/>
	<key>CFBundleDocumentTypes</key>
	<array>
		<dict>
			<key>CFBundleTypeName</key><string>MapCraft map</string>
			<key>CFBundleTypeExtensions</key><array><string>mcmap</string></array>
			<key>CFBundleTypeRole</key><string>Editor</string>
		</dict>
	</array>
</dict>
</plist>
EOF

# Apple Silicon only runs signed code; an ad-hoc signature is enough for a downloaded app opened with Open Anyway.
if [[ "$(uname)" == Darwin ]]; then
	codesign --force --deep --sign - "$app"
else
	rcodesign sign "$app"
fi
(cd dist && zip -qry MapCraft-macos.zip MapCraft.app)
rm -rf "$app"
