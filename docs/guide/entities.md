# Zones and teleports

<a id="place-where-players-start"></a>
<a id="place-a-point-entity"></a>

In the [tutorial](../tutorial/README.md#7-place-the-player) you placed a player start and made your first zones.
Everything on this page goes in the same way: click its name in the **Entities** tab (`Ctrl+4`), and then click or draw in a view.

The names on this page are SurfsUp's.
Other games have their own.

<a id="add-light"></a>
<a id="light"></a>

For a sun, lamps and spotlights, see [Light your map](lighting.md).

## Time a run from start to finish

<a id="make-a-zone"></a>

In a surf or bhop map, players race the clock, so the map needs a start and a finish.

1. Right click the first platform, and choose **Generate Zone > Start**.
   The timer starts when a player leaves it.
2. Do the same on the last platform with **Finish**.
   The timer stops there.
3. Set the zone's **Height** in the inspector to 256, so nobody jumps over it.

![Generate Zone open in the right click menu of a many sided platform, with Start (1) and Finish (2) in its list, and the zone it makes, which follows the platform's corners, with Height under Zone Shape in the inspector (3)](img/ent-generate-zone.webp)

### Which zone do I need?

- **`kill_box`** sends the player back.
  Put one under everything they can fall off.
- **`zone_split`** records a time halfway.
- **`teleport_zone`** moves the player somewhere else.
- **`zone_booster`** pushes the player.
- **`bhop_zone`** lets players bunny hop here without losing their run.
- **`zone_distance`** measures a long jump, as in the tutorial.

Point at a name in the list to read what the others do.

## Send players somewhere with a teleport

<a id="connect-two-things"></a>

A teleport is two entities, and the first one finds the second by its **name**.

1. Place a `teleport_destination` where players should come out, and type a name for it, such as `jump_start`.
2. Click `teleport_zone` in the **Entities** tab, and draw a box where players should go in.
3. Pick that name in the zone's **Destination**.

![A teleport_destination named jump_start (1), a teleport_zone under two platforms with a line to it (2), and jump_start in its Destination field (3)](img/ent-link.webp)

A line in the views shows that they belong together.
Is the word **Destination** orange?
Then nothing in the map has that name: look for a typing mistake.

For buttons and doors, see [Buttons and doors](logic.md).

## Change an entity's settings

Click an entity, and its settings are in the **inspector** on the right.

1. Its name, for when something else has to find it.
2. What kind of entity it is, called its **class**.
   Pick another to turn it into something else.
3. The question mark explains what it is for.
4. **Smart edit** switches between easy fields and the raw settings.
5. Type here to find a setting.

![The inspector of a teleport zone: its name (1), its class (2), help (3), Smart edit (4) and the filter (5)](img/ent-settings.webp)

- Point at a setting's name to read what it does.
- An orange bar marks what you changed, and the curved arrow puts the normal value back.
- With nothing selected, you see the settings of the whole map, such as its title and game mode.

## Let players walk through a block

<a id="turn-blocks-into-an-entity"></a>

For a curtain, a bush or a hologram:

1. Click the block.
2. Click **illusionary** under **Type** in the inspector.

![A crate selected in a room (1), and World, detail and illusionary under Type in the inspector (2)](img/ent-type.webp)

- **detail** is for small decoration, such as trim and pillars.
- **World** makes it a plain block again.

## Find something

<a id="find-an-entity"></a>

1. Press `Ctrl+F`.
2. Type part of a name or a setting.
3. Click a result to go there.

![The Find tab searched for start (2), with the entities it found below (3)](img/ent-find.webp)

## More detail

### Where a new entity lands

- In the 3D view it stands on the face you click, with its origin on the grid.
  A yellow box shows where.
  Over empty sky it floats a little in front of the camera.
- In a flat view it lands on the grid, at the depth of the last block you drew.
- It goes into the group or layer where [new objects go](organizing.md#where-new-objects-go).

### The Entities tab

- A diamond is an entity that sits at one spot, and a cube is one made of blocks.
- `starting_platform` and `finish_line` are ready made platforms with their zones included.
- `zone_respawn` changes where the player comes back, `zone_checkpoint` works like `bhop_zone`, and `zone_point_tp` moves the player to a point.
- [Surf ramps and bhop](surf.md#zones) has tips on the size and place of zones.
- Clicking a class that is made of blocks also switches to the Block tool: every block you draw then becomes one of that class, until you choose another tool.
  Zones and triggers get no texture.
- The class you clicked last is also what **Zone from Selection** and **Tie to Entity** make.
- An empty tab means the map has no game; see [Add another game](sdks-and-plugins.md).

### The inspector

- Drag a number to change it, or click it to type.
- The pencil, **Only Changed**, hides every setting you did not touch.
- **Fold All** (the double arrow) folds every section.
  Click a section's bar to fold just that one; MapCraft remembers it.
- With three sections or more, a row of their names lets you jump to one.
- Three or more settings of one kind sit in a group of their own.
  Its bar says how many you changed, such as **3 of 7 changed**.
- A dimmed name means the setting still has its normal value.
- Settings your game does not know are in italics, with a trash can to remove them.
- To add one, type its name in **new key** and click the plus.
- `Ctrl+Alt+E` switches **Smart edit**.
  With it off you can rename the raw keys.
- **Origin** is where it stands and **Angles** how it is turned.
  Hold `Shift` while you drag a number to go slowly.
- Right click a row of three numbers for **Copy Value** and **Paste Value**.

### Math in number fields

1. Click a number, and type a sum such as `512*8+64`.
2. Press `Enter`, and the field has the result.

![A ramp's Length or radius with 512*8+64 typed in (1), and the same field after Enter, with 4160 (2)](img/ent-math.webp)

This works in every number field, with `+`, `-`, `*`, `/` and parentheses.

### Several at once

Select several of the same class, and what you change goes to all of them.
A field that differs reads **mixed**.
Changing one number of a position, or one tick box, leaves the rest of each entity alone.

### Tie to Entity

- **Tools > Organize > Tie to Entity** (`Ctrl+T`) puts the selected blocks in one new entity of the class you last clicked in the Entities tab (`func_detail` if you clicked none).
  Blocks that are already in an entity are left alone.
- **Tools > Organize > Move to World** (`Ctrl+Shift+W`) takes them out again.
- **Brush Type** does the same and also takes blocks out of the entity they were in.
- The **Type** row in the inspector has the most common ones as buttons.
- Blocks tied to a trigger lose their texture and get the game's trigger material on export.

### Turning point of a brush entity

A door turns around its **origin**, shown as a small cross.

- Drag the round handle in a flat view to move it; the blocks stay put.
- **Tools > Organize > Center Origins** puts it in the middle.
- In the Vertex tool, select corners and choose **Set Origin to Selected Corners** in the right click menu, for a hinge.

### Generate Zone

- It works in every view and on a brush's row in the Scene tab.
- When the brush you click is one of several selected ones, you get one zone entity that covers them all.
- The zone has the corners of the brush's top, so it fits round platforms and slopes too.
- **Height** counts from the highest point under the zone, and is at least 2 meters (78.74 units).
- **Grow sides** moves every side out, and a number below 0 pulls them in.
- To move one corner by hand, use the [Vertex tool](vertex.md).

### Zone from Selection

**Tools > Organize > Zone from Selection** puts a zone on the platform you selected.

- The zone covers the platform and is 256 units tall.
- While no zone class is picked, MapCraft asks you to pick one.

### Lines between entities

Select an entity to see lines to everything it names, by its settings or its outputs.
For a class your game does not define, the keys `target`, `parentname`, `respawn` and `landmark` count.

### Find and replace

- `key=value` finds entities whose `key` contains `value`.
- **Select all** selects every result.
- **Replace in values** changes the found text in settings and outputs, in the whole map or only **In selection**.
  It does not work with a `key=value` search.

### What Alt+P looks for

<a id="what-check-looks-for"></a>

**Tools > Check for Problems** (`Alt+P`) lists these in the **Issues** tab:

- A class your game does not have.
- A brush entity without blocks, which **Fix** removes.
- A point entity that holds blocks.
- A name that points nowhere, which **Fix** clears.
