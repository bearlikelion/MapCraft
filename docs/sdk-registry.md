# SDK registries

A registry is a list of SDKs that MapCraft can download: one JSON file, `index.json`.
The SDK Manager and `mapcraft-cli sdk` read it to install and update SDKs.

The official registry is the MapCraftSDKs repository.
You can host your own in the same format, on a web server or in a folder.

## Publish an SDK

1. Check it: `mapcraft-cli sdk check <dir>`.
2. Pack it: `mapcraft-cli sdk package <dir>`.
   This makes the zip and prints the entry for `index.json`.
3. Put the zip online and add the entry to your registry's `index.json`.
4. Add the registry in **Preferences > SDK registries**.

## Where MapCraft looks

**Preferences > SDK registries** lists the registries, the official one first.
Each is an `https://` or `http://` URL, or a path to an `index.json` on disk.
Use a path on disk for a private registry or for testing.

## Format

```json
{
  "format": "mapcraft.sdk-registry",
  "version": 1,
  "name": "MapCraft SDKs",
  "sdks": [
    {
      "id": "surfsup",
      "name": "SurfsUp",
      "version": "3",
      "description": "Surf maps for SurfsUp v3.",
      "author": "MapCraft",
      "license": "MIT",
      "homepage": "https://example.com/surfsup",
      "download": "https://example.com/releases/surfsup-3.zip",
      "sha256": "9f2c...64 hex digits...",
      "size": 193512,
      "min_mapcraft": "0.2.0",
      "plugins": ["godot", "source-bsp", "surfsup"],
      "logo": "surfsup/logo.jpg"
    }
  ]
}
```

### The registry

| Key | Meaning |
|---|---|
| `format` | Always `mapcraft.sdk-registry` |
| `version` | Registry format version, currently 1; MapCraft refuses a newer one |
| `name` | Shown above the registry's SDKs |
| `sdks` | The entries |

### Each entry

| Key | Required | Meaning |
|---|---|---|
| `id` | yes | The SDK's id from its `sdk.toml`; lowercase letters, digits, `_` and `-`; unique in the registry |
| `name` | yes | The name people see |
| `version` | yes | The SDK's version; numbers separated by dots compare as numbers, anything else counts as different |
| `download` | yes | The zip's URL, or a path relative to the registry file |
| `sha256` | yes | SHA-256 of the zip, 64 hex digits |
| `size` | yes | Size of the zip in bytes, at most 512 MiB |
| `description` | no | One or two sentences |
| `author` | no | Who maintains it |
| `license` | no | SPDX expression, such as `MIT` or `CC-BY-4.0` |
| `homepage` | no | Where to read more or report problems |
| `min_mapcraft` | no | The oldest MapCraft version the SDK works with |
| `plugins` | no | Ids of the plugins the zip ships |
| `logo` | no | A PNG or JPEG logo's URL, or a path relative to the registry file |

### Mistakes and unknown keys

- **Unknown keys** are ignored, so later versions can add some without breaking older readers.
- **A bad entry refuses the whole registry:** a missing required key, a bad id, a duplicate id or a malformed checksum.
  That way a mistake is caught before anyone installs from it.

### Relative paths

A relative `download` or `logo` starts from the registry itself: next to a local `index.json`, or beside the registry URL.
Entries in a remote registry always become URLs, so a remote registry can never make MapCraft read a local file.

## Logos

Put `logo.png` or `logo.jpg` in the SDK folder; 460 by 215 pixels fits the card best.

- Only PNG and JPEG load, up to 1 MiB and 4096 pixels a side.
- An installed SDK shows its own file, and a registry entry shows the file its `logo` names.
- An SDK without a logo, or with one that does not load, gets a tile with its name.
- Logos load in the background and are kept in the `logos` folder of the user's data folder, so each downloads once per SDK version.

## The zip

`mapcraft-cli sdk package <dir>` makes the zip for you.
It holds one SDK folder, either at its root or inside a single folder.

- Every file goes in except hidden ones, under `<id>/`.
- Timestamps are fixed, so the same files always give the same checksum.
- The command prints the entry for `index.json`, with `sha256`, `size` and `min_mapcraft` filled in.
- A folder with a logo gets `"logo": "<id>/logo.png"` (or `.jpg`) in its entry.
  This suits a registry that keeps each SDK's folder beside its `index.json`, as MapCraftSDKs does.

## Command line

```sh
mapcraft-cli sdk list [--registry <url|path>] [--data <dir>]
mapcraft-cli sdk check <dir|id> [--var name=value]... [--data <dir>]
mapcraft-cli sdk install <id> [--registry <url|path>] [--data <dir>]
mapcraft-cli sdk remove <id> [--data <dir>]
mapcraft-cli sdk package <dir> [--out <dir>] [--url <base>]
mapcraft-cli sdk new <dir> --id <id> --name <name> [--godot]
```

- `--data` replaces the user's data folder, which is how CI installs into a temporary one.
- `--url` goes before the zip's file name in the printed `download`, for registries that host zips elsewhere.
- `sdk new` writes the same template as the SDK Manager's Create tab, and `--godot` is its **Include Godot entities** option.

## Checks

The SDK Manager's Check button and `mapcraft-cli sdk check` run the same checks.
Each one passes, warns or fails.

| Checked | What must be true |
|---|---|
| `sdk.toml` | It parses |
| Each FGD | It exists and parses without problems |
| Each plugin | `plugins/<id>.wasm` exists, loads and reports the same id |
| Each path setting | It is set (a warning when not) and exists (a failure when set but missing) |
| Each texture folder | It exists; the check also counts its materials |
| Each program a profile runs | It exists, as a path or on `PATH` |
| Each map in `samples/` | It loads and has no problems with the SDK's FGDs |

A path that is not set only warns, because it belongs to each user's machine.
Anything that is set but broken fails.

`mapcraft-cli sdk check` exits with an error when anything fails, and the MapCraftSDKs review workflow relies on that.

## More detail

## The first launch

MapCraft's downloads hold no SDKs, so every game's SDK installs from a registry.
When MapCraft starts and finds none, it opens the **Add an SDK** window.

- It shows every registry's SDKs as cards, each with a logo, name, version, description, author, size and an **Install…** button.
  The SDK Manager's Available tab shows the same cards.
- A registry that does not load, such as when you are offline, says so and offers **Retry**.
- **Not now** closes the window, and it opens again at the next launch until an SDK is installed.

Once an SDK is installed, MapCraft loads it and opens its SDK Settings, so the user can point it at their game.

- An untitled map that is still empty and has no SDK starts over on the new SDK, as **File > New Map** would.
- Any other map keeps its SDK, and the status bar says that **File > New Map** starts a map on the new one.

## Installing

Installing downloads the zip, checks its size and SHA-256, and unpacks it into `sdks/<id>` in the user's data folder:

| System | Folder |
|---|---|
| Linux | `~/.local/share/mapcraft/sdks` |
| Windows | `%LOCALAPPDATA%\mapcraft\sdks` |
| macOS | `~/Library/Application Support/mapcraft/sdks` |

### What keeps an install safe

- Entries with absolute paths, `..`, drive letters or links are refused, so a zip cannot write outside its folder.
- At most 20,000 files and 2 GiB unpack, counted from the bytes written and not from the sizes the zip claims.
- The zip must hold an `sdk.toml` whose `id` matches the entry.
- The SDK unpacks into a staging folder first.
  An older copy is swapped out only once the new one has loaded, and comes back if the swap fails.
- An SDK installed or updated this way asks again before its compile profiles first run a program.

### Which copy wins

In release builds, an installed SDK wins over one in the source tree or another SDK folder.
Debug builds load the source tree's first, so an SDK being developed there wins.

### Removing

Only SDKs in the user's data folder can be removed.
SDKs in the source tree, in `MAPCRAFT_SDK_PATH` or in folders from Preferences are never deleted.
