# Reshape a block

A block does not have to stay a box.
With the Vertex tool you drag its corners, and with the Edge tool its edges, to lean a wall, make a roof or round something off.
A **vertex** is a corner.

## Move a corner

1. Press `V` with a block selected.
2. Drag one of the yellow squares.

![A crate in the Vertex tool, with a yellow square on every corner](img/tools-vertex.webp)

In a flat view, one square often stands for several corners behind each other.
They all move together.

Does the bar at the bottom say **Cannot move there**?
Then the block would get a dent, and blocks cannot have dents.
Build that shape from two blocks.

## Make a roof

1. Put a box on top of your house, and press `V`.
2. In the Front view, drag the top left corner to the middle of the top.
3. Drag the top right corner to the same spot.

![The box on a small brick house seen from the front, with its two top corners marked (2 and 3), and the finished roof in 3D](img/vertex-roof.webp)

## Move an edge or a side

<a id="pick-corners-edges-or-sides"></a>

Moving a whole edge at once keeps things straight, for example to slant one side of a platform.

1. Press `Shift+E` with a block selected.
2. Drag a light blue square to move that edge.

![A crate in the Edge tool, with a light blue square on every edge](img/tools-edge.webp)

- Press `3` for whole sides, shown as green dots, and `V` for corners again.
- Double click a square to select the matching edges all the way around the block.
- Hold `Shift` and click to select more than one.
- In the 3D view, hold `Alt` while you drag to go up and down.

## Round off an edge

Sharp edges look hard.
A **bevel** makes them round.

1. Press `Shift+E`, and click the square of an edge.
2. Press `Ctrl+B`, and move the mouse until it is wide enough.
   Scroll to make it rounder, and click to keep it.
3. Not right yet?
   Change its numbers in the **Adjust Last Bevel** window.

![An edge selected on a stone block (1), and the same edge rounded, with the Adjust Last Bevel window (3)](img/vertex-bevel.webp)

## Remove a corner

Click a corner and press `Delete`.
The block closes up around the rest.

In this tool, `Delete` never deletes the whole block.
Use **Edit > Delete** for that.

## Close small gaps

Do two pieces almost touch, but not quite?

1. Select both and press `V`.
2. Press `Alt+M`.

Corners that are less than 1 unit apart become one.

## More detail

### Selecting

- Drag a box from an empty spot to select everything inside it, and drag any selected one to move them all.
- A selected corner, edge or side turns orange.
- Double clicking an edge selects its ring: four edges on a box, all the side edges on a cylinder.
  **Select Edge Loop** in the right click menu does this for every selected edge.
- A ring stops at a side with more or fewer than four edges, and stays on one block.
- In the 3D view, a click takes the nearest corner, plus the same corner of other selected blocks.
- Hold `Shift` with a box to add, and `Ctrl` to take away.
- Switching between corners, edges and sides keeps what you selected, as far as it still fits.
- Click away from the handles to select blocks as usual.

### Moving

- With the mouse over a flat view, the arrow keys move the selected ones one grid step.
- Corners jump to the grid and to other corners.
  Edges and sides move in whole grid steps.
- Moving an edge or side into its neighbors, so corners would be lost, is refused.

### Deleting and merging

- `M` melts the corners you selected into one.
- **Merge by Distance** (`Alt+M`) has its distance beside the **By Distance** button on the top bar.
- In side mode, `Delete` removes the sides and lets the ones around them grow together.
  Deleting the sides of a bevel brings the sharp edge back.
- **Merge by Distance** works on the selected corners, or on all of them when none are selected, also between blocks.
- Anything that would leave a flat or open block is refused.

### Bevels

- In corner or side mode, `Ctrl+B` bevels the edges between the corners you selected.
- The width jumps to the grid while **Snap** is on.
- **Profile** sets the curve: 0.5 is round, 0.25 or less is flat, and near 1 is boxy.
- New sides take the material beside them, and the texture runs on around the curve.
- Edges on opposite sides of a face can meet in the middle, when the width is half the face.
- These are refused, and the status bar says why: a width larger than a side next to the edge, two bevels that would run into each other, and an edge that is not between two sides of the block.

### Origins

With corners of a brush entity selected, **Set Origin to Selected Corners** in the right click menu puts the entity's turning point in their middle, such as a door's hinge.
