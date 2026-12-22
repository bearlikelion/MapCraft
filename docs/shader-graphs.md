# Shaders

<a id="shaders-and-shader-graphs"></a>

A MapCraft map can carry Godot shaders: one for the sky, and one on each brush.
They draw live in the 3D views, and the Godot addon uses them in the game.

This page is the full reference.
To put your first shader on a map, see [Shaders and skies](guide/shaders.md) in the User Guide.

<a id="embedded-shaders"></a>

## Shaders in a map

| On | Kind | What it does |
|---|---|---|
| The World | `shader_type sky;` | Replaces the sky |
| A brush | `shader_type spatial;` | Draws the brush's faces in place of their materials |

A shader is saved inside the `.mcmap` (see the [format](mcmap-format.md#embedded-shaders)), so the map's own save covers it.
Every add, remove and edit is an undo step.
Duplicate, Paste Special, and copy and paste keep a brush's shader and its parameters.

### Add and remove

| To | Select | Then |
|---|---|---|
| Add a starter shader | One or more brushes | **Tools > Shader > Add Shader**, or **Add shader** in the inspector |
| Add a starter sky | The World, or nothing | **Tools > Shader > Add Shader**, or **Add sky shader** in the World's inspector |
| Use a ready-made one | One or more brushes | **Tools > Shader > Library**, or **Shader library** in the inspector |
| Take it off | What carries it | **Tools > Shader > Remove Shader**, or **Remove shader** in the inspector |

### One shader on many brushes

Brushes with the same source share one shader, in the editor and in the game.

- **To share one,** select brushes with and without it and add a shader.
  The others get that shader and its parameters.
- **To edit it everywhere,** first use **Tools > Shader > Select Brushes With Same Shader**, or **Select same shader** in the inspector.
  An edit, an import or a remove reaches the edited brush and every other selected brush with the same source, and the Script tab says how many.

### The Shaders list

The left panel's **Shaders** tab (`Ctrl+7`) lists every node with a shader, such as `World (sky)` or `Brush #12`.
**Filter shaders** narrows the list.

- Click one to select its node and open its source in the Script tab.
- The one being edited is highlighted.
- One that does not compile is red; point at it to read the error.

## Shader library

These come with MapCraft.
One you pick replaces the shader the brush has.
From then on it is an ordinary shader: change its settings under **Shader Parameters**, or edit its source.

| Shader | What it draws |
|---|---|
| Water | Ripples, refraction, and in the game a tint that deepens with the water and foam where it meets the shore |
| Lava | Glowing cracks between drifting plates of crust |
| Flowing Texture | The brush's own material, scrolling and swaying, for slime, conveyors and Quake style liquids |
| Frosted Glass | A blurred, grainy view of what is behind it |
| Crystal | Shimmering facets with bright edges |
| Portal | Swirling plasma |
| Force Field | A see-through wall of hexagons with pulses running up it |
| Hologram | Drifting contour lines |
| Heat Haze | Wobbling air over whatever is behind it |
| Grid | Glowing lines that sit on the map's grid, 64 units apart |
| Arrows | Arrows running along the face's texture, for boosters and conveyors; rotate the texture to aim them |

Flowing Texture and Arrows follow the face's texture.
The others are laid out in the world, so a pattern runs on across neighboring brushes.

To do that in your own shader, take the position in `fragment()` as `CAMERA_POSITION_WORLD + mat3(INV_VIEW_MATRIX) * VERTEX`.
It is right both in the game and in the 3D views.
The library's sources are in `crates/engine/src/shaders/`.

## Shader parameters

Select the World, a brush with a shader, or several brushes that share one, and the inspector shows **Shader Parameters**.
It lists the shader's uniforms in source order, under foldable `group_uniforms` and `subgroup_uniforms` headers, as Godot's inspector does.

| Uniform | Shows as |
|---|---|
| A number with `hint_range` | A slider that keeps the hint's step; whole numbers for `int` |
| Any other number | A drag field |
| `bool` | A checkbox |
| A vector | A drag field per component |
| `source_color` | A color picker, with alpha for `vec4` |
| `sampler2D` | A material slot |
| `hint_screen_texture` | Read only, since MapCraft fills it |

- **Several brushes:** an edit sets the parameter on all of them, and one they disagree on shows as mixed.
- **Material slots:** the button shows the slot's material in the Materials tab, and the bucket puts the current material in it.
  You can also drag a material in.
  An empty slot shows the Godot default its hint gives.
- **Changed values** have a revert button.
- **Undo:** each change is one step, and so is dragging one value.

Values are stored as the node's `shader_params` (see the [format](mcmap-format.md#shader-parameters)).
They stay through source edits for uniforms that still exist, and go away with the shader.
Materials they name load and pack into `.mcpck` like face materials.

## The shader workspace

The shader editors take the place of the views.
Tabs at the top switch between **Viewport**, **Material**, **Shader Graph** and **Script**, and switching keeps unsaved work.

Open them from **File > Export > Shader Editor…**, from **Shader Material** in the Materials tab, or by clicking a shader in the Shaders list.

- Save and Save As save the map from the Script tab, and the open document from the Shader Graph and Material tabs.
  Their shortcuts work while you type.
- Viewport shortcuts are off while a shader tab is open.
- When you quit, MapCraft offers **Save documents**, **Discard shader changes** or **Cancel**.
  A canceled or failed save keeps the editor open.

### Script

The Script tab edits the picked shader's source, with Godot syntax highlighting, line numbers and the cursor position.
Compile errors show under its toolbar with the line they come from.

- Typing goes straight into the map.
  A run of typing undoes as one step, ended when the editor loses focus.
- While typing, `Ctrl+Z` steps the text editor's own history.
  The tab's Undo and Redo buttons are the map's.
- **Import .gdshader…** replaces the picked shader with a file's source, and **Export .gdshader…** writes it to a file.
- Source is at most 256 KiB.

### Shader Graph

The graph builds a simple shader from nodes, without code.

1. Click an output port and then an input port, or drag between them.
   `Escape` cancels.
2. Connect to the output card: color nodes for albedo and emission, scalar nodes for roughness and metallic.
3. Press **Generate source**.
   It replaces the shader picked in the Shaders list and opens it in the Script tab.
   With none picked, it waits for the next one.

Version 1 has scalar constants, RGB constants, time, multiplication and sine:

- Multiplication takes scalar and scalar, scalar and color, or color and color.
- Sine keeps its input's type.
- Constants must be finite, and a graph holds at most 128 nodes.
- Nodes can be connected in any order; loops and types that do not fit are refused and leave the graph as it was.

Editing and saving:

- Right-click a node's header to delete it.
  Reconnect what uses it first.
- Undo and Redo keep up to 64 edits, moved nodes included, and their shortcuts act on the graph.
- **Save graph** writes an editable `.mcshader` JSON file with the node positions.
  An older file without positions opens in a default arrangement.
- You cannot open another graph while this one has unsaved edits.
- A graph file is separate from the map and is not packed into `.mcpck`.
- A file from a newer version, missing inputs and connections that do not fit are reported.

<a id="pbr-material-authoring"></a>

### Material

The **Material** tab opens and saves PBR descriptors (see [the format](mcpck-format.md#pbr-descriptors-version-2)).

- Save one as `materials/<name>.json` in a custom asset folder, with its pictures under that folder's `textures/`.
- Saving reloads the project's assets, and the views show the material when the map uses it.
- Use Lit mode to see normal maps, roughness, metallic and emission.
- Your descriptor wins over a plugin's material of the same name.
- An invalid descriptor, or one with missing pictures, gives a magenta material and a message.
- You cannot open another descriptor while this one has unsaved changes.

## Drawing in the 3D views

Embedded shaders draw in the 3D views all the time, and `TIME` runs while any of them draws.
The views are a preview: the game draws the whole shader, and the views draw most of it.

### What the views draw

| In the shader | What the views draw |
|---|---|
| `spatial` | `fragment()`, with `ALBEDO` in simple shading plus `EMISSION`; `render_mode unshaded` leaves the shading out |
| `light()` | Once, for the light the views shade with, on top of the same soft light in the shadows; it takes the place of the simple shading |
| `sky` | The whole sky, with `EYEDIR`, `SKY_COORDS`, `TIME` and the map's first sun as `LIGHT0`, or the views' default light without one |
| Sky passes at `use_half_res_pass` and `use_quarter_res_pass` | First, at full resolution, read back through `HALF_RES_COLOR` and `QUARTER_RES_COLOR` |

- A brush's shader draws on the faces the game draws, so `tools/` faces never show it.
  Adding a shader to a new brush, still in the SDK's `new_brush` material, gives it the current material in the same undo step.
- Shaded brushes look the same in the Lit view, and do not take the baked light around them.
- A map lit by its game's own compiler, such as a Quake map, shows a brush's material instead of its shader while that light is showing.

### What the views leave out

- `vertex()`, writes to `DEPTH` and the other render modes are ignored.
- `hint_depth_texture` reads black.
- `hint_screen_texture` holds the frame before any shaded brush.
  Refraction works, but shaded brushes do not see each other through it.
- Other sampler types, `#include`, and `canvas_item` and `particles` shaders cannot be drawn yet.

Wrap code in `#ifdef MAPCRAFT_PREVIEW` to give the views a stand-in for what they lack.

### Values and textures

- Uniforms take their parameter or default values.
  `source_color` values are turned linear, as Godot does.
- Positions and directions are in Godot's Y-up axes and meters.
  `VERTEX`, `NORMAL` and `VIEW` are relative to the camera in world orientation, not view space.
- Up to 8 `sampler2D` uniforms draw.
  With a material parameter they show its albedo; without one, Godot's default for their hint: white, black, transparent or a flat normal.
  A material that is missing shows the magenta checker.
- A sampler with `source_color` reads the picture as a color, and any other reads its pixels as stored, as in Godot.
  On OpenGL both read it as a color.

### Errors and limits

- A brush whose shader does not compile draws its materials.
- A sky shader on a brush, or a spatial shader on the World, is an error.
- Hints that Godot 4 renamed, such as `hint_color`, are errors that name the new hint.
- Up to 64 different shaders draw at once, and the rest report an error.
  The same source with different parameters counts as different.
- Each one compiles once and is reused until it changes, so dragging a value compiles it again at each step.
