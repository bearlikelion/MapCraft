# Keep a big map tidy

A small map is easy to find your way in.
A big one has thousands of blocks.
Two habits help most: **group** what belongs together, and **hide** what is in the way.

## Group things

<a id="groups"></a>

A table is five blocks.
Put them in a group, and you move them as one table.

1. Select all the parts.
   Hold `Ctrl` and click to add more.
2. Press `Ctrl+G`.
3. Press `F2` and type a name.
   The group is in the **Scene** tab on the left.

![A table made of five blocks (1), Group (2), and the group named Table in the Scene tab (3)](img/org-group.webp)

`Ctrl+U` takes a group apart again.

> [!WARNING]
> Do not take apart a surf ramp or a [mirror group](mirror-groups.md) without need.
> A ramp loses its settings, and a mirror group loses its other half.

## Click the whole group, or one part

<a id="choose-what-a-click-selects"></a>

1. Click one block of the table to select only that block.
   **Double click** it to select the whole group.
2. Press `Alt+3`, and a click selects one single block, even inside a ramp or a door.
   `Alt+1` goes back.

![The whole table selected (1), and only its top selected, with the three buttons for this on the top bar (2)](img/org-click.webp)

Is something else in front?
Click the same spot again, and you get the thing behind it.

## Hide things that are in the way

1. Click something.
2. Press `I` to hide **everything else**, or `H` to hide only **this**.
3. Press `U` to bring everything back.

![A table selected in a room (1), and only the table left after Isolate (2)](img/org-hide.webp)

Hiding is only for you.
Hidden things are still in the game.

Do you keep clicking something by accident?
Lock it with `Ctrl+Alt+K`: you still see it, but clicks go through it.
`Ctrl+Alt+Shift+K` unlocks everything.

## Find something in the list

<a id="the-scene-panel"></a>
<a id="search"></a>

The **Scene** tab (`Ctrl+1`) lists everything in your map.

1. Click a row to select that thing, and double click to go there.
2. Click the eye to hide it.
3. Type here to search.
   `brick` finds every block with bricks on it.

![The Scene tab: a row (1), its eye (2) and the search box (3)](img/org-scene.webp)

Drag a row onto a group to put it inside.

## See only props, lights or one kind of entity

1. Click the funnel next to the search box.
2. Pick what you want to see, such as **Props** or `zone_split`.
   Pick more to see them together.
3. Pick **Show Everything** to get the whole list back.

![The funnel (1), zone_split picked in its menu (2) and Show Everything (3), beside the list with only the two splits left](img/org-filter.webp)

This changes only the list: everything stays visible in the views.

## Split a map into layers

<a id="layers"></a>
<a id="where-new-objects-go"></a>

Layers are for the big parts of a map, such as "course", "decoration" and "lights".

1. Click the **+** above the list.
2. Type a name, and drag rows onto it.
3. Click its eye to hide the whole layer.

![The plus at the top of the Scene tab (1), a layer named Decoration (2) and its eye (3)](img/org-layer.webp)

One name in the list is **orange**: new things go there.
Right click another layer and choose **New objects go here** to change that.

## Copies that change together

<a id="copies-that-follow-the-original"></a>

You have ten identical tables, and want to change them all.
With **linked copies**, you change only one.

1. Select the group.
2. Press `Alt+D` instead of `Ctrl+D`, and move the copy away.
3. Change the first one.
   The copies change too.

![A table (1) and its linked copy (2), and both with a blue top after changing only the first one (3)](img/org-linked.webp)

To reach one block inside the group, press `Alt+3` first.
Should one copy be different?
Click it, and click **Make real** in the inspector.

For copies in **other maps**, use a [prefab](prefabs.md).

## Undo something from a while ago

<a id="undo-one-thing-from-a-while-ago"></a>

1. Open the **History** tab (`Ctrl+8`).
2. Click the first arrow in a row to undo only that.

![The History tab (1), with the undo arrow in front of Delete (2)](img/org-history.webp)

To undo the last change to one wall, click the wall and press `Ctrl+Alt+Z`.

## Work on several maps

<a id="several-maps-at-once"></a>
<a id="the-maps-panel"></a>
<a id="copy-and-paste-between-maps"></a>

- Every map you open gets its own tab above the views.
  `Ctrl+Tab` goes to the next one.
- The **Maps** tab (`Ctrl+9`) lists the maps in your folders.
  Click one to open it.
- To copy something to another map, press `Ctrl+C`, click the other tab, and press `Ctrl+V`.
  `Ctrl+Shift+V` puts it at exactly the same place.

## More detail

### Selecting

- The three buttons on the top bar set what a click selects:
  - **Groups** (`Alt+1`), the normal one: one part, and a double click its whole group.
  - **Objects** (`Alt+2`): a whole entity, such as a door made of three blocks, but never a group.
  - **Solids** (`Alt+3`): always one single block.
- `Ctrl`+click adds or removes; `Shift`+click does too in a flat view.
- `Ctrl+A` selects everything, except what is hidden, locked, or outside a [cordon](#cordons).
  `Ctrl+Shift+A` selects nothing.
- Would you rather get the whole group with one click?
  Turn on **A click selects the whole group, a double click one brush** in **Edit > Preferences**.

### Groups and linked copies

- A new group sits where the first thing you selected was.
- Pressing `Alt+D` on several things groups them first.
- Copies can be moved, turned, flipped and scaled on their own.
- Moving the original group itself moves only the original.
- **Edit here** turns the selected copy into the original, so you can change it right where it stands.
  All the others then follow that one.
- The pointer icon selects the original from a copy, or all copies from an original.
- If you delete the original, its copies show nothing, and `Alt+P` reports them.
- The saved map holds every copy in full, so games need not know about links.

### More about the Scene tab

<a id="more-about-the-scene-panel"></a>

- Right click a row for copy, paste, duplicate and delete, and a brush for [Generate Zone](entities.md#make-a-zone).
- `Ctrl+Shift+F` jumps to the search box from anywhere, `Enter` goes to the next match, and `Escape` brings the whole list back.
- The funnel is orange while it hides rows.
  Pick as many kinds as you like; the search box then looks only through those.
- `Shift`+click selects a range of rows, and `Ctrl+Shift`+click adds one.
- **Paste** in the right click menu puts things inside that row, or beside it when it cannot hold them.
- Drop on the middle of a row to go inside it, and near its edge to go before or after it.
  `Escape` cancels.
- The eye of a selected row works on all selected ones.
- A block's row shows its main material, and an entity with a name shows as `name (class)`.
- A brush entity only takes blocks, layers stay at the top, and a surf ramp takes nothing, since it builds its own contents.
- While you search, press `Down` to use your keys in the views again and keep the list as it is.

### Layers and new objects

- `Ctrl+Shift+N` makes a layer.
- **Leave out of exports** in the inspector keeps a layer out of the game, for sketches and measuring blocks.
- Layers cannot be inside each other.
- Everything you import lands in a layer of its own.
- The pin in the inspector's header also sets where new things go; click it again for the world.

### Hiding and locking

- Both are saved with the map and can be undone.
- Locking a layer or group locks everything in it.
- You can still place things on locked blocks, and `Alt`+click still picks up their material.

### Maps and tabs

- `Ctrl+W` closes a map, and asks first if it is not saved.
- **Add Folder…** in the **Maps** tab adds a folder that is not in the list.
- Each tab has its own selection, cameras and undo steps; a `*` means not saved.
- Middle click a tab to close it, and right click for **Close Others** and **Show in Folder**.
- The **Maps** tab finds the project around each map you opened lately.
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

![The Tags tab (2), the name field and Tag selection (3), and a tag called start on one thing, with the auto tags below it](img/organizing-tags.webp)

**Auto tags** below them are made for you from your game's entity classes, such as all timer zones.
They are not saved in the map.
**Show All** (`U`) does not bring back what a tag hides; click the eye of that tag.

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
