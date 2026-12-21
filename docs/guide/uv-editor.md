# The UV editor

The UV editor shows the sides you picked laid out flat on top of their texture.
Drag them around on the picture, and you see right away what ends up on the wall.
Use it when a sign, a door or a pattern has to sit in exactly the right place.

(**UV** is just a name for "where on the picture".
U is across and V is down.)

## Open it

1. Press `Shift+F` for the Face tool.
2. Click a side.

It is at the top of the inspector on the right.

**Want it bigger?**
Click the name of any view, such as **Front**, and choose **UV Editor**.
Choose **Front** there again to go back.

![A view's header menu open on UV Editor](img/materials-uv-menu.webp)

## Place a texture

- **Drag the shape** to slide the texture.
- **Drag a corner square** to make it bigger or smaller.
  Hold `Shift` to keep its shape.
- **Drag the round handle** above to turn it.
- **Hold `Ctrl`** to move in whole steps.

Changed your mind halfway?
Press `Escape` before you let go.

![The UV editor in the Top view's place, showing a ramp's faces laid out over the metal grate texture](img/materials-uv-editor.webp)

Scroll to zoom, hold the right button to slide the picture, and press `F` to see all the sides you picked.

The orange square is one copy of the texture.
Outside it, the picture repeats.

## Wrap a texture around a shape

On a curved ramp, the texture often breaks at every piece.
**Unwrap** makes it run on without seams.

1. Select the ramp.
2. Right click it and choose **UV > Unwrap**.

![The UV editor's right click menu: Unwrap, Project from View, Cube Projection, Reset and Fit UV View](img/materials-unwrap.webp)

| Command | Does |
|---|---|
| **Unwrap** (`U`) | Runs the texture on across every shared edge |
| **Project from View** | Lays one picture over everything, the way you look at it in the 3D view |
| **Cube Projection** | Lines each side up with the world |
| **Reset** | Starts over, as on a new block |

A closed shape such as a box always keeps one seam, where the ends meet.

## More detail

### Mouse and keys

| Do this | To |
|---|---|
| Click a side | Pick only that one; `Ctrl` or `Shift` adds or removes it |
| Drag a box from an empty spot | Pick the sides whose middle is inside; `Ctrl` or `Shift` adds them |
| Drag an edge square | Scale one way |
| Arrow keys | Move one step; `Shift` moves one dot |
| Double click, or the target button | See all the sides you picked |

What you pick here is picked in the 3D view too.
Each drag is one undo step.

### Blender keys

With the mouse over a UV editor, press `G` to move, `R` to turn or `S` to scale.
The texture follows the mouse until you click.

- `X` or `Y` keeps to one direction.
- `Ctrl` moves in whole dots, turns in steps of 15 degrees and scales in tenths.
- `Escape` or a right click puts it back.

These keys only work over a UV editor; elsewhere `R` is still the Rotate tool.

### What the colors mean

- Sides that share an edge and a material have the same color.
  Such a set is called an **island**.
- The side you picked last has a white outline.
- The orange box around the sides has the handles.

### Zoom

The inspector's UV editor and each view's keep their own zoom.
Picking other sides in the 3D view shows them all again; picking inside the UV editor leaves the zoom alone.
