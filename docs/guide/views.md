# Getting around

This page shows you how to look at your map: the four views, the 3D camera and the grid.
Spend five minutes here and everything else gets easier.

> [!TIP]
> Open a sample map to practice on: **File > SDK Manager**, then **Test** next to your game.

## The four views

MapCraft shows the same map four times:

- **3D** is a camera you fly through the map.
- **Top** looks straight down, like a floor plan.
- **Front** and **Side** look at the map from two sides.

Use the 3D view to see what you are making, and the flat ones to draw and line things up.

The view under your mouse has an orange outline.
Keys act on that view, so **point first, then press**.

1. Click a view's name to change what it shows.
2. Drag the gap between views to resize them.

![The four views of the sample surf map, with the 3D view's name and the spot where the views meet marked](img/views-four.webp)

## Fly the 3D camera

Hold the **right mouse button**, and the camera moves like a player in a game:

| Do this | To |
|---|---|
| Move the mouse | Look around |
| `W` `A` `S` `D` | Fly forward, left, back, right |
| `Q` or `E` | Go down or up |
| Add `Shift` | Fly three times as fast |
| Scroll | Change your flying speed |

Without the right button:

| Do this | To |
|---|---|
| Scroll | Move forward or back |
| Middle drag | Slide sideways |
| Hold `Alt` and the right button | Circle around what you point at |

## Move in a flat view

- **Scroll** to zoom in and out where you point.
- **Hold the right or middle button and drag** to slide the map.
- **Double click** to go to what you selected.

## I am lost

| Key | Shows |
|---|---|
| `Home` | The whole map |
| `F` | What you selected |
| `Shift+Home` | The middle of the map |

`F` works on the view under your mouse, or on all of them when the mouse is elsewhere.
You can also double click anything in the Scene panel to go to it.

## See one view bigger

Press `Space` to fill the window with the view under your mouse.
Press it again to get all four back.

1. The button with four corners, at the right end of a view's bar, does the same.

![The 3D view filling the window, with the button that brings back all four views marked](img/views-maximize.webp)

## The grid

The lines in the flat views are the grid, and what you draw or move jumps to them.
That is what keeps your walls lined up.

- `[` makes the grid smaller, for small details.
- `]` makes it bigger, for big rooms.

The size is on the top bar.
It starts at 16 units, and sizes such as 8, 16, 32 and 64 work well for most things.

![The top bar with the grid size and its Smaller grid and Larger grid buttons highlighted](img/views-grid.webp)

> [!TIP]
> Build with the biggest grid that works.
> Small grids make small gaps that are hard to find later.

If a flat view shows an orange number in its bar, you are zoomed out so far that it uses a bigger grid.
Zoom in to get yours back.

## Snapping

Snapping is that jump to the grid.
Two buttons on the top bar control it, and both start on:

- **Snap** (the magnet, `Shift+W`): things jump to the grid.
- **Corners** (`Shift+Q`): what you drag also jumps to the corners of nearby blocks.

![The top bar with the Snap and Corners switches highlighted](img/views-snapping.webp)

While you drag, an orange cross shows where you will land, and a yellow ring means you caught a corner.

Want to place a prop on a slope?
Turn on **Snap to Surfaces** (`Shift+R`), and what you drag in the 3D view slides over floors, walls and ramps.
Turn it off again when you are done.

## Change how the 3D view looks

Press `Z` with the mouse over the 3D view to step through four looks:

| Look | Shows | Good for |
|---|---|---|
| **Textured** | Your materials | Most of the time |
| **Flat Shaded** | Plain gray blocks, a different gray for each direction, darker in the corners | Seeing shapes |
| **Wireframe** | Only lines | Finding things behind other things |
| **Lit** | Your materials with the map's lights | Checking the mood |

![The same room in the four render modes: Textured, Flat, Wireframe and Lit](img/views-render-modes.webp#wide)

You can also pick one from the menu in the 3D view's bar.

## Change how the flat views look

The flat views color each floor by its height, so a map reads like a floor plan.
Dark blue is lowest, then teal, green, yellow, orange and red, and pink is highest.
Walls are black.

Would you rather see lines?
Press `Z` with the mouse over a flat view to switch to **Wireframe**, and again to switch back.

Each flat view's bar also shows:

1. Which way you are looking and how far you are zoomed in.
2. The menu for heights or wireframe.
3. The chain, which makes all flat views zoom together.
4. The button that fills the window with this view.

![The Top view's header with the axes and scale, the look menu, the chain button and the maximize button marked](img/views-2d-header.webp)

## Hide what is in the way

| Key | Does |
|---|---|
| `H` | Hides what you selected |
| `I` | Hides everything else |
| `U` | Shows everything again |

![Ramp 3 isolated: the other rows in the Scene panel are dimmed and only the ramp is drawn](img/views-isolate.webp)

Hidden things are still in your map and still go to the game.
[Organizing](organizing.md#hide-things-that-are-in-the-way) has more ways to hide things.

## The status bar

The bar at the bottom shows what is selected, where your mouse is, the grid size and your game.
On the right it gives a hint for the current tool, or says what just happened.

![The status bar showing Ramp 3 selected, the cursor position, grid 16, groups mode, texture lock on and the SurfsUp SDK](img/views-status-bar.webp)

The button at its far right opens the **Output** panel, where longer messages go.

## More detail

You can skip the rest until you need it.

### Which way is which

Z points up.

| View | Across | Up | Looks from |
|---|---|---|---|
| Top | X | Y | above |
| Front | Y | Z | the +X side |
| Side | X | Z | the -Y side |

The small arrows in the corner of the 3D view show X (red), Y (green) and Z (blue).
Click one to look along it, and click it again to look from the other end.

### One or two views

- **View > Layout > One View Layout** (`Shift+Space`) shows one big view.
  `Space` then steps through 3D, Top, Front and Side.
- **View > Layout > Two View Layout** shows the 3D view beside one flat view.
  `Space` turns the flat one to Top, Front or Side.

`Shift+Space` again, or **Restore** in the view's bar, goes back.
Any view can also become the [UV editor](uv-editor.md) from its name menu.

### Move things with the arrow keys

The arrow keys move the selection one grid step, the way they point on screen.
In the 3D view, up and down raise and lower it while you look level, and push it away or pull it closer while you look steeply down.
Hold `Alt` for the other of the two.

### More about the camera

- While you hold the right button, single keys only fly; keys with `Ctrl` still work.
- Circling with `Alt` turns around the surface you pressed on, or a point ahead when there is none.
  Scroll while circling to move closer or farther.
- The flying speed starts at 512 units per second; **Edit > Preferences** sets it too.

### More about heights

- A map with a roof shows the floors under it.
  Where rooms lie above each other, you see the top one.
- Open ground, and maps with no roof, show their topmost surfaces.
  A new map does too, until it has lights, spawns or props under a roof, since those tell MapCraft where the inside is.
- Front and Side look into the rooms the same way, colored by how near they are.
- Point entities are dots, and triggers are faint outlines.
- All flat views share the setting, also at **View > Show > Heights in 2D Views**.
- **View > Layout > Link 2D Zoom** (`Shift+Z`) is the chain button.

### More about snapping

- When you move something, the corner nearest to where you grabbed it is the one that jumps.
- With **Snap** on, turning goes in steps of 15 degrees; see [Rotate](tools.md#rotate).
- **Align to Surface** also turns what you drag to stand straight on a slope, while Snap to Surfaces is on.
- **Tools > Transform > Snap Selection to Grid** (`Ctrl+B`) puts things that are off the grid back on it.
- The grid goes from 0.125 up to 4096 units.

### Lit

Lit shows roughly how your lights and materials will look, without waiting for the game.

- A map with no lights gets a stand-in sun, so you still see something.
- A `light_environment` draws the same sky and sun the Godot addon builds, so you can tune them in the inspector.
- Quake lights shade like the game's own lighting.
- For games whose light MapCraft [bakes](entities.md#add-light), such as SurfsUp, it shows the baked light with its shadows.
  For other games nothing casts shadows.
- Fog is not shown.
- Triggers and zones disappear once the light is baked, as in the game.
  Turn on **View > Show > Triggers in Lit** to keep them in view.
- Imported Counter-Strike: Source maps show the light they were made with.
- Models with an unlit material, or with light baked into them, are drawn as they are.

![A surf stage in the Lit mode, with ice and lava ramps under a blue Godot sky](img/views-lit.webp)

[Lit preview](../lighting.md) lists the light settings it reads.
To change how shiny or bumpy a material looks here, see [Your own materials](own-materials.md#how-a-plain-picture-looks-in-lit).

### Sky

The **Sky** button in the 3D view's bar, or **View > Show > Sky**, shows and hides the sky.
Hide it when it gets in your way.

- The light stays the same.
- Sky faces, such as Quake's `sky` textures, then draw like normal faces.
  With [baked lighting](../sdk-format.md#baked-lighting) in Lit they keep showing the sky, and only the sky behind the map goes away.
- Flat Shaded and Wireframe never draw a sky.

### Render mode keys

`Ctrl+Alt+1` is Textured, `Ctrl+Alt+2` Flat Shaded, `Ctrl+Alt+3` Wireframe and `Ctrl+Alt+4` Lit.
Every 3D view uses the same look.

### Color by object

**View > Show > Color Brushes by Object** (`Ctrl+Alt+C`) gives each brush its own color in Wireframe, so you can tell neighbors apart.
It starts on.
Brushes in an entity keep the entity's color.

![The Top view with Color by object on, each brush a different color, and off, all edges white](img/views-color-by-object.webp)

### Color by slope

**View > Show > Color by Slope** (`Ctrl+Alt+5`) colors every face by how steep it is.
Use it to find a floor that is too steep to stand on, or a surf ramp that is too flat.

| Color | Means |
|---|---|
| Green | You can stand on it (up to 45.573 degrees, the limit in Source games) |
| Blue | You can surf on it (up to 72 degrees) |
| Orange | A wall |
| Purple | A ceiling |

Set other limits in **Edit > Preferences**.
Most surf ramps are between 47 and 64 degrees.
Terrain is colored triangle by triangle, and triggers keep their own color.

### Map limits

Some games have a biggest size for maps, such as -4096 to 4096 in Quake.
The flat views draw that limit in red, and **Check** (`Alt+P`) lists anything outside it.

### Leak trails

Source and Quake maps must be sealed: no gap may lead from the inside to the empty space around the map.
A gap is called a **leak**.
When a compile finds one, MapCraft draws a red line from inside the map out through the gap.

1. Press `Period` (**Run > Next Leak Point**) to follow the line with the camera, and `Comma` to go back.
2. Find where it leaves the map, and close that gap.

**Run > Unload Leak Trail** hides the line, and so does opening another map or compiling again.
**Run > Load Leak Trail** opens a `.lin` or `.pts` file by hand.
