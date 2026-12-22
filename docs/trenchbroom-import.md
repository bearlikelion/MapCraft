# TrenchBroom and func_godot import

This import makes an SDK from a game you already set up for TrenchBroom, so you can map for it in MapCraft.
It reads the TrenchBroom game config, as func_godot's `TrenchBroomGameConfig` resource exports it, and the func_godot map settings of the Godot project behind it.

For the steps, see [TrenchBroom and func_godot](guide/trenchbroom.md) in the User Guide.
This page says what is read, where it goes and what is left out.

## Run it

- **In MapCraft:** **File > SDK Manager…**, then **Create**, then **Import from TrenchBroom / func_godot**.
- **From the command line:** `mapcraft-cli sdk import-trenchbroom <folder> [--out <dir>] [--data <dir>]`

Both write the SDK into the user SDK folder; `--out` names another.
The code is `crates/sdk-manager/src/trenchbroom.rs`.

## Inputs

Pick either folder, and the importer looks for the other one:

| You pick | It holds |
|---|---|
| The TrenchBroom game folder | `GameConfig.cfg` and the FGDs it lists |
| The Godot project | `project.godot` |

### From the TrenchBroom folder to the project

TrenchBroom's `Preferences.json` is two folders up, and its `Games/<name>/Path` is the game path.
The project is that folder, or the nearest one above it that holds `project.godot`.

### From the project to the TrenchBroom folder

func_godot saves `func_godot_config.json` (or the older `<Name>_FuncGodotConfig.json`) in the project's user data folder, `app_userdata/<config/name>` under Godot's data folder.
Its `TRENCHBROOM_GAME_CONFIG_FOLDER` is the folder.

### Which settings are used

- **Map settings:** the first `FuncGodotMapSettings` resource in the project outside `addons`.
  Without one, the addon's `func_godot_default_map_settings.tres`, and then func_godot's defaults.
- **`GameConfig.cfg`:** read as JSON, with `//` and `/* */` comments allowed.
  Versions 9 (`materials`), 8 (`textures`) and 4 to 7 (`textures.package` and `textures.format`) work.

## What goes where

| `sdk.toml` | From |
|---|---|
| `id` | The game name in lowercase, other characters as `-`, else `trenchbroom-game` |
| `name` | `name` in `GameConfig.cfg` |
| `plugins` | `godot` for the material list and `quake` for `.map` files, copied from the first installed SDK that ships each |
| `units_per_meter` | `inverse_scale_factor` of the map settings, 32 by default |
| `fgd` | `entities.definitions`, copied into `fgd/` with the files they `@include` |
| `textures.roots` | `base_texture_dir` with `res://` as `${project}/`, plus `base_material_dir` when that folder exists |
| `textures.extensions` | `texture_file_extensions` of the map settings, else the config's material extensions, keeping the types MapCraft can show |
| `textures.default` | The texture on the most brush faces of the project's `.map` files, else the first image in the texture folder |
| `textures.scale` | `faceattribs.defaults.scale` |
| `models.roots` | TrenchBroom's game path, which FGD `model(...)` paths are relative to |
| `paths.project` | The Godot project folder that was found |
| `compile` | One profile, **Export .map to Godot project** |

- **Without map settings,** `textures.roots` is the config's material root under TrenchBroom's game path.
- **The default texture** is never one that matches the config's brush face tag patterns or `excludes`, or TrenchBroom's `__TB_empty`.
- **The SDK also gets** a `README.md` that says where it came from.

### The export profile

It runs `{ export = "map", to = "${project}/<maps>/${map_name}.map" }`.
`<maps>` is the project folder that holds the most `.map` files, outside `addons` and TrenchBroom's `autosave` folders, else `maps`.

## Why a Valve220 .map

func_godot users already build `.map` files with a FuncGodotMap node.
So the SDK exports one, and does not switch them to MapCraft's own Godot addon.

- **Groups:** the `quake` plugin writes layers and groups as TrenchBroom's `func_group` entities (`_tb_type`, `_tb_id`, `_tb_layer`, `_tb_group`), which func_godot reads for its groups hierarchy.
  Layers left out of exports stay out.
- **Material names** are paths under the texture folder without the extension, which is how func_godot looks textures and materials up under `base_texture_dir`.
- **Long names:** the exporter warns about texture names longer than Quake's 15 characters.
  func_godot has no such limit.

## Not carried over

- `FuncGodotFGDFile` resources.
  The exported FGD already holds what they generate, and reading them would mean copying func_godot's exporter and following its changes.
- `.def` and `.ent` definitions, `.wal` textures and palettes.
- Texture WADs listed in the map settings; WADs inside the texture folder still list through the `quake` plugin.
- Brush and face tags, content and surface flags, the entity scale expression and the icon.
- The map settings' clip, skip and origin textures.
- Godot projects with a custom user data folder (`use_custom_user_dir`), and NetRadiant Custom gamepacks.

<a id="hostile-input"></a>

## Limits and safety

| File | Read up to |
|---|---|
| `GameConfig.cfg`, `project.godot`, `Preferences.json`, `func_godot_config.json` | 1 MiB |
| An FGD | 16 MiB |
| A `.map` file | 16 MiB, and 64 MiB in all |

- The search through the project skips hidden folders, never follows links, and stops 16 folders deep or after 100000 entries.
- FGDs and `@include`s outside the game folder are refused.
  A damaged FGD is copied with its problems listed, and one that cannot be read is left out.
- A config that is not JSON, or has no name, is refused with the reason.
- Folders containing `${` are not written into the manifest.
- The import never replaces an existing folder.
  It loads the written manifest before it reports success, and removes the folder when anything fails.
