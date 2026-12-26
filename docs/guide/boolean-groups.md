# Cut doors and windows

Put a block where the hole should be, press one key, and there is a door.
You can still move the hole afterwards, because MapCraft remembers the block that made it.

## Make a doorway

<a id="make-a-hole"></a>

1. Build a wall.
2. Draw a block where the door goes, and make it stick out on both sides of the wall.
   64 wide and 112 tall is a good door.
3. Press `Ctrl+Shift+B` with that block selected.

![A blue block standing through a brick wall (2), and the doorway it leaves after Subtract (3)](img/boolean-door.webp)

The block is now an orange outline.
It is not in the game, only the hole is.

Did the floor get a hole too?
Raise the bottom of the orange block until it stands on the floor.

## Change the hole

Click inside the hole to select the orange block, and then:

- **Move the door:** drag it.
- **Make it wider:** drag its white squares.
- **Color the inside of the opening:** give it a [material](materials.md).
- **Close the hole again:** press `Delete`.

A round window works the same way: use a **Cylinder** instead of a box.

## Make a row of windows

1. Cut one window, and keep its orange block selected.
2. Press `Ctrl+Shift+D`, pick a **Direction**, and set how many **Copies** you want and the **Gap** between them.
3. Tick **Live**, then click **Make copies**.

![The Array window with 3 copies along X, 80 apart and Live ticked (2 and 3), and a wall with four windows](img/boolean-windows.webp)

Move the first window now, and the others follow.

## When you are done

<a id="finish-it"></a>

You can leave it like this: the game only gets the finished wall.

Sure that you will not move the hole any more?
Click **Boolean** in the **Scene** tab on the left, and then **Apply** in the inspector.
The wall becomes ordinary blocks, and a big map stays a little faster.

## More detail

### Add and Subtract

Every block in the group either **adds** or **subtracts**.
Change it under **Boolean** in the inspector, after selecting one block with `Alt+3`.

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

You can put a whole group in, and still change it afterwards:

- A **mirror group** cuts or adds on both sides.
- A **linked copy**, a **surf ramp**, a **sweep**, a **spin** or an **array** cuts or adds with everything it builds.
- **Another boolean group** is worked out first.
  A hole with a bar through it: subtract the bar from the cutter.
- A **plain group** only keeps things together.
  Set it to **Subtract** and everything in it cuts.
  A block cannot add from inside a group that subtracts.

### In the views

- Clicking the wall selects the block it came from.
  A double click selects the whole group.
- In the Face tool, clicking the inside of a hole selects the matching side of the cutting block.
  When that side comes from a mirrored half or a linked copy it may not work; select it on the original.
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
