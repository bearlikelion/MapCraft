# Boolean groups

A boolean group cuts a hole with another block, and lets you move the hole afterwards.
Push a cylinder through a wall, and the wall gets a round window.
Move the cylinder, and the window moves with it.

## Make a hole

1. Build a wall.
2. Draw a block where the hole should be.
   Make it stick out on both sides of the wall.
3. With that block selected, press `Ctrl+Shift+B` (**Tools > Boolean > Subtract**).

That is your hole.
The cutting block now shows as an orange outline, and it is not in the game.

- **Move or resize the hole:** move or resize the orange block.
  Click inside the hole to select it.
- **Another hole in the same wall:** draw another block and press `Ctrl+Shift+B` again.
- **Color the inside of the hole:** put a material on the orange block.
- **Remove the hole:** delete the orange block.

## Make a doorway

1. Draw a block about 64 wide and 112 tall, standing on the floor and sticking out of the wall on both sides.
2. Press `Ctrl+Shift+B`.

Does the floor get cut too?
Raise the bottom of the orange block until it sits on top of the floor.

## Finish it

You can leave it like this: the game only gets the finished wall.
When you are sure you will not move the hole any more, click **Apply** in the inspector.
The wall becomes ordinary blocks, and a big map stays a little faster.

> [!TIP]
> **Carve** (`Ctrl+Shift+C`) makes the same cut right away, with nothing to move later.

## More detail

### Add and Subtract

Every block in the group either **adds** or **subtracts**.
Change it under **Boolean** in the inspector, after picking one block with `Alt+3`.

| Command | Key | Does |
|---|---|---|
| **Subtract** | `Ctrl+Shift+B` | The selected things cut everything they touch |
| **Add** | `Ctrl+Alt+B` | They add to the shape; new ones join the selected group, or the one they touch |
| **Release from Boolean** | none | Takes them out of the group |
| **Apply Boolean** | none | Turns the result into ordinary blocks |

They are under **Tools > Boolean** and in the right click menu.

- The result is everything that adds, minus everything that subtracts.
  The order does not matter.
- When you press Subtract, the block and everything it touches go into a new group named Boolean.
  If it touches a wall that is already in one, it joins that group.
- Blocks inside an entity, such as `func_detail`, are not cut.

### Groups inside

You can put a whole group in, and it stays live:

- A **mirror group** cuts or adds on both sides.
- A **linked copy**, a **surf ramp**, a **sweep**, a **spin** or an **array** cuts or adds with everything it builds.
- **Another boolean group** is worked out first.
  A hole with a bar through it: subtract the bar from the cutter.
- A **plain group** only keeps things together.
  Set it to **Subtract** and everything in it cuts.
  A block cannot add from inside a group that subtracts.

**A row of windows:** make one hole, then use the [Array dialog](brush-commands.md#the-array-dialog) with **Live** on.

### In the views

- Clicking the wall selects the block it came from.
  In Groups mode, a double click selects the group.
- In the Face tool, the inside of a hole picks the matching side of the cutting block.
  When that side comes from a mirrored half or a linked copy it may not work; pick it on the original.
- A hidden cutting block still cuts.

### Apply

- Groups inside become plain groups with their share of the pieces, and stop following anything.
- Entities stay where they are.
- If a group inside has linked copies elsewhere, make those copies real first.
- To apply only an inner boolean group, select that one.

### Limits

- There is only Add and Subtract, no Intersect.
- Cutters with many sides make many pieces, so do not give a cylinder more sides than it needs.
  One group stops at 4096 pieces.
- Entities, prefabs and paths neither add nor cut.
- Very many boolean groups can make a map feel slow; apply the ones you are done with.
- In maps from older versions, a group inside a boolean group did nothing; it now adds.

### In the game

The saved map and every export hold only the finished pieces.
MapCraft keeps the cutting blocks beside them in the `.mcmap`, so you can go on editing.
For importer authors: [the .mcmap format](../mcmap-format.md#boolean-groups).
