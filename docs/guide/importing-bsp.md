# Bring a CS:S map to SurfsUp

A `.bsp` is a finished map, the file that Counter-Strike: Source plays.
MapCraft can open one again, so you can bring a surf map to SurfsUp, or see how a map you admire was built.
A map brought over like this is called a **port**.

> [!NOTE]
> Ask the maker before you publish a changed version of their map.

## Bring it in

1. Choose **File > New Map** and pick **SurfsUp** (or **Counter-Strike: Source**, to keep working on it for that game).
2. In **File > SDK Settings**, set **Counter-Strike: Source game folder** to the game's `cstrike` folder, so the textures can be found.
   You can skip this for maps that carry all their own.
3. Choose **File > Import > Source or Quake BSP** and pick the file.

![The File menu with Import open and Source or Quake BSP picked (3)](img/bsp-import.webp)

Big maps take a moment.
Then press `Home` to see it all.
The **Output** panel (`Ctrl+5`) says what came in, and what did not.

Is it dark inside, or are walls in the way?
Turn off **View > Show > Nodraw**, and press `Ctrl+Alt+1` for the plain textures.

## Finish the port

<a id="turn-a-css-surf-map-into-a-surfsup-map"></a>

Teleports, boosters, kill boxes, the sky and the light are turned into their SurfsUp versions for you.
What is left is the start, the finish and a check.

1. **Save it** (`Ctrl+S`).
2. **Press `Alt+2`**, so a click on a door or a zone selects all of it, and not one of its blocks.
   `Alt+1` goes back to normal afterwards.
3. **Make the start and the finish.**
   In CS:S they are not in the map but on the server, so choose one of these:
   - Do you have the server's SurfTimer file (`surf_x.zon`)?
     Choose **File > Import > SurfTimer zones**.
   - Do you have a Momentum Mod file (`surf_x.json`)?
     Choose **File > Import > Momentum Mod zones**.
   - No file?
     Click `zone_start` in the Entities tab, select the start platform, and choose **Tools > Organize > Zone from Selection**.
     Do the same with `zone_finish`.
4. **Press `Alt+P`** and fix what it lists.
5. **[Play it](godot.md)**.

## Bring in a Quake map

Surf, race and slide maps for Quake come in the same way.

1. In **File > SDK Settings**, set **Quake folder** to the folder that holds `id1`.
   The colors of the textures are in there, and without them the walls are gray.
2. Choose **File > Import > Source or Quake BSP** and pick the file.
3. **Look for the start and the finish** in the **Entities** group.
   Race and slide maps often bring their own.
   If yours does not, make them as in [Finish the port](#finish-the-port).
4. **Walk the route once.**
   Lifts, doors and trains stand still in SurfsUp, so a route that needs one needs a teleport or a ramp instead.
5. **Press `Alt+P`** and fix what it lists.

![Two Quake maps in the 3D view: a surf map with green ramps, and a race map through a metal base](img/bsp-quake.webp)

## Something looks wrong

| What you see | Why, and what to do |
|---|---|
| A Quake map is darker than you know it | Your Quake client brightens the picture; select the world and raise `lightmap_gain` |
| Gray walls in a Quake map | Set the **Quake folder**, then use **File > Import > Refresh Port…** |
| Pink or checkered walls | The texture was not found; set the `cstrike` folder and import again |
| **File > Import** is gray | The map has no game that reads `.bsp`; pick SurfsUp with **File > Switch SDK** |
| A message about the version | MapCraft reads Counter-Strike: Source, Half-Life 2, Garry's Mod and Quake maps, not Half-Life's |
| Invisible walls everywhere | They are in the hidden group **BrushCollision**; that is how the map was made |
| You cannot reshape a ramp | It may be a model; use [Collision to Brushes](brush-commands.md#collision-to-brushes) |

## More detail

### What you get

Everything lands in a new layer named after the file, sorted into groups:

| Group | Holds |
|---|---|
| **World** | The blocks you see |
| **BrushCollision**, **LadderCollision** | Invisible walls and ladders; hidden at first |
| **SourceEntities** | Triggers, doors and teleports |
| **Props** | Models |
| **Skybox3D** | The small far away scenery |
| **SourceEnvironment** | Lights and fog |

A Quake map has the groups **World**, **Liquids**, **Entities** and **Lights** instead.

A folder with the same name appears beside the `.bsp`, with the map's textures, models, light and sky.
Keep it there: the map needs it, and packs it when you play.

The light is the one the map had in Counter-Strike: Source.
What you move or add gets new light.

### Update an old import

A newer MapCraft may read the same `.bsp` better.
To get that without losing your changes, open your map, choose **File > Import > Refresh Port…** and pick the `.bsp` again.

- It updates the pictures, models, light and sky.
- It leaves your blocks and entities alone.
- The `.bsp` must still be beside the folder.
- Undo does not bring the old files back, so refresh again instead.

### Zone files

- Bonuses, stages and checkpoints come in too, in order.
- A zone made of several areas becomes one entity.
- Areas where a Momentum Mod map allows bunny hopping become `bhop_zone`.
- Cancel zones are left out, since SurfsUp has none.

### Is the map already open for Counter-Strike: Source?

<a id="already-open-in-the-css-sdk"></a>

Choose **File > Switch SDK…** and click **Convert** beside SurfsUp.

### Without a conversion

When you import into a Counter-Strike: Source map, nothing is converted.
Its pictures go to the `materials` folder of MapCraft's data folder, and models show from the game's own files.
Decals show in the views but are not written back to a `.vmf`.

### Exactly what is read

[BSP import](../bsp-import.md) lists what happens to every kind of thing in the file: collision, overlays, water, the sky and the light.
