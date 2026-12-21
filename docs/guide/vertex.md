# The Vertex tool

A **vertex** is a corner of a block.
With the Vertex tool you drag corners, edges and sides to give a block another shape: lean a wall, make a roof, or round off an edge.

## Move a corner

1. Select a block and press `V`.
2. Drag one of the yellow squares.

That is all there is to it.
In a flat view, one square often stands for several corners behind each other, and they all move together.

![A platform in the Vertex tool: corner handles in vertex mode, and edge handles in edge mode](img/tools-vertex.webp)

If the status bar says **Cannot move there**, the block would get a dent, and blocks cannot have dents.
Move another corner, or build the shape from two blocks.

## Pick corners, edges or sides

Press a number to choose what you work on:

| Key | You move | Shown as |
|---|---|---|
| `1` | Corners | Yellow squares |
| `2` | Edges | Light blue squares |
| `3` | Sides | Green dots |

- Click one to pick it, and it turns orange.
- Hold `Shift` or `Ctrl` and click to add more.
- Drag a box from an empty spot to pick all inside it.
- Drag any picked one to move them all.
- In the 3D view, hold `Shift` or `Alt` to move up and down.

The buttons for all this are on the top bar.

## Make a roof

A quick exercise that shows how it works:

1. Draw a box and press `V`.
2. In the Front view, drag the top left corner to the middle of the top.
3. Drag the top right corner to the same spot.

You now have a gable roof.

## Round off an edge

This is called a **bevel**.

1. Press `2` and click an edge.
2. Press `Ctrl+B`.
3. Move the mouse to set how wide it is, and scroll to make it rounder.
4. Click to keep it, or press `Escape`.

![A beveled block edge, with the Adjust Last Bevel window showing its width, one segment and profile 0.5](img/tools-bevel.webp)

The **Adjust Last Bevel** window lets you change your mind, until you edit the block again.

## Remove a corner

- `Delete` removes the corners you picked, and the block closes up around the rest.
- `M` melts the corners you picked into one.

> [!NOTE]
> In this tool, `Delete` never deletes the whole block.
> Use **Edit > Delete** for that.

## Close small gaps

When pieces should touch but do not quite, their corners are a tiny bit apart.

1. Select the blocks and press `V`.
2. Press `Alt+M` (**Merge by Distance**).

Corners within 1 unit of each other become one.
Change the distance beside the **By Distance** button.

## More detail

### Selecting

- In edge mode, double click an edge to pick its ring: the matching edges all the way around the block.
  On a box that is four edges; on a cylinder, all the side edges.
  **Select Edge Loop** in the right click menu does this for every picked edge.
- A ring stops at a side with more or fewer than four edges, and stays on one block.
- In the 3D view, a click takes the nearest corner, plus the same corner of other selected blocks.
- Hold `Shift` with a box to add, and `Ctrl` to take away.
- Switching between corners, edges and sides keeps what you picked, as far as it still fits.
- Click away from the handles to select blocks as usual.

### Moving

- With the mouse over a flat view, the arrow keys move the picked ones one grid step.
- Corners jump to the grid and to other corners.
  Edges and sides move in whole grid steps.
- Moving an edge or side into its neighbors, so corners would be lost, is refused.

### Deleting and merging

- In side mode, `Delete` removes the sides and lets the ones around them grow together.
  Deleting the sides of a bevel brings the sharp edge back.
- **Merge by Distance** works on the picked corners, or on all of them when none are picked, also between blocks.
- Anything that would leave a flat or open block is refused.

### Bevels

- In corner or side mode, `Ctrl+B` bevels the edges between the corners you picked.
- The width jumps to the grid while **Snap** is on.
- **Profile** sets the curve: 0.5 is round, 0.25 or less is flat, and near 1 is boxy.
- New sides take the material beside them, and the texture runs on around the curve.
- Edges on opposite sides of a face can meet in the middle, when the width is half the face.
- These are refused, and the status bar says why: a width larger than a side next to the edge, two bevels that would run into each other, and an edge that is not between two sides of the block.

### Origins

With corners of a brush entity picked, **Set Origin to Selected Corners** in the right click menu puts the entity's turning point in their middle, such as a door's hinge.
