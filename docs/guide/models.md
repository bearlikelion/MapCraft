# Props and models

A **prop** is a 3D model you put in your map: a barrel, a tree, a lamp.
Blocks are for walls and floors; props are for everything too detailed to build from blocks.

## Place a prop

1. Open the **Models** tab (`Ctrl+6`).
2. Click a model.
3. Click on the floor in the 3D view.

![The Models tab (1) with a barrel picked (2), and the barrel standing in a room (3)](img/model-place.webp)

Press `Q`, and you can move it like anything else.
`End` drops it on the floor.

> [!TIP]
> Decorating a slope?
> Turn on **Snap to Surfaces** (`Shift+R`), and props follow the ground while you drag them.
> [Randomize Transform](brush-commands.md#make-copies-look-different) makes a row of trees look natural.

## Use your own model

Is the **Models** tab empty?
Then add one:

1. Drag a `.glb` file from your file manager onto the 3D view.
2. Let go where it should stand.

It is copied in with your game's models, so every map can use it.
You can make `.glb` files in [Blender](gltf.md), or download them.
Mind the license: the model travels with your map.

## Change its size, or let players walk through it

<a id="should-players-bump-into-it"></a>
<a id="make-it-bigger"></a>

Click the prop, and look in the inspector:

1. **Scale** makes it bigger or smaller.
   2 is twice as big.
2. **Collision** is what players bump into.

![The inspector of a barrel, with Scale (1) and Collision (2)](img/model-settings.webp)

Pick a **Collision** that fits:

- **Convex**, a simple shape around it, is good for crates and rocks.
- **Trimesh**, its exact shape, is for arches, stairs and anything with a hole.
- **None** lets players walk through it, for grass and small decoration.

## Play an animation

Does the model move, such as a fan or a flag?
Pick its **Animation** in the inspector, and keep the prop selected to see it.
**Animation loop** sets whether it starts over, goes back and forth, or stops at the end.

## More detail

### Change one part of a model

Some models have several parts, such as a crate with a loose lid.

1. Right click the prop in the **Scene** tab and tick **Editable Children**.
2. Click a part, in the tab or in a view.
3. Move it, hide it, or give it a **Collision** of its own.

**Reset Transform** puts a part back.
Moving a part takes the parts below it along, and hiding it hides them too.
This does not work on models with an animation.

The changes are kept on the prop as `mesh.<name>.origin`, `.angles`, `.scale`, `.hidden` and `.collision` keys, so copying and prefabs keep them.
A part is named by its glTF node, or `#<index>` when the name is missing or used twice.

### The Models tab

- **File > Add Model** adds one without placing it.
- Type to search, hover a picture for the full path, and use **Previews** to switch to a plain list.
- Your own models are in the **Custom** folder, under **Folders**.
- To remove one you added, right click it and choose **Delete**.
  The file is gone for good, and props that used it become plain boxes.
  You cannot delete models that belong to the game.
- Models an entity always shows, such as SurfsUp's platforms, are not in the list.
- Some games have no entity for props.
  For those, the tab shows models but cannot place them.
- Pictures are drawn the first time you scroll to them, and kept.
  A gray cube means the model could not be read.

### Which files work

- MapCraft reads `.glb` and `.gltf`, the formats Godot uses.
  For Counter-Strike: Source it also shows the game's own models; see [Counter-Strike: Source](cstrike.md#materials-and-models).
- A `.gltf` you drop, or any glTF file in a game that has no entity for props, comes in as blocks instead; see [Blender and glTF](gltf.md).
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
