# Prefabs

A prefab is a piece of a map in its own file.
Build a start area once, and use it in every map.
Change the file later, and every map that uses it gets the change.

Use a prefab when you want something in **several maps**.
For copies inside **one map**, a [linked copy](organizing.md#copies-that-follow-the-original) is easier.

## Make one

1. Save your map first.
2. Select what the prefab should hold.
3. Press `Ctrl+Shift+P` (**Tools > Prefab > Save Selection as Prefab**) and give it a name.

What you selected is now one single object that comes from that file.

![The Tools menu with its Prefab submenu open and the four prefab commands highlighted: Save Selection as Prefab, Insert Prefab, Make Prefab Local and Reload Prefabs](img/prefabs-menu.webp)

## Use it in a map

Press `Ctrl+Alt+P` (**Tools > Prefab > Insert Prefab**) and pick the file.
It appears where your mouse was.
Move, turn and copy it like anything else.

Any map can be a prefab, so you can put one map inside another.

## Change it everywhere

1. Select one and click **Open prefab** (the folder icon) in the inspector.
2. Change it and save.
3. Go back to your map and press `Ctrl+Alt+R` (**Reload Prefabs**).

Every copy is now up to date.

![A prefab instance, start_area.mcmap, selected in the scene tree, with its path, origin, angles, Open prefab, Make local and Overrides in the inspector](img/prefabs-instance.webp)

## Change just one of them

**A small thing**, such as the name of a teleport:
select it and look at **Overrides** in the inspector.
It lists the settings of every entity in the prefab, and what you change there is for this one only.
The curved arrow undoes it.

![The Overrides section under zone_start; play_sfx is overridden, so it shows its curved arrow](img/prefabs-overrides.webp)

**Something bigger:** press `Ctrl+Shift+U` (**Make Prefab Local**).
It becomes a normal group you can edit, and no longer follows the file.

![After Make Prefab Local, the instance is a plain group named start_area.mcmap holding its info_player_start and zone_start](img/prefabs-local.webp)

## More detail

- Saving your map first lets the prefab be found relative to it, so you can move or share the whole folder.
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
