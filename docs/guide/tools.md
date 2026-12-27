# Move, turn and resize

In the [tutorial](../tutorial/README.md) you drew blocks and dragged them into place.
Here is how to change them afterwards: turn them, stretch them, cut them and copy them.

Most tools change what is selected, so click your block first.
`Escape` always brings you back to the Select tool.

## Move, copy and stretch by dragging

<a id="tools"></a>
<a id="select"></a>

The Select tool does most of the work.

1. Press `Q` and click a block.
   Hold `Ctrl` and click to select more than one.
2. Drag it to move it.
   Hold `Ctrl` while you drag to get a copy.
3. Drag a white square to make it longer or shorter.

![A crate selected in the 3D view and in the Top view, where white squares surround it](img/tools-select.webp)

- Hold `Alt` and drag in the 3D view to move up and down.
- Click the same spot again to select what is behind it.

## Slide something along a wall

<a id="move"></a>

The Move tool keeps to one direction, so a crate stays against the wall.

1. Press `W`.
   Three arrows appear: red and green go sideways, and blue goes up.
2. Drag an arrow.

![The Move tool's red, green and blue arrows on a crate](img/tools-move.webp)

## Turn something

<a id="rotate"></a>

1. Press `R`.
2. Drag a ring in the 3D view, or drag around the orange circle in a flat view.
   It turns in steps of 15 degrees.

![The Rotate tool: three rings around a crate in the 3D view, and an orange circle around it in the Top view](img/tools-rotate.webp)

For a quick quarter turn, press `Ctrl+R`.

## Make something twice as big

<a id="scale"></a>

1. Press `T`.
2. Drag a square handle to stretch that side.

![The Scale tool's handles on a crate](img/tools-scale.webp)

For exactly twice as big, type `2` in the **x**, **y** and **z** fields on the top bar and press `Enter`.

## Make a wall higher

<a id="extrude"></a>

The Extrude tool pushes or pulls one side, and leaves the rest where it is.

1. Press `E` with a block selected.
2. Point at a side.
   It turns red.
3. Drag it out or in.

![Extrude: the top of a crate in red (2), then the crate pulled taller (3)](img/tools-extrude.webp)

Hold `Ctrl` while you drag, and a new block grows out of that side.
To pull a whole row of sides out at once, see [Several sides at once](#more-about-extrude).

## Cut a corner off

<a id="clip"></a>

The Clip tool cuts a block in two along a line.
That also turns a box into a ramp.

1. Press `C` with a block selected.
2. Click two points in a flat view.
   Yellow stays, and red goes.
3. Press `Enter` to cut.

![Clipping a crate: two yellow points across it in the Side view (2), and the ramp that is left (3)](img/tools-clip.webp)

Is the wrong side red?
Press `Ctrl+Enter` until the part you want is yellow.
It goes from one side to the other, and then to both.

## Draw a ramp, a pillar or an arch

<a id="block"></a>
<a id="shapes-that-build-themselves"></a>

Not everything has to start as a box.

1. Press `B`, and pick a shape on the top bar: **Wedge** for a ramp, **Cylinder** for a pillar, or **Arch**.
2. Drag it in the Top view, as you do with a box.

![Drawing a block: the shapes on the top bar (1), and a new box being dragged out in the Top view of a room (2)](img/tools-block.webp)

A puzzle piece marks shapes that your game adds, such as **Surf Ramp** and **Bhop Platforms** for SurfsUp.
[Surf ramps and bhop](surf.md) shows how they work.

## Measure a distance or an angle

<a id="measure"></a>

Will the jump fit, and how steep is that ramp?
The Measure tool tells you, and changes nothing.

1. Press `Shift+M`.
2. Click a corner, an edge or a side of a block.
3. Point at another one.
   The white line is the shortest way between them, with its length and the angle beside it.

![The Measure tool (1): the top of a crate clicked (2), the pointer on a ramp (3), and the distance and angle between them](img/tools-measure.webp)

- Click the second one to keep the line, and click again to start a new one.
  `Escape` clears it.
- Point without clicking first, and it reads the length of an edge, how steep a side is, or where a corner is.
- Two sides have two angles, as in `31° (149°)`: one seen from the inside, one from the outside.
- In a flat view, an empty spot counts as a point on the grid.

## Find a command you forgot

<a id="the-right-click-menu"></a>

Right click the thing you want to change.
The menu shows what you can do with it, and the keys that do the same.

![The right click menu over a crate, from Duplicate down to Lock](img/tools-right-click.webp)

Right click with nothing selected, and **Add** places a shape, an entity or a path.

## The other tools

<a id="entity"></a>
<a id="vertex"></a>
<a id="face"></a>
<a id="sculpt-and-path"></a>

Each has a page of its own:

- **Vertex** (`V`) and **Edge** (`Shift+E`) move the corners and edges of a block: [Reshape a block](vertex.md).
- **Face** (`Shift+F`) works on one side of a block: [Paint with materials](materials.md).
- **Entity** (`N`) places everything that is not a block: [Zones and teleports](entities.md).
- **Sculpt** (`D`) shapes the ground like clay: [Hills and terrain](displacements.md).
- **Path** (`P`) draws a curve: [Roads, pipes and arches](curves.md).

## More detail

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
Pick it from **View > Pivot**, or beside the tool buttons in Rotate and Scale:

- **Pivot at Center**: the middle of the selection.
  This is the normal one.
- **Pivot at Origin**: the entity's or prefab's own origin, such as a door's hinge.
- **Pivot Where Placed**: point at any spot and press `Shift+C`.

**Local Axes** (`Shift+O`) turns the arrows to match the object, so you can slide a turned ramp along its own length.

### More about Select

- In a flat view, drag a box from an empty spot to select everything inside it.
- The arrow keys move the selection one grid step.
- `Ctrl+D` makes a copy exactly on top of the original.
- In the 3D view, dragging from anything that is not selected draws a new block, so click a thing first and then drag it.
- One click selects one thing; to make it select a whole group, see [Keep a big map tidy](organizing.md#choose-what-a-click-selects).
- With several things selected, the labels show the size of the box around them all.
- Dragging over the selection moves it even when something else is closer to you.
- `Shift` works like `Alt` once a drag in the 3D view has started, for desktops that use `Alt+drag` to move windows.
- `Shift`+arrow keys move one unit, and `Ctrl`+arrow keys move a copy.
- `Shift`+click adds or removes in a flat view; in the 3D view it selects a single side.
- Nothing can shrink below one grid step.
- `Ctrl+Shift`+drag on a side grows a new block from it, `Alt+Shift`+drag slides the side, and `Ctrl+Alt+Shift`+drag stamps a new block straight out.

### More about Block

- The shapes are **Box**, **Wedge** (a ramp), **Cylinder** (a pillar), **Spike** (a pyramid or a cone), **Sphere** and **Arch** (a curved wall).
- For round shapes, **sides** on the top bar sets how smooth they are; 12 to 16 is plenty for most pillars.
- In the 3D view, drag on the floor or on the side of another block to draw there, and hold `Shift` or `Alt` to set the height.
- In SurfsUp a new block says **SKIP** on every side until you paint it, and the game does not draw those sides.
  In other games it gets the current material.
- A flat view cannot show how deep a new block goes, so it copies the depth of what you last selected.
- **Wedge** is full height at its low X side and slopes down to its high X side.
- **Cylinder** and **Spike** take 3 to 64 sides, and **Sphere** 4 to 32.
- **Arch** takes 1 to 64 sides, and makes one group.
  **arc** is how many degrees it covers, and **wall** is how thick it is.
  **start** is the angle where it begins: 0 is the +X direction, and higher numbers go counter-clockwise.
- `Alt+B` steps through the shapes, and right clicking the Block icon lists them.
- A drag in the 3D view that starts on empty ground builds at height 0.
- In the 3D view, a new block rises as tall as what you last selected.
- For a shape that builds itself, **Facing** turns it, and the curved arrow beside it adds a quarter turn.
- A new one starts with the settings you last used, also after a restart.
- The **Plugins** menu makes the same shapes from a window.
  To write your own, see the [Plugin API](../plugin-api.md).

### More about Rotate

- Pick another step beside the tool buttons, or **Free** for none.
- `Ctrl+Shift+R` is a quarter turn the other way.
- The label shows how far you turned; positive is counter-clockwise, looking down the axis.
  With a step set, the exact angle is in brackets.
- You can type any step in the **step** field.
- The TrenchBroom preset adds its quarter turns: roll (`Alt+Up`, `Alt+Down`), pitch (`Alt+Page Up`, `Alt+Page Down`) and yaw (`Alt+Left`, `Alt+Right`), about the view under the mouse.

### More about Scale

- Dragging a handle keeps the opposite side still; typing a factor grows both ways from the middle.
- Beside each field you see the size it would make, before you press `Enter`.
- The fields go back to 1 afterwards, so pressing `Enter` again changes nothing.
- Models scale evenly, which sets their **Scale**; with **Snap** on it goes in whole numbers, never below 1.

### More about Extrude

- `Alt`+drag slides the side, so the block leans.

Two buttons on the top bar choose what happens to the sides around the one you drag.
On a box they do the same.

- **Stretch** (the normal one): the neighbors stretch to meet it, so a slope stays a slope.
- **Along normal**: the side moves straight out and keeps its shape.

Which side you get:

- In the 3D view, the one under the mouse.
  Point just past an edge to grab the side hidden behind it.
- In a flat view, the nearest one you see edge on, however far away.
- With several blocks selected, their sides that line up with it move along.
- Where two selected blocks touch, both sides of the seam move, so one grows as the other shrinks.
  In the 3D view, point at the edge where the seam meets the surface.

Good to know:

- `Ctrl`+drag inward cuts the block in two.
- `Ctrl+Alt`+drag stamps a block between the side and a moved copy of it.
  Stamps only go outward, and keep the textures of the walls they continue.
- Across a seam, `Ctrl`+drag just moves the seam, and a stamp uses the side you point at.
- Afterwards the new blocks are selected; after a cut, both pieces are.
- With **Snap** on, the drag stops where a corner of the side meets the grid.
- `Escape` cancels, and a drag that would leave nothing is refused.

Several sides at once:

1. In the Face tool, [select the sides](materials.md#select-a-row-of-sides), such as the outside of a curved wall.
2. Hold `Shift` and drag one of them.
   Hold `Ctrl+Shift` for new blocks, or `Ctrl+Alt+Shift` to stamp them.

- Each side moves straight out, and all go equally far; with **Snap** on, that goes in grid steps.
- Neighbors meet in a clean corner, with no gap and no overlap, on the inside of a bend as well as on the outside.
- The inside of a bend closes up at some point, and MapCraft tells you how far you can go.
- `E` keeps the sides selected, so you can drag them with the Extrude tool's own keys too.

### More about Clip

- Drag a point to move it, or press `Escape` to take the last one back.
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

- In Select, `Shift`+click a side in the 3D view to come straight here with that side selected.
- The inspector lines up textures ([Paint with materials](materials.md#line-a-texture-up)) and makes [terrain](displacements.md).
- Switching to Face with blocks selected selects all their sides, except those hidden between touching blocks.
- `Ctrl`+click adds one side, or takes it out again.
- `Shift`+click selects the whole row from the last side you clicked to this one, across blocks that touch.
- Double click a side to select the ring of sides around the block, such as the four walls of a room.
  The ring crosses the edge nearest to your mouse.
  Where another block carries on across that edge, you get the row through all the blocks instead.
- `Ctrl+C` copies a side's look, and `Ctrl+V` puts it on the ones you selected; see [Paint with materials](materials.md#copy-the-look-of-a-face).
- Leaving the tool deselects the sides, except when you go to Extrude or Sculpt, which then only change those.

### What the right click menu holds

- **Objects:** copy, delete, materials, hollow, carve, boolean, merge, clip, brush type, generate zone, transform, UV, organize, curves, focus, hide, isolate and lock.
- **Faces** (Face tool): materials, copy and paste a face, UV commands, sweep and spin.
- **Corners** (Vertex tool): merge, bevel and delete come first.
- **Rows in the Scene tab** have their own menu; see [Keep a big map tidy](organizing.md#the-scene-panel).
- **Edit UVs in This View**, under **UV**, turns that view into the [UV editor](uv-editor.md).

Gray entries cannot run right now.
A right click while you size a bevel cancels it, and `Alt`+right click puts a material on a face.
