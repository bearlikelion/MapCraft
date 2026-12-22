# Build half, get both

Many maps are the same on both sides: an arena for two teams, or a street with houses on either side.
Build one half, and MapCraft builds the other.

## Mirror your half

<a id="mirror-groups"></a>
<a id="make-one"></a>

1. Build one half, up to the middle, and select all of it.
2. Press `Ctrl+Shift+M`.

![Half of a room, selected (1), and the whole room after Make Mirror Group (2)](img/mirror-make.webp)

Both halves are now one **mirror group**.

## Keep building

1. Add or change something on your own half.
2. The same thing appears on the other side.

![A blue block added on the left half (1), and its copy on the right half (2)](img/mirror-edit.webp)

That is why you can mirror early, and work out the details later.

## Move the middle

<a id="move-the-middle-line"></a>

Is the copy in the wrong place?
Double click any part of the mirror group to select all of it, and look in the inspector:

1. **Axis** is the direction: **X** for left and right, **Y** for front and back, **Z** for up and down.
2. **Plane at** is where the middle is.
   Drag the number, and watch the other half move.
3. **Make real** turns the other half into plain blocks.

![The Mirror section of the inspector: Axis (1), Plane at (2) and Make real (3)](img/mirror-settings.webp)

## Build one corner, get four

An arena with four equal corners takes only a quarter of the work.

1. Build one corner, select it, and press `Ctrl+Shift+M`.
2. Both corners are still selected, so press `Ctrl+Shift+M` again.
3. In the inspector, set **Axis** to **Y**.

![One corner of an arena, mirrored once (1) and mirrored again (2), Axis set to Y (3), and the finished arena with four corners](img/mirror-four.webp)

## Make the halves different

Do you want a door on one side only?

1. Finish everything that is the same on both sides.
2. Double click any part of it, and click **Make real** in the inspector.
3. Change one side.

From then on, the other half no longer follows.

> [!WARNING]
> Do not use **Ungroup** for this.
> It throws the other half away.

## More detail

- **Tools > Organize > Make Mirror Group** does the same as `Ctrl+Shift+M`.
- Clicking the mirrored half selects the piece it was copied from.
- **Carry textures** mirrors the textures too; turned off, they line up as on your half.
  It starts the same as [texture lock](materials.md#texture-lock).
- The middle starts at the edge of your half that is nearest to 0 on the grid, or at 0 when your half crosses it.
- If you select one group, that group becomes the mirror group; otherwise your selection goes into a new group named Mirror.
- Moving the group moves the middle with it.
- A block that touches the middle meets its copy with no gap.
  One that crosses it adds only the part that is missing.
- Entities turn to face the way a reflection would.
  One that stands exactly on the middle is not doubled.
- Prefabs are turned, not flipped.
- `Alt+P` checks the mirrored half too, and shows its problems on your half.
- The saved map holds both halves, so games need not know about mirrors.
  For importer authors: [the .mcmap format](../mcmap-format.md#mirror-groups).
