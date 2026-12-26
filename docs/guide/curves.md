# Roads, pipes and arches

Blocks have straight sides, so how do you build a winding road or an arch?
You draw a line, and MapCraft builds many small blocks along it.

## Draw a path

A path is only a guide line.
Players do not see it.

1. Press `P`.
2. In the Top view, press the mouse button where you want a point, and drag a little to make a smooth bend.
   Do that for every point.
3. Press `Enter` when you are done.

![The Path tool (1) and four points of a winding path in the Top view (2)](img/curves-path.webp)

To change it later, press `Q`, click it, and drag its points.

## Build a road along it

<a id="sweep-build-along-a-path"></a>

First draw a thin block across the start of the path, as wide and as high as your road.

1. Press `Shift+F`.
2. Click the side of the block that faces along the path.
3. Press `Ctrl+Alt+S`.

![The Face tool (1), a thin block at the start of a path (2), and the winding road after Sweep Along Path (3)](img/curves-sweep.webp)

This is called a **sweep**.
Draw a round block instead, and you get a pipe.
Move a point of the path, and the road moves with it.

## Change the road

Click **Sweep** in the **Scene** tab on the left, and look in the inspector:

1. **Segments** makes the bends smoother.
2. **Twist** rolls the road over, as in a roller coaster.
3. **End scale** makes the far end narrower or wider.

![The inspector of a sweep, with Segments (1), Twist (2) and End scale (3)](img/curves-road-settings.webp)

## Build an arch or a ring

<a id="spin-build-around-a-point"></a>

1. Draw one foot of the arch, press `Shift+F`, and click its top.
2. In the Top view, point halfway between this foot and where the other one should come, and press `Ctrl+Alt+N`.
3. In the inspector, set **Angle** to 180, and **Axis** to X or Y.

![The top of a small block selected (1), the point to spin around in the Top view (2), and the arch, with its Angle and Axis in the inspector (3)](img/curves-spin.webp)

This is called a **spin**.
For a ring or a round tower, click a **side** of the block in step 1, and set **Angle** to 360 and **Axis** to Z.

## Put lamp posts along a road

<a id="array-copies-along-a-path"></a>

1. Click the lamp post.
2. Hold `Ctrl` and click the path.
3. Press `Ctrl+Alt+D`.

![A lamp post (1) and a path (2) selected, and below them eight lamp posts along the path after Array Along Path (3)](img/curves-array.webp)

**Count** in the inspector sets how many you get.
Do they lean over on a slope?
Set **Turn** to **Yaw only**.

## Make copies in a row or a ring

<a id="array-at-even-steps"></a>

You do not need a path for that: see [Make stairs or a row of pillars](brush-commands.md#the-array-dialog).

## Edit the blocks yourself

<a id="make-it-final"></a>

MapCraft rebuilds the road whenever you change it, so work you do on its blocks by hand is lost.
Are you happy with the shape?
Click **Sweep** in the **Scene** tab, and then **Make real** in the inspector.
The road becomes plain blocks.
From then on it no longer follows the path.

## More detail

### Paths

- Click a point without dragging for a sharp corner.
- With the Path tool, click the line to add a point there, and `Ctrl+click` a point to remove it.
- [Surf ramps](surf.md#draw-your-own-ramp) can follow a path too.
- Click the first point, which is green, to close the path into a loop.
- With the path selected, drag a round handle to bend the line, or hold `Alt` and drag a square point to turn a corner into a bend.
- In a flat view, points lie at the depth of the last block you drew.
  In the 3D view they go on what you click.
- `Escape` goes back to Select, and `Ctrl+Z` takes back the last point.
- Hold `Alt` and drag a round handle to move only that side of the bend, for a sharp turn.
- In the 3D view, hold `Shift` to move points up and down.
- Drag the line itself in a flat view to move the whole path.
- The inspector shows its length, and **Closed** makes it a loop.
- A selected path is red, and others are pink.

### Sweeps

- For a road with curbs, build the slice from three blocks and select the side of each.
- It follows the selected path, or the newest one.
- The side you select must have no dents, so build an L or a U from several blocks.
- **Segments** counts per bend; a straight part always takes one.
- On a closed path, **Twist** rounds to whole turns.
- The road stays upright, even through a loop, and its pieces meet without gaps.
- Textures come from the block you started with and run on around every bend.
- The block you started with stays; hide it or put it on a layer that is left out of exports if you do not want it.

### Spins

- **Steps** makes a spin rounder, and **Pivot** is the point it turns around.
- The axis goes through the point under the mouse, or else the middle of the selection.
- It stands upright for a standing side, and lies flat for a side lying flat, so a floor tile swings up into an arch.

### Even arrays

| Setting | Does |
|---|---|
| **Copies** | How many besides the original, up to 256 |
| **Offset** | How far each is from the one before it |
| **Turn** | How far each is turned from the one before it, about X, then Y, then Z |
| **Pivot** | The point they turn around |

- Moving the original moves the whole array.
  Moving only the array lasts until it rebuilds.
- To move, turn or flip both, select both.
- An array of something that builds itself, such as a sweep or a mirror group, copies what it builds.
- An array of a cutting block in a [boolean group](boolean-groups.md) cuts too.

### When you change something later

<a id="live-results"></a>

- Changing a setting, the path or the original rebuilds everything, in the same undo step.
- Moving a path takes its sweeps and arrays along.
- Deleting the path or the original leaves the result as it is.
- You cannot drag anything into the group, and copying it gives a plain group.
- A sweep or spin makes at most 4096 blocks.
- Games get ordinary blocks.
  For importer authors: [the .mcmap format](../mcmap-format.md#paths-and-curve-groups).
