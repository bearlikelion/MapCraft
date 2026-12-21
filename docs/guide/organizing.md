# Organizing

A small map is easy to find your way in.
A big one has thousands of blocks.
This page shows you how to keep them together, find them, and get them out of your way.

Start with two habits:

- **Group what belongs together** (`Ctrl+G`).
- **Hide what is in the way** (`H`).

## Groups

A group ties things together, so you can move them as one.

1. Select the things, such as all the parts of a table.
2. Press `Ctrl+G`.
3. Press `F2` and give it a name.

`Ctrl+U` takes the group apart again.

![The scene tree with a new group in the Course layer, and the inspector showing its name in the header](img/organizing-group.webp)

> [!WARNING]
> Taking a surf ramp apart keeps its blocks but loses its settings.
> Taking a [mirror group](mirror-groups.md) apart loses the mirrored half.

### Choose what a click selects

Clicking a table can mean "the table" or "this one leg".
Three buttons on the top bar decide:

| Button | Key | A click selects |
|---|---|---|
| **Groups** | `Alt+1` | The part you click; **double click** for its whole group |
| **Objects** | `Alt+2` | The entity or block, never the group |
| **Solids** | `Alt+3` | One single block |

![Two copies of the scene tree side by side: in Groups mode a double click selects the whole Ramp 3 group, in Solids mode a click selects one brush inside it](img/organizing-modes.webp "Left: Groups selects the whole ramp. Right: Solids selects one brush.")

Cannot click something because another thing is in front?
Click the same spot again, and again, to go deeper.

## Hide things that are in the way

| Key | Does |
|---|---|
| `H` | Hides what you selected |
| `I` | Hides everything else |
| `U` | Shows everything again |

![Ramp 3 isolated: the 3D view shows only that ramp and the scene tree shows closed eyes on the hidden objects](img/organizing-isolate.webp)

Hiding is only for you: hidden things still go to the game.

**Do you keep clicking something by accident?**
Lock it with `Ctrl+Alt+K`.
You still see it, but clicks go past it.
`Ctrl+Alt+Shift+K` unlocks everything.

## The Scene panel

The **Scene** tab (`Ctrl+1`) at the top left lists everything in your map, like folders and files.

- Click a row to select it.
- Double click it to go there.
- Click the **eye** to hide or show it.
- Press `F2` to rename it.
- Drag a row into a group or layer to move it there.
- Right click it for copy, paste, duplicate and delete.

![Dragging Ramp 1 onto the Hazards layer: an orange outline around Hazards shows it will land inside](img/organizing-drag.webp)

### Search

Type in the **Search** box above the list, or press `Ctrl+Shift+F` from anywhere.
It looks at names, entity classes and materials, so `brick` finds every block with bricks.

- `Enter` goes to the first match, and again to the next.
- `Escape` brings the whole list back.

## Layers

Layers split a map into big parts, such as "course", "decoration" and "lights".
You can hide or lock a whole part with one click.

1. Click the **+** above the list (`Ctrl+Shift+N`).
2. Type a name.
3. Build: new things now go into this layer.

![A new layer, Layer 4, selected in the scene tree, with its name in the inspector's header and the Leave out of exports switch below](img/organizing-layer.webp)

**Leave out of exports** keeps a layer out of the game.
Use it for sketches and measuring blocks.

### Where new objects go

One layer or group has an **orange** name: that is where new things land.
To change it, right click another one and choose **New objects go here**.

![Right clicking the Gameplay layer in the scene tree opens a menu that starts with New objects go here](img/organizing-new-objects.webp)

## Several maps at once

Every map you open gets its own tab above the views.

- `Ctrl+Tab` goes to the next one.
- `Ctrl+W` closes one, and asks first if it is not saved.
- The **+** starts a new map.

### The Maps panel

The **Maps** tab (`Ctrl+9`), at the lower left, lists the maps in your project's folders.
Click one to open it.

Is your folder not there?
Click **Add Folder…**.

### Copy and paste between maps

1. Select something and press `Ctrl+C`.
2. Click the other map's tab.
3. Press `Ctrl+V`.

This works for anything: blocks, entities, whole groups and layers.
`Ctrl+Shift+V` puts it at exactly the same place as in the first map.

## Copies that follow the original

You have ten identical pillars and want to change them all.
With **linked copies** you change one, and the rest follow.

1. Select the group.
2. Press `Alt+D` instead of `Ctrl+D`.
3. Move the copy where you want it.

Now edit inside the original (switch to **Solids** with `Alt+3` to reach its blocks), and every copy changes too.

![The scene tree with Ramp 2 (linked copy) selected, and the inspector's Linked copy section with the Select original icon, Edit here and Make real](img/organizing-linked.webp)

Need one to be different?
Select it and click **Make real** in the inspector.

To reuse something in other maps, make it a [prefab](prefabs.md).

## Undo one thing from a while ago

`Ctrl+Z` goes back step by step.
But maybe you want to undo a change to one wall, and keep everything you did since.

1. Select the wall.
2. Press `Ctrl+Alt+Z`.

Only the wall goes back.

The **History** tab (`Ctrl+8`) lists your last edits.
The first arrow on a row undoes just that edit, and the second brings it back.

## More detail

You can skip the rest until you need it.

### Selecting

- `Ctrl`+click adds or removes; `Shift`+click does too in a flat view.
- `Ctrl+A` selects everything you can click, and `Ctrl+Shift+A` nothing.
  Hidden, locked, tagged off and out of cordon things are left out.
- **Preferences > Selection** can swap the two in Groups mode, so a click takes the group and a double click the part.

### Groups and linked copies

- A new group sits where the first thing you selected was.
- Pressing `Alt+D` on several things groups them first.
- Copies can be moved, turned, flipped and scaled on their own.
- Moving the original group itself moves only the original.
- **Edit here** makes the selected copy the original.
- The pointer icon selects the original from a copy, or all copies from an original.
- If you delete the original, its copies show nothing, and **Check** reports them.
- The saved map holds every copy in full, so games need not know about links.

### The Scene panel

- `Shift`+click selects a range of rows, and `Ctrl+Shift`+click adds one.
- **Paste** in the right click menu puts things inside that row, or beside it when it cannot hold them.
- Drop on the middle of a row to go inside it, and near its edge to go before or after it.
  `Escape` cancels.
- The eye of a selected row works on all selected ones.
- A block's row shows its main material, and an entity with a name shows as `name (class)`.
- A brush entity only takes blocks, layers stay at the top, and a surf ramp takes nothing, since it builds its own contents.
- While you search, press `Down` to use your keys in the views again and keep the list as it is.

### Layers and new objects

- Layers cannot be inside each other.
- Everything you import lands in a layer of its own.
- The pin in the inspector's header also sets where new things go; click it again for the world.

### Hiding and locking

- Both are saved with the map and can be undone.
- Locking a layer or group locks everything in it.
- You can still place things on locked blocks, and `Alt`+click still picks their material.

### Maps and tabs

- Each tab has its own selection, cameras and undo steps; a `*` means not saved.
- Middle click a tab to close it, and right click for **Close Others** and **Show in Folder**.
- The Maps panel finds the project around each map you opened lately.
  Right click a map there for **Place as Prefab**, and use the round arrows to look for new files.
- When you paste, names, settings, outputs and tags come along.
  Linked copies stay linked only when their original is copied too.
- If the other map's game lacks a material, MapCraft lists it.
- Copying works between two MapCraft windows as well.

### Tags

Tags are labels you can put on anything, wherever it is, like Hammer's visgroups.
One thing can have several.

1. Select the things.
2. Open the **Tags** tab (`Ctrl+2`).
3. Type a name and click **Tag selection**.

Each tag has an eye to hide it all, a pointer to select it all, buttons to add or take out the selection, and a trash can.
Deleting a tag keeps the things.

![The Tags tab with a Start tag on one object, and the Zones auto tags Timing and Hazards below it](img/organizing-tags.webp)

**Auto tags** below them are made for you from your game's entity classes, such as all timer zones.
They are not saved in the map.
**Show All** leaves tags alone, since each has its own eye.

### Cordons

A **cordon** is a box that hides everything outside it, so you can work on one corner of a huge map.

1. Select that part.
2. Click **New cordon around selection**, at the bottom of the **Tags** tab.

![A cordon around Ramp 3: the 3D view shows only the ramp inside a blue box, with Cordon 1 listed in the Tags tab](img/organizing-cordon.webp)

The tick box turns it on and off, and **Fit to the selection** moves it.

> [!WARNING]
> With a cordon on, the game also gets only what is inside it.
> Turn it off before you play the whole map.

### Undo in the selection and History

- Press `Ctrl+Alt+Z` again to go further back, and `Ctrl+Alt+Shift+Z` or `Ctrl+Alt+Y` to come forward.
- Selecting a group covers everything in it.
- An edit that changed several things goes back only for the selected ones.
  An edit that made, deleted or grouped things goes back whole.
- MapCraft will not undo an edit when a later one changed the same thing.
  The status bar names that one: undo it first.
- In the History tab, undone edits are crossed out.
  Undoing one there is an edit itself, so `Ctrl+Z` takes it back.
- **History steps** in **Edit > Preferences** sets how many it lists; it starts at 50.
