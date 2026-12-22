# Buttons and doors

A button opens a door.
Walking into a room turns on the light.
You make this by letting one entity tell another what to do.

> [!NOTE]
> This works in games such as Counter-Strike: Source.
> SurfsUp's zones do their job without it, so skip this page if you only make SurfsUp maps.

## Let a button open a door

<a id="think-of-it-as-a-sentence"></a>

Say it as a sentence first: when **my button** is **pressed**, tell **my door** to **open**.

1. Click the door, and give it a name in the inspector, such as `my_door`.
2. Click the button.
3. Go to **Outputs** in the inspector, and click **Add output**.
   An **output** is what one entity tells another.
4. Pick `OnPressed`, `my_door` and `Open`.
   The fields suggest what fits.

![A wall with a door (1) and a button beside it (2), and the button's output: OnPressed, my_door, Open (4)](img/logic-output.webp)

- **Delay** waits this many seconds first.
- **Once** does it only the first time.
- The trash can removes it.

## See it as a picture

With many buttons and doors, it gets hard to follow who tells whom.

1. Click **Logic Graph**, beside **Viewport**.
2. Each box is an entity, and a line runs to whatever it controls.
3. Drag from the ring of one box to another box to connect them, then pick the **Input** in the inspector.

![The Logic Graph tab (1), with a line from the box my_button to the box my_door (2), and the ring to drag from (3)](img/logic-graph.webp)

A **red** line goes nowhere, because no entity has that name.

## Who controls this?

Your door opens, and you do not know why?
Click it, and look at **Inputs** in the inspector.
It lists everything that tells this door something, and the pointer at the end of a row takes you there.

## More detail

### The Logic Graph

- A yellow line is an output, and a gray one is a setting that names another entity, such as a teleport and its destination.
- With something selected, it shows only what is linked to that.
  Click **Whole map** for everything.
- Click a box to select its entity, or a line to select its output.
  `Delete` removes the line you selected.
- Drag from the dot on an output's row to add another output of the same kind.
  Zoom in if you do not see the dots.
- Connecting to an entity without a name gives it one.
- Drag boxes to move them, and **Arrange** puts them back in columns.
  Their places are not saved with the map.
- Drag with the middle or right button to slide, scroll to zoom, and press `F` to see it all.
- It shows at most 400 entities, and says so when there are more.
- You can also open it from **View > Panels > Logic Graph**.

### When the sections show

**Outputs** shows when the entity's class has outputs in your game, or when it already has one.
**Inputs** shows when the class has inputs, or when another entity's output points at this one.
