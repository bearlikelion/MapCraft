# Paint with materials

A **material** is the picture on the side of a block: bricks, grass, metal.
It is also called a **texture**.
In the [tutorial](../tutorial/README.md#6-pick-materials) you clicked a block and then a material, and the whole block changed.
This page shows how to make it look right.

<a id="put-a-material-on-something"></a>

## Paint only one side

A room often wants one special wall.

1. Hold `Shift` and click the wall in the 3D view.
   Hold `Ctrl` and click to select more sides.
2. Click a material.

![The back wall of a brick room selected on its own (1), and painted with limestone (2)](img/mat-side.webp)

> [!TIP]
> New blocks in SurfsUp say **SKIP** on every side.
> Players do not see those sides, so paint every side that should show.

## Paint fast

<a id="the-current-material"></a>

You do not have to go back to the list for every wall.

1. Hold `Alt` and click a side that already looks right.
   Its material is now the **current material** on the top bar.
2. Hold `Alt` and right click other sides to paint them with it.

![The brick of a wall taken as the current material (1), and two sides of a crate painted with it (2)](img/mat-paint.webp)

This works in any tool.
Is a side still selected from before?
Press `Q` first, or `Alt`+click paints with that side instead of picking up a new material.

## Line a texture up

Is the picture too big, crooked, or cut off in the wrong place?

1. Press `Shift+F` and click the side.
2. Click **Fit** to stretch the picture over the side exactly once.
   This is good for signs and doors.
3. Click an **Align** button to lay it straight: the globe for floors and walls, the cube for ramps.
4. Or drag the numbers: **Offset** slides it, **Texture scale** makes it bigger, and **Rotation** turns it.

![A wall selected with the Face tool (1), and the Alignment part of the inspector with Fit (2), Align (3) and the numbers (4)](img/mat-fit.webp)

You can also drag the picture itself: see [Place a texture exactly](uv-editor.md).

## Copy the look of a side

<a id="copy-the-look-of-a-face"></a>

One wall looks perfect, and you want the next one to match?

1. Press `Shift+F` and click the good side.
2. Press `Ctrl+C`.
3. Click the other side and press `Ctrl+V`.

![A limestone wall (1), and the wall beside it with the same look running on around the corner (3)](img/mat-copy.webp)

The picture runs on around the corner by itself.

## Swap one material for another

Tired of the bricks?
Change them all at once.

1. Choose **Tools > Material > Replace Materials**.
2. Under **Find**, on the left, click the old material.
3. Under **Replace with**, on the right, click the new one.
4. Choose **Selection** or **Whole map**, and click **Replace**.

![The Replace Materials window with brick picked under Find (2), concrete under Replace with (3), and Whole map and Replace at the bottom (4)](img/mat-replace.webp)

## Put up a sign or an arrow

<a id="decals"></a>

A **decal** is a picture laid on top of a wall or a floor: an arrow, a sign, a crack.

1. Click the picture while nothing is selected.
2. Point at a surface in the 3D view and press `Shift+P`.

![An arrow picked in the Materials tab (1), and placed on a wall and on the floor (2)](img/mat-decal.webp)

Move, turn and resize it like anything else.
Pictures with see-through parts work best, and you can [add your own](own-materials.md).

## Hide a repeating pattern

A small picture on a big field shows an ugly grid.
Select the field, and set **Anti-tiling** in the inspector to **Hex tiling**.

![A large field of dirt with a clear repeating pattern, and the same field with Hex tiling, where the pattern is gone](img/mat-antitiling.webp)

- **Hex tiling** is for dirt, rock, sand, grass and snow.
- **Variation** is for bricks, planks and anything with straight lines.

## Keep the texture in place while you move a block

<a id="texture-lock"></a>

The padlock on the top bar is **texture lock** (`Shift+L`).

1. **On** (the normal way): the picture moves along with the block.
2. **Off**: the picture stays where it is, and the block slides over it.
   Use this when walls beside each other must line up while you resize them.

![The padlock on the top bar, switched on](img/mat-lock.webp)

## Special materials

Three materials are not pictures but instructions for the game:

- **`tools/clip`** makes an invisible wall.
  Put it over stairs or around a ledge.
- **`tools/skip`** makes a side that is not drawn, though you still bump into it.
- **`tools/trigger`** is for areas that do something, such as a [finish zone](entities.md#make-a-zone).

For water, lava and other surfaces that move, see [Shaders and skies](shaders.md).

## More detail

### The Materials tab

<a id="the-materials-panel"></a>

- The paint bucket, **Apply to selection**, puts the current material on the selection again.
- It lists every material of your game, plus the [texture folders](sdks-and-plugins.md#texture-folders) you added.
- Searching looks at folder names too.
- **Folders**, under the search box, lets you hide the ones you never use.
  Your own materials are in **Custom**, at the top.
  It remembers this for each game, and hidden materials that are in use still show in your map.
- Right click a material for **Select Faces Using It** and **Select Brushes Using It**.
  Hidden and locked blocks are left out.
- To make a click only choose the material, turn off **Clicking a material applies it to the selection** in **Edit > Preferences**.
  A double click then applies it.
- An empty tab means the map has no game; choose **File > Switch SDK**.

### All ways to apply

| Do this | Changes |
|---|---|
| Click a material | The selected sides, or every side of the selected blocks; on a [surf ramp](surf.md#give-each-part-its-own-material), its surf side |
| `Shift+T`, or a paint bucket | The same |
| `Alt`+right click a side | Only that side |
| Drag a material onto a material field in the inspector | What that field shows |

**Tools > Material > Clear Material** (the eraser) takes it off again.
Sides with no material export to Hammer as `tools/toolsnodraw`, or `tools/toolstrigger` on triggers.

### Material slots

Any field in the inspector that shows a material's name and picture is a **slot**, and so is the picture on the top bar.

- Click the picture to find that material in the **Materials** tab.
- Drag a material from the tab onto it to change it.
- Click its bucket to give it the current material.

When what you selected uses several materials, the field reads, for example, **12 materials**.
Click it for the list, and change just one of them there.

![Dragging a brick material over the unfolded Material row: every slot is outlined, and the one under the pointer is lit](img/materials-slots.webp)

### The settings of a side

<a id="the-face-panel"></a>

Select a side with the Face tool, and the inspector shows these:

| Control | Does |
|---|---|
| **Material** | The material, as a [slot](#material-slots) |
| **Paste face** | Pastes the look you last copied |
| **Offset** | Slides the texture, counted in its pixels |
| **Texture scale** | Units per pixel; bigger stretches the texture |
| **Rotation** | Turns it |
| **Justify** | Fit, center, or push to an edge |
| **Align** | The globe lines the texture up with the map's own directions, and the cube with the side itself, so the bottom of the picture points downhill |
| **Lightmap scale** | How fine baked shadows are on this side; lower is finer |
| **Anti-tiling** | See [Hide a repeating pattern](#hide-a-repeating-pattern) |

With several sides selected, a field reads **mixed** when they differ.
Dragging it changes each by the same amount, and typing gives them all the same number.
The **Displacement** section is for [Hills and terrain](displacements.md).

### Whole blocks

With blocks selected in the Select tool, the **Brushes** section of the inspector has the same basics for all their sides at once: **Material**, **Texture scale**, **Shift** (moves 16 pixels), **Align** and **Anti-tiling**.

![The Brushes section for whole brushes: Material, Texture scale, Shift, Align and Anti-tiling](img/materials-brushes.webp)

<a id="pick-a-ring-of-sides"></a>

### Select a ring of sides

In the Face tool, double click a side to select all the sides around the block, such as the four walls of a room.
Double click near a side edge for the walls, or near the top edge for the front, top, back and bottom.
**Edit > Select Face Loop** does the same from two neighboring sides.
The ring stops at a side that does not have four edges.

### Select a row of sides

A curved wall or a ramp is a row of blocks, and you can select the same side of all of them.

1. In the Face tool, click the side of the first block.
2. Hold `Shift` and click the side of the last one.
   The sides in between are selected too.

![A curved ramp of twelve blocks: the first side clicked (1), and the whole row selected after a click on the last one (2)](img/mat-row.webp)

For the whole row, double click a side near the edge where the next block starts.
The row stops where it turns a sharp corner, where it splits in two, and at a block that is hidden or locked.
On a closed ring, `Shift`+click takes the shorter way around.

### Run a texture around a corner by hand

1. Hold `Alt` and click the side that looks right.
2. Hold `Alt+Shift` and right click the next side, then the next.

Each one continues the texture of the side before it, with no seam.

### Carry a look over with the mouse

This is TrenchBroom's way.
Select the good side with the Face tool, then in the 3D view:

| Hold | And click | Carries |
|---|---|---|
| `Alt` | sides facing the same way | Material and placement |
| `Alt+Shift` | sides around a corner | The same, turned to run on around the corner |
| `Ctrl+Alt` | any side | Only the material |

Drag to change every side you pass over, or double click to do a whole block.
With no side selected, `Alt`+click picks up a material instead.
Some games keep extra flags on a side, called `contents`.
Those never carry over.

### Replace Materials

- **Used** lists only materials that are in use, and the box beside it sorts by name or by how much each is used.
- Hover a material to see how many sides use it.
- A question mark means the map uses a material your game does not have.
- **Replace text inside names** changes part of many names, for example `dev/` to `concrete/`.
  This one minds upper and lower case.
- The window stays open, and one `Ctrl+Z` undoes each replacement.

### More about decals

- A decal needs the `decal` class, which the SurfsUp and EverQuest SDKs have, and those made for a Godot game.
- It starts at the picture's size, at most 128 units, with its top up the wall, or away from you on a floor.
- With sides selected in the Face tool, `Shift+P` puts one in the middle of each.
- It can run across several blocks and over terrain, and follows them when you move it.
- **Depth** is how far it reaches for a surface.
  Raise it on bumpy ground, and keep it small near thin walls.
- **Picture part** shows only part of the picture: `0 0 0.5 1` is the left half, and `1 0 0 1` flips it.
- **Order** (0 to 3) decides which one is on top.
- One that touches nothing shows as a faint picture, so you can move it back.
- `tools/` materials take no decals, and **Replace Materials** does not change them.

![A selected decal's inspector with Material, Width, Height, Depth, Picture part and Order](img/materials-decal-inspector.webp)

### Anti-tiling

- The views and the Godot game draw the same patches in the same places; the few exceptions are in the [Godot addon](../../godot/README.md#anti-tiling) page.
- Pixel art textures always use **Variation**, and the inspector says so.
- Source and Quake cannot show it, so those faces export plain.
