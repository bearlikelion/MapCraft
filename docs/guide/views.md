# Get around faster

The [tutorial](../tutorial/README.md#2-look-around) showed you how to fly, zoom and set the grid.
These tricks save you time on every map after that.

Keys work on the view under your mouse, so **point first, then press**.

## Go to something

<a id="move-in-a-flat-view"></a>
<a id="i-am-lost"></a>

1. Click it, in a view or in the **Scene** tab on the left.
2. Point at a view and press `F`.

![A pillar selected far away (1), and the same pillar up close after Focus Selection (2)](img/view-focus.webp)

Completely lost?
`Home` shows the whole map.

## Make one view big

<a id="hide-what-is-in-the-way"></a>
<a id="see-one-view-bigger"></a>

1. Point at a view and press `Space`.
   Press it again to get all four back.

![The 3D view filling the whole window after Maximize View (1)](img/view-max.webp)

## Fly up, down and around

<a id="fly-through-your-map"></a>
<a id="fly-the-3d-camera"></a>

While you hold the right mouse button in the 3D view:

- `E` goes up, and `Q` goes down.
- `Shift` goes faster.
- The mouse wheel sets how fast you fly.
- The pointer hides and stays where it is, so you can keep turning.

To circle around something, point at it, hold `Alt`, and drag with the right button.

## Change what the views show

<a id="the-four-views"></a>

1. Click a view's name to show something else in it.
2. Drag the spot where the four views meet to make one bigger.

![The four views of a small room, with their names (1) and the point where they meet (2)](img/view-four.webp)

## Let things snap together

<a id="snapping"></a>
<a id="set-the-grid"></a>
<a id="the-grid"></a>

Two buttons on the top bar make things jump into place.
Both start turned on.

1. The magnet is **Snap** (`Shift+W`): things jump to the grid.
2. **Corners** (`Shift+Q`): things also jump to the corners of other blocks.

![Snap (1) and Corners (2) on the top bar, and a small crate jumping to the side of a bigger one](img/view-snap.webp)

An orange cross shows where it will land.

Use the biggest grid that works: small grids make small gaps.
16 or more is good for walls, and 8 or less for details.

To put props on a slope, turn on **Snap to Surfaces** (`Shift+R`): what you drag in the 3D view then follows the ground.

## Change how the 3D view looks

Point at it and press `Z` to go to the next look.

- **Textured** is for most of the time.
- **Flat Shaded** shows shapes without the materials.
- **Wireframe** shows only lines, to find what is behind something.
- **Lit** shows your [lights](lighting.md).

![The same room in the four looks: Textured, Flat Shaded, Wireframe and Lit](img/views-render-modes.webp#wide)

## Read the flat views

<a id="change-how-the-flat-views-look"></a>

The colors show **height**: dark blue is lowest, then green, yellow and red, and pale pink is highest.

![The Top view of a room with colors for height on the left, and with only lines on the right](img/view-heights.webp "Left: heights. Right: lines.")

Do you like lines better?
Point at the view and press `Z`.

## More detail

### The bar of a flat view

1. Which way you are looking and how far you are zoomed in.
2. The menu for heights or wireframe.
3. The chain, which makes all flat views zoom together.
4. The button that fills the window with this view.

![The bar of the Front view: its name, axes and zoom (1), the look menu (2), the chain (3) and the button that makes it big (4)](img/views-2d-header.webp)

An orange number in the bar means you are zoomed out so far that the view uses a bigger grid.
Zoom in to get yours back.

### The status bar

The bar at the bottom shows what is selected, where your mouse is, the grid size and your game.
On the right it gives a hint for the current tool, or says what just happened.
The button at its far right opens the **Output** panel, where longer messages go.

![The status bar: a brush selected, grid 16, groups mode, texture lock on, the SurfsUp SDK, and a hint for the Select tool](img/views-status-bar.webp)

### Which way is which

Z points up.

| View | Across | Up | Looks from |
|---|---|---|---|
| Top | X | Y | above |
| Front | Y | Z | the +X side |
| Side | X | Z | the -Y side |

The small arrows in the corner of the 3D view show X (red), Y (green) and Z (blue).
Click one to look along it, and click it again to look from the other end.
Drag with the middle mouse button to turn away from it again.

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
- For games whose light MapCraft [bakes](lighting.md), such as SurfsUp, it shows the baked light with its shadows.
  For other games nothing casts shadows.
- Fog from a `light_environment` shows too.
- Triggers and zones disappear once the light is baked, as in the game.
  Turn on **View > Show > Triggers in Lit** to keep them in view.
- Imported Counter-Strike: Source maps show the light they were made with.
- Models with an unlit material, or with light baked into them, are drawn as they are.

![A surf stage in the Lit mode, with ice and lava ramps under a blue Godot sky](img/views-lit.webp)

[Lit preview](../lighting.md) lists the light settings it reads.
To change how shiny or bumpy a material looks here, see [Use your own pictures](own-materials.md#how-a-plain-picture-looks-in-lit).

### Sky

The **Sky** button in the 3D view's bar, or **View > Show > Sky**, shows and hides the sky.
Hide it when it gets in your way.

- The light stays the same.
- Sky faces, such as Quake's `sky` textures, then draw like normal faces.
  With [baked lighting](../sdk-format.md#baked-lighting) in Lit they keep showing the sky, and only the sky behind the map goes away.
- Flat Shaded and Wireframe never draw a sky.

### A key for each look

<a id="render-mode-keys"></a>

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
The flat views draw that limit in red, and `Alt+P` lists anything outside it.

### Leak trails

Source and Quake maps must be sealed: no gap may lead from the inside to the empty space around the map.
A gap is called a **leak**.
When a compile finds one, MapCraft draws a red line from inside the map out through the gap.

1. Press `Period` (**Run > Next Leak Point**) to follow the line with the camera, and `Comma` to go back.
2. Find where it leaves the map, and close that gap.

**Run > Unload Leak Trail** hides the line, and so does opening another map or compiling again.
**Run > Load Leak Trail** opens a `.lin` or `.pts` file by hand.
