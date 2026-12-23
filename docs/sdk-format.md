# SDK manifests

An SDK is a folder that teaches MapCraft one game.
Its `sdk.toml` says which entities exist, where the materials are, which plugins to load, and how to build and start a map.

The game's own textures, models and FGDs stay in the player's game install, and the SDK points at them.

## Start from a template

Make a new SDK in **File > SDK Manager…**, on the **Create** tab, or from the command line:

```sh
mapcraft-cli sdk new <dir> --id <id> --name <name>
```

Both write the same files.
The SDK Manager also lists every SDK MapCraft found, checks them, and installs more from registries.

### For a Godot game

Turn on **Include Godot entities**, or add `--godot`, when your game loads maps with the [MapCraft addon](../godot/README.md).
The template then has:

- `fgd/godot.fgd`, with the entities the addon builds: `light_environment`, `light`, `light_spot`, `prop_static`, `decal`, `func_detail`, `func_illusionary` and `info_player_start`.
- An `sdk.toml` with lightmap baking and model placing turned on.
- `godot/<id>.tres`, the entity map to copy into your project's `addons/mapcraft/sdks` folder.

### From TrenchBroom

`mapcraft-cli sdk import-trenchbroom <folder>` makes an SDK from a TrenchBroom game or a Godot project that uses func_godot.
[TrenchBroom and func_godot import](trenchbroom-import.md) has the details.

## Folder layout

```
my-game/
  sdk.toml          the manifest below
  fgd/              entity definitions the manifest lists
  plugins/<id>.wasm one file per id in the plugins key
  samples/*.mcmap   example maps; the SDK Manager's Test button opens the first one
  convert/<sdk>.toml rules for turning another SDK's maps into this one's (see Converting maps)
  logo.png          or logo.jpg, shown on the SDK's card; 460 by 215 pixels fits best
  README.md         what the SDK is for and how to set it up
```

The logo is optional: PNG or JPEG only, at most 1 MiB, with no `sdk.toml` key.
`mapcraft-cli sdk package` adds it to the registry entry (see [Logos](sdk-registry.md#logos)).

When the SDK is ready, [publish it to a registry](sdk-registry.md).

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

Relative paths start at the SDK folder.
An unknown key is an error, so a typo is caught when the SDK loads.

### About the SDK

| Key | Meaning |
|---|---|
| `id` | Lowercase letters, digits, `_` and `-`; saved in every map made with this SDK |
| `name` | The name people see |
| `version` | Version text; dotted numbers such as `1.2.0` let the SDK Manager tell which copy is newer |
| `description` | One or two sentences, shown in the SDK Manager and copied into registry entries |
| `author` | Who maintains the SDK |
| `license` | SPDX expression for the SDK's own files, such as `MIT` |
| `homepage` | Where to read more or report problems |

### Maps and entities

| Key | Meaning |
|---|---|
| `plugins` | Ids of the plugins the SDK needs |
| `fgd` | Entity definition files, merged in order; later classes replace earlier ones |
| `triggers` | Trigger classes, `["trigger*"]` by default |
| `units_per_meter` | Map units per meter, 39.37 by default |
| `map_size` | The lowest and highest coordinate on every axis, such as `[-4096, 4096]` for Quake |

- **Triggers:** a name ending in `*` covers every class that starts with the rest.
  Brushes tied to a trigger class lose their materials, and the 3D views draw them see-through in the class color.
- **Map size:** without `map_size`, an FGD's `@mapsize` gives it.
  Without either, maps have no limit.

### Textures

| Key | Meaning |
|---|---|
| `textures.roots` | Folders searched for materials; the first match wins |
| `textures.extensions` | File types that count as materials: `png`, `jpg`, `jpeg`, `tga` and `bmp` by default |
| `textures.default` | The current material when the SDK loads |
| `textures.new_brush` | Material the shape tools make brushes of; without it, the current material |
| `textures.nodraw` | Material of faces nobody sees, `tools/skip` by default; Fix Z-Fighting gives it to hidden faces |
| `textures.scale` | Texture scale for new faces |
| `textures.pixelated` | `true` shows big pixels instead of smoothing, as Quake and other early 3D games do; off by default |
| `textures.sky` | Name prefixes of sky materials, such as `["sky"]` for Quake |
| `textures.trigger` | Material an export gives trigger faces that have none, such as `tools/toolstrigger` for Source |

- **Player folders:** texture folders the player adds in SDK Settings are searched after `textures.roots`.
- **KTX2:** add `ktx2` to `textures.extensions` to read it, for blocks in BC1, BC3, BC5 or BC7 without supercompression.
- **New brushes:** set `textures.new_brush` to a tool material such as `tools/skip`, so mappers paint only the faces players see.
- **Sky pictures:** the far layer is in the right half and the near layer, with clear pixels, in the left half.
  Faces with a sky material show the sky projected from the view direction, as Quake draws it.
- **Triggers:** without `textures.trigger`, trigger faces export the way the plugin writes a face without a material.

### Models

| Key | Meaning |
|---|---|
| `models.roots` | Folders that glTF model paths start from; empty uses `textures.roots` |
| `models.class` | Point entity class the Models tab places models with; without it, models can be previewed but not placed |
| `models.key` | The key that holds a model's path, `model` by default |

### Paths and running

| Key | Meaning |
|---|---|
| `paths.<name>` | A folder or program the player picks once, used elsewhere as `${name}` |
| `files.roots` | More folders plugins may read, such as a game install; ones whose paths are not set are skipped |
| `compile` | The profiles in the Run menu (see [Compile steps](#compile-steps)) |

A path's `default` may name other paths, such as `"${cstrike}/../bin/cstrike.fgd"`.
It stays unset until those paths are set.

## Variables

Write `${name}` in any string in `fgd`, `textures.roots`, `models.roots` and compile steps.
Every path in `paths` is a variable, and these always exist:

| Variable | Value |
|---|---|
| `${map}` | Full path of the map being compiled |
| `${map_dir}` | Its folder |
| `${map_name}` | Its file name without extension |
| `${sdk_dir}` | The SDK folder |
| `${cpu_count}` | Number of CPU threads |
| `${<path>_dir}` | The folder holding one of the `paths`, such as `${game_dir}` for the `game` executable |
| `${bake_dir}` | The editor's bake folder, where bake profiles write |

An unknown variable, or a path that is not set yet, stops the compile with an error that names it.

List `${bake_dir}` in `files.roots`, so the plugin that reads the bake can open it.

## Compile steps

A compile profile is one entry in the Run menu: a name and a list of steps.

Export and pack steps run first, because they need the open map.
The other steps then run in order, and the profile stops at the first one that fails.

Add `os = "linux"`, `"windows"` or `"macos"` to show a profile only on that system.
MapCraft asks before it runs an SDK's programs for the first time.

### Run a program

```toml
{ run = "...", args = [...], cwd = "...", env = { NAME = "..." }, wine = true }
```

- `env` sets environment variables, such as `LD_LIBRARY_PATH` for tools that load a game's libraries.
  Its values can hold variables, like `args`.
- `wine = true` runs a Windows tool through Wine on Linux and macOS.

### Copy a file

```toml
{ copy = "...", to = "..." }
```

The destination folder is made if it is missing.

### Export the map

```toml
{ export = "id", to = "..." }
```

Writes the map with the exporter `id` of one of the SDK's plugins, such as a Quake `.map` before `qbsp` runs.
Prefabs and mirror copies are worked out first.
Layers left out of exports and anything outside an active cordon are dropped.

### Pack the map with its assets

```toml
{ pack = "${map}", to = ".../${map_name}.mcpck" }
```

Writes one self-contained [`.mcpck`](mcpck-format.md): the map, plus the pictures and models it takes from the player's own folders.

A map with no such assets is copied to `to` as a `.mcmap` instead.
Either way the file of the other kind at that path is deleted, so the game never loads an old copy.

### Embed pictures in a compiled map

```toml
{ embed = "id", into = "..." }
```

Puts the pictures of the map's own materials into the file at `into`, with the embedder `id` of one of the SDK's plugins.
Materials that come from the game are left out.
It runs in order with the other steps, so put it after the tools that make the file.

The Counter-Strike: Source SDK's `bsp` embedder writes each picture into the `.bsp`'s pak lump as a `.vtf` and `.vmt`.
That is how a map converted from SurfsUp shows its own textures in the game.

## Baked lighting

Give a profile `bake = "..."` to show the game's own lighting in the Lit view.

1. The profile runs without saving the map, with `${map_dir}` set to `${bake_dir}`.
2. Its steps leave a file there, and `bake` names it, such as `"${map_name}.bsp"`.
3. The plugin whose `load-model` reads that file type turns it into lit parts (see [Models](plugin-api.md#models)).
4. The Lit view draws those parts in place of the brushes.

While a Lit view is open, MapCraft bakes again shortly after each edit.
Picking the profile in the Run menu bakes at once.

After you change a brush, the Lit view draws the brushes with live lights until the new bake is ready, so a drag never shows the old shape.

A Quake bake shows the colored light that `light -bspxlit` writes into the `.bsp`, so it needs no `.lit` file.
When both are there, the light in the `.bsp` wins, since it always matches the compile.

## Converting maps

`convert/<source>.toml` says how a map made for the SDK `<source>` becomes a map for this one.
The SurfsUp SDK has `convert/cstrike.toml`, for example.

The rules run in two places:

- **File > Switch SDK…** shows **Convert** beside an SDK that has rules for the map's current SDK.
  It rewrites the entities and materials as one undo step, then switches.
- An import whose files belong to another SDK, such as a Source BSP or VMF (`cstrike`), is converted as it comes in, as its own undo step.

Classes without a rule stay as they are, and Check for Problems lists them so you can fix them by hand.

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
needs_flags = 65                              # removed when its spawnflags hold none of these bits

[classes.func_wall]
world = true                                  # its brushes join the world and the entity goes

[classes.func_buyzone]
drop = true                                   # removed, brushes and all

[materials]
"tools/toolsplayerclip" = "tools/clip"        # face materials renamed
```

The SDK Manager's check reads every rule file.
It fails on one it cannot read, and warns about a `to` class that the SDK's FGDs do not define.

## Where SDKs are found

MapCraft searches these folders in order and uses the first SDK with a given id:

1. `sdks` next to the MapCraft executable, for builds that ship with SDKs.
   These update with MapCraft, not through the SDK Manager.
2. `sdks` in the user's data folder, where the SDK Manager installs and creates SDKs.
3. The `sdks` folder of the source tree MapCraft was built from.
4. Folders in `MAPCRAFT_SDK_PATH`.
5. Extra SDK folders from Preferences.

A debug build searches the source tree's `sdks` first, so the SDKs you are working on win over installed copies.

Release downloads hold no SDKs, so a fresh install finds none and opens the **Add an SDK** window (see [The first launch](sdk-registry.md#the-first-launch)).
