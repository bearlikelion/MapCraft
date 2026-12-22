# Play and share your map

<a id="tell-mapcraft-where-the-game-is"></a>
<a id="play-in-surfsup"></a>
<a id="play"></a>

Press `F9`: MapCraft saves your map and starts the game on it.
Change something, press `F9`, and look.
That is how a map gets good.

Is it your first time?
The tutorial shows how to [find your game](../tutorial/README.md#13-find-your-game) and [start it](../tutorial/README.md#14-play-it).

## If something is wrong

<a id="if-it-does-not-work"></a>

1. Press `Alt+P`.
2. Read the list, and click a line to go to the problem.
3. Click **Fix all** for the ones MapCraft can solve.

![The Issues tab saying that a map has no start and no finish zone (2), with the Fix all button (3)](img/ent-check.webp)

Does the game not start at all?
The **Output** panel (`Ctrl+5`) says why.

### Common problems

| What you see | What to do |
|---|---|
| The game does not start | Check the path in **File > SDK Settings**; red means the file is not there |
| You fall into nothing | Put an `info_player_start` on your floor |
| The timer does not start | Add a [start and a finish](entities.md#make-a-zone) |
| A wall is missing, but you bump into it | It still has the **SKIP** material; [paint it](materials.md#put-a-material-on-something) |
| Checkerboards on a wall | The game does not have that material; pick another, or [add your own](own-materials.md) |
| Part of the map is missing | Turn off [cordons](organizing.md#cordons), and check for layers with **Leave out of exports** |
| Something hidden still shows | Hiding is only for the editor; delete it instead |

## Give it to a friend

<a id="share-it"></a>

Your map is one file in the game's `Maps` folder, and its name ends in `.mcpck` or `.mcmap`.
That folder is next to the game itself: right click SurfsUp in your Steam library, and choose **Manage > Browse local files**.
A friend who puts the file in their own `Maps` folder can play it.
Your own pictures and models travel along inside it, so share only what you are allowed to share.

## For your own Godot game

MapCraft maps load straight into Godot 4.4 and newer.

1. Download `MapCraft-godot-addon.zip` from the [latest release](https://github.com/bearlikelion/MapCraft/releases/latest), and unzip it into your project's folder, so you get `addons/mapcraft`.
2. Open the project in Godot once.
3. In MapCraft, choose **File > SDK Manager** and open the **Create** tab.
   Turn on **Include Godot entities**, and create the SDK.
4. Copy the new SDK's `godot/<id>.tres` into the project's `addons/mapcraft/sdks` folder.
   It tells the addon what each entity becomes.
5. Save your map somewhere in the project.

Your map is now a scene in Godot.
Drag it into another scene, or open it.
Save it again in MapCraft, and Godot updates it.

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
