# SDK manifests

An SDK is a folder with an `sdk.toml` file.
It tells MapCraft how to edit maps for one game: which entities exist, where materials live, which plugins to load and how to compile and launch a map.
Game content (textures, models, FGDs a game ships itself) stays in the user's game install; the SDK points at it.

## Folder layout

```
my-game/
  sdk.toml          the manifest below
  fgd/              entity definitions the manifest lists
  plugins/<id>.wasm one file per id in `plugins`
  samples/*.mcmap   example maps; the SDK Manager's Test button opens the first one
  convert/<sdk>.toml rules for turning another SDK's maps into this one's (see Converting maps)
  logo.png          or logo.jpg, shown on the SDK's card; 460 by 215 pixels fits best
  README.md         what the SDK is for and how to set it up
```

The logo is optional, PNG or JPEG only, at most 1 MiB; there is no `sdk.toml` key for it.
`mapcraft-cli sdk package` adds it to the registry entry, as described in [`sdk-registry.md`](sdk-registry.md#logos).

File > SDK Manager… lists every SDK MapCraft found, checks them, installs more from registries and makes new ones from a template.
`mapcraft-cli sdk new <dir> --id <id> --name <name>` writes the same template.
With **Include Godot entities** on, or `--godot`, the template is for a Godot game that loads maps with the [MapCraft addon](../godot/README.md): `fgd/godot.fgd` holds the entities the addon builds (`light_environment`, `light`, `light_spot`, `prop_static`, `decal`, `func_detail`, `func_illusionary`, `info_player_start`), `sdk.toml` turns on lightmap baking and model placing, and `godot/<id>.tres` is the entity map to copy into the project's `addons/mapcraft/sdks` folder.
`mapcraft-cli sdk import-trenchbroom <folder>` makes an SDK from a TrenchBroom game or a Godot project using func_godot, as described in [`trenchbroom-import.md`](trenchbroom-import.md).
Publishing an SDK to a registry is described in [`sdk-registry.md`](sdk-registry.md).

## Example

```toml
id = "surfsup"
name = "SurfsUp"
version = "1.0.0"
description = "Surf maps for SurfsUp."
author = "MapCraft"
license = "MIT"
homepage = "https://example.com/surfsup"
plugins = ["godot", "surfsup"]
units_per_meter = 39.37
fgd = ["fgd/surfsup.fgd"]

[textures]
roots = ["textures"]
extensions = ["png", "jpg"]
default = "ramps-orange1"
scale = 1.0

[models]
roots = ["models"]
class = "prop_static"

[paths.game]
prompt = "SurfsUp game executable"
kind = "file"

[[compile]]
name = "Play in SurfsUp"
steps = [
    { copy = "${map}", to = "${game_dir}/Maps/${map_name}.mcmap" },
    { run = "${game}", args = ["+map", "${map_name}"] },
]
```

## Keys

| Key | Meaning |
|---|---|
| `id` | Lowercase letters, digits, `_` and `-`; stored in maps made with this SDK |
| `name` | Display name |
| `version` | Version text; dotted numbers such as `1.2.0` let the SDK Manager tell which copy is newer |
| `description` | One or two sentences, shown in the SDK Manager and copied into registry entries |
| `author` | Who maintains the SDK |
| `license` | SPDX expression for the SDK's own files, such as `MIT` |
| `homepage` | Where to read more or report problems |
| `plugins` | Ids of the WebAssembly plugins the SDK needs |
| `units_per_meter` | Map units per meter, 39.37 by default |
| `map_size` | The lowest and highest coordinate maps may use on every axis, such as `[-4096, 4096]` for Quake; unset, an FGD's `@mapsize` gives it, and without either maps are unbounded |
| `fgd` | Entity definition files, merged in order; later classes replace earlier ones |
| `triggers` | Trigger classes, `["trigger*"]` by default, where a name ending in `*` covers every class starting with the rest; brushes tied to one lose their materials and the 3D views draw them see-through in the class color |
| `textures.roots` | Folders searched for materials, first match wins; texture folders the user adds in SDK Settings are searched after these |
| `textures.extensions` | File types that count as materials: `png`, `jpg`, `jpeg`, `tga` and `bmp` by default; `ktx2` can be listed too, read when its blocks are BC1, BC3, BC5 or BC7 and it is not supercompressed |
| `textures.default` | The current material when the SDK loads |
| `textures.new_brush` | Material the shape tools make brushes of, such as `tools/skip`, so mappers paint only the faces players see; unset, they use the current material |
| `textures.nodraw` | Material of faces nobody sees, which Fix Z-Fighting gives hidden faces; `tools/skip` by default |
| `textures.scale` | Texture scale for new faces |
| `textures.pixelated` | `true` magnifies textures without smoothing, as Quake and other early 3D games do; off by default |
| `textures.sky` | Name prefixes of sky materials, such as `["sky"]` for Quake; a sky picture holds the far layer in its right half and the near layer, with clear pixels, in its left half, and faces with it show the sky projected from the view direction, as Quake draws it |
| `textures.trigger` | Material exports give trigger faces that have none, such as `tools/toolstrigger` for Source; unset, they export as the plugin writes a face without a material |
| `models.roots` | Folders glTF model paths are relative to; empty uses `textures.roots` |
| `models.class` | Point entity class the Models tab places models with; unset, models can be previewed but not placed |
| `models.key` | The key that holds a model's path, `model` by default |
| `files.roots` | More folders plugins may read, such as a game install; ones whose paths are unset are skipped |
| `paths.<name>` | A folder or program the user picks once; available as `${name}`. Its `default` may name other paths, such as `"${cstrike}/../bin/cstrike.fgd"`, and stays unset until they are |
| `paths.<name>.steam` | Finds the path in a Steam app's install folder when the user set nothing, such as `{ app = 240, find = ["cstrike"] }`; the first `find` entry that exists wins, and without `find` it is the install folder itself. Only builds shipped on Steam can ask Steam, so others leave it to the user or `default` |
| `compile` | Compile profiles shown in the Run menu |
| `workshop.app` | The game's Steam app id; builds shipped on Steam then offer File > Publish to Steam Workshop, which uploads the map as `<map name>.mcmap` with prefabs baked in, beside a `<map name>.mcpck` (see [`mcpck-format.md`](mcpck-format.md)) holding the PNG and JPEG pictures and `.glb` models it takes from the user's own texture folders |
| `workshop.tags` | Tags the Publish window offers; a tag spelled like a value of one of the world's dropdown keys, ignoring case, is set from that key instead of by hand, so SurfsUp's `Surf`, `Bhop`, `Jump` and `Climb` follow the world's **Game mode** |

Relative paths are relative to the SDK folder.
Unknown keys are an error, so typos are caught when the SDK loads.

## Variables

Any string in `fgd`, `textures.roots`, `models.roots` and compile steps can use `${name}`.
Besides the `paths` the user set, these are always available:

| Variable | Value |
|---|---|
| `${map}` | Full path of the map being compiled |
| `${map_dir}` | Its folder |
| `${map_name}` | Its file name without extension |
| `${sdk_dir}` | The SDK folder |
| `${cpu_count}` | Number of CPU threads |
| `${<path>_dir}` | The folder holding one of the `paths`, such as `${game_dir}` for the folder of the `game` executable |
| `${bake_dir}` | The editor's bake folder, where bake profiles write; list it in `files.roots` so the plugin that reads the bake can |

An unknown variable, or a path the user has not set yet, stops the compile with an error naming it instead of expanding to nothing.

## Compile steps

- `{ run = "...", args = [...], cwd = "...", env = { NAME = "..." }, wine = true }` runs a program. `env` sets environment variables for it, such as `LD_LIBRARY_PATH` for tools that load a game's libraries, and its values expand like `args`. With `wine = true`, a Windows tool runs through Wine on Linux and macOS.
- `{ copy = "...", to = "..." }` copies a file, creating the destination folder.
- `{ export = "id", to = "..." }` writes the map with the exporter `id` of one of the SDK's plugins, such as a Quake `.map` before `qbsp` runs. Prefabs and mirror copies are resolved first, and layers left out of exports and anything outside an active cordon are dropped.
- `{ pack = "${map}", to = ".../${map_name}.mcpck" }` writes the map and the pictures and models it takes from the user's own folders as one self-contained [`.mcpck`](mcpck-format.md) at `to`; a map with no such assets is copied to `to` with a `.mcmap` extension instead.
  Either way the file of the other kind at that path is deleted, so the game never loads a stale copy.
- `{ embed = "id", into = "..." }` puts the pictures of the materials the map takes from files, rather than from the game, into the file at `into` with the embedder `id` of one of the SDK's plugins.
  The Counter-Strike: Source SDK's `bsp` embedder writes each one into the compiled `.bsp`'s pak lump as a `.vtf` and `.vmt`, so a map converted from SurfsUp shows its own textures in the game.
  It runs in order with the other steps, after the tools that made the file.

Export and pack steps run before all other steps, because plugins and the map's assets live in the editor; the other steps then run in order and the profile stops at the first failure.
A profile with `os = "linux"`, `"windows"` or `"macos"` is listed only on that system, so an SDK can run a game's native tools on each.
MapCraft asks before running an SDK's programs the first time.

## Baked lighting

A profile with `bake = "..."` bakes the map's lighting for the Lit view, so it shows what the game draws.
It runs without saving the map, with `${map_dir}` set to `${bake_dir}`, and `bake` names the file its steps leave there, such as `"${map_name}.bsp"`.
The plugin whose `load-model` reads that file's type turns it into lightmapped parts (see [`plugin-api.md`](plugin-api.md)), and the Lit view draws them in place of the brushes.
A Quake bake shows colored light that `light -bspxlit` writes into the `.bsp` itself, so it needs no `.lit` file; when both are there, the `.bsp`'s own colored light wins, since it always matches the compile.
While a Lit view is open, MapCraft bakes again shortly after each edit; choosing the profile in the Run menu bakes at once.
Until the new bake lands after a change to the brushes, the Lit view draws the brushes as they are now, with live lights, so a drag never shows the old shape.

## Converting maps

`convert/<source>.toml` tells MapCraft how a map made for the SDK `<source>` becomes this SDK's, such as `convert/cstrike.toml` in the SurfsUp SDK.
File > Switch SDK… shows **Convert** beside an SDK that has rules for the map's current SDK; it rewrites the map's entities and materials as one undo step, then switches.
An import whose plugin says its files use another SDK, such as a Source BSP or VMF (`cstrike`), is converted the same way as it comes in, as its own undo step.
Classes without a rule are kept as they are, so Check for Problems lists what is left to do by hand.

```toml
[classes.trigger_teleport]
to = "teleport_zone"                          # the class it becomes
keys = { target = "next_stage" }              # keys renamed, old = new
set = { kill_velocity = "1" }                 # keys set after renaming
remove = ["landmark", "spawnflags"]           # keys removed

[classes.info_player_terrorist]
to = "info_player_start"
single = true                                 # only the first entity that becomes this class is kept

[classes.trigger_multiple]
to = "bhop_zone"
names = ["bhop"]                              # only entities whose targetname contains one of these, ignoring case
not_names = ["nobhop"]                        # and none of these

[classes.func_wall]
world = true                                  # its brushes join the world and the entity goes

[classes.func_buyzone]
drop = true                                   # removed, brushes and all

[materials]
"tools/toolsplayerclip" = "tools/clip"        # face materials renamed
```

The SDK Manager's check reads every rule file, fails on one that does not parse, and warns about a `to` class the SDK's FGDs do not define.

## Where SDKs are found

MapCraft searches these folders in order and uses the first SDK with a given id:

1. `sdks` next to the MapCraft executable, for builds that ship with SDKs, such as on Steam; these update with MapCraft, not through the SDK Manager.
2. `sdks` in the user's data folder, where the SDK Manager installs and creates SDKs.
3. The `sdks` folder of the source tree MapCraft was built from.
4. Folders in `MAPCRAFT_SDK_PATH`.
5. Extra SDK folders from Preferences.

A debug build searches the source tree's `sdks` first, so the SDKs you are working on win over installed copies.

Release downloads hold no SDKs, so a fresh install finds none and opens the Add an SDK window described in [`sdk-registry.md`](sdk-registry.md#the-first-launch).
