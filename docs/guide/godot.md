# Play your map

The best way to find out if your map is fun is to play it, early and often.
For SurfsUp that takes one key.
Making maps for your own Godot game works too; see [below](#for-your-own-godot-game).

## Play in SurfsUp

**The first time:**

1. Open **File > SDK Settings**.
2. Click **Browse…** next to **SurfsUp game executable**, and pick the game.

![SurfsUp SDK Settings with the SurfsUp game executable marked 2](img/godot-sdk-settings.webp#wide)

**Every time:**

1. Click the orange play button at the top right, and pick **Play in SurfsUp**.

![The Run button's list with Play in SurfsUp marked 1](img/godot-run-button.webp)

MapCraft saves your map, puts it in the game's `Maps` folder and starts the game on it.

After that, just press `F9`.
Change something, press `F9`, and look.

The first time, MapCraft asks **Run this SDK's programs?**
Click **Allow** to let it start the game.

## If it does not work

Look at the **Output** panel (`Ctrl+5`) first: it says what went wrong.

| What you see | What to do |
|---|---|
| The game does not start | Check the path in **File > SDK Settings**; red means the file is not there |
| You fall into nothing | Place an `info_player_start` inside your map |
| Part of the map is missing | Turn off [cordons](organizing.md#cordons), and check for layers with **Leave out of exports** |
| Something hidden still shows | Hiding is only for the editor; delete it, or put it on a layer that is left out |
| A wall is missing, but you bump into it | It still has the **SKIP** material; give it a texture |
| Checkerboards or missing textures | The game does not have that material; use one from the game, or add yours with [File > Add Material](own-materials.md) |
| The timer does not start | The map needs a `zone_start` and a `zone_finish` |

Press `Alt+P` as well: **Check** finds many of these before you play.

## Share it

MapCraft puts one file in the game's `Maps` folder: a `.mcpck` that holds your map with its light, prefabs and your own pictures and models.
A friend who puts that file in their own `Maps` folder can play it.

> [!TIP]
> Share only pictures and models you are allowed to share.

## For your own Godot game

MapCraft maps load straight into Godot 4.4 and newer.
You need the free addon and an SDK for your game.

1. Download `MapCraft-godot-addon.zip` from the [latest release](https://github.com/bearlikelion/MapCraft/releases/latest) and unzip it into your project's folder, so you get `addons/mapcraft`.
2. Open the project in Godot once.
3. In MapCraft, choose **File > SDK Manager** and open the **Create** tab.
   Turn on **Include Godot entities** and create the SDK.
4. Copy the new SDK's `godot/<id>.tres` into the project's `addons/mapcraft/sdks` folder.
   It tells the addon what each entity becomes.
5. Save your map somewhere in the project.

The map now shows in Godot like a scene.
Drag it into another scene, or open it.
Save the map again in MapCraft, and Godot updates it.

## More detail

### Maps as scenes

| In MapCraft | In Godot |
|---|---|
| Plain blocks | One mesh and one collision body |
| Point entities | `Marker3D` nodes |
| Brush entities | `Area3D` nodes |
| Props | Their model |
| Prefabs | A scene of their own |
| Settings of an entity | Metadata on its node |

- The scene uses only Godot's own nodes, so your finished game needs no addon to load it, except its `shaders` folder when you use blended terrain or anti-tiling.
- Sides hidden between touching blocks are left out, and so is everything outside an active [cordon](organizing.md#cordons).
- `tools/` materials are not drawn but do collide, and `tools/clip` hides its whole block.
- Materials are found by name under the **Material Root**: first a `.tres`, `.res` or `.material`, then a picture.
- How players bump into props is set by their **Collision**; see [Props and models](models.md#should-players-bump-into-it).

[MapCraft for Godot](../../godot/README.md) has every detail, for programmers.

### Import options

Select the `.mcmap` in Godot's FileSystem dock, change these in the **Import** dock, and click **Reimport**.

| Option | Normally | Does |
|---|---|---|
| **Units Per Meter** | 39.37 | Map units per meter |
| **Material Root** | `res://Assets/Textures` | Where materials are looked up |
| **Entity Map** | empty | What each entity becomes; empty uses the one for the map's SDK |
| **Collision** | on | Makes the map solid |
| **Trimesh Collision** | off | The whole world collides as one mesh |

Use **Trimesh Collision** for surf maps, so players do not catch on the seams of a curved ramp.
SurfsUp maps always use it.

### Load maps while the game runs

For maps that players download:

- `load()` turns any `.mcmap` path into a scene, also outside the project.
- A `MapCraftMap` node builds a map while the game runs.
  Set **Map File** and call `build()`, or leave **Build On Ready** on.
  It sends `entity_built(node, classname, properties)` for each entity, so your game can finish it.

A game exported before you added the addon cannot do this.

### What Run does, exactly

- It writes a `.mcpck` when the map has something extra to carry, and a plain `.mcmap` otherwise.
- It makes the `Maps` folder if it is missing, and starts the game with `+map <map name>`.
- Materials and models that come with the game are not packed, since the game has them.
- [Compile profiles](sdks-and-plugins.md#compile-profiles) explains the Run menu.
