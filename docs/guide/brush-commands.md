# Shape and copy blocks

Turn one block into a room, a step into a staircase, or a crate into a whole row.
Select something first, then press the key, or find the command in the right click menu.

## Make a room

<a id="hollow"></a>

**Hollow** takes the inside out of a block and leaves the walls, the floor and the ceiling.

1. Set the grid to how thick the walls should be.
   16 is a good wall.
2. Draw a block as big as the room, and keep it selected.
3. Press `Ctrl+H`.

![A solid brick block (2), and the same block after Hollow with its ceiling hidden (3)](img/brush-hollow.webp)

To look inside, as in the picture, click the ceiling and press `H`.
`U` brings it back.
Next, [cut a door](boolean-groups.md).

## Make a row of the same thing

<a id="the-array-dialog"></a>
<a id="tile-a-block"></a>

Beams on a wall, pillars, windows, fence posts: build the first one, and **Array** makes the rest at an even distance.

1. Select the first one, and press `Ctrl+Shift+D`.
2. Pick a **Direction**, and set how many **Copies** you want.
3. Set the **Gap**: the empty space between one and the next.
   Outlines show where the copies will go.
4. Click **Make copies**.

![The Array window over a wall with one beam: the copies and the direction (2), the gap (3), Make copies (4), and yellow outlines where the copies will go](img/brush-tile.webp)

## Make stairs or a ring

Stairs go two ways at once, so they use the **Offset** instead of a direction.

1. Select the first step, and press `Ctrl+Shift+D`.
2. Set how many **Copies** you want.
3. Open **Offset, turn and pivot**, and set the **Offset**: how far each one moves from the one before.
   For stairs, that is the depth of a step in X or Y and its height in Z.
4. Click **Make copies**.

![The Array window set to 7 copies, 32 along X and 16 up (2 and 3), and the stairs it makes (4)](img/brush-array.webp)

For **a ring of eight**, set 7 copies, 45 in the Z field of **Turn**, and the **Pivot** in the middle of the ring.

Tick **Live** if you may want to change the numbers later.
The copies then also change when you change the original.

## Copy, flip and turn

<a id="the-ones-you-will-use-most"></a>

For the other side of a jump, copy the first side and flip it.

1. Press `Ctrl+D`.
   The copy lies exactly on top of the original.
2. Drag the copy away.
3. Press `Ctrl+L` to flip it left to right.

![A ramp, and its flipped copy selected beside it in the 3D view and the Top view](img/brush-copy.webp)

- `Ctrl+I` flips front to back.
- `Ctrl+R` gives it a quarter turn.
- `End` drops it to the floor.
- `Shift+G` brings it under your mouse from far away.

Is your whole map the same on both sides?
[Build half and get both](mirror-groups.md).

## Make copies look different

A row of identical crates looks fake.

1. Select them, and choose **Tools > Transform > Randomize Transform**.
2. Set how much each one may turn, tilt and grow.
3. Click **Randomize**, and click again for another try.

![The Randomize Transform window (2 and 3), and a row of crates that all stand a little differently](img/brush-randomize.webp)

## Move by exact numbers

1. Press `Ctrl+M`.
2. Pick **Move**, **Rotate** or **Scale**, and type the numbers.
   Move counts in units, Rotate in degrees, and a Scale of 2 is twice as big.
3. Click **Apply**.

![The Transform window with Move picked and 64 in the Z field (2), and the Apply button (3)](img/brush-numbers.webp)

## Join blocks

Two boxes side by side can become one.
Select them and press `Ctrl+J`.

It only works when together they make one shape without dents.

## Cut a hole

- **A hole you can still move** is best to start with: see [Cut doors and windows](boolean-groups.md).
- **A cut that is final:** select the cutting block and press `Ctrl+Shift+C` (**Carve**).
  Everything it touches is cut, and you can delete the cutting block afterwards.

## More detail

### Every command

| Command | Key | Does |
|---|---|---|
| **Brush > Carve** | `Ctrl+Shift+C` | Cuts the selected blocks out of everything they touch |
| **Brush > Hollow** | `Ctrl+H` | Makes walls one grid step thick, in a group named Hollow |
| **Brush > Merge Brushes** | `Ctrl+J` | Joins blocks into one |
| **Brush > Merge Faces** | none | With two sides selected in the Face tool, makes a new block that fills the space between them |
| **Brush > Fix Z-Fighting** | none | Stops sides that lie on top of each other from flickering |
| **Brush > Collision to Brushes** | none | Turns a prop's invisible collision into blocks you can edit |
| **Boolean > Subtract** | `Ctrl+Shift+B` | Cuts a hole you can still move; see [Cut doors and windows](boolean-groups.md) |
| **Transform > Flip X**, **Flip Y**, **Flip Z** | `Ctrl+L`, `Ctrl+I`, `Ctrl+Alt+L` | Mirrors through the middle |
| **Transform > Rotate 90° Clockwise** | `Ctrl+R` | A quarter turn |
| **Transform > Rotate 90° Counter-Clockwise** | `Ctrl+Shift+R` | A quarter turn the other way |
| **Transform > Snap Selection to Grid** | `Ctrl+B` | Moves each thing onto the grid without changing its shape |
| **Transform > Drop to Floor** | `End` | Moves each thing down until it rests on something |
| **Transform > Move to Pointer** | `Shift+G` | Carries the selection under the mouse; click to put it down |
| **Transform > Transform** | `Ctrl+M` | Moves, turns or scales by numbers |
| **Transform > Array** | `Ctrl+Shift+D` | Makes even copies |
| **Transform > Randomize Transform** | none | Turns and scales each thing a little |

While **texture lock** is on, textures move along with the blocks; see [Paint with materials](materials.md#texture-lock).

### Limits worth knowing

- **Carve** leaves a block alone when it is hidden, locked, or outside a [cordon](organizing.md#cordons).
- **Fix Z-Fighting** gives covered sides the game's no-draw material.
  Sides that only partly overlap cannot be fixed this way, since a hole would show; it selects them, so you can resize or carve their blocks.
- **Drop to Floor** falls through triggers, clips and other `tools/` blocks.
  Something sunk into its floor comes up onto it, and something with nothing below it stays put.
- **Snap Selection to Grid** puts the lowest corner on the grid, or the origin of an entity or prefab.
- **Move to Pointer** holds the selection by its middle in a flat view, and by its base in the 3D view.
  `Escape` or a right click leaves it where it was.

### Array

- **Copies** counts the ones besides the original, up to 256.
- Drag a number to change it, or click it to type one.
- For a spiral stair, set both **Offset** and **Turn**.
- With **Live** on, the copies follow the original, and selecting them shows the numbers in the inspector.
  Click **Make real** there when you are done; see [Roads, pipes and arches](curves.md#array-at-even-steps).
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
