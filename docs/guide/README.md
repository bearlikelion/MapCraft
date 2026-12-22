# User guide

MapCraft is a program for building game levels.
This guide takes you from your first block to playing your own map.

**Never made a map before?**
Do these three things, in this order:

1. [Install MapCraft](installing.md) and add your game.
2. Follow the [Tutorial](../tutorial/README.md).
   You build a small long jump map and play it, one step at a time.
3. Read [Getting around](views.md), so moving through your map feels easy.

After that, open a page when you need it.
You do not have to read the guide from start to end.

**Made maps before?**
[Install MapCraft](installing.md), skim [Getting around](views.md), and pick the Hammer, TrenchBroom or Blender keys in [Keyboard shortcuts](shortcuts.md#change-a-shortcut).

## The window

![The MapCraft window: the top bar, the panels, the tool column, the four views, the inspector and the status bar](img/editor-overview.webp#wide)

1. **Top bar**: menus and settings.
   The orange play button at the right end starts your game on the map.
2. **Panels**: lists to pick from.
   The top one shows everything in your map, and the bottom one shows your maps, materials, entities and models.
3. **Tools**: what your mouse does, such as select, move or draw a block.
4. **Views**: your map from four sides at once.
5. **Inspector**: the settings of whatever you have selected.
6. **Status bar**: a hint for the current tool, and messages about what just happened.

Hover any button to see its name and its key.

## Start here

- [Install MapCraft](installing.md): download it and add your game.
- [Tutorial: your first map](../tutorial/README.md): build a long jump from nothing, one step at a time.
- [Words to know](words.md): brush, entity, SDK and the rest, in plain words.
- [Getting around](views.md): look at your map, move the camera, and use the grid.
- [Hotkeys](hotkeys.md): the keys worth learning first.
- [Saving and backups](saving.md): save, open, and get lost work back.

## Build

- [Tools](tools.md): what each tool does and how to use it.
- [Brush commands](brush-commands.md): hollow, cut, join, flip, copy in rows.
- [The Vertex tool](vertex.md): reshape a block by its corners and edges, and round it off.
- [Surf ramps and bhop](surf.md): ready made ramps and jump platforms you can tune.
- [Boolean groups](boolean-groups.md): cut a hole that you can still move later.
- [Paths, sweeps and spins](curves.md): curved roads, pipes, arches and round towers.
- [Terrain](displacements.md): hills, cliffs and uneven ground.

## Paint

- [Materials](materials.md): put textures on your blocks and line them up.
- [The UV editor](uv-editor.md): place a texture exactly where you want it.
- [Your own materials](own-materials.md): use your own pictures, with shine and bumps.

## Bring it to life

- [Entities and zones](entities.md): spawn points, lights, triggers and timer zones.
- [Props and models](models.md): place 3D models such as crates and trees.
- [Making things happen](logic.md): let a button open a door.

## Keep it tidy

- [Organizing](organizing.md): groups, layers, hiding things, and several maps at once.
- [Mirror groups](mirror-groups.md): build half of a symmetric map and get the other half for free.
- [Prefabs](prefabs.md): build something once and use it in many places.

## Play and share

- [Play your map](godot.md): try your map in SurfsUp or your own Godot game.
- [Counter-Strike: Source](cstrike.md): make CS:S maps.
- [SDKs and plugins](sdks-and-plugins.md): add another game, or change a game's settings.

## Bring in other work

- [Import a BSP map](importing-bsp.md): open a finished Counter-Strike: Source map.
- [Import a SurfsUp SDK map](importing-sdk.md): open a map made with the SurfsUp SDK in Godot.
- [Blender and glTF](gltf.md): trade shapes with Blender and other 3D programs.
- [TrenchBroom and func_godot](trenchbroom.md): use MapCraft with a func_godot game.

## Look it up

- [Keyboard shortcuts](shortcuts.md): every key, and how to change them.
- [Technical docs](../README.md): file formats, plugins and building MapCraft; you do not need them to make maps.

## How do I...?

| I want to... | Go to |
|---|---|
| make a first map | [Tutorial](../tutorial/README.md) |
| make a room | [Brush commands](brush-commands.md#hollow) |
| cut a door or a window | [Boolean groups](boolean-groups.md) |
| make a ramp | [Tools](tools.md#block) |
| make a surf ramp | [Surf ramps and bhop](surf.md) |
| copy something many times | [Brush commands](brush-commands.md#the-array-dialog) |
| change a texture | [Materials](materials.md#put-a-material-on-something) |
| fix a stretched or crooked texture | [Materials](materials.md#line-a-texture-up) |
| use my own picture | [Your own materials](own-materials.md) |
| see the sides of my blocks in the game | [Materials](materials.md#special-materials) |
| add a light or a sun | [Entities and zones](entities.md#add-light) |
| add a start and a finish | [Entities and zones](entities.md#make-a-zone) |
| hide the ceiling while I work | [Organizing](organizing.md#hide-things-that-are-in-the-way) |
| move something between two maps | [Organizing](organizing.md#copy-and-paste-between-maps) |
| find something I lost | [Organizing](organizing.md#search) |
| get back work I lost | [Saving and backups](saving.md) |
| play my map | [Play your map](godot.md) |
