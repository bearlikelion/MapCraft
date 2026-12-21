# Paths, sweeps and spins

Blocks have straight sides, so how do you build a winding road, a pipe or an arch?
You draw a line, and MapCraft builds many small blocks along it.

| I want | Use |
|---|---|
| A road, a rail, a pipe | [Sweep](#sweep-build-along-a-path) |
| An arch, a ring, a round tower | [Spin](#spin-build-around-a-point) |
| Lamp posts along a road | [Array along a path](#array-copies-along-a-path) |
| A row or ring without a path | [Array at even steps](#array-at-even-steps) |

All of them stay live: bend the path, and the road bends too.

## Draw a path

A path is just a line.
It does not show up in the game.

1. Press `P`.
2. Click in the Top view to add points.
   Hold and drag instead of clicking to make a smooth bend.
3. Press `Enter` when you are done, or click the first point to close it into a loop.

![A Bezier path in the Top view: a smooth point with its two handles (2), and the green first point, which closes the loop (3)](img/curves-path.webp)

To change it later, select it and:

- drag a **square** to move that point;
- drag a **dot** to bend the line there;
- hold `Alt` and drag a square to turn a corner into a bend.

## Sweep: build along a path

1. Draw a block at the start of the path, in the shape of a slice of your road.
2. Press `Shift+F` and click the side that looks along the path.
3. Press `Ctrl+Alt+S` (**Tools > Curves > Sweep Along Path**).

![A flat block at the start of a path, with its side face picked in the Face tool (2)](img/curves-sweep-pick.webp)

MapCraft drags that side along the path and fills in the road.

![The sweep: a curved deck following the S-shaped path in the 3D and Top views, with Segments, Twist and End scale in the inspector](img/curves-sweep.webp#wide)

| Setting | Does |
|---|---|
| **Segments** | More makes smoother bends |
| **Twist** | Rolls the road along the way |
| **End scale** | Makes it thinner or wider toward the end |

For a road with curbs, build the slice from three blocks and pick the side of each.

## Spin: build around a point

1. Draw a block and pick one side of it with the Face tool.
2. In the Top view, point at the middle of the circle you want.
3. Press `Ctrl+Alt+N` (**Tools > Curves > Spin**).

![A standing face spun a full turn about an upright axis into a round platform, with Angle, Steps, Axis and Pivot in the inspector](img/curves-spin.webp#wide)

| Setting | Does |
|---|---|
| **Angle** | How far around; 360 is a full ring, 180 an arch |
| **Steps** | More makes it rounder |
| **Axis** | Z for a ring lying flat, X or Y for an arch |
| **Pivot** | The middle of the circle |

## Array: copies along a path

1. Select what you want to copy, such as a lamp post.
2. Hold `Ctrl` and click the path.
3. Press `Ctrl+Alt+D` (**Tools > Curves > Array Along Path**).

![Eight copies of a block placed along a path, with Count, Spacing and Turn in the inspector](img/curves-array.webp#wide)

| Setting | Does |
|---|---|
| **Count** | How many, spread evenly |
| **Spacing** | Or: how far apart; 0 uses Count |
| **Turn** | **Follow** leans with the path; **Yaw only** keeps them upright |

## Array at even steps

For a row, a ring or a stair without a path, press `Ctrl+Shift+D` and tick **Live**.
See [the Array dialog](brush-commands.md#the-array-dialog).

## Make it final

While it is live, MapCraft rebuilds the blocks, so changes you make to them by hand are lost.
Click **Make real** in the inspector when you want to edit them yourself.
It then no longer follows the path.

## More detail

### Paths

- In a flat view, points lie at the depth of the last block you drew.
  In the 3D view they go on what you click.
- `Escape` goes back to Select, and `Ctrl+Z` takes back the last point.
- Drag a dot with `Alt` to move only that side, for a sharp bend.
- In the 3D view, hold `Shift` to move points up and down.
- Drag the line itself in a flat view to move the whole path.
- The inspector shows its length, and **Closed** makes it a loop.
- A selected path is red, and others are pink.

### Sweeps

- It follows the selected path, or the newest one.
- The side you pick must have no dents, so build an L or a U from several blocks.
- **Segments** counts per bend; a straight part always takes one.
- On a closed path, **Twist** rounds to whole turns.
- The road stays upright, even through a loop, and its pieces meet without gaps.
- Textures come from the block you started with and run on around every bend.
- The block you started with stays; hide it or put it on a layer that is left out of exports if you do not want it.

### Spins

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
- An array of something live, such as a sweep or a mirror group, copies what it builds.
- An array of a cutting block in a [boolean group](boolean-groups.md) cuts too.

### Live results

- Changing a setting, the path or the original rebuilds everything, in the same undo step.
- Moving a path takes its sweeps and arrays along.
- Deleting the path or the original leaves the result as it is.
- You cannot drag anything into the group, and copying it gives a plain group.
- A sweep or spin makes at most 4096 blocks.
- Games get ordinary blocks.
  For importer authors: [the .mcmap format](../mcmap-format.md#paths-and-curve-groups).
