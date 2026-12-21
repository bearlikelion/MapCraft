# Plugin API

MapCraft plugins are WebAssembly components built against [`wit/plugin.wit`](../wit/plugin.wit).
Any language that can target the component model works: Rust, C and C++, C#, Go, JavaScript, Python and Zig.
The core editor has no game-specific code; plugins provide it.

## What a plugin can do

A plugin exports ten functions:

| Export | Purpose |
|---|---|
| `manifest` | Its id, name, version, commands, importers, exporters, the model file types it reads, and whether it lists materials or validates maps |
| `run-command` | Runs one of its commands with parameter values and returns brushes and entities |
| `list-materials` | Lists the SDK's materials for the browser, with a preview image or color each |
| `load-materials` | Returns full-size pictures of materials it listed smaller, for the textures a map uses |
| `import-file` | Reads a file the user picked for one of its importers and returns brushes and entities |
| `export-file` | Writes the map in one of its export formats and returns the file's bytes |
| `validate` | Checks the map and returns problems for Check for Problems |
| `load-model` | Reads a model a point entity names, for the views |
| `list-models` | Lists the model paths it reads, such as models in a game's packages, for the Models tab |
| `compile-issues` | Reads the output of a compile that exported the map through it and returns problems for Check for Problems, such as a brush a compiler rejected |

A plugin built against the `scalable-plugin` world also exports `resize.scale-params`, which lets its generators follow a resize (see [Generator groups](#generator-groups)).
A plugin built against the `embedding-plugin` world also exports `embed`: `embedders` lists the file types it takes and `embed-file` returns a file a compile step made with pictures added, which an SDK's `embed` compile step calls (see [`sdk-format.md`](sdk-format.md#compile-steps)).

It can call five host functions:

| Import | Purpose |
|---|---|
| `log` | Writes a line to the Output panel |
| `list-files` | Lists files in the SDK's asset folders by extension |
| `read-file` | Reads a file from the SDK's asset folders |
| `read-range` | Reads part of a file from them, for archives too big to read whole |
| `file-path` | Gives where one of those files is on disk, for an export that a compiler outside the editor reads |

Plugins get nothing else: no other files, no network, no processes, no environment.
Each call has a fuel budget of a few seconds of work and each plugin a memory cap, so a plugin that loops or runs away is stopped and reported instead of freezing the editor.
A plugin that traps is switched off until the SDK is reloaded.

## Commands

A command declares its parameters, and the editor builds the form for them: numbers and integers with ranges, toggles, choices, text and materials.
Values arrive filled in and clamped to their ranges, so a plugin never sees a missing or out of range value.

A command makes its output around the origin.
The editor places it at the selection's center, or where the cursor last was in a 2D view.

Brushes come in two forms:

- `faces`: three points per face plane, clockwise seen from outside the brush, the same convention as `.map` and `.vmf` files.
- `hull`: the convex solid around a list of points.
  Faces get the hull's material, except those whose outward normal is within about 8 degrees of a `surface` hint, which get that hint's material.
  It is the simpler form for generators: list the corners and say which way the special faces point.

An empty material means the material picked in the browser.
Every command, import and export also gets a `context`: the grid size, the material picked in the browser, and `game`, the SDK's name, which the Quake plugin writes as the game a `.map` is for.

A `faces` face can also carry `attrs`, the game attributes MapCraft keeps per face (such as `lightmapscale`, `smoothing_groups` or `anti_tile`), and a `disp`, a displacement:

| Field | Meaning |
|---|---|
| `power` | 1 to 4; the grid has 2^power + 1 vertices a side |
| `corners` | The face's four corners in grid order: the start corner, then counter-clockwise seen from outside; coming back from a plugin only the first is read, as the start corner |
| `heights` | Each vertex's height along the face's outward normal, row by row: a row runs from the start corner toward the second corner, and rows step toward the fourth |
| `blend` | Each vertex's share of the second layer, 0 to 1, in the same order; empty is 0 everywhere |
| `offsets` | Each vertex's move along the face in map space, in the same order, on top of its height; any part along the normal is ignored, and empty is none |
| `blend-material` | The second layer's material, when the face has one |

The editor keeps at most 64 attributes a face, each key and value at most 1024 bytes.
An importer's `shader` attribute, and each `shader.<uniform>` attribute holding that uniform's value as JSON, are not kept: the editor takes them off, and when the import converts the map to another SDK a face whose `shader` is `source_water` gives its brush SurfsUp's Source water shader with those values (see [Importing Source BSP](guide/importing-bsp.md#ported-maps-keep-their-own-textures-and-models)).
A displacement whose power is not 1 to 4, whose heights, blend or offsets do not fill the grid, or that holds a height or offset that is not a number comes in flat, and the Output panel counts it.
A displacement on a face without exactly four corners is kept but draws and exports flat.

### Generator groups

A command with `generator: true` puts its output in a group that remembers the plugin, the command, the parameters and where the group sits.
Selecting the group shows the parameters in the inspector; changing one runs the command again and replaces the group's contents, as one undo step per edit.
Moving or turning the group moves the generator with it.

A slash in a parameter's label puts it under a heading in the inspector: `Trim/Depth` is **Depth** under **Trim**.
Headings come in the order their first parameters do, after the parameters without one, and material parameters without a heading go under **Materials**.
A heading named after an option of a choice parameter, such as `Spiral`, shows only while that option is picked.

The output can hold entities with their own brushes too, such as the Surf Ramp's `func_illusionary` trim.
Exporters and engine importers see ordinary brushes and entities, so a map made with a generator does not need the plugin to load.

Resizing the group in the views stretches its output, and the group keeps that stretch for every rebuild, so changing a parameter afterwards keeps the new size.
A plugin can fold a resize into the parameters instead, so the inspector shows the new size: build it against the `scalable-plugin` world, which is `plugin` plus the `resize` interface, and implement `scale-params`.
When a resize ends, the editor calls it with the command, its parameters and how far the resize stretched each of the output's own axes (2 is twice as long), then rebuilds the group from the parameters it returns, in the same undo step as the resize.
Return parameters whose output is the stretched output, or as near to it as the command allows; parameters left out keep their values.
Return `none` to keep the stretch on the group, for example for a mirror (a negative scale) or a layout that cannot follow it.
The editor only asks about stretches along the output's own axes; a tilt or a skew always stays on the group.
The SurfsUp plugin's Surf Ramp is a complete example.

## Importers

A manifest's `importers` list file formats the plugin reads, each with an id, a label and its extensions.
They appear under File > Import.
The editor reads the picked file and passes its bytes and file name to `import-file`, so an importer needs no file access of its own.
The output is placed as it is, in map space, in a new layer named after the file.
A point entity named `worldspawn` in the output is not placed: its keys go on the map's world, filling in those the world does not have yet, so a file's level settings (such as Quake's `_sunlight` or `message`) come along without replacing the open map's own.
An entity's `connections` are its outputs (Hammer's I/O), each wiring an output to an input of the entities named `target`, with a parameter, a delay in seconds and how many times it fires (-1 for every time); they show in the inspector's Outputs tab.
A plugin with no importers returns an empty list and an error from `import-file`.

An import's `lighting` carries light the file was compiled with; empty is none.
Today it holds VRAD's lightmaps, which a port keeps in its asset folder as `vrad.lighting` and the baker uses on the faces they still fit.
The layout, little endian: `MCVR`, u32 version 1, u32 face count, then per face the plane (normal and distance, 4 f32), two rows `(a, b, c, d)` (8 f32) taking a map point to its luxel with luxel centers at whole numbers, u32 width, height and outline point count, the outline (3 f32 each), and width x height ColorRGBExp32 luxels row by row.
A displacement's rows are zero and its outline has four points: its luxels spread evenly over the outline, across from the first point to the last and down from the first to the second.
After the faces the blob may go on with light baked per model vertex: a u32 entry count, then per entry a u32 vertex count and that many ColorRGBExp32 colors.
An entity's `vertex_light` key names its entry by index, and its model's `lightmap-uvs` give each vertex's place in the entry as U; the baker copies the entries into the `.mclight` (see [`mclight-format.md`](mclight-format.md)).
After the vertex light, whose entry count is then always written, the blob may end with what the compiled map's sky faces hide: a whole [`.mcsky`](mcsky-format.md), starting at its `MCSK`.
A port keeps that part in its asset folder as `sky.mcsky`, apart from `vrad.lighting`, and packs it with the map.

## Exporters

A manifest's `exporters` list file formats the plugin writes, each with an id, a label and its extensions.
They appear under File > Export, and compile profiles run them with an `export` step (see [`sdk-format.md`](sdk-format.md)).
`export-file` gets the map as `map-data`: worldspawn's key values, then a flat list of nodes (layers, groups, entities and brushes) where each node names its parent by index and parents always come first.
Every brush comes with its faces (three points, material, texture axes, `attrs` and `disp`) and its corners, and every entity with its key values and `connections`.
A face's `disp` always has a power of 1 to 4 and a full grid of heights, with `corners` filled in; a displacement that does not fit its face (one that is not four-cornered, or whose heights do not fill the grid) goes out flat, and the Output panel counts it.
`blend-material` is set only when it is a real second layer: not empty, not the face's own material and not a `tools/` material.
The editor has already resolved prefabs and mirror copies and removed layers left out of exports and everything outside an active cordon, so an exporter writes what it gets.
It returns the file's bytes, and the editor saves them.

## Validators

A plugin that sets `validates` in its manifest is asked to check the map whenever Check for Problems runs.
`validate` gets the same `map-data` an exporter gets and returns a list of issues, each a warning or an error with a message and, when one node is at fault, that node's index in `map-data.nodes`.
The editor lists them with its own problems and selects the node when the user clicks the issue.
A plugin that does not validate returns an empty list.

After a compile profile with an `export` step finishes or fails, the editor gives the plugin that exported the map the same `map-data` and the compilers' output lines through `compile-issues`, and lists what it returns the same way, so a message such as a brush a compiler rejected selects that brush.
An exporter that wants this numbers what it writes by node index, so it can tell which node a compiler's message names.
A plugin returns an empty list when it has nothing to read in a compile's output.

## Materials

A plugin that sets `materials` in its manifest replaces the plain image listing of the SDK's texture folders.
Each material has a name, which is what faces store and what engine importers look up, and a preview: an image path in the asset folders, or an sRGB color.
The Materials panel groups materials by the part of their name before the first `/`; a plugin whose names carry no folder, such as Quake's bare WAD texture names, sets `folder` instead, and the panel shows the material there (the Quake plugin gives each WAD its own folder).
A plugin that returns its own pictures (`pixels`) may shrink them to save memory; it then sets `size` to the texture's real width and height, because texture scales and offsets count real texels.
Importers do the same for the materials they return.
When a map uses a material whose listed picture is smaller than its `size`, the editor asks the plugin's `load-materials` for the full picture of every such material at once, so a big library can list small previews and the views still draw the textures sharp.
A plugin that never shrinks its pictures returns `none` for each name.

`pbr` gives the maps the Lit view shades with, as paths in the asset folders; the editor reads them only when a map uses the material, so listing stays cheap.
Leave it out (`none`) for materials without such maps; they draw fully rough and not metallic.

| Field | Meaning |
|---|---|
| `normal` | Tangent space normal map, green pointing up the picture (OpenGL, as Godot uses) |
| `normal-dx` | The normal map is DirectX style, green pointing down; the editor flips it |
| `roughness`, `metallic`, `ao` | A `channel-map`: a picture's path and the channel (`red`, `green`, `blue`, `alpha` or `gray`) holding the value |
| `roughness-value`, `metallic-value` | Multiply their map, as in Godot, or stand alone without one; 0 to 1 |

Ambient occlusion darkens only ambient light.
A packed occlusion, roughness and metallic picture is one path named three times with the channels `red`, `green` and `blue`.

Three more fields say how the game draws the material:

| Field | Meaning |
|---|---|
| `uv-scale` | How many times the texture repeats across its own texel size, as Godot's `uv1_scale`; the views tile it as densely, ignoring the sign; `none` is once |
| `pixelated` | The game draws it with nearest filtering, so the views do too |
| `blend` | `layer` for a material that can be either layer of a blended displacement, `own` for one that holds two textures and mixes them by vertex weight itself (such as Source's WorldVertexTransition), `unblendable` for one painting refuses |

## Models

The editor reads glTF models itself; a plugin reads the game's own model formats.
A plugin lists the extensions it reads in its manifest's `models`, such as `mdl` and `bsp` for Quake, and the editor then asks it, through `load-model`, for every model path with one of them that an entity's class or `model` key names.
The model comes back as parts, each a list of positions in map units around the entity's origin and facing +X, one UV per position (0 to 1 across the texture, V down), three indices per triangle and an index into the model's `textures`, which are RGBA pictures.
The editor works out the normals and places the model by the entity's `origin`, `angles` or `angle`, and `scale`.
A model's `hulls` are the convex pieces a player collides with in place of its triangles, each a list of corners, as a Source `.phy` keeps them: an empty list collides with nothing, and `none` leaves the triangles to collide.
A part's `lightmap-uvs` without a `lightmap` are a second UV set.
A part's `shading` says how a game lights it: `lit` by the scene, `unlit` not at all, so it shows its texture as it is, or `glow` by the scene with its texture glowing on top.
When the editor saves the model as a `.glb` for a game, such as a ported map's props, the hulls go in its root `extras` as `mapcraft_hulls`, the second UV set in `TEXCOORD_1`, and every material's `extras` set `mapcraft_specular` to 0, since a model that is only pictures has no shine.
An `unlit` part's material carries the `KHR_materials_unlit` extension, and a `glow` part's names its texture as its `emissiveTexture` too.
A model that fails to load shows as the entity's box, with the plugin's message in the Output panel.
A plugin that reads no models leaves `models` empty and returns an error from `load-model`.
The Models tab lists the glTF files in the SDK's model folders and the paths `list-models` returns, such as models packed in a game's archives; a plugin with none returns an empty list.

`load-model` also reads the file an SDK's bake profile leaves (see [`sdk-format.md`](sdk-format.md)), such as a compiled `.bsp`, which the Lit view draws in place of the brushes.
For that, each part names its SDK `material` and can carry a `lightmap`, an index into `textures`, with one `lightmap-uvs` coordinate per position.
The material's sRGB color is multiplied by twice the lightmap's value and clamped, as Quake draws lightmaps, so 128 shows the material as it is; a part without a lightmap shows the material unlit, and sky materials show the sky.
The Quake plugin colors a `.bsp`'s lightmaps from its BSPX `RGBLIGHTING` lump (ericw-tools `light -bspxlit`), else from a `.lit` beside it, else in gray.
It places them by the BSPX `LMSHIFT`, `LMOFFSET`, `LMSTYLE` and `DECOUPLED_LM` lumps when the `.bsp` has them, so lightmaps at other scales than 16 units a luxel line up.
It also reads a Quake 3 `.bsp` that q3map2 compiled, curved patches included, with lightmaps doubled as ioquake3 brightens them, so the Lit view's own doubling shows them at the game's strength.

## Where plugins come from

- An SDK lists the plugin ids it needs in `sdk.toml` (`plugins = ["godot", "surfsup"]`), and MapCraft loads `plugins/<id>.wasm` from the SDK folder.
- Every `.wasm` file in the user's plugins folder is loaded too, whatever the SDK: `~/.local/share/mapcraft/plugins` on Linux, `%LOCALAPPDATA%\mapcraft\plugins` on Windows, `~/Library/Application Support/mapcraft/plugins` on macOS.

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
}

export!(Mine);
```

Build with `cargo build --target wasm32-wasip2 --release`.
The first-party plugins in [`plugins/`](../plugins) are complete examples; `cargo xtask plugins` builds them and copies each into the SDKs that list it.

## Writing a plugin in Python

[`plugins/stairs-py/app.py`](../plugins/stairs-py/app.py) is a staircase generator written in Python.
Build it with [componentize-py](https://github.com/bytecodealliance/componentize-py):

```sh
pip install componentize-py
cd plugins/stairs-py
componentize-py -d ../../wit -w plugin componentize app -o stairs.wasm
```

Then copy `stairs.wasm` into your user plugins folder.
A Python plugin carries its own interpreter, so it is about 18 MB and takes a couple of seconds to load.

## Versioning

The WIT package is `mapcraft:plugin@0.7.0`.
Until 1.0 the API may change between releases, and a plugin built for another API version is not loaded and the Output panel asks for it to be rebuilt.
Version 0.2.0 added face `attrs` and `disp` and material `uv-scale`, `pixelated` and `blend`, so a plugin built for 0.1, in an SDK or in the user's plugins folder, is not loaded and the Output panel asks for it to be rebuilt against 0.2.
Version 0.3.0 added material `folder`, so a plugin built for 0.2 is not loaded until it is rebuilt against 0.3; a plugin that does not group its materials sets it to `none`.
The `resize` interface and the `scalable-plugin` world are an optional part of 0.3.0: the editor uses `resize` when a plugin exports it, so plugins built against `plugin` load as before.
The `embed` interface and the `embedding-plugin` world are an optional part of 0.5.0 in the same way.
Version 0.4.0 added `list-models` and `compile-issues`, so a plugin built for 0.3 is not loaded until it is rebuilt against 0.4; a plugin with no packaged models or compile messages returns empty lists.
Version 0.5.0 added group `hidden` and importer `sdk`, so a plugin built for 0.4 is not loaded until it is rebuilt against 0.5; a plugin whose groups all start visible sets `hidden` to `false`, and an importer whose files belong to no particular SDK sets `sdk` to `none`.
Version 0.6.0 added displacement `offsets`, output `lighting` and model `hulls`, so a plugin built for 0.5 is not loaded until it is rebuilt against 0.6; a plugin with none of them sets `offsets` and `lighting` to empty lists and `hulls` to `none`.
Version 0.7.0 added model part `shading`, so a plugin built for 0.6 is not loaded until it is rebuilt against 0.7; a plugin whose models are all lit by the scene sets it to `lit`.
