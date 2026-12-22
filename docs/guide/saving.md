# Get back lost work

MapCraft keeps copies for you, so a crash or a mistake rarely costs much.

## Is my map saved?

<a id="save"></a>

1. Look at the map's tab.
   A star means there is something you have not saved.

![A star on the tab of a map with unsaved changes (1)](img/save-star.webp)

`Ctrl+S` saves it, and `Ctrl+Shift+S` saves a copy under another name.

## I made a mistake

- `Ctrl+Z` takes back the last thing you did, and you can press it many times.
- `Ctrl+Shift+Z` brings it back.
- **File > Revert** throws away everything since your last save.
  It asks first.

## MapCraft closed before I saved

Start it again.
It asks **Recover unsaved work?**
Click **Open**, look at your map, and save it.

This works because MapCraft keeps a hidden copy, made every 5 minutes while you work.

## I want yesterday's version

Every time you save, the old file goes into a folder named `backups`, beside your map.

1. Press `Ctrl+O` and open that folder.
2. For a map named `level`, open `level.1.mcmap` for the version before your last save, or `level.2.mcmap` for the one before that.

MapCraft keeps three.
For more, open **Edit > Preferences** (`Ctrl+Comma`) and raise **Keep backups**.

## Open an older map

<a id="open"></a>

Press `Ctrl+O`, or drag a `.mcmap` file onto the window.
**File > Open Recent** has your last maps.

Keep all your maps in one folder.
The **Maps** tab (`Ctrl+9`) then lists them, and you open one with a click.

## More detail

### Autosave

- In **Recover unsaved work?**, **Not now** keeps the copy for later, and **Delete autosaves** throws it away.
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
| A picture | Starts a new material; see [Use your own pictures](own-materials.md) |

A file MapCraft cannot read changes nothing, and the status bar says so.

### Reload Assets

Changed a texture, a model, a prefab or the game's entity list in another program?
Press `F5` (**File > Reload Assets**) and MapCraft reads them again.
Your map, selection and undo steps stay as they are.
