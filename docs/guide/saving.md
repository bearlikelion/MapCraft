# Saving and backups

Press `Ctrl+S` to save, and do it often.
MapCraft also keeps copies for you, so a crash or a mistake rarely costs much.

## Save

- `Ctrl+S` saves the map.
  The first time, it asks where to put it.
- `Ctrl+Shift+S` (**File > Save As**) saves a copy under another name.

A `*` in the window title and on the map's tab means there are changes you have not saved.

> [!TIP]
> Make a folder for each project and keep its maps together.
> The [Maps panel](organizing.md#the-maps-panel) then lists them all.

## Open

- `Ctrl+O` opens a map, and **File > Open Recent** lists the last ones.
- You can also drag a `.mcmap` file onto the MapCraft window.
- Every map opens in its own tab, so you can have several open; see [Organizing](organizing.md#several-maps-at-once).

## I made a mistake

`Ctrl+Z` takes back the last thing you did, and `Ctrl+Shift+Z` brings it back.
You can press it many times.

To throw away everything since your last save, choose **File > Revert**.
It asks first.

## MapCraft closed before I saved

Start MapCraft again.
It asks **Recover unsaved work?**

- **Open** brings your work back.
  Save it after you have looked at it.
- **Not now** keeps it for later.
- **Delete autosaves** throws it away.

This works because MapCraft saves a hidden copy every 5 minutes while you have unsaved changes.

## I want yesterday's version

Every time you save, MapCraft first copies the old file into a `backups` folder beside your map.
Open one like any other map:

- `level.1.mcmap` is the version before your last save.
- `level.2.mcmap` is the one before that.

It keeps 3 of them.
To keep more, change **Keep backups** in **Edit > Preferences** (`Ctrl+Comma`).

## More detail

### Autosave

- **Autosave every** in **Edit > Preferences** sets the minutes between autosaves; 0 turns them off.
- Autosaves wait until you finish a drag, so they never catch half a move.
- Saving the map, or quitting normally, deletes its autosave.
- They live in the `autosave` folder of MapCraft's data folder: `~/.local/share/mapcraft/autosave` on Linux, `%LOCALAPPDATA%\mapcraft\autosave` on Windows.
- Each map has its own, named for the map and its folder, so two maps called `level.mcmap` in different projects do not mix.
- Each open MapCraft window keeps its own too, so a second window never deletes the first one's.

### Backups

- **Keep backups** at 0 turns them off.
- Saving a map that has not changed makes no new backup.
- The `backups` folder holds a `.gdignore` file, so Godot does not import the copies.

### Dropping files on the window

While you drag a file over the window, it dims and says what will happen.

| File | What happens |
|---|---|
| `.mcmap` | Opens the map |
| A map from another program, such as a Quake `.map` or a Hammer `.vmf` | Comes into the open map as a new layer, as **File > Import** does |
| `.glb` or `.gltf` | Comes in as a prop or as brushes; see [Blender and glTF](gltf.md) |
| A picture | Starts a new material; see [Your own materials](own-materials.md) |

A file MapCraft cannot read changes nothing, and the status bar says so.

### Reload Assets

Changed a texture, a model, a prefab or the game's entity list in another program?
Press `F5` (**File > Reload Assets**) and MapCraft reads them again.
Your map, selection and undo steps stay as they are.
