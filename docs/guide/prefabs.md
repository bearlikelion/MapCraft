# Reuse a piece

A **prefab** is a piece of a map in its own file.
Build a table once, and use it in every map.
Change the file later, and every table changes.

Do you need copies in **one** map only?
Then [linked copies](organizing.md#copies-that-follow-the-original) are easier.

## Save a piece

<a id="make-one"></a>

Save your map first, so MapCraft knows which folder it is in.

1. Select the piece.
2. Press `Ctrl+Shift+P`, and give the file a name.
3. The piece is now one single thing in your map, with the name of its file.

![A table with two stools, selected (1), Save Selection as Prefab (2), and table.mcmap in the Scene tab (3)](img/prefab-make.webp)

## Put it in a map

<a id="use-it-in-a-map"></a>

1. Choose **Tools > Prefab > Insert Prefab**, and pick the file.
2. Move, turn and copy it like anything else.

![Insert Prefab in the Tools menu (1), and two more tables in the room (2)](img/prefab-use.webp)

Any map can be a prefab, so you can put one map inside another.

## Change it

<a id="change-it-everywhere"></a>
<a id="change-just-one-of-them"></a>

Click one, and look in the inspector:

1. The folder button opens the file.
   Change it, save it, go back to your map and press `Ctrl+Alt+R`.
   Now every copy is up to date.
2. The broken chain button makes **only this one** a normal group, which you can change by hand.
3. **Overrides** lists the settings of the entities inside.
   What you change here is for this one only.

![The inspector of a prefab: open its file (1), make it local (2) and Overrides (3)](img/prefab-change.webp)

## More detail

- The keys are `Ctrl+Shift+P` (Save Selection as Prefab), `Ctrl+Alt+P` (Insert Prefab), `Ctrl+Shift+U` (Make Prefab Local) and `Ctrl+Alt+R` (Reload Prefabs).
- A new prefab lands where your mouse is.
- The curved arrow beside an override puts the file's own value back.
- Your map finds a prefab by where its file is, seen from the map's folder.
  So move or share the whole folder, not only the map.
- A prefab is centered on the grid point nearest to its middle.
- **Overrides** covers every setting except `origin`.
- Making a prefab local applies its overrides, does the same for prefabs inside it, turns its layers into groups, and makes its mirrored halves real.
- Prefabs can hold other prefabs, up to 16 deep.
  One that contains itself is refused, and the status bar says `<path> contains itself`.
- A red note in the inspector means the file cannot be loaded.

### In the game

- **Run** puts the contents of every prefab into what it sends to the game, so SurfsUp needs no prefab files.
  Your own map keeps them as prefabs.
- In your own Godot project, each prefab loads as a scene of its own, so the prefab files must be in the project too.
