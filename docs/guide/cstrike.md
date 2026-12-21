# Counter-Strike: Source

You can make maps for Counter-Strike: Source with the game's own materials and models, and open and save Hammer's `.vmf` files.

## Set it up

1. Install Counter-Strike: Source.
2. In MapCraft, choose **File > SDK Manager**, open **Available**, and install **Counter-Strike: Source**.
3. In **File > SDK Settings**, set **Counter-Strike: Source game folder** to the `cstrike` folder, inside the folder the game is installed in.

![Counter-Strike: Source SDK Settings with the game folder set](img/cstrike-settings.webp)

4. Choose **File > New Map**, pick **Counter-Strike: Source** and click **Create**.

![The New Map window with the SDK list open and Counter-Strike: Source outlined](img/cstrike-new-map.webp)

**On Linux** you need one thing more, since the Linux game comes without the programs that finish a map; see [Linux](#linux).

## What every CS:S map needs

- **A closed outside.**
  No gaps, or you get a [leak](views.md#leak-trails).
  Put `tools/toolsskybox` on the walls and roof where you want to see sky.
- **Spawn points:** `info_player_terrorist` and `info_player_counterterrorist`, one for each player.
- **Light:** a `light_environment` for the sun, or `light` entities indoors.

## Play it

1. Choose **Run > Build and play**.

Unlike SurfsUp, this game needs its maps **compiled**: turned into a `.bsp`.
MapCraft does that for you and then starts the game.
It can take a minute, or much longer for a big map.

![The Run menu with Build and play outlined, between Fast, Compile, Final and Compile with Wine](img/cstrike-run.webp)

| Choose | For |
|---|---|
| **Fast** | A quick look while you build; the light is rough |
| **Compile** | Normal quality |
| **Final** | The version you share |
| **Build and play** | Compile, and start the game |

If something is wrong, the **Issues** panel opens.
Click a line to go to the block that caused it.

After **Compile**, start the game yourself and type `map <name>` in the console.

## Open a map from Hammer

Choose **File > Import > Valve map (VMF)** and pick the `.vmf`.
Files from Hammer, Hammer++ and decompilers such as BSPSource all work.

![The File menu with Import open and Valve map (VMF) outlined](img/cstrike-import.webp)

If a window says that materials or models are missing, click **Locate Folder…** and pick the folder that has them, or **Skip** to go on without.

## Send a map to Hammer

Choose **File > Export > Valve map (VMF)**.

![The File menu with Export open and Valve map (VMF) outlined](img/cstrike-export.webp)

## More detail

### Linux

The programs that compile a map (`vbsp`, `vvis` and `vrad`) only come with the Windows game.
There are two ways:

- Install the Windows version of the game and Wine, and use **Run > Compile with Wine**.
- Build them for Linux from the Source SDK 2013, and copy `vbsp`, `vvis`, `vrad`, `vvis_dll.so` and `vrad_dll.so` into the game's `bin/linux64` folder.

In the Windows game they are in the `bin` folder, next to `cstrike`.

### Materials and models

- Everything is read from your own game; MapCraft copies nothing.
- Your own files in `cstrike/materials` and `cstrike/download/materials` show up too, and models in `cstrike/models`.
- Folders that never go on blocks, such as `models`, `vgui`, `hud`, `console`, `particle`, `sprites` and `overviews`, are left out.
- The first time after starting your computer, the list can take about 15 seconds.
- A gray picture means its texture is missing or cannot be read.
- The 3D view repeats textures more often than the game does.
  Their placement is still right.
- New blocks get `dev/dev_measuregeneric01b` at Hammer's usual scale of 0.25.
- Models show their first look, and one that holds only animations shows as a box.

### What a VMF import keeps

- All blocks, entities, settings and outputs, also hidden ones.
- Visgroups become groups, such as `Parent / Child`.
  Something in several goes into the first.
- Hammer groups become groups named `Group <id>`; groups inside groups go into the outer one.
- A decompiled map's own textures come from the folder BSPSource writes beside the `.vmf`.
- A `func_instance` stays an entity, and its map is not brought in.
- The map's own settings, such as `skyname`, come along unless your map already has them.
- Not brought in: cameras, cordons, Hammer's view settings and outputs that cannot be read.
  The Output panel lists them.

### What a VMF export writes

- Layers and groups become visgroups.
- Every setting gets its normal value written out, since the game does not know them.
- Exporting the same map twice gives the same file.
- If another `.vmf` with that name is there, it is kept as `<name>.vmf.bak`.
- Compiling exports to a `build` folder beside your map, and copies the `.bsp` to `cstrike/maps`.
- **Final** also lights the map for HDR and uses vrad's slower `-final` setting.
- Anti-tiling is dropped, since the game has none.

### Terrain

[Terrain](displacements.md) goes both ways, with its shape and its blend.

- The game blends two textures with one special material that uses the `WorldVertexTransition` shader, such as `nature/blendgrassdirt001a`.
  Use one of those as the block's own material, and paint with the Sculpt tool's **Paint**.
  The views show only its first texture.
- A blend made with a second material still exports its amounts, and the Output panel reminds you to pick such a material.
- Points pushed sideways are dropped on import.
- The game allows terrain only on plain blocks, so on an entity it comes out flat.
  So does terrain of power 1.
