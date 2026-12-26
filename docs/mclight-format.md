# The .mclight lightmap format

A `.mclight` file holds a map's baked lighting, made by MapCraft's baker (`crates/light`, `mapcraft-cli bake`).
It sits beside the `.mcmap` it was baked from and goes into the map's `.mcpck`.

Each drawn brush face has its own rectangle of luxels (lightmap pixels) in a big shared picture.
They are stored the way Godot's directional lightmaps store them, so an importer can hand them to `LightmapGIData` unchanged.

## What the file holds

In this order, all little endian:

1. [Header](#header): the version, the map it belongs to, and the counts.
2. [Face table](#face-table): where each face's light is.
3. [Texels](#texels): the light itself, compressed.
4. [Vertex light](#vertex-light): light for models, when the map has some.

## Header

| Bytes | Type | Field |
|---|---|---|
| 4 | `MCLM` | Magic |
| 4 | u32 | Version, currently 2 |
| 8 | u64 | Fingerprint of the map it was baked from |
| 4 | u32 | Slice size: slices are this many texels square, at most 8192 |
| 4 | u32 | Slice count, at most 64 |
| 4 | u32 | Face count, at most 4,000,000 |

Readers refuse any version but 2, because version 1 stored the L1 layers along the map's axes.

### The fingerprint

If the map's fingerprint differs from the file's, the map or its bake settings changed since the bake.

The fingerprint is FNV-1a over:

- every brush's node id, face points, material, the light that material gives off, and `lightmapscale`;
- the keys of worldspawn and every `light*` entity;
- the settings it was baked at: luxel size, slice size, bounces, rays, sun samples, ray bias, extra samples, softening, bounce color, bounce scale when it is not 1, and dirt when it is on.

## Face table

One 48-byte entry per face that has a lightmap:

| Bytes | Type | Field |
|---|---|---|
| 8 | u64 | Brush node id |
| 4 | u32 | Face index in the brush |
| 4 | u32 | Slice |
| 32 | 8 x f32 | Two rows `(a, b, c, d)` that take a map point to its UV in the slice |

A vertex at map position `(x, y, z)` gets `u = a x + b y + c z + d` from the first row and `v` from the second.
Both go from 0 to 1 across the slice.

- A face lit the same everywhere has rows `(0, 0, 0, d)`, which point every vertex at the middle of one texel.
- Faces hidden between brushes, tool faces and displacements have no entry.

## Texels

A u64 gives the length of the zlib stream that follows, which Godot's `PackedByteArray.decompress` reads with `COMPRESSION_DEFLATE`.
It inflates to `slice count x 4 x size x size` u32 texels: for each slice, four layers, each row by row from the top.

### One texel

Each texel is RGBE9995 (Godot's `Image.FORMAT_RGBE9995`):

| Bits | Holds |
|---|---|
| 0 to 8 | Red |
| 9 to 17 | Green |
| 18 to 26 | Blue |
| 27 to 31 | A shared exponent |

A color is worth `mantissa x 2^(exponent - 24)`.

### The four layers

They are Godot's L1 spherical harmonics, in Godot's order:

| Layer | Holds |
|---|---|
| 1 | L0: the light as it is, linear |
| 2 | L1 along Y |
| 3 | L1 along Z |
| 4 | L1 along X |

Each L1 layer is divided by 8 times L0 and shifted by 0.5, so it fits 0 to 1.

The axes are Godot's, Y up: Godot's X is the map's X, its Y the map's Z, and its Z the map's -Y.

### How a face looks

Godot shows a face with normal `n` (in those axes) as `L0 + 4 L0 (y' n.y + z' n.z + x' n.x)`, then multiplies by the surface's albedo.
Here `y'` is `(layer 2 - 0.5) x 2`, and the same for the others.

Values are in Godot's light units: a white face square to a sun of energy 1 reads 1.

## Vertex light

A file may end with light baked per model vertex, which a ported map brings for its props.

| Type | Field |
|---|---|
| u32 | Entry count |
| u32 per entry | Vertex count |
| RGBE9995 per vertex | Color, linear like the texels |

- An entity's `vertex_light` key names its entry by index, counted from 0.
- The U of a vertex's second UV set is its color's index in that entry, as a whole number.
- A file without any ends at the texels, and a reader that does not know this table stops there.
