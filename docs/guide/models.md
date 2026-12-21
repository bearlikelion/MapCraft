# Props and models

A **prop** is a 3D model you put in your map: a crate, a tree, a lamp.
Blocks are for walls and floors; props are for everything too detailed to build from blocks.

## Place a prop

1. Open the **Models** tab (`Ctrl+6`).
2. Click a model.
3. Click in a view to place it.

![The Models tab with platform.glb picked, the platform model placed in the map and drawn in all four views, and its prop_static settings in the inspector](img/entities-models.webp#wide)

Move and turn it like anything else.
Press `End` to drop it on the floor.

> [!TIP]
> To put props on a slope, turn on **Snap to Surfaces** (`Shift+R`) and drag them over it.
> To make a row of trees look natural, use [Randomize Transform](brush-commands.md#make-copies-look-different).

## Use your own model

Drag a `.glb` file from your file manager onto a view.
It is copied in with your game's models, and placed where you let go.

You can make `.glb` files in Blender (**File > Export > glTF 2.0**), or download them from asset sites.
Mind the license: the model travels with your map.

To add one without placing it, choose **File > Add Model**.

## Should players bump into it?

Select the prop and set **Collision** in the inspector:

| Setting | Means | Good for |
|---|---|---|
| **Convex** | A simple shape around it | Crates, rocks; this is the normal one |
| **Trimesh** | Its exact shape | Arches, stairs, anything with a hole |
| **None** | Players walk through it | Grass, small decoration |

## Make it bigger

Set **Scale** in the inspector, or use the Scale tool (`T`).

## Play an animation

If the model has animations, pick one from **Animation** in the inspector.
**Animation loop** sets whether it starts over, goes back and forth, or stops at the end.
Select the prop to see it move.

## More detail

### Change one part of a model

Some models have several parts, such as a crate with a loose lid.

1. Right click the prop in the Scene panel and tick **Editable Children**.
2. Click a part, in the panel or in a view.
3. Move it, hide it, or give it a **Collision** of its own.

**Reset Transform** puts a part back.
Moving a part takes the parts below it along, and hiding it hides them too.
This does not work on models with an animation.

The changes are kept on the prop as `mesh.<name>.origin`, `.angles`, `.scale`, `.hidden` and `.collision` keys, so copying and prefabs keep them.
A part is named by its glTF node, or `#<index>` when the name is missing or used twice.

### The Models tab

- Type to search, hover a picture for the full path, and use **Previews** to switch to a plain list.
- Your own models are in the **Custom** folder, under **Folders**.
- To remove one you added, right click it and choose **Delete**.
  The file is gone for good, and props that used it become plain boxes.
  You cannot delete models that belong to the game.
- Models an entity always shows, such as SurfsUp's platforms, are not in the list.
- A game without a prop class can show models here, but not place them.
- Pictures are drawn the first time you scroll to them, and kept.
  A gray cube means the model could not be read.

### Which files work

- MapCraft reads `.glb` and `.gltf`, the formats Godot uses.
  For Counter-Strike: Source it also shows the game's own models; see [Counter-Strike: Source](cstrike.md#materials-and-models).
- A `.gltf` you drop, or any glTF file in a game without a prop class, comes in as blocks instead; see [Blender and glTF](gltf.md).
- Dropping the same file twice uses the copy that is already there.
- A map that was never saved is saved first.

### How models show

- The 3D view shows them with their colors, at the size and facing they will have in the game; the flat views show lines.
- Any entity shows a model when its class names one, or its `model` key does.
- A missing, broken or very big model (over about a million triangles) shows as a box, and the Output panel says why.
- Only the selected prop plays its animation, and only in the 3D view.
  Blend shape animation does not play, and models with more than about 260,000 vertices stay still.

### Collision in Godot

- The shapes use the collision layer and mask the game's entity map sets.
- A model from an [imported BSP](importing-bsp.md) that brings its own collision pieces uses those instead of **Convex**.

### For SDK authors

A class names its model in the FGD with `studio("props/crate.glb")`, or TrenchBroom's `model({ "path": "props/crate.glb" })`.
Paths start at the SDK's model folders, and a leading `res://` is ignored.
See [SDK manifests](../sdk-format.md).
