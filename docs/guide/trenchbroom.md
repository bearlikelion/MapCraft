# TrenchBroom and func_godot

This page is for people who make a Godot game with the **func_godot** addon, and build its maps in TrenchBroom.
MapCraft can read that setup, so you can build the same maps here, and still open them in TrenchBroom.

Starting a new game?
[Play and share your map](godot.md#for-your-own-godot-game) shows an easier way.

## Bring your game in

1. In Godot, select your `TrenchBroomGameConfig` resource, and click **Export GameConfig**.
2. In MapCraft, choose **File > SDK Manager**, and open the **Create** tab.
3. Under **Import from TrenchBroom / func_godot**, click **Browse…** and pick your Godot project folder.
4. Click **Import SDK**.

![The SDK Manager's Create tab, with the tab itself (2), and the Browse (3) and Import SDK (4) buttons for a TrenchBroom game](img/sdks-import-trenchbroom.webp)

A message lists anything MapCraft had to guess.
Now choose **File > New Map** and pick your game.

## Send a map to Godot

1. Choose **Run > Export .map to Godot project**.
2. In Godot, point your FuncGodotMap node at that file and click **Build**, as always.

## Open maps from TrenchBroom

- To open one, drag the `.map` file onto the window, or choose **File > Import > Quake map**.
- To go back, choose **File > Export > Quake map (Valve220)**.
  Layers and groups come along.

## After you change your entities in Godot

<a id="you-changed-your-entities"></a>

MapCraft does not see the change by itself.
Export the game config in Godot again, remove the SDK in the SDK Manager, and import it once more.
Your maps still find it.

## More detail

- If you only edited the `.fgd` of the SDK itself, `F5` is enough.

### What comes over

- **Entities**, with their models.
- **Materials**, with the names func_godot uses, so `walls/brick` here is `walls/brick` there.
- **Scale**: 32 units to a meter, unless you changed it.
- **The default material**: the one your maps use most.
- **The texture scale** for new blocks.

### Other ways to start

- Instead of the project folder, you can pick your game's folder in TrenchBroom: `~/.TrenchBroom/games/<game>` on Linux, `%APPDATA%\TrenchBroom\games\<game>` on Windows.
- **Open .map…** picks a map, makes the SDK from the folder around it, and opens the map.
- **File > SDK Settings** holds your project folder.

### Export

- The file is a Valve `.map` with your map's name, in the folder where your project keeps its maps.
  If another file with that name is there, it is kept as `<name>.map.bak`.
- func_godot's groups hierarchy setting works, and layers with **Leave out of exports** stay out.
- The first line names the game, such as `// Game: Quake`, so TrenchBroom opens it with the right one.
- Sides without a material are written as `__TB_empty`.
- Terrain comes out flat and anti-tiling is dropped, and the Output panel counts them.
- Long texture names only give a warning when the map uses WAD files.

### Limits

- MapCraft reads the exported FGD, not your FuncGodotFGDFile resources.
- When the project or the TrenchBroom folder cannot be found from the other, pick the other one.
  A Godot project points at TrenchBroom through the game config folder in func_godot's local config, and TrenchBroom points back through the game path in its preferences.
- `.def` and `.ent` files, `.wal` textures, texture WADs from the map settings and NetRadiant Custom gamepacks are not read.
- Clip, skip and origin textures are plain materials here; func_godot still treats them as special.

[TrenchBroom and func_godot import](../trenchbroom-import.md) lists how each setting is read.
