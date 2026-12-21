# Tools

A tool decides what your mouse does.
The tools are in the column left of the views: click one, or press its key.

You need three of them on day one: **Select**, **Block** and **Entity**.
The rest can wait until you want what they do.

| | Tool | Key | Use it to |
|---|---|---|---|
| 1 | **Select** | `Q` | Pick, move and resize things |
| 2 | **Move** | `W` | Move in one exact direction |
| 3 | **Extrude** | `E` | Push or pull one side of a block |
| 4 | **Rotate** | `R` | Turn |
| 5 | **Scale** | `T` | Make bigger or smaller |
| 6 | **Block** | `B` | Draw new blocks |
| 7 | **Entity** | `N` | Place spawn points, lights and props |
| 8 | **Clip** | `C` | Cut a block in two |
| 9 | **Vertex** | `V` | Move corners |
| 10 | **Face** | `Shift+F` | Texture one side of a block |
| 11 | **Sculpt** | `D` | Shape hills |
| 12 | **Path** | `P` | Draw a curve |

![The tool column with its twelve tools numbered from Select at the top to Path at the bottom](img/tools-column.webp)

`Escape` always brings you back to Select.
Each drag is one step, so one `Ctrl+Z` undoes all of it.

## Select

Press `Q`.
This is the tool you use most.

**Pick something**

- Click it.
- Click the same spot again to pick what is behind it.
- Hold `Ctrl` and click to add more, or to take one out.
- In a flat view, drag a box from an empty spot to pick everything inside it.
- Click an empty spot to pick nothing.

**Move it**

- Drag it, in any view.
- In the 3D view it slides along the floor.
  Hold `Alt` while you drag to move it up and down.
- The arrow keys move it one grid step.

**Resize it**

- In a flat view, drag one of the white squares around it.
  The side you drag turns red, and the other side stays where it is.

**Copy it**

- Hold `Ctrl` while you drag.
- Or press `Ctrl+D`.
  The copy lies exactly on top of the original, so drag it away.

![Resizing a ramp in the Top view: the moving side is red and labels show its size in every view](img/tools-select-resize.webp)

> [!NOTE]
> In the 3D view, dragging from anything that is not selected draws a new block.
> Click a thing first, then drag it.

Clicking picks one thing.
To make a click pick a whole group, see [Organizing](organizing.md#choose-what-a-click-selects).

## Block

Press `B`.
Blocks are what floors, walls and ramps are made of.

1. Pick a shape on the top bar; a box is fine to start with.
2. Drag a rectangle in a flat view.
   Labels show the size.

Your block is selected right away.
In SurfsUp its sides say **SKIP** until you give them a [material](materials.md): the game does not draw those sides, so paint the ones players see.
In other games it gets the current material.
It is as deep as the last thing you selected, or 64 units the first time.
Resize it with Select if you want it deeper.

![Drawing a block: the Block tool outlined, the shapes on the top bar (1), and a new box being dragged in the Top view with its size labels (2)](img/tools-block.webp)

| Shape | Makes |
|---|---|
| **Box** | A box |
| **Wedge** | A ramp |
| **Cylinder** | A pillar |
| **Spike** | A pyramid or a cone |
| **Sphere** | A ball |
| **Arch** | A curved wall |

For round shapes, **sides** on the top bar sets how smooth they are.
More sides look rounder but cost more to draw; 12 to 16 is plenty for most pillars.

**In the 3D view** you can draw too: drag on the floor, or on the side of another block.
Hold `Shift` or `Alt` while you drag to set the height.

### Shapes that build themselves

Your game can add shapes of its own, such as **Surf Ramp** and **Bhop Platforms** for SurfsUp.
They have a puzzle piece icon.

1. Click the shape.
   Its settings show in the inspector on the right.
2. Point at a spot in a view.
   A yellow outline shows where it will go.
3. Click to place it.

Select it later and change any setting, and it builds itself again.
[Surf ramps and bhop](surf.md) explains the settings.

## Entity

Press `N`.
Entities are things such as spawn points, lights and props.

1. Click what you want in the **Entities** tab (`Ctrl+4`).
2. Click in a view to place it.

In the 3D view it stands on whatever you click.
In a flat view it goes at the depth of the last block you drew.

![The Entity tool picked, and an info_player_start standing on a room's floor in the 3D view](img/tools-entity.webp)

[Entities and zones](entities.md) tells you what to place and how to set it up.

## Move

Press `W`.
Three arrows appear on your selection in the 3D view: red is X, green is Y, blue is Z (up).

- Drag an arrow to move only in that direction.
- Hold `Ctrl` to drag out a copy.

![The Move tool's red, green and blue arrows on a selected ramp in the 3D view](img/tools-move.webp)

## Rotate

Press `R`.

- In a flat view, drag around the orange circle.
- In the 3D view, drag one of the three rings.

It turns in steps of 15 degrees.
Pick another step beside the tool buttons, or **Free** for no steps.

For a quick quarter turn, press `Ctrl+R`, or `Ctrl+Shift+R` for the other way.

![The Rotate tool's red, green and blue rings around a selected ramp](img/tools-rotate.webp)

## Scale

Press `T`.
Drag a square handle to stretch or shrink that side.

To make something exactly twice as big, type `2` in the **x**, **y** and **z** fields beside the tool buttons and press `Enter`.

![The Scale tool's handles on a selected ramp in the 3D view](img/tools-scale.webp)

## Extrude

Press `E`.
Extrude grabs one side of a block and pushes or pulls it.

1. Select a block.
2. Point at a side, and it turns red.
3. Drag it.

![Extrude: the hovered top face of a platform in red, then the platform pulled taller](img/tools-extrude.webp)

| Hold | And drag to |
|---|---|
| nothing | Make the block longer or shorter |
| `Ctrl` | Grow a new block out of that side |
| `Alt` | Slide the side, so the block leans |

> [!TIP]
> You do not have to switch tools for this.
> In Select, hold `Shift` and drag a side.

## Clip

Press `C`.
Clip cuts a block along a line, for example to turn a box into a ramp.

1. Select the block.
2. Click two points in a flat view, or drag a line.
3. Look at the preview: yellow stays, red goes.
   Press `Ctrl+Enter` to keep the other side, or both.
4. Press `Enter` to cut.

![Clipping a ramp diagonally in the Top view: two yellow points with their coordinates, the part that stays outlined in yellow, the part that goes in red, and Both, Front and Back on the top bar](img/tools-clip.webp)

Wrong spot?
Drag a point to move it, or press `Escape` to take it back.

## Vertex

Press `V`.
A vertex is a corner.
Drag the yellow squares to move the corners of a block, and it changes shape.

![A platform in the Vertex tool: corner handles in vertex mode, and edge handles in edge mode](img/tools-vertex.webp)

It can move edges and whole sides too, and round off sharp edges.
[The Vertex tool](vertex.md) shows how.

## Face

Press `Shift+F`.
Click one side of a block to pick only that side, and hold `Ctrl` to pick more.
The inspector then shows how the texture sits on it.

![A stone wall picked with the Face tool, outlined in cyan, and the face panel in the inspector with its UV editor at the top](img/tools-face.webp)

Use it to [line up textures](materials.md#line-a-texture-up) and to [make terrain](displacements.md).

> [!TIP]
> In Select, hold `Shift` and click a side in the 3D view to jump straight to this tool with that side picked.

## Sculpt and Path

- **Sculpt** (`D`) pushes terrain up and down like clay.
  See [Terrain](displacements.md).
- **Path** (`P`) draws a curve that roads, pipes and rows of posts can follow.
  See [Paths, sweeps and spins](curves.md).

![A four point path drawn with the Path tool, curving through its middle points, with its length in the inspector](img/tools-path.webp)

## The right click menu

Right click anything, without dragging, for a menu of what you can do with it.
When you do not know where a command is, look here first.

![The right click menu over a selected surf ramp, from Duplicate down to Lock](img/tools-right-click.webp)

Right click with nothing selected, and **Add** lets you place a shape, an entity or a path.

![The right click menu with nothing selected: Add, Select All, Show All, Unlock All, Frame All and Go to Origin](img/tools-right-click-empty.webp)

Many of these commands are explained in [Brush commands](brush-commands.md).

## More detail

You can skip the rest until you need it.

### Pick it up with the mouse

Press `G` (**Grab**), and the selection sticks to your mouse with no button held, as in Blender.

- Press `X`, `Y` or `Z` to keep to that direction, or `Shift` with one of them to keep to the other two.
  Press the same key again for the object's own direction, and once more to let go of it.
- Type a number for an exact distance: `G`, `Z`, `64` raises it 64 units.
- Press `R` or `S` to turn or scale instead, and `G` to move again.
- Hold `Ctrl` to turn snapping off, or on when it is off.
- Click or press `Enter` to keep it.
  `Escape` or a right click puts it back.

The Blender [preset](shortcuts.md#change-a-shortcut) also puts **Rotate with Pointer** on `R`, **Scale with Pointer** on `S` and **Duplicate and Grab** on `Shift+D`.

### Pivot and axes

The **pivot** is the point things turn and scale around.
Pick it from **Tools > Transform > Pivot**, or beside the tool buttons in Rotate and Scale:

- **Pivot at Center**: the middle of the selection.
  This is the normal one.
- **Pivot at Origin**: the entity's or prefab's own origin, such as a door's hinge.
- **Pivot Where Placed**: point at any spot and press `Shift+C`.

**Local Axes** (`Shift+O`) turns the arrows to match the object, so you can slide a turned ramp along its own length.

### More about Select

- With several things selected, the labels show the size of the box around them all.
- Dragging over the selection moves it even when something else is closer to you.
- `Shift` works like `Alt` once a drag in the 3D view has started, for desktops that use `Alt+drag` to move windows.
- `Shift`+arrow keys move one unit, and `Ctrl`+arrow keys move a copy.
- `Shift`+click adds or removes in a flat view; in the 3D view it picks a single side.
- Nothing can shrink below one grid step.
- `Ctrl+Shift`+drag on a side grows a new block from it, `Alt+Shift`+drag slides the side, and `Ctrl+Alt+Shift`+drag stamps a new block straight out.

### More about Block

- The depth of a new block in a flat view matches everything you last selected, even after you deselect it.
- **Wedge** is full height at its low X side and slopes down to its high X side.
- **Cylinder** and **Spike** take 3 to 64 sides, and **Sphere** 4 to 32.
- **Arch** runs **arc** degrees counter-clockwise from **start** degrees off +X, with a wall **wall** units thick and 1 to 64 sides, as one group.
- `Alt+B` steps through the shapes, and right clicking the Block icon lists them.
- A drag in the 3D view that starts on empty ground builds at height 0.
- In the 3D view, a new block rises as tall as what you last selected.
- For a shape that builds itself, **Facing** turns it, and the curved arrow beside it adds a quarter turn.
- A new one starts with the settings you last used, also after a restart.
- The **Plugins** menu makes the same shapes from a window.
  To write your own, see the [Plugin API](../plugin-api.md).

### More about Rotate

- The label shows how far you turned; positive is counter-clockwise, looking down the axis.
  With a step set, the exact angle is in brackets.
- You can type any step in the **step** field.
- The TrenchBroom preset adds its quarter turns: roll (`Alt+Up`, `Alt+Down`), pitch (`Alt+Page Up`, `Alt+Page Down`) and yaw (`Alt+Left`, `Alt+Right`), about the view under the mouse.

### More about Scale

- Dragging a handle keeps the opposite side still; typing a factor grows both ways from the middle.
- Beside each field you see the size it would make, before you press `Enter`.
- The fields go back to 1 afterwards, so a second click does nothing by accident.
- Models scale evenly, which sets their **Scale**; with **Snap** on it goes in whole numbers, never below 1.

### More about Extrude

Two buttons on the top bar choose what happens to the sides around the one you drag.
On a box they do the same.

- **Stretch** (the normal one): the neighbors stretch to meet it, so a slope stays a slope.
- **Along normal**: the side moves straight out and keeps its shape.

Which side you get:

- In the 3D view, the one under the mouse.
  Point just past an edge to grab the side hidden behind it.
- In a flat view, the nearest one you see edge on, however far away.
- Sides of other selected blocks on the same plane move along.
- Where two selected blocks touch, both sides of the seam move, so one grows as the other shrinks.
  In the 3D view, point at the edge where the seam meets the surface.

Good to know:

- `Ctrl`+drag inward cuts the block in two.
- `Ctrl+Alt`+drag stamps a block between the side and a moved copy of it.
  Stamps only go outward, and keep the textures of the walls they continue.
- Across a seam, `Ctrl`+drag just moves the seam, and stamps are refused.
- Afterwards the new blocks are selected; after a cut, both pieces are.
- With **Snap** on, the drag stops where a corner of the side meets the grid.
- `Escape` cancels, and a drag that would leave nothing is refused.

### More about Clip

- In a flat view, the cut goes straight through away from you.
  In the 3D view, start on a side and the cut goes straight into it.
- For a tilted cut, place two points in the Top view and a third in Front or Side.
- Double click a side in the 3D view to cut exactly along it.
  Another block cut this way meets it with no gap, even when it is slanted or off the grid.
- `Delete` takes back the last point here, and never deletes your blocks; use **Edit > Delete** for that.
- A third point in line with the first two is refused.
  Clicking again after three points starts a new line, and so does clicking after two in the flat view that placed them.
- A point from a flat view sits halfway through the selection.

### More about Face

- Switching to Face with blocks selected picks all their sides, except those hidden between touching blocks.
- Double click a side to pick the ring of sides around the block, such as the four walls of a room.
  The ring crosses the edge nearest to your mouse.
- `Ctrl+C` copies a side's look, and `Ctrl+V` puts it on the ones you picked; see [Materials](materials.md#copy-the-look-of-a-face).
- Leaving the tool drops what you picked, except when you go to Sculpt, which then only changes those.

### What the right click menu holds

- **Objects:** copy, delete, materials, hollow, carve, boolean, merge, clip, brush type, transform, UV, organize, curves, focus, hide, isolate and lock.
- **Faces** (Face tool): materials, copy and paste a face, UV commands, sweep and spin.
- **Corners** (Vertex tool): merge, bevel and delete come first.
- **Rows in the Scene panel** have their own menu; see [Organizing](organizing.md#the-scene-panel).
- **Edit UVs in This View**, under **UV**, turns that view into the [UV editor](uv-editor.md).

Gray entries cannot run right now.
A right click while you size a bevel cancels it, and `Alt`+right click puts a material on a face.
