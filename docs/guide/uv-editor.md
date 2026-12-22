# Place a texture exactly

A sign that has to sit in the middle, a door that has to fit its frame: this is where you do that.
The **UV editor** shows the side you selected laid flat on its picture, and you drag it to the right spot.

(**UV** only means "where on the picture": U is across and V is down.)

## Open it

1. Press `Shift+F` and click a side.
2. Look at the top of the inspector: there is the side, on its picture.
3. Want it bigger?
   Click the name of a flat view, such as **Front**, and choose **UV Editor**.

![A side of a crate selected (1), the UV editor in the inspector (2), and UV Editor in the Front view's menu (3)](img/uv-open.webp)

To get the flat view back, click the name again and choose **Front**.

## Place a texture

1. Drag the shape to slide the picture.
2. Drag a corner to make the picture bigger or smaller.
   Hold `Shift` to keep its shape.
3. Drag the round handle to turn it.

![The UV editor filling a view: the side of a crate (1), its corners (2) and the round handle above it (3)](img/uv-place.webp)

The 3D view changes while you drag.
Changed your mind?
Press `Escape` before you let go.

Hold `Ctrl` to move in whole steps, and press `F` to see everything you selected.

## Wrap a texture around a curve

<a id="wrap-a-texture-around-a-shape"></a>

On a curved wall or ramp, the picture can look stretched, or break at every piece.
**Unwrap** makes it run on evenly.

1. Select the curved wall.
2. Right click it, and choose **UV > Unwrap**.

![A curved wall whose square tiles are uneven, and the same wall after Unwrap, where every tile is the same size](img/uv-unwrap.webp)

A shape that goes all the way around keeps one seam, where the ends meet.

## More detail

### The other commands

They are in the right click menu too, under **UV**.

- **Project from View** lays one picture over everything, the way you look at it in the 3D view.
- **Cube Projection** lines each side up with the world.
- **Reset** starts over, as on a new block.
- The orange square is one copy of the texture; outside it, the picture repeats.

### Mouse and keys

| Do this | To |
|---|---|
| Click a side | Select only that one; `Ctrl` or `Shift` adds or removes it |
| Drag a box from an empty spot | Select the sides whose middle is inside; `Ctrl` or `Shift` adds them |
| Drag an edge square | Scale one way |
| Arrow keys | Move one step; `Shift` moves one pixel |
| Double click, or the target button | See all the sides you selected |

What you select here is selected in the 3D view too.
Each drag is one undo step.

### Blender keys

With the mouse over a UV editor, press `G` to move, `R` to turn or `S` to scale.
The texture follows the mouse until you click.

- `X` or `Y` keeps to one direction.
- `Ctrl` moves in whole pixels, turns in steps of 15 degrees and scales in tenths.
- `Escape` or a right click puts it back.

These keys only work over a UV editor; elsewhere `R` is still the Rotate tool.

### What the colors mean

- Sides that share an edge and a material have the same color.
  Such a set is called an **island**.
- The side you selected last has a white outline.
- The orange box around the sides has the handles.

### Zoom

The inspector's UV editor and each view's keep their own zoom.
Selecting other sides in the 3D view shows them all again; selecting inside the UV editor leaves the zoom alone.
