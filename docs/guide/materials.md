# Materials

A material is the picture on the side of a block: bricks, grass, metal.
This page shows you how to put materials on things and make them look right.

## Put a material on something

1. Click a block to select it.
2. Open the **Materials** tab (`Ctrl+3`).
3. Click a material.

The whole block gets it.

**Only one side?**
Hold `Shift` and click that side in the 3D view, then click a material.
Hold `Ctrl` to pick more sides first.

**Many blocks at once?**
Select them all, then click the material.

![The Materials panel with numbered markers on the search box, the Previews toggle, a material picture and Apply to selection outlined](img/materials-panel.webp)

1. **Search** by name, such as `brick`.
2. Switch between pictures and a list of names.
3. Click a picture to use that material.
4. The paint bucket puts it on the selection again.

## The current material

The last material you clicked is the **current material**, and its picture is on the top bar.
New blocks get it, except in SurfsUp, where they start as **SKIP** (see [Special materials](#special-materials)).

![The top bar with the Material chip highlighted, showing the current material ramps-orange1](img/materials-current.webp)

**Paint like with a brush:** hold `Alt` and right click sides in the 3D view.
Each one gets the current material, whatever tool you are using.

**Take a material from the map:** hold `Alt` and click a side that has it.
It becomes the current material.

![Alt+clicking the side of a ramp (1) makes its metal grate the current material on the top bar](img/materials-pick.webp)

## Line a texture up

Is the texture too big, crooked or cut off at the wrong place?

1. Press `Shift+F` for the Face tool and click the side.
2. Look at the inspector on the right.
3. Try these, in this order:

| Button | Does |
|---|---|
| **Fit** (the expand icon) | Stretches the picture so it fills the side exactly once |
| **Align to face** | Lays it straight on the side, good for ramps |
| **Align to world** | Lines it up with its neighbors, good for floors and walls |
| **Center** and the arrows | Pushes it to the middle or to an edge |

Or use numbers: **Offset** slides it, **Texture scale** makes it bigger or smaller, and **Rotation** turns it.
You can drag these fields with the mouse.

![The Face tool with one stone wall picked in cyan, and the face panel in the inspector with the wall laid over its texture in the UV section](img/materials-face-panel.webp#wide)

The picture at the top of the inspector shows the side laid flat on its texture, and you can drag it there too.
That is the [UV editor](uv-editor.md).

## Copy the look of a face

One side looks perfect, and you want the others to match?

1. Press `Shift+F` and click the good side.
2. Press `Ctrl+C`.
3. Pick the other sides and press `Ctrl+V`.

The texture runs on around corners by itself.

## Texture lock

When you move a block, should its texture move along?

- **On** (the normal setting): the texture sticks to the block.
- **Off**: the texture stays where it is in the world, and the block slides over it.
  Use this when neighboring walls must line up while you resize them.

Switch it with `Shift+L`, or the padlock on the top bar.

![The Texture lock button on the top bar, switched on](img/materials-texture-lock.webp)

## Swap one material for another

Do you want to change all the bricks in your map to concrete?

1. Choose **Tools > Material > Replace Materials**.
2. Click the old material on the left.
3. Click the new one on the right.
4. Choose **Selection** or **Whole map**, and click **Replace**.

![The Replace Materials window with numbered markers on the material picked under Find, the one picked under Replace with, the Selection and Whole map choice and the Replace button](img/materials-replace.webp#wide)

## Hide a repeating pattern

A small texture on a big floor shows an ugly grid.
**Anti-tiling** in the inspector hides it:

- **Variation** adds soft light and dark patches.
  It works on everything.
- **Hex tiling** also mixes the texture up.
  Use it for rock, sand, grass and snow, but not for bricks, planks or anything with straight lines.

## Decals

A **decal** is a picture laid on top of a wall or floor: an arrow, a sign, a crack.

1. Click the picture in the Materials panel while nothing is selected.
2. Point at a surface in the 3D view and press `Shift+P`.

![Two arrow decals and a hazard stripe laid over a wall and a floor in the 3D view](img/materials-decal.webp)

Move, turn and resize it like anything else.
Pictures with see-through parts work best.

## Special materials

Names that start with `tools/` are not pictures but instructions for the game.
In the editor they are orange and see-through.

| Material | In the game |
|---|---|
| `tools/clip` | An invisible wall; one side with it is enough for the whole block |
| `tools/skip` | This side is not drawn, but you still bump into it; new SurfsUp blocks start with it on every side |
| `tools/trigger` | An area that does something, such as a finish zone |

## More detail

You can skip the rest until you need it.

### The Materials panel

- It lists every material of your game, plus the [texture folders](sdks-and-plugins.md#texture-folders) you added.
- Searching looks at folder names too.
- **Folders**, under the search box, lets you hide the ones you never use.
  Your own materials are in **Custom**, at the top.
  It remembers this for each game, and hidden materials that are in use still show in your map.
- Right click a material for **Select Faces Using It** and **Select Brushes Using It**.
  Hidden and locked blocks are left out.
- To make a click only choose the material, turn off **Clicking a material applies it to the selection** in **Edit > Preferences**.
  A double click then applies it.
- An empty panel means the map has no game; choose **File > Switch SDK**.

### All ways to apply

| Do this | Changes |
|---|---|
| Click a material | The picked sides, or all of the selected blocks |
| `Shift+T`, or a paint bucket | The same |
| `Alt`+right click a side | Only that side |
| Drag a material onto a material field in the inspector | What that field shows |

**Tools > Material > Clear Material** (the eraser) takes it off again.
Sides with no material export to Hammer as `tools/toolsnodraw`, or `tools/toolstrigger` on triggers.

### Material slots

Any field in the inspector that shows a material's name and picture is a **slot**, and so is the picture on the top bar.

- Click the picture to find that material in the panel.
- Drag a material from the panel onto it to change it.
- Click its bucket to give it the current material.

When what you selected uses several materials, the field reads, for example, **12 materials**.
Click it for the list, and change just one of them there.

![Dragging a brick material over the unfolded Material row: every slot is outlined, and the one under the pointer is lit](img/materials-slots.webp)

### The face panel

| Control | Does |
|---|---|
| **Material** | The material, as a [slot](#material-slots) |
| **Paste face** | Pastes the look you last copied |
| **Offset** | Slides the texture, counted in its own dots |
| **Texture scale** | Units per dot; bigger stretches the texture |
| **Rotation** | Turns it |
| **Justify** | Fit, center, or push to an edge |
| **Align** | To the world, or to the face with V pointing downhill |
| **Lightmap scale** | How fine baked shadows are on this side; lower is finer |
| **Anti-tiling** | See [Hide a repeating pattern](#hide-a-repeating-pattern) |

With several sides picked, a field reads **mixed** when they differ.
Dragging it changes each by the same amount, and typing gives them all the same number.
The **Displacement** section is for [Terrain](displacements.md).

### Whole blocks

With blocks selected in the Select tool, the **Brushes** section of the inspector has the same basics for all their sides at once: **Material**, **Texture scale**, **Shift** (moves 16 dots), **Align** and **Anti-tiling**.

![The Brushes section for whole brushes: Material, Texture scale, Shift, Align and Anti-tiling](img/materials-brushes.webp)

### Pick a ring of sides

In the Face tool, double click a side to pick all the sides around the block, such as the four walls of a room.
Double click near a side edge for the walls, or near the top edge for the front, top, back and bottom.
**Edit > Select Face Loop** does the same from two neighboring sides.
The ring stops at a side that does not have four edges.

### Run a texture around a corner by hand

1. Hold `Alt` and click the side that looks right.
2. Hold `Alt+Shift` and right click the next side, then the next.

Each one continues the texture of the side before it, with no seam.

### Carry a look over with the mouse

This is TrenchBroom's way.
Pick the good side with the Face tool, then in the 3D view:

| Hold | And click | Carries |
|---|---|---|
| `Alt` | sides facing the same way | Material and placement |
| `Alt+Shift` | sides around a corner | The same, turned to run on around the corner |
| `Ctrl+Alt` | any side | Only the material |

Drag to change every side you pass over, or double click to do a whole block.
With no side picked, `Alt`+click picks up a material instead.
A side's `contents` flags, in games that have them, never carry over.

### Replace Materials

- **Used** lists only materials that are in use, and the box beside it sorts by name or by how much each is used.
- Hover a material to see how many sides use it.
- A question mark means the map uses a material your game does not have.
- **Replace text inside names** changes part of many names, for example `dev/` to `concrete/`.
  This one minds upper and lower case.
- The window stays open, and one `Ctrl+Z` undoes each replacement.

### Decals

- A decal needs the `decal` class, which the SurfsUp and EverQuest SDKs have, and those made for a Godot game.
- It starts at the picture's size, at most 128 units, with its top up the wall, or away from you on a floor.
- With sides picked in the Face tool, `Shift+P` puts one in the middle of each.
- It can run across several blocks and over terrain, and follows them when you move it.
- **Depth** is how far it reaches for a surface.
  Raise it on bumpy ground, and keep it small near thin walls.
- **Picture part** shows only part of the picture: `0 0 0.5 1` is the left half, and `1 0 0 1` flips it.
- **Order** (0 to 3) decides which one is on top.
- One that touches nothing shows as a faint picture, so you can move it back.
- `tools/` materials take no decals, and **Replace Materials** does not change them.

![A selected decal's inspector with Material, Width, Height, Depth, Picture part and Order](img/materials-decal-inspector.webp)

### Anti-tiling

- The views and the Godot game draw the same patches in the same places; the few exceptions are in the technical [Godot addon](../../godot/README.md#anti-tiling) page.
- Pixel art textures always use **Variation**, and the inspector says so.
- Source and Quake cannot show it, so those faces export plain.
