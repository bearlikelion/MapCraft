# Add another game

MapCraft itself knows no game.
An **SDK** teaches it one: its materials, its spawn points and zones, and how to start it.
You install one for each game you make maps for.

## Add a game

1. Choose **File > SDK Manager**, open the **Available** tab, and click **Install…** under the game.

![The list of games in a new MapCraft, with Install under SurfsUp (1)](../tutorial/img/tutorial-sdk.webp)

When there is a newer version, the button says **Update…**.

## Tell MapCraft where your game is

1. Press `Ctrl+Shift+Comma` (**File > SDK Settings**).
2. Click **Browse…** beside a row, and pick the file or folder that the row names.
3. Click **Apply**.

![SDK Settings (1), with the row for the game (2) and the Apply button (3)](../tutorial/img/tutorial-settings.webp)

A **red** path means that nothing is there.
You do this once for each game.

For SurfsUp, only **SurfsUp game executable** is needed.
Fill in **Counter-Strike: Source game folder** too if you want to [import CS:S maps](importing-bsp.md) with their textures.

## Pick the game for a map

You choose it in **File > New Map**, and the map remembers it.

![The New Map window with its SDK list open, from None to SurfsUp](img/sdks-new-map.webp)

To change it later, click the game's name at the bottom of the window.
Your blocks stay, but the other game may not know all your entities: press `Alt+P` to see which.

## Something is wrong with a game

<a id="something-is-wrong-with-an-sdk"></a>

Choose **File > SDK Manager**, and click **Check** beside the game.
It lists what works and what does not.

![The SDK Manager after clicking Check next to SurfsUp, with a green pass or a yellow warn in front of each thing it looked at](img/sdks-manager-check.webp)

## More detail

### The SDK Manager's buttons

| Button | Does |
|---|---|
| **Configure** | Opens its settings |
| **Check** | Tests it |
| **Test** | Opens a sample map |
| **Open Folder** | Shows its files |
| **Remove…** | Deletes it, after asking |

### Play or compile

The **Run** menu holds what your game can do with a map; [Play and share your map](godot.md) shows how it works for SurfsUp.

![The Run menu with the SurfsUp profiles, Bake Lighting and Automatic Light Bake, then Run Last Profile and Cancel](img/sdks-run-menu.webp)

- `F9` does the last one again, and `Shift+F9` stops it.
- The **Output** panel shows how it goes, and ends with `== finished ==` or the reason it failed.
- The first time, MapCraft asks **Run this SDK's programs?**
  Only click **Allow** for SDKs you trust, since it lets them start programs on your computer.

### Plugins

A **plugin** adds something to MapCraft, such as the Surf Ramp shape or a new kind of file to import.
They come with your SDK, so there is nothing to do.
What they add is in the **Plugins** menu, in **File > Import** and **File > Export**, and beside the shapes of the Block tool, with a puzzle piece.

![The Plugins menu with Surf Ramp and Bhop Platforms, then the loaded plugins Godot, Source BSP and SurfsUp with their versions](img/sdks-plugins-menu.webp)

### Make an SDK for your own game

The **Create** tab of the SDK Manager starts one from a template, or [from a TrenchBroom game](trenchbroom.md).
For a Godot game, turn on **Include Godot entities**; see [Play and share your map](godot.md#for-your-own-godot-game).
Programmers find the format in [SDK manifests](../sdk-format.md), and how to publish one in [SDK registries](../sdk-registry.md).

### The first launch

- The **Add an SDK** window comes back each time you start, until a game is installed.
- If your open map is new, empty and has no game, installing one turns it into a map for that game.
  Any other map keeps its own.

### Switching a map's game

- You can also use **File > Switch SDK**, and pick **None** for no game.
- `Ctrl+Z` does not undo it; switch back instead.
- If a map's SDK is not installed, the bar at the bottom says so, and its materials and entities are missing until you install it.

### Where MapCraft looks for SDKs

Installed SDKs are in the `sdks` folder of MapCraft's data folder, which **Edit > Open Data Folder** shows:

| System | Folder |
|---|---|
| Linux | `~/.local/share/mapcraft/sdks` |
| Windows | `%LOCALAPPDATA%\mapcraft\sdks` |
| macOS | `~/Library/Application Support/mapcraft/sdks` |

To use SDKs from another folder, add it under **Extra SDK folders** in **Edit > Preferences**.
When two folders have the same SDK, the first one wins.
The full order is in [SDK manifests](../sdk-format.md#where-sdks-are-found).

![Edit > Preferences with Extra SDK folders and its Add folder button in the SDKs section](img/sdks-extra-folders.webp)

### Texture folders

Do you have a folder full of textures?
Add it at the bottom of **SDK Settings**, under **Texture folders**:

1. Click **Browse…** for a folder, or **File…** for one file, such as a Quake WAD.
2. Click **Apply**.

They now show in the **Materials** tab, and models in that folder can be placed too.

- A material's name is its path inside the folder.
  When two folders hold the same name, the game's own wins, then the first in your list.
- **Folders shown in the Materials panel** hides the ones you never use.
- The game must have the same files.
  SurfsUp looks in `res://Assets/Textures`, so a texture from another folder shows here but not there.
  Use [Add Material](own-materials.md) for pictures that should travel with the map.
- Textures that came with an imported map show only for the game you imported it with.

### Compile profiles

Each entry in the **Run** menu is a **profile**: a list of steps, such as copy a file and start a program.

- Running one saves the map first.
- It stops at the first step that fails, or when a path in SDK Settings is empty.
- When a compile finds a gap in your map, MapCraft shows the way to it; see [Leak trails](views.md#leak-trails).
- MapCraft remembers your **Allow** for each SDK.

### Shapes that rebuild themselves

- What a generator makes, such as a Surf Ramp, is a group that remembers its settings.
- Moving, turning and resizing keep them.
- You cannot drag other things into the group.
- Without its plugin, the group still works, but you can only edit its blocks by hand; the inspector names the plugin.

![The Block tool's shapes on the top bar, with the SurfsUp generators Surf Ramp and Bhop Platforms after the Box, Wedge, Cylinder, Spike, Sphere and Arch icons](img/sdks-generators.webp)

### More about plugins

- Commands in the **Plugins** menu open a window with settings.
  **Create** puts the result in the middle of the selection, or where the mouse was.
- The bottom of the menu lists the plugins that are loaded.
- To use one in every map, put its `.wasm` file in the `plugins` folder of the data folder.
- What you import goes into a new layer, and dropping a file on the window imports it too.
- They run in a sandbox: no internet, no other programs, and only the game's folders to read.
  One that hangs or crashes is stopped, and your map is safe.
- Problems show in the Output panel.
- To write one, in almost any language, see the [Plugin API](../plugin-api.md).

| Plugin | Adds |
|---|---|
| `godot` | The materials of a Godot project |
| `surfsup` | [Surf Ramp and Bhop Platforms](surf.md), [SurfsUp SDK maps](importing-sdk.md), and [zone files](importing-bsp.md#zone-files) |
| `source-bsp` | [Importing `.bsp` maps](importing-bsp.md) |
| `source` | A Source game's materials and `.vmf` files; see [Counter-Strike: Source](cstrike.md) |
| `quake` | WAD textures, Quake models and `.map` files; see [TrenchBroom and func_godot](trenchbroom.md) |
