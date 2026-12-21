# Making things happen

A button opens a door.
Walking into a room turns on the light.
In mapping, this works with **outputs**: when something happens to one entity, it tells another one what to do.

> [!NOTE]
> This works in games whose entities have outputs, such as Counter-Strike: Source.
> SurfsUp's zones do their job without them, so you can skip this page if you only make SurfsUp maps.

## Think of it as a sentence

> When **this button** is **pressed**, tell **the door** to **open**.

Each part is a field:

| Part | Field | Example |
|---|---|---|
| When this happens | **Output name** | `OnPressed` |
| to this entity | **Target** | `my_door` |
| do this | **Input** | `Open` |

## Let a button open a door

1. Select the door and give it a name in the inspector, such as `my_door`.
2. Select the button.
3. In the **Outputs** section, click **Add output**.
4. Pick `OnPressed`, `my_door` and `Open`.
   The fields suggest what fits.

![The Outputs section with one output: Output name, Target, Input, Parameter, Delay and Once](img/entities-outputs.webp)

- **Delay** waits this many seconds first.
- **Once** does it only the first time.
- **Parameter** is an extra value some inputs need, such as a speed.

The trash can removes an output.

## See it as a picture

With many outputs it gets hard to follow who tells whom.
Click the **Logic Graph** tab beside **Viewport**.

Each box is an entity, and a line runs from it to whatever it controls:

- **Yellow**: an output.
- **Gray**: a setting that names another entity, such as a teleport and its destination.
- **Red**: goes nowhere, because no entity has that name.

Drag from the ring at the right of a box to another box to connect them.
Then pick the **Input** in the inspector.

## Who controls this?

Select an entity and look at its **Inputs** section.
It lists every entity that tells this one something, and the pointer at the end of a row takes you there.
An entity without a name has none, since nothing can find it.

## More detail

### The Logic Graph

- With something selected, it shows only what is linked to that.
  Click **Whole map** for everything.
- Click a box to select its entity, or a line to select its output.
  `Delete` removes the line you picked.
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
