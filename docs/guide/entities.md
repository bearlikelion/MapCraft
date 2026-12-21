# Entities and zones

Blocks give your map its shape.
**Entities** make it work: where the player appears, where the light comes from, where the timer starts and stops.

There are two kinds:

- **Point entities** sit at one spot: a spawn point, a light, a crate.
- **Brush entities** are an area or a thing made of blocks: a start zone, a door.

Your game decides which entities exist.
The names in this page are those of SurfsUp.

## Place a point entity

1. Open the **Entities** tab (`Ctrl+4`).
2. Click the one you want.
   Hover it to read what it does.
3. Click in the 3D view, on the floor where it should stand.

![A newly placed info_player_start selected on a room's floor in the 3D view, with its origin in the inspector](img/entities-place.webp#wide)

A diamond in the list means a point entity, and a cube means one made of blocks.

![The Entities tab listing SurfsUp's brush classes (zone_start, zone_finish, kill_box and more) and point classes (info_player_start, teleport_destination, prop_static and more)](img/entities-tab.webp)

**Every map needs one `info_player_start`.**
Without it, the game does not know where to put the player.

## Make a zone

A **zone** is an invisible area that does something when a player enters it.
The start and finish of a run are zones.

The quick way is to let MapCraft fit one to a platform:

1. Click `zone_start` in the **Entities** tab.
2. Select the platform the run starts on.
3. Choose **Tools > Organize > Zone from Selection**.

A see-through box now stands on the platform.
Do the same with `zone_finish` for the end of the run.

![Zone from Selection: zone_start (1) clicked in the Entities tab, and the new zone (3) standing on the start platform in the 3D view](img/entities-zone-from-selection.webp)

You can also draw a zone by hand: click its class in the Entities tab, then draw a block where you want it.

![A surf course in the 3D view with a green start zone, blue split zones and a red finish zone](img/entities-zones.webp)

### Which zone do I need?

| Class | What it does |
|---|---|
| `zone_start` | Starts the timer when the player leaves it |
| `zone_finish` | Stops the timer |
| `zone_split` | Records a time halfway |
| `kill_box` | Sends the player back; put one under everything they can fall off |
| `teleport_zone` | Moves the player to a `teleport_destination` |
| `zone_respawn` | Changes where the player comes back |
| `zone_booster` | Pushes the player |
| `zone_checkpoint`, `bhop_zone` | Lets players bunny hop here without losing their run |
| `zone_distance` | Long Jump: measures the jump from here to where the player lands |
| `zone_point_tp` | Moves the player to a point |

`starting_platform` and `finish_line` are ready made platforms with their zones included.
[Surf ramps and bhop](surf.md#zones) has tips on size and placing.

## Add light

**The sun and the sky:** place one `light_environment` anywhere.
It lights the whole map.
Change the sun's direction, the sky's colors and the fog in the inspector.

**A lamp:** place a `light` where the lamp hangs.
For a spotlight, use `light_spot`; it shines straight down until you turn it.

- **Range** is how far the light reaches.
- **Color and brightness** is its color, and how strong it is.

To see your light, point at the 3D view and press `Ctrl+Alt+4` for **Lit**.
MapCraft works out the shadows in the background while you build.
When you are happy, choose **Run > Bake Lighting** for a sharper version.

> [!TIP]
> A lamp outside in the sun does little.
> Lamps matter in rooms with a roof.

## Change an entity's settings

Select it, and its settings are in the **inspector** on the right.

![The inspector for a teleport_zone with numbered markers on the name, the class dropdown, Class help, Smart edit and the filter](img/entities-inspector.webp)

1. Its name.
   Give it one when something else has to find it, such as a teleport.
2. Its class.
   Pick another to turn it into something else.
3. The question mark explains what it is for.
4. **Smart edit**: friendly fields, or the raw settings.
5. Type here to find a setting.

Then change what you need:

- Hover a setting's name to read what it does.
- Drag a number to change it, or click it to type.
- An orange bar marks what you changed.
- The curved arrow puts the normal value back.

Lots of settings, and you only want to see yours?
Click the pencil (**Only Changed**).

With nothing selected, the inspector shows the settings of the whole map.

## Connect two things

Some entities point at another one by name.
A teleport is a good example:

1. Place a `teleport_destination` and type a name for it in the inspector, such as `stage2`.
2. Make a `teleport_zone`.
3. In its **Destination** field, pick `stage2`.

A line in the views shows that they belong together.

![A selected teleport_zone in the Top view with a line running to its teleport destination](img/entities-link-lines.webp)

If the field's name is orange, nothing in the map has that name.
Look for a typing mistake.

For buttons, doors and other things that react to each other, see [Making things happen](logic.md).

## Turn blocks into an entity

Did you draw something that should be a door, or something players can walk through?

1. Select the blocks.
2. Right click and open **Brush Type**.
3. Pick what they should be.

**World** in the same menu turns them back into plain blocks.

Two useful ones in SurfsUp:

- `func_detail`: small decoration, such as trim and pillars.
- `func_illusionary`: you see it, but walk right through it.

![The Type row in the inspector: World, detail and illusionary](img/entities-brush-type.webp)

## Find an entity

Press `Ctrl+F` and type part of a name or a setting.
Click a result to go to it.

![The Find tab below the views listing info_player_start, zone_start and the zone_split entities, with Select all and Replace in values](img/entities-find.webp#wide)

## Check your work

Press `Alt+P`.
MapCraft lists entities with a problem, such as a teleport to a name that does not exist.
**Fix** repairs the ones it can.

## More detail

You can skip the rest until you need it.

### Where a new entity lands

- In the 3D view it stands on the face you click, with its origin on the grid.
  A yellow box shows where.
  Over empty sky it floats a little in front of the camera.
- In a flat view it lands on the grid, at the depth of the last block you drew.
- It goes into the group or layer where [new objects go](organizing.md#where-new-objects-go).

### The Entities tab

- Clicking a class of blocks also picks the Block tool: every block you draw then becomes one of that class, until you choose another tool.
  Zones and triggers get no texture.
- The class you clicked last is also what **Zone from Selection** and **Tie to Entity** make.
- An empty tab means the map has no game; see [SDKs and plugins](sdks-and-plugins.md).

### The inspector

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
- In the Vertex tool, pick corners and choose **Set Origin to Selected Corners** in the right click menu, for a hinge.

### Zone from Selection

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

### What Check looks for

- A class your game does not have.
- A brush entity without blocks, which **Fix** removes.
- A point entity that holds blocks.
- A name that points nowhere, which **Fix** clears.

### Light

- The Entities tab describes every light setting, and [Lit preview](../lighting.md) lists which ones the Lit view reads.
- **Run > Automatic Light Bake** turns the background bake on and off.
- **Lightmap scale**, in the map's own settings (select nothing), is how fine the shadows are: 64 is soft, 16 is sharp and slower.
- **Bake Lighting** saves the light beside the map, and playing the map sends it along.
