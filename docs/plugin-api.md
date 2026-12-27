# Plugin API

A plugin is a WebAssembly component that adds what one game needs: shape generators, importers, exporters, materials and models.
The editor itself knows no game.

Any language that builds WebAssembly components works: Rust, C and C++, C#, Go, JavaScript, Python and Zig.
The full interface is one file, [`wit/plugin.wit`](../wit/plugin.wit).

## What a plugin can do

A plugin exports ten functions.
Return an empty list or an error from the ones you don't need.

| Export | What it does |
|---|---|
| `manifest` | Says who the plugin is and what it offers: id, name, version, commands, importers, exporters and model file types |
| `run-command` | Runs a command and returns brushes and entities |
| `list-materials` | Lists the SDK's materials, with a preview picture or color each |
| `load-materials` | Returns full-size pictures of materials it listed smaller |
| `import-file` | Reads a file the user picked and returns brushes and entities |
| `export-file` | Writes the map in one of its formats and returns the bytes |
| `validate` | Checks the map and returns problems for Check for Problems |
| `load-model` | Reads a model that a point entity names |
| `list-models` | Lists the models it can read, such as ones packed in a game's archives, for the Models tab |
| `compile-issues` | Reads a compile's output and returns problems, such as a brush a compiler rejected |

### What a plugin can call

| Import | What it does |
|---|---|
| `log` | Writes a line to the Output panel |
| `list-files` | Lists files in the SDK's asset folders by extension |
| `read-file` | Reads a file from those folders |
| `read-range` | Reads part of a file, for archives too big to read whole |
| `file-path` | Gives a file's place on disk, for an export that an outside compiler reads |

### Limits

- A plugin gets nothing else: no other files, no network, no processes, no environment.
- Each call may do a few seconds of work, and each plugin has a memory cap.
  One that loops or runs away is stopped and reported, and the editor keeps running.
- A plugin that crashes is switched off until the SDK is reloaded.

### Two optional extras

Most plugins are built against the `plugin` world.
Two larger worlds add one interface each:

| World | Adds | For |
|---|---|---|
| `scalable-plugin` | `resize.scale-params` | Generators that follow a resize (see [Follow a resize](#follow-a-resize)) |
| `embedding-plugin` | `embed.embedders` and `embed.embed-file` | Putting pictures into a file a compile step made (see [the embed step](sdk-format.md#embed-pictures-in-a-compiled-map)) |

`embedders` lists the file types the plugin takes, and `embed-file` returns the file with the pictures added.

## Writing a plugin in Rust

```toml
[lib]
crate-type = ["cdylib"]

[dependencies]
wit-bindgen = "0.63"
```

```rust
wit_bindgen::generate!({ path: "wit", world: "plugin" });

struct Mine;

impl Guest for Mine {
    fn manifest() -> Manifest { /* ... */ }
    fn run_command(id: String, params: Vec<Param>, context: Context) -> Result<Output, String> { /* ... */ }
    fn list_materials() -> Result<Vec<MaterialInfo>, String> { Ok(Vec::new()) }

    fn import_file(_importer: String, _name: String, _data: Vec<u8>, _context: Context) -> Result<Output, String> {
        Err("this plugin imports no files".into())
    }

    fn export_file(_exporter: String, _map: MapData, _context: Context) -> Result<Vec<u8>, String> {
        Err("this plugin exports no files".into())
    }

    fn validate(_map: MapData) -> Vec<Issue> {
        Vec::new()
    }

    fn load_materials(names: Vec<String>) -> Vec<Option<Image>> {
        names.iter().map(|_| None).collect()
    }

    fn load_model(path: String) -> Result<Model, String> {
        Err(format!("this plugin reads no models: {path}"))
    }

    fn list_models() -> Vec<String> {
        Vec::new()
    }

    fn compile_issues(_map: MapData, _log: Vec<String>) -> Vec<Issue> {
        Vec::new()
    }
}

export!(Mine);
```

1. Copy the repository's `wit/` folder into your crate.
2. Build with `cargo build --target wasm32-wasip2 --release`.
3. Copy the `.wasm` file into a [plugins folder](#where-plugins-come-from).

The first-party plugins in [`plugins/`](../plugins) are complete examples.
`cargo xtask plugins` builds them and copies each into the SDKs that list it.

## Writing a plugin in Python

[`plugins/stairs-py/app.py`](../plugins/stairs-py/app.py) is a staircase generator written in Python.
Build it with [componentize-py](https://github.com/bytecodealliance/componentize-py):

```sh
pip install componentize-py
cd plugins/stairs-py
componentize-py -d ../../wit -w plugin componentize app -o stairs.wasm
```

Then copy `stairs.wasm` into your plugins folder.

A Python plugin carries its own interpreter, so it is about 18 MB and takes a couple of seconds to load.

## Where plugins come from

MapCraft loads a plugin from either of two places:

- **An SDK.** Its `sdk.toml` lists the ids it needs (`plugins = ["godot", "surfsup"]`), and MapCraft loads `plugins/<id>.wasm` from the SDK folder.
- **Your own plugins folder.** Every `.wasm` file in it is loaded, whatever the SDK.

| System | Your plugins folder |
|---|---|
| Linux | `~/.local/share/mapcraft/plugins` |
| Windows | `%LOCALAPPDATA%\mapcraft\plugins` |
| macOS | `~/Library/Application Support/mapcraft/plugins` |

## Commands

A command makes brushes and entities, like a ramp or a staircase.

It declares its parameters, and the editor builds the form: numbers and integers with ranges, toggles, choices, text and materials.
Values arrive filled in and clamped to their ranges, so a plugin never sees a missing or out of range value.

Make the output around the origin.
The editor places it at the selection's center, or where the cursor last was in a 2D view.

Every command, import and export also gets a `context`: the grid size, the current material, and `game`, the SDK's name.
The Quake plugin writes `game` as the game a `.map` is for.

### Brushes

Describe a brush in one of two ways:

| Form | What you give | Good for |
|---|---|---|
| `hull` | A list of corner points; the brush is the solid around them | Generators |
| `faces` | Three points per face plane, clockwise seen from outside, as in `.map` and `.vmf` files | Importers |

- **Materials on a hull:** every face gets the hull's material.
  A `surface` hint gives its own material to faces that point within about 8 degrees of its direction.
- **An empty material** means the current material.

### Face attributes

A `faces` face can carry `attrs`: the game attributes MapCraft keeps per face, such as `lightmapscale`, `smoothing_groups` or `anti_tile`.
The editor keeps at most 64 a face, each key and value at most 1024 bytes.

An importer can also hand over a shader this way.
A `shader` attribute names it, and each `shader.<uniform>` attribute holds that uniform's value as JSON.
The editor takes these off the face.
When the import converts the map to another SDK, a face whose `shader` is `source_water` gives its brush SurfsUp's Source water shader with those values (see [Ported maps keep their own textures and models](bsp-import.md#ported-maps-keep-their-own-textures-and-models)).

A generator can name the part of its output a face is, so hand paint finds that part again when the settings change.
The `part` attribute holds a name without spaces, then where the face starts and ends along that part and across it, from 0 to 1, such as `surf 0.25 0.5 0 1`.
Both ranges are optional, and an empty `part` is a face nobody sees.
The editor takes `part` off the face too, so games never see it.

### Displacements

A `faces` face can carry a `disp`, a grid of raised points for terrain:

| Field | Meaning |
|---|---|
| `power` | 1 to 4; the grid has 2^power + 1 vertices a side |
| `corners` | The face's four corners, from the start corner, then counter-clockwise seen from outside |
| `heights` | How far each vertex is raised along the face's outward normal |
| `offsets` | How far each vertex moves along the face in map space, on top of its height; empty is none |
| `blend` | Each vertex's share of the second material, 0 to 1; empty is 0 everywhere |
| `blend-material` | The second material, when the face has one |

- **Order:** the lists go row by row.
  A row runs from the start corner toward the second corner, and rows step toward the fourth.
- **Corners from a plugin:** only the first is read, as the start corner.
- **Offsets:** any part along the normal is ignored.

A displacement comes in flat, and the Output panel counts it, when its power is not 1 to 4, its lists do not fill the grid, or a height or offset is not a number.
One on a face without exactly four corners is kept, but draws and exports flat.

### Generator groups

Set `generator: true` on a command to keep its output editable.
The output goes in a group that remembers the plugin, the command, the parameters and where the group sits.

- Selecting the group shows the parameters in the inspector.
  Changing one runs the command again and replaces the group's contents, as one undo step.
- Moving or turning the group moves the generator with it.
- The output can hold entities with their own brushes, such as the Surf Ramp's `func_illusionary` trim.
- Exporters and engine importers see ordinary brushes and entities, so a map does not need the plugin to load.

### Group the parameters

A slash in a parameter's label puts it under a heading: `Trim/Depth` is **Depth** under **Trim**.

- Headings come in the order their first parameters do, after the parameters without one.
- Material parameters without a heading go under **Materials**.
- Applying a material to all of a generator's output fills in the first parameter under **Materials**, or else its first material parameter.
  While finding its faces, the editor passes the name `mapcraft/applied` for it, so use material names as they come.
- A heading named after an option of a choice parameter, such as `Spiral`, shows only while that option is picked.

### Follow a path

A generator can build along a path the user draws.

1. Give the command a text parameter with the id `path_points`.
2. Read the path from it: `{"points": [{"pos": [x, y, z], "in": [x, y, z], "out": [x, y, z]}], "closed": false}`.
   Each pair of neighboring points is a cubic Bezier span: `pos`, `out` of the first, then `in`, `pos` of the second.
   A `closed` path has one more span, from the last point back to the first.

The editor offers such a command on a selected path instead of among the Block tool's shapes, and does not show the parameter.
The points are in the generator's own space, with sharp corners already rounded.
The path moves into the group, and the command runs again whenever the path changes, also during a drag, so keep it fast.
When it returns an error, the group keeps its last output.

The SurfsUp plugin's Surf Ramp Along Path is a complete example.

### Follow a resize

Resizing a generator group stretches its output, and the group keeps that stretch through every rebuild.
A plugin can turn the resize into new parameters instead, so the inspector shows the new size.

1. Build against the `scalable-plugin` world, which is `plugin` plus the `resize` interface.
2. Implement `scale-params`.
   When a resize ends, it gets the command, its parameters and how far each of the output's own axes was stretched (2 is twice as long).
3. Return parameters whose output is the stretched output, or as near to it as the command allows.
   Parameters you leave out keep their values.

The editor then rebuilds the group in the same undo step as the resize.

Return `none` to keep the stretch on the group, for example for a mirror (a negative scale) or a layout that cannot follow.
The editor only asks about stretches along the output's own axes; a tilt or a skew always stays on the group.

The SurfsUp plugin's Surf Ramp is a complete example.

## Importers

List the formats you read in the manifest's `importers`, each with an id, a label and its extensions.
They appear under **File > Import**.

The editor reads the picked file and passes its bytes and name to `import-file`, so an importer needs no file access of its own.
The output is placed as it is, in map space, in a new layer named after the file.

- **Level settings:** a point entity named `worldspawn` is not placed.
  Its keys fill in the ones the map's world does not have yet, so a file's settings (such as Quake's `_sunlight` or `message`) come along without replacing the open map's own.
- **Outputs:** an entity's `connections` are Hammer's I/O.
  Each wires an output to an input of the entities named `target`, with a parameter, a delay in seconds and how many times it fires (-1 for every time).
  They show in the inspector's Outputs tab.

An import can also carry the light its file was compiled with (see [Light from a compiled file](#light-from-a-compiled-file)).

## Exporters

List the formats you write in the manifest's `exporters`, each with an id, a label and its extensions.
They appear under **File > Export**, and compile profiles run them with an [`export` step](sdk-format.md#export-the-map).

`export-file` gets the map as `map-data` and returns the file's bytes, which the editor saves.
`map-data` holds worldspawn's keys, then a flat list of nodes: layers, groups, entities and brushes.
Each node names its parent by index, and parents always come first.

| Node | Comes with |
|---|---|
| Brush | Its corners and its faces: three points, material, texture axes, `attrs` and `disp` |
| Entity | Its keys and its `connections` |

The editor has already worked out prefabs and mirror copies, and removed layers left out of exports and everything outside an active cordon.
Write what you get.

- **Displacements:** a face's `disp` always has a power of 1 to 4, a full grid of heights and `corners` filled in.
  One that does not fit its face goes out flat, and the Output panel counts it.
- **Second materials:** `blend-material` is set only when it is a real second layer: not empty, not the face's own material and not a `tools/` material.

## Validators

Set `validates` in the manifest to check the map whenever Check for Problems runs.

`validate` gets the same `map-data` as an exporter and returns issues, each a warning or an error with a message.
Add a node's index in `map-data.nodes`, and clicking the issue selects that node.

### Read a compiler's messages

After a compile profile with an `export` step finishes or fails, the editor calls `compile-issues` on the plugin that exported the map.
It passes the same `map-data` and the compilers' output lines, and lists what comes back like any other issue.

So a message about a brush a compiler rejected can select that brush.
To make that work, number what you export by node index.

## Materials

Set `materials` in the manifest to list materials yourself, in place of the plain pictures in the SDK's texture folders.

Each material has a name, which faces store and engine importers look up, and a preview: a picture's path in the asset folders, or an sRGB color.

- **Folders:** the Materials tab groups materials by the part of the name before the first `/`.
  When names carry no folder, such as Quake's WAD textures, set `folder` instead; the Quake plugin gives each WAD its own.
- **Your own pictures:** return them in `pixels`.
  You may shrink them to save memory; then set `size` to the texture's real width and height, because texture scales and offsets count real texels.
  Importers do the same for the materials they return.
- **Full size:** when a map uses a material whose picture is smaller than its `size`, the editor asks `load-materials` for all such materials at once.
  Return `none` for a name you never shrank.

### PBR maps

`pbr` gives the maps the Lit view shades with, as paths in the asset folders.
The editor reads them only when a map uses the material, so listing stays cheap.
Leave it out (`none`) for materials without such maps; they draw fully rough and not metallic.

| Field | Meaning |
|---|---|
| `normal` | Tangent space normal map, green pointing up the picture (OpenGL, as Godot uses) |
| `normal-dx` | The normal map is DirectX style, green pointing down; the editor flips it |
| `roughness`, `metallic`, `ao` | A `channel-map`: a picture's path and the channel holding the value (`red`, `green`, `blue`, `alpha` or `gray`) |
| `roughness-value`, `metallic-value` | Multiply their map, as in Godot, or stand alone without one; 0 to 1 |

Ambient occlusion darkens only ambient light.
For a packed occlusion, roughness and metallic picture, name one path three times with the channels `red`, `green` and `blue`.

### How the game draws it

| Field | Meaning |
|---|---|
| `uv-scale` | How many times the texture repeats across its own size, as Godot's `uv1_scale`; the sign is ignored, and `none` is once |
| `pixelated` | The game draws it with nearest filtering, so the views do too |
| `blend` | Whether terrain painting can use it: `layer`, `own` or `unblendable` |

- `layer` can be either material of a blended displacement.
- `own` holds two textures and mixes them by vertex weight itself, such as Source's WorldVertexTransition.
- `unblendable` is refused by painting.

## Models

The editor reads glTF itself, and a plugin reads the game's own model formats.

List the extensions you read in the manifest's `models`, such as `mdl` and `bsp` for Quake.
The editor then asks `load-model` for every model path with one of them that an entity's class or `model` key names.
It works out the normals, and places the model by the entity's `origin`, `angles` or `angle`, and `scale`.

A model that fails to load shows as the entity's box, with your message in the Output panel.
The Models tab lists the glTF files in the SDK's model folders and the paths from `list-models`.

### What a model holds

A model has `textures`, which are RGBA pictures, and parts.

| Field of a part | Meaning |
|---|---|
| Positions | In map units around the entity's origin, facing +X |
| UVs | One per position, 0 to 1 across the texture, V down |
| Indices | Three per triangle |
| Texture | An index into the model's `textures` |
| `lightmap-uvs` | A second UV set |
| `shading` | `lit` by the scene, `unlit` to show the texture as it is, or `glow` to be lit with the texture glowing on top |

A model's `hulls` are the solid pieces a player collides with in place of its triangles, each a list of corners, as a Source `.phy` keeps them.
An empty list collides with nothing, and `none` leaves the triangles to collide.

## Versioning

The WIT package is `mapcraft:plugin@0.7.0`.
Until 1.0 the API may change between releases.
A plugin built for another version is not loaded, and the Output panel asks for it to be rebuilt.

| Version | What it added | If your plugin does not use it |
|---|---|---|
| 0.2.0 | Face `attrs` and `disp`; material `uv-scale`, `pixelated` and `blend` | |
| 0.3.0 | Material `folder` | Set it to `none` |
| 0.4.0 | `list-models` and `compile-issues` | Return empty lists |
| 0.5.0 | Group `hidden` and importer `sdk` | Set `hidden` to `false` and `sdk` to `none` |
| 0.6.0 | Displacement `offsets`, output `lighting` and model `hulls` | Leave `offsets` and `lighting` empty and set `hulls` to `none` |
| 0.7.0 | Model part `shading` | Set it to `lit` |

The `resize` interface with its `scalable-plugin` world (0.3.0) and the `embed` interface with its `embedding-plugin` world (0.5.0) are optional.
The editor uses them when a plugin exports them, so plugins built against `plugin` load as before.

## More detail

## Light from a compiled file

An import's `lighting` carries the light the file was compiled with; empty is none.
Today it holds a Source or Quake map's lightmaps.
A port keeps them in its asset folder as `compiled.lighting`, and the baker uses them on the faces they still fit.

Everything is little endian, in this order:

| Part | Type | Holds |
|---|---|---|
| Magic | `MCVR` | |
| Version | u32 | 1 |
| Face count | u32 | |
| Each face | 4 f32 | The plane: normal, then distance |
| | 8 f32 | Two rows `(a, b, c, d)` that take a map point to its luxel, with luxel centers at whole numbers |
| | 3 u32 | Width, height and outline point count |
| | 3 f32 a point | The outline |
| | ColorRGBExp32 a luxel | Width x height luxels, row by row |
| Vertex light, optional | u32 | Entry count |
| Each entry | u32, then ColorRGBExp32 a vertex | Vertex count, then that many colors |
| Sky, optional | [`.mcsky`](mcsky-format.md) | What the map's sky faces hide, starting at its `MCSK` |

- **Displacements:** the rows are zero and the outline has four points.
  The luxels spread evenly over the outline, across from the first point to the last and down from the first to the second.
- **Vertex light:** an entity's `vertex_light` key names its entry by index.
  Its model's `lightmap-uvs` give each vertex's place in the entry as U, and the baker copies the entries into the [`.mclight`](mclight-format.md#vertex-light).
- **Sky:** when it is there, the vertex light's entry count is always written before it.
  A port keeps the sky in its asset folder as `sky.mcsky`, apart from `compiled.lighting`, and packs it with the map.

## Baked maps

`load-model` also reads the file an SDK's bake profile leaves, such as a compiled `.bsp` (see [Baked lighting](sdk-format.md#baked-lighting)).
The Lit view draws it in place of the brushes.

For that, each part names its SDK `material` and can carry a `lightmap`, an index into `textures`, with one `lightmap-uvs` coordinate per position.

- The material's sRGB color is multiplied by twice the lightmap's value and clamped, as Quake draws lightmaps, so 128 shows the material as it is.
- A part without a lightmap shows the material unlit.
- Sky materials show the sky.

## Models saved for a game

When the editor saves a model as a `.glb`, such as a ported map's props, it writes the extra facts where glTF keeps them:

| From the model | In the `.glb` |
|---|---|
| `hulls` | `mapcraft_hulls` in the root `extras` |
| The second UV set | `TEXCOORD_1` |
| No shine, since the model is only pictures | `mapcraft_specular` set to 0 in every material's `extras` |
| An `unlit` part | The `KHR_materials_unlit` extension on its material |
| A `glow` part | Its texture as the material's `emissiveTexture` too |

## How the Quake plugin does it

- **Colored light** comes from the `.bsp`'s BSPX `RGBLIGHTING` lump (ericw-tools `light -bspxlit`), else from a `.lit` beside it, else it is gray.
- **Other lightmap scales** than 16 units a luxel line up, because it reads the BSPX `LMSHIFT`, `LMOFFSET`, `LMSTYLE` and `DECOUPLED_LM` lumps when the `.bsp` has them.
- **Quake 3** `.bsp` files from q3map2 work too, curved patches included.
  Their lightmaps are doubled as ioquake3 brightens them, so the Lit view shows them at the game's strength.
