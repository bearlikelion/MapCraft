# Brush commands

These commands change the blocks you have selected: cut them, join them, flip them or copy them many times.
Select something first, then find the command in the right click menu or the **Tools** menu.

## The ones you will use most

| I want to | Command | Key |
|---|---|---|
| Turn a block into a room | **Hollow** | `Ctrl+H` |
| Cut a hole with another block | **Boolean > Subtract** | `Ctrl+Shift+B` |
| Make a copy | **Duplicate** | `Ctrl+D` |
| Turn it a quarter | **Rotate 90° Clockwise** | `Ctrl+R` |
| Mirror it | **Flip X**, **Flip Y**, **Flip Z** | `Ctrl+L`, `Ctrl+I`, `Ctrl+Alt+L` |
| Put it on the floor | **Drop to Floor** | `End` |
| Bring it here from far away | **Move to Pointer** | `Shift+G` |
| Make a row, a ring or a stair | **Array** | `Ctrl+Shift+D` |

## Hollow

**Hollow** (`Ctrl+H`) turns a block into walls with an empty inside.
The walls are one grid step thick, so set the grid first: 16 is a good wall.

## Cut a hole

There are two ways.

**A hole you can still move** (best to start with): put a block where the hole goes, select it and press `Ctrl+Shift+B`.
See [Boolean groups](boolean-groups.md).

**A cut that is final:** select the cutting block and press `Ctrl+Shift+C` (**Carve**).
Everything it touches is cut, and you can delete the cutting block afterwards.

> [!TIP]
> For a plain rectangular doorway, building the wall from three blocks around the opening is often the cleanest.

## Join blocks

Select two or more and press `Ctrl+J` (**Merge Brushes**).
It only works when together they make one shape without dents, such as two boxes side by side.

## Move by exact numbers

Press `Ctrl+M` for the **Transform** window.

1. Pick **Move**, **Rotate** or **Scale**.
2. Type X, Y and Z.
3. Click **Apply**.

![The Transform dialog with Move, Rotate and Scale and the X, Y and Z fields](img/tools-transform.webp)

Move is in units, Rotate in degrees, and Scale in times: 2 is twice as big.

## The Array dialog

An **array** is many copies at an even distance.
Press `Ctrl+Shift+D`.

![The Array dialog with Copies, Offset, Turn and Pivot](img/tools-array.webp)

| To make | Set |
|---|---|
| A row of pillars | **Offset**: how far apart they are |
| A straight stair | **Offset**: the depth of a step, and its height in Z |
| A ring of eight pillars | 7 **Copies**, 45 in the Z field of **Turn**, and the **Pivot** in the middle of the ring |
| A spiral stair | Both |

**Copies** is how many you get besides the original, up to 256.

Tick **Live** if you may want to change it later.
The copies then follow the original, and selecting them shows the numbers in the inspector.
Click **Make real** there when you are done.
See [Paths, sweeps and spins](curves.md#array-at-even-steps).

## Make copies look different

A row of identical rocks looks fake.
Select them and choose **Tools > Transform > Randomize Transform**.

1. Set how much each may turn, tilt and grow.
2. Click **Randomize** (the dice).
   Click again for another try.

## More detail

### Every command

| Command | Key | Does |
|---|---|---|
| **Brush > Carve** | `Ctrl+Shift+C` | Cuts the selected blocks out of everything they touch |
| **Brush > Hollow** | `Ctrl+H` | Makes walls one grid step thick, in a group named Hollow |
| **Brush > Merge Brushes** | `Ctrl+J` | Joins blocks into one |
| **Brush > Merge Faces** | none | With two sides picked in the Face tool, makes a new block that fills the space between them |
| **Brush > Fix Z-Fighting** | none | Stops sides that lie on top of each other from flickering |
| **Brush > Collision to Brushes** | none | Turns a prop's invisible collision into blocks you can edit |
| **Boolean > Subtract** | `Ctrl+Shift+B` | Cuts a hole that stays live; see [Boolean groups](boolean-groups.md) |
| **Transform > Flip X**, **Flip Y**, **Flip Z** | `Ctrl+L`, `Ctrl+I`, `Ctrl+Alt+L` | Mirrors through the middle |
| **Transform > Rotate 90° Clockwise** | `Ctrl+R` | A quarter turn |
| **Transform > Rotate 90° Counter-Clockwise** | `Ctrl+Shift+R` | A quarter turn the other way |
| **Transform > Snap Selection to Grid** | `Ctrl+B` | Moves each thing onto the grid without changing its shape |
| **Transform > Drop to Floor** | `End` | Moves each thing down until it rests on something |
| **Transform > Move to Pointer** | `Shift+G` | Carries the selection under the mouse; click to put it down |
| **Transform > Transform** | `Ctrl+M` | Moves, turns or scales by numbers |
| **Transform > Array** | `Ctrl+Shift+D` | Makes even copies |
| **Transform > Randomize Transform** | none | Turns and scales each thing a little |

While **texture lock** is on, textures move along with the blocks; see [Materials](materials.md#texture-lock).

### Limits worth knowing

- **Carve** leaves hidden, locked, tagged off and out of cordon blocks alone.
- **Fix Z-Fighting** gives covered sides the game's no-draw material.
  Sides that only partly overlap cannot be fixed this way, since a hole would show; it picks them, so you can resize or carve their blocks.
- **Drop to Floor** falls through triggers, clips and other `tools/` blocks.
  Something sunk into its floor comes up onto it, and something with nothing below it stays put.
- **Snap Selection to Grid** puts the lowest corner on the grid, or the origin of an entity or prefab.
- **Move to Pointer** holds the selection by its middle in a flat view, and by its base in the 3D view.
  `Escape` or a right click leaves it where it was.

### Array

- **Offset** and **Turn** count from one copy to the next.
- **Turn** goes about X, then Y, then Z, through the **Pivot**.
- **Pivot at selection** and **Pivot at origin** fill in the pivot for you.
- Live copies sit in a group named Array beside the originals, and follow every change to them.

### Transform and Randomize

- **Rotate** in the Transform window turns about the middle of the selection, X first, then Y, then Z.
- **Randomize** turns each thing about its own middle.
  **Seed** gives the same result for the same number.
  While the window is open, changing a value redoes the last roll.
- Point entities such as props turn by their `angles` and stay where they stand.

### Collision to Brushes

This is for imported surf maps, where ramps are often models with invisible collision pieces.

- Each piece becomes a clip block in a group beside the prop, and the prop's own `collision` turns off.
- You can then close the seams between them with [Merge by Distance](vertex.md#close-small-gaps).
- The picture of the ramp does not follow the blocks, so only change them a little.
- Each block matches its piece to 1/32 of a unit, which is how exact Source is.
- It needs a model that lists its collision pieces, as those of an [imported BSP](importing-bsp.md) do.
  A prop with a piece no block can match keeps its own collision, and the status bar counts them.
