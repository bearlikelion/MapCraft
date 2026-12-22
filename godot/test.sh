#!/usr/bin/env bash
# Imports test/course.mcmap in headless Godot with the built extension and checks the scene.
# Usage: ./test.sh  (set GODOT to the editor binary when it is not on PATH)
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
godot="${GODOT:-godot}"
ln -sfn ../addons "$here/test/addons"
# Listing the extension up front avoids a Godot 4.7 crash when --import finds a new one mid-run.
mkdir -p "$here/test/.godot"
# A cached import would hide changes to what the importer makes.
rm -rf "$here/test/.godot/imported"
echo "res://addons/mapcraft/mapcraft.gdextension" > "$here/test/.godot/extension_list.cfg"
"$godot" --headless --path "$here/test" --import
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
pack="$tmp/course.pck"
"$godot" --headless --path "$here/test" -s res://addons/mapcraft/tools/pack_map.gd -- res://course.mcmap res://maps/course/course.scn "$pack"
"$godot" --headless --path "$here/test" -s mapcraft_import_test.gd -- "$pack"
"$godot" --headless --path "$here/test" -s mapcraft_pack_test.gd

"$godot" --headless --path "$here/test" -s mapcraft_environment_test.gd
"$godot" --headless --path "$here/test" -s mapcraft_shader_test.gd
"$godot" --headless --path "$here/test" -s mapcraft_lightmap_test.gd
"$godot" --headless --path "$here/test" -s mapcraft_sky_test.gd
"$godot" --headless --path "$here/test" -s mapcraft_decal_test.gd

# CI has no GPU; a virtual display keeps the window off the desktop.
if [[ -z "${CI:-}" ]] && command -v xvfb-run >/dev/null; then
	xvfb-run -a "$godot" --display-driver x11 --audio-driver Dummy --path "$here/test" -s mapcraft_sky_pixels_test.gd
fi
