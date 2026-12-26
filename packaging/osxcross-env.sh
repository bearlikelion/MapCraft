# Sourced from the repository root: points cargo at osxcross's compilers when not on a Mac.
# OSXCROSS is osxcross's target folder.
if [[ "$(uname)" != Darwin ]]; then
	osxcross="${OSXCROSS:-$PWD/../osxcross/target}"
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
