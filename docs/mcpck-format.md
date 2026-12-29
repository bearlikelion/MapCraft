# The .mcpck format

A `.mcpck` file carries the pictures and models a map uses that the game does not ship.
It sits beside the map as `<map name>.mcpck`, and the Godot addon reads it whenever it loads `<map name>.mcmap` from a file.
It can also hold the map itself, so one file is the whole level.

Players share packs with each other, so a pack may come from a stranger.
That is why the format is small, uncompressed, and checked before anything in it is used.
If your game loads maps from players, read the [threat model](#threat-model).

## What a pack can hold

| Entry | Holds | Since version |
|---|---|---|
| `materials/<material>.png` or `.jpg` | The picture for a material | 1 |
| `models/<path>.glb` | A binary glTF model | 1 |
| `materials/<material>.json` | A material with more than a picture (see [PBR descriptors](#pbr-descriptors-version-2)) | 2 |
| `textures/<path>.png` or `.jpg` | A picture that a descriptor uses | 2 |
| `map.mcmap` | The map (see [Self-contained maps](#self-contained-maps-version-3)) | 3 |
| `lighting.mclight` | The map's [baked lighting](#baked-lighting-version-4) | 4 |
| `sky.mcsky` | What a ported map's [sky](#sky-version-5) hides | 5 |
| `textures/<path>` named by a model | A picture that models share (see [Shared model pictures](#shared-model-pictures-version-6)) | 6 |

Nothing else may be in a pack: no Godot resources (`.tres`, `.res`, `.scn`, `.tscn`, `.pck`), scripts, shaders, SVG, WebP, glTF text files or native libraries.

`map.mcmap`, `lighting.mclight` and `sky.mcsky` are at the top level, at most once each.
`lighting.mclight` must start with `MCLM` and `sky.mcsky` with `MCSK`.

### Versions

MapCraft writes a newer version only when the pack holds something that needs it.
Packs without it stay readable by older addons, and an older version refuses the newer entries.
Readers refuse versions other than the ones they know; today's readers take 1 to 6.

## Layout

A pack is a header, a table of contents, and the entries' data.
Every integer is little-endian.

| Offset | Size | Field |
|---|---|---|
| 0 | 4 | Magic, the bytes `MCPK` |
| 4 | 4 | Version, `1` to `6` |
| 8 | 4 | Entry count |
| 12 | | Table of contents, one record per entry |

Each record in the table:

| Size | Field |
|---|---|
| 2 | Name length in bytes |
| name length | Name |
| 8 | Offset of the entry's data from the start of the file |
| 8 | Length of the entry's data |

- **Back to back:** the data follows the table in table order.
  Each entry starts where the one before it ends, and the last ends at the end of the file.
- **Not compressed:** PNG, JPEG and GLB are compressed already, and a format without a decompressor cannot hold a decompression bomb.
- **Order:** MapCraft writes entries sorted by name, so the same entries always make the same file.
  Readers accept any order.

## Entries

### How a material is found

A face's material name is looked up as `materials/<name>`, ignoring ASCII case and the extension.

A picture in the pack wins over the game's own material of that name, for this map only.
It becomes a `StandardMaterial3D` with the picture, mipmapped, as its albedo.

### How a model is found

A point entity's `model` value is cleaned up first: trimmed, backslashes turned into slashes, and a leading `res://` or `/` dropped.
When it then ends in `.glb` or `.gltf`, `models/<path>.glb` is looked up ignoring ASCII case.
So `Props\Crate.GLB` and `props/crate.gltf` both find `models/Props/Crate.glb`.

- A model in the pack wins over the game's file at that path, for this map only.
- The exporter packs a `.gltf`, with the buffers and pictures beside it, as one `.glb`.

### Animations

A point entity's `animation` key names one of its model's animations, which the addon plays when the map loads.
The name is tried as written, then as Godot sanitizes animation names.
Its `animation_loop` key sets the loop mode: `linear` (the default), `pingpong` or `none`.

The addon copies that animation into an `AnimationLibrary` named `mapcraft` as `default`, and sets the model's `AnimationPlayer` to autoplay `mapcraft/default`.

## PBR descriptors (version 2)

A descriptor describes a material that is more than one picture.
It is UTF-8 JSON, at most 16 KiB, and has exactly these fields:

```json
{
  "version": 1,
  "albedo": [1.0, 1.0, 1.0, 1.0],
  "roughness": 1.0,
  "metallic": 0.0,
  "emission": [0.0, 0.0, 0.0],
  "textures": {"albedo": "textures/stone.png", "normal": "textures/stone_normal.png"}
}
```

| Field | Range |
|---|---|
| `albedo`, `roughness`, `metallic` | 0 to 1 |
| `emission` | 0 to 64 |
| `textures` | Any of `albedo`, `normal`, `roughness`, `metallic` and `emission` |

- Normal maps use OpenGL conventions; roughness and metallic maps use the red channel.
- Albedo alpha below 1 turns on alpha transparency.
- A texture must name a PNG or JPEG entry under `textures/`, ignoring ASCII case but with its extension.
- A descriptor replaces the plain picture for its material name, so the two cannot be in one pack.
- An invalid descriptor, or one whose textures are missing, gives a missing material and a message.
- The picture limits and the shared pixel budget apply as usual, and nothing loads through `ResourceLoader`.

### Descriptor version 2

It adds these optional fields, and a `height` texture:

| Field | Default | Range | Godot |
|---|---|---|---|
| `emission_energy` | 1 | 0 to 64 | `emission_energy_multiplier` |
| `normal_strength` | 1 | 0 to 16 | `normal_scale` |
| `height_scale` | 1 | -16 to 16 | `heightmap_scale` |
| `height_flip` | false | true or false | `heightmap_flip_texture`: the height texture is a depth map, white lowest |

- A `height` texture turns on height mapping with deep parallax.
- Emission is the emission color plus the emission texture, times `emission_energy`, in Godot and in Lit mode alike.
- The editor writes version 1 unless one of these fields differs from its default or a `height` texture is set, so older addons keep reading plain descriptors.
- A version 1 descriptor with a version 2 field or texture is refused.

### Making one in the editor

- **File > Add Material…**, the Materials tab's **+** button, or dropping pictures on the window makes a descriptor from PBR maps.
  Each picture goes to a slot by the last word of its name: `albedo`, `normal`, `rough`, `metal`, `glow`, `height`, `depth` and the like.
- **Inspect Material**, on a material's right click menu in the Materials tab, edits one in place.
  It checks the values, then writes the file when the pointer is released, so a refused value never reaches the file.
- The shader editor's **Material** tab writes them too.

New files go in the folder beside the saved map (`<map name>/`): `materials/<name>.json`, `textures/<name>_<slot>.png`, and `models/<path>.glb` for **File > Add Model…**.
A name already taken is refused.

To place files by hand, put descriptors in `materials/` and their pictures in `textures/` under one of your custom asset folders.

### What gets packed

The exporter packs the descriptor of every face material, blend layers included, and each picture once.

It also writes a descriptor for any of the map's own materials that the views shade with more than a picture.
A roughness or metallic map kept in a combined picture's green, blue or averaged channels is written out as its own red-channel picture, the only channel these readers take.

### What the editor shows

Custom descriptors appear in the Materials tab and the views, and saving one reloads the project's assets.

- Lit mode uses the normal map at its strength, the roughness and metallic maps, and emission at its energy.
- Height maps show only in Godot.
- Albedo tint also shows in Textured views and thumbnails.
- Shader graphs cannot use descriptors yet.

## Self-contained maps (version 3)

A pack with a `map.mcmap` entry is a whole level in one file.
MapCraft leaves out the map's line breaks and indentation, and refuses a map that is not JSON with `"format": "mapcraft.map"`.
The entry has the same 128 MiB limit as any other, counted after that spacing is gone.

The Godot addon builds it when it is given the pack itself: `load("<name>.mcpck")`, or a `MapCraftMap` node whose `map_file` is the pack.

- It reads the map like a `.mcmap` from a file, never through `ResourceLoader`.
- The map takes pictures and models from the same pack and does not look for another one.
- A pack without a map, opened this way, builds nothing and logs that it holds no map.

## Baked lighting (version 4)

The editor adds the [`.mclight`](mclight-format.md) beside the map only when it was baked from the map being packed.

The Godot addon then:

1. Gives the lightmapped meshes a UV2 from the file's face table, and splits them into one mesh per atlas slice.
2. Adds a `LightmapGI` named `BakedLighting` with the atlas.
3. Sets the `light_environment` sun to static bake mode, so it lights only what moves.

When the world's `lightmap_mode` key is `unshaded`, it adds no `LightmapGI`.
Each lightmapped face is drawn unlit, as its texture times its lightmap.

A damaged entry is reported, and the map falls back to realtime lighting.

## Sky (version 5)

The editor adds the [`sky.mcsky`](mcsky-format.md) it finds in one of the map's asset folders, where importing a Source BSP into another SDK leaves it.

The Godot addon adds a `MapCraftSkyView` named `SkyView` that holds the map's sky faces.
They hide what Source would not have drawn behind them.
The group holding the map's `sky_camera` is drawn as its 3D skybox (see [A ported map's sky](../godot/README.md#a-ported-maps-sky)).

A damaged entry is reported and left out: the map still builds, without its sky faces.

## Shared model pictures (version 6)

Models ported from another game often use the same pictures.
A GLB holds its own copy of each, so a map with many such models could carry one picture dozens of times.

So the editor moves every picture a packed model embeds into a `textures/models/<n>.png` or `.jpg` entry, one per distinct picture.
The model's image becomes a pointer with no buffer view:

```json
{"mimeType": "image/png", "extras": {"mcpck": "textures/models/<n>.png"}}
```

- The name must match a `textures/` entry of the kind its `mimeType` says, ignoring ASCII case but with its extension.
- Before Godot sees the model, the addon puts the picture back: it appends the bytes to the model's BIN chunk as a new buffer view and points the image at it.
- A shared picture counts toward the pixel limit once, however many models use it.

## More detail

## Reading a pack

The Godot addon looks for `<map>.mcpck` whenever it builds a map from a file: `load()`, a `MapCraftMap` node, or an import.
When there is none it reads `<map>.mcpack`, the name older MapCraft versions wrote.

1. The pack's size is checked, then the whole file is read into memory once.
2. The header, the table of contents, the offsets, lengths and names are checked.
   A problem there refuses the whole pack with an error in the log, and the map loads with the game's own materials and models.
3. An entry's content is checked when the map first uses it.
   A picture that fails draws as a missing material, and a model that fails becomes an empty `Node3D`, each with a warning in the log.
   The rest of the pack is still used.

Nothing is extracted to disk, gets a `res://` or `user://` path, or enters the resource cache.
So a pack cannot stand in for the game's files or reach another map.

- **Pictures** decode only through Godot's PNG and JPEG buffer loaders.
- **Models** load through `GLTFDocument.append_from_buffer` with an empty base path and their pictures embedded uncompressed, then `generate_scene`.
  Each model loads once per map, and every entity that uses it gets a copy.

## Writing a pack

MapCraft's writer is `mapcraft_format::pack` in Rust:

| Function | What it does |
|---|---|
| `write(entries: &[(String, Vec<u8>)]) -> Result<Vec<u8>, PackError>` | Builds a pack from `(name, bytes)` entries |
| `save(path, entries)` | Writes one atomically |
| `path_for(map)` | Gives the path beside a map |
| `material_entry(material, picture)`, `model_entry(model)` | Give the entry name the addon looks up |
| `read(bytes)`, `load(path)` | Read a pack back |

The writer runs every reader check on the bytes it made.
So MapCraft never writes a pack the addon would refuse or drop an entry from.

## Names

- A name is 1 to 255 bytes of `A` to `Z`, `a` to `z`, `0` to `9`, space, `_`, `-` and `.`, with `/` between path segments.
- No segment is empty, `.` or `..`, so a name has no leading or trailing slash and no `//`.
- Besides the fixed names above, it starts with `materials/`, `textures/` or `models/` and ends in an extension from the table, in lower case, with at least one character in between.
- Names are unique ignoring ASCII case and the extension, so `materials/Rock.png` and `materials/rock.jpg` cannot share a pack.
- Backslashes, colons, NUL and everything outside ASCII are refused, so a name can never be a drive letter, an absolute path or a way out of the pack.
- Names are only lookup keys: nothing is written to disk under them.

## Pictures

- **Kind:** the content must be the kind of picture the name's extension says.
- **Size:** width and height are each 1 to 4096, read from the header before anything decodes the picture.
- **Total:** all the pictures a map decodes from its pack, the ones inside models included, add up to at most 268,435,456 pixels: sixteen 4096 by 4096 pictures.
- **PNG:** it starts with the PNG signature and then its `IHDR` chunk, which gives the size.
- **JPEG:** it starts with `FF D8`, and its markers are walked to its one frame header.
  Baseline, extended and progressive frames (`SOF0` to `SOF2`) are allowed; lossless, hierarchical and arithmetic ones are refused.
  Every segment ends inside the file, and there are at most 64 scans.

## Models

### The GLB file

- It starts with `glTF`, version 2, and the length in its header is the entry's length.
- Its JSON chunk comes first, at most 2 MiB.
- At most one BIN chunk follows, and ends exactly at the end of the entry.

### What the JSON may hold

| Part | Rules |
|---|---|
| The whole | An object nested at most 64 deep |
| Buffers | At most one, with no `uri` and a `byteLength` that fits in the BIN chunk |
| Buffer views | On buffer 0 and inside it; a `byteStride` is 4 to 252 |
| Images | No `uri`; a buffer view or a shared picture (version 6); a `mimeType` of `image/png` or `image/jpeg` that matches the bytes |
| Nodes | Children exist; no node has two parents or is its own ancestor; nested at most 64 deep |
| Skins | Joints are distinct nodes that exist, and so does `skeleton`; a node's `skin` exists |
| Cameras | None |
| `extras` | Allowed; Godot keeps them as `extras` metadata on the nodes and resources it makes |

- **Accessors** each name a buffer view, have no `sparse`, and read only inside their view.
  They use one of glTF's six component types and the type `SCALAR`, `VEC2`, `VEC3`, `VEC4` or `MAT4`, and hold 1 to 4,194,304 elements.
- **Mesh primitives** have no morph targets, and their attributes and `indices` name accessors.
  Counting an accessor's elements times its components each time a primitive uses it, all primitives add up to at most 16,777,216 values.
- **Skins** with `inverseBindMatrices` use a `MAT4` accessor with one element per joint.
- **Extensions** are allowed only from this list, in `extensionsUsed`, `extensionsRequired` and every `extensions` object: `KHR_materials_emissive_strength`, `KHR_materials_unlit`, `KHR_mesh_quantization` and `KHR_texture_transform`.

### Animations

- A channel targets an existing node's `translation`, `rotation` or `scale`, never `weights`.
- Its sampler exists, with an `interpolation` of `LINEAR`, `STEP` or `CUBICSPLINE`.
- The input is a `SCALAR` accessor.
  The output has 3 components (4 for `rotation`) and as many elements as the input, or three times as many for `CUBICSPLINE`.
- Counting each channel's input elements plus its output values, all channels add up to at most 16,777,216 values.

The exporter drops morph targets, and the animation channels that drive them, before it writes a model.

## Limits

`crates/format/src/pack.rs` and `godot/src/mapcraft_pack.cpp` each keep these in one place, with the same values.

| Pack | Limit |
|---|---|
| Pack size | 1 GiB |
| Entries | 1024 |
| Name length | 255 bytes |
| Entry size | 128 MiB |

| Pictures | Limit |
|---|---|
| Width and height | 4096 |
| Pixels decoded per map | 268,435,456 |
| JPEG scans | 64 |

| Models | Limit |
|---|---|
| GLB JSON chunk | 2 MiB |
| JSON nesting | 64 |
| Nodes | 4096 |
| Node nesting | 64 |
| Meshes | 1024 |
| Mesh primitives | 4096 |
| Accessors | 16,384 |
| Buffer views | 16,384 |
| Materials | 1024 |
| Textures | 1024 |
| Images | 256 |
| Buffers | 1 |
| Animations | 256 |
| Animation channels | 16,384 |
| Skins | 256 |
| Elements per accessor | 4,194,304 |
| Mesh values per model | 16,777,216 |
| Animation values per model | 16,777,216 |

An entry could hold 64 MiB before MapCraft 0.8.0, so an older addon refuses a pack with a larger one.

## Threat model

This part is for anyone who changes the readers, or ships a game that loads maps from players.

### What an attacker controls

A shared map is a folder its author fills: the `.mcmap`, the `.mcpck` and any other file they like.
In the pack that means every byte: the header, the names, offsets and lengths, every picture header and pixel, and all of a model's JSON and binary data.

### What each check stops

| Check | What it stops |
|---|---|
| Size limits, checked before anything is allocated | A header that claims a huge entry count, entry, pack or GLB JSON chunk |
| Entries back to back, with bounds checked by subtraction | Overlapping entries, entries past the end, and offsets that overflow when added to a length |
| Allowed names only | Path traversal, absolute paths, drive letters, NUL truncation and look-alike Unicode |
| Allowed extensions and magic bytes | Godot resources, scenes and scripts, so nothing in a pack can run code; SVG and WebP decoders never see its bytes |
| Picture size limits and the pixel budget | Decompression bombs: a tiny file whose header claims a vast picture |
| The JPEG scan limit | Progressive JPEGs whose thousands of scans each pass over the whole picture |
| No `uri` on buffers and images, and an empty base path | Every file read |
| Allowed glTF extensions only | Extensions Godot acts on without checking `extensionsUsed`, such as lights and node visibility, and ones that make physics bodies or decode other picture formats |
| Animations that reach only the model's own nodes, and no cameras | A track that moves something outside the model, or a model that takes the view |
| Matching each sampler's output count to its input | Godot's track builder reading outside its arrays |
| The node check | A parent loop, which makes Godot's glTF importer loop forever |
| Accessor limits, the mesh budget and the animation budget | Memory bombs |
| Never registering pack content | A pack that replaces the game's assets for other maps |

Why some of these matter in Godot:

- Godot's own GLB reader allocates the JSON chunk's length straight from the header.
- It reads a buffer `uri` as a file, and loads an image `uri` through `ResourceLoader`, which can load a scene or a script.
- It decodes an accessor into arrays sized by its element count.
  A sparse accessor, or one without a buffer view, makes a zero-filled array from its count alone, and one shared by many primitives is decoded once for each.

### What is still trusted

- Godot's libpng and libjpeg-turbo, on pictures that passed the header checks.
- Godot's glTF importer, for everything the checks let through.
  That includes checking that indices, materials, textures and node meshes exist, and building materials and textures.
- Any `GLTFDocumentExtension` the game itself registers.
- Godot's JSON parser; the addon checks the same parse of the same text that the glTF importer makes.

### Beyond the pack

Godot runs a resource's scripts while it loads the resource.
A `.tscn`, `.scn`, `.tres` or `.res` can carry a built-in script whose `_init` runs before any code can look at what was loaded.
So every string in a map that becomes a `ResourceLoader` path can be used for an attack, not only the pack.

**Prefabs.**
The addon used to load a prefab's path through `ResourceLoader` wherever it pointed.
A map could name a `.tscn` with a built-in script beside it, or plant `<prefab>.mcmap.remap` or `.import` to turn a `.mcmap` path into one.
Now it builds a prefab from its `.mcmap` file's bytes with the same builder, never through `ResourceLoader`.
It goes up to 16 prefabs deep and 256 prefab copies per map, and leaves out a prefab that contains itself.

**Names inside `res://`.**
Godot keeps a leading `..` in a `res://` path.
An exported game looks up a `res://` file its packs lack in its working folder, often the game's install folder.
So a model path like `../../downloads/x.tscn` could reach a scene in a folder of downloaded maps.
Before it builds a path from a model path (less a leading `res://` or `/`), a material name or an SDK name, the addon refuses one with an empty, `.` or `..` segment, a segment ending in a dot or space, or a `\`, `:` or control character.

**The map itself.**
`load()` and `ResourceLoader` follow a `<map>.mcmap.remap` or `<map>.mcmap.import` beside the map to any resource, scripts included, before the addon is ever called.

> [!WARNING]
> Build maps downloaded from players with a `MapCraftMap` node, which reads the file itself, and not with `load()`.

### What the addon cannot close

Materials and models the map names by path still load through `ResourceLoader` from inside `res://`.
That is safe only while everything in `res://` is the game's own.

A game that mounts a player's `.pck` into `res://` with `ProjectSettings.load_resource_pack` lets that pack add `.tscn`, `.tres`, `.res`, `.remap` and `.import` files there.
A map that names one of them runs its scripts.
Blocking `.gd` files in the pack does not help, since scripts can be built into scenes and resources.
SurfsUp's support for `.pck` maps does this, so it stays a risk no check in the addon can remove.

Games should:

- stop mounting packs from untrusted sources;
- build downloaded maps from bytes with a `MapCraftMap` node;
- ship custom pictures and models in a `.mcpck`, which never registers anything in `res://`.
