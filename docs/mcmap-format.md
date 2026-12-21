# The `.mcmap` format

A `.mcmap` file is UTF-8 JSON.
This page is the reference for importers such as the Godot extension, a Unity importer or game tools.

## Envelope

```json
{
  "format": "mapcraft.map",
  "schema_version": 1,
  "generator": "MapCraft 0.1.0",
  "sdk": "surfsup",
  "map": { "root": { ... }, "tags": [ ... ], "cordons": [ ... ], "extra": { ... } },
  "view": { ... }
}
```

- `format` is always `mapcraft.map`.
- `schema_version` is an integer; readers refuse versions newer than they know.
  MapCraft writes 6 when some group has `"operation": "subtract"` or a `repeat` curve, so older builds refuse it instead of dropping either.
  Otherwise it writes 5 when some displacement has `offsets` (see Displacements).
  Otherwise it writes 4 when some node carries an embedded `shader` (see Embedded shaders), so older builds refuse it instead of dropping the shaders on save.
  Otherwise it writes 3 when the map has a boolean group (see Boolean groups), so older builds refuse it instead of opening an empty group.
  Otherwise it writes 2 when some displacement carries blend data (`blend` weights or a second layer, see Displacements), so older builds refuse a painted map instead of dropping its paint on save; every other map is written as 1.
- `sdk` is the id of the SDK the map was made with and may be missing.
- `view` holds editor state (cameras, layout) and is not part of the map.
- `tags` is a list of `{id, name, color, parent, hidden}`; nodes list the tag ids they carry.
- `cordons` is a list of `{name, bounds: {min, max}, active}` boxes; while one is active, compilers and exporters should keep only what touches an active cordon.
- Unknown keys must be ignored, so newer writers can add data without breaking older readers.

## Nodes

`map.root` is a tree of nodes.
Every node has an `id` (unique integer), a `type`, and optionally `children`, `tags`, `hidden`, `locked`, `extra`, `shader`, `shader_params`, `derived` and `sources`.

| `type` | Fields | Children |
|---|---|---|
| `world` | `classname` (`worldspawn`), `properties` | anything except `world` |
| `layer` | `name`, `color`, `omit_from_export` | groups, entities, brushes, prefabs, paths |
| `group` | `name`, `generator`, `mirror`, `link`, `curve`, `boolean`, `operation` | groups, entities, brushes, prefabs, paths |
| `entity` | `classname`, `properties`, `connections` | brushes (a brush entity) or none (a point entity) |
| `brush` | `faces`, `operation` | none |
| `prefab` | `path`, `origin`, `angles`, `overrides` | none |
| `path` | `points`, `closed` | none |

`properties` is a list of `[key, value]` string pairs in file order; keys can repeat in imported data.
`connections` is a list of `{output, target, input, param, delay, times_to_fire}`; `times_to_fire` of -1 means every time.
A `generator` (`{plugin, command, params, origin, angles, stretch}`) marks a group whose children were produced by a plugin; importers treat them as ordinary children.
`stretch`, when present, is a 3x3 matrix as nine numbers, column by column, applied to the plugin's output before `origin` and `angles` place it: a resize, tilt or mirror that the parameters do not describe.
A prefab's `path` is relative to the map that contains it, and starts with `../` for a map elsewhere in the same project; `angles` are pitch, yaw and roll in degrees.

## Embedded shaders

A node's `shader` is the full source text of a Godot shader (`.gdshader`) stored in the map.
On the `world` node it is a `shader_type sky;` shader that replaces the sky; on a `brush` it is a `shader_type spatial;` shader that draws all of that brush's faces instead of their materials.
MapCraft ignores `shader` on other node types.
Source is at most 256 KiB; MapCraft refuses longer edits, and a longer or broken shader in a file still loads and shows its error in the editor.
A `shader` that is not a string is dropped on load rather than failing the map.

`shader_params` maps uniform names to values that replace the shader's own defaults, as a Godot `ShaderMaterial`'s parameters do:

```json
"shader_params": { "water_color": [0.05, 0.25, 0.6, 0.55], "ripple_strength": 0.08, "ripple_noise": "materials/ripple_noise", "on": true }
```

- `float`, `int` and `uint` uniforms take a number; `bool` takes `true` or `false`.
- Vectors (`vec2` to `vec4`, `ivec`, `uvec`), colors included, take an array of numbers, one per component; `source_color` values are sRGB, as in Godot.
- A `sampler2D` takes a string naming a material exactly as faces name theirs, resolved through the SDK and the map's asset folders and packed into `.mcpck` like face materials; the shader samples its albedo picture.
- A missing entry means the shader's default.
  An entry for a uniform the shader does not declare, or whose value does not fit the uniform's type, is kept as data and ignored when drawing.
- At most 256 entries; names are at most 256 bytes, strings at most 1024 bytes and arrays 1 to 16 finite numbers.
  Entries outside these bounds, nulls and objects are dropped on load.
- Removing a node's shader removes its parameters.
Importers may compile the source with the engine's own shader compiler, for example as a Godot `ShaderMaterial` or `Sky`, and fall back to the face materials when they cannot.
The Godot addon does: the world's shader becomes the sky material of the map's environment, making a `WorldEnvironment` when the map has none, and a brush's shader draws every face of that brush, shared by brushes whose source and `shader_params` match.
It skips a shader longer than 256 KiB or of the wrong `shader_type` with a warning, keeping the default sky or the face materials, and skips a `shader_params` entry the shader does not declare or whose value does not fit the uniform's type.

## Mirror groups

A group with a `mirror` (`{axis, offset, texture_lock}`) is kept symmetric: its children are the edited half, and MapCraft copies them across the plane where coordinate `axis` (`"x"`, `"y"` or `"z"`) equals `offset`.
The writer emits that copy as ordinary children after the originals, each subtree flagged `"derived": true`, with ids and face ids numbered after the map's own.
Importers need not know about mirroring: they treat derived nodes like any others and get the whole symmetric map.
MapCraft drops derived nodes when it reads a file and builds them again from the originals.

How the copy is made:

- Brushes are reflected exactly, so a brush that touches the plane meets its copy with no gap.
  A brush that crosses the plane adds only the part of its reflection it does not already fill, so nothing overlaps and a brush centered on the plane adds nothing.
- With `texture_lock` the copies' textures are mirrored with them; without it they keep the originals' texture axes.
- Point entities get the mirrored `origin`, and their `angles` (or `angle`) turn to face as the reflection does: yaw is reflected across an X or Y plane, and pitch is negated across a Z plane.
  Point entities and prefab instances lying on the plane are not copied, so a light or spawn on the middle line is not doubled.
- Prefab instances are copied as instances at the mirrored origin with mirrored angles; their contents are turned, not flipped.
- A mirror group inside another one is copied as a mirror group across the reflected plane, with its own derived half.

## Linked copies

A group with a `link` (`{source, frame}`) takes part in linked copies; `frame` is a 4 by 4 matrix, 16 numbers in column order.
Without `source` the group is an original, and `frame` moves with it.
With `source` (a group id) the group is a copy: its children are the source's children moved by `frame` times the inverse of the source's frame, written like mirror copies as subtrees flagged `"derived": true`.
Importers treat them like any other nodes; MapCraft drops them on load and builds them again.
A copy of a group that holds copies gets those copies' contents too, and a copy inside a mirror group is mirrored with it.

## Boolean groups

A group with `"boolean": true` cuts and adds brushes: the brushes and groups in it each carry an `operation`, `"add"` (the default, left out) or `"subtract"`, and the group stands for everything that adds less everything that subtracts.
The writer emits that result as ordinary convex brushes, each flagged `"derived": true`, with ids and face ids numbered after the map's own.
Each piece is among the `children` of the group its Add brush is in: the boolean group itself, or a group inside it.
The brushes it was made from go in `sources`, a list of nodes beside `children` that importers skip.
A group inside that held only cutters goes in `sources` whole.
Importers need not know about booleans: walking `children` as usual gives the result and never a Subtract brush.
MapCraft reads `sources` back as the group's first children, drops the derived ones, and builds the result again.

How the result is made:

- A group inside takes part with every brush it stands for, its mirrored half or linked contents included; one that is itself a boolean group is worked out first and takes part with its result.
- Every brush of a group whose `operation` is `"subtract"` cuts; in any other group each brush does what its own `operation` says.
- `operation` means nothing outside a boolean group.
- Each brush that adds is cut by each one that subtracts in turn; the order does not matter.
  Add brushes are not merged with each other, so two that overlap give pieces that overlap.
- A face opened by a cut is the Subtract brush's face turned around, with its material and texture axes.
- Entities, prefabs and paths in it, at any depth, are written as usual and take no part.
- A linked copy of a boolean group cuts its copied brushes the same way.

## Paths and curve groups

A `path` is a curve of cubic Bezier spans that builds nothing by itself, so importers can skip it.
`points` is a list of `{pos, in, out}`: a point and its two handles, all in map space.
Span `i` runs from `points[i].pos` with control points `points[i].out` and `points[i + 1].in` to `points[i + 1].pos`; a `closed` path has one more span from the last point back to the first.
A handle lying on its point makes a sharp corner.

A group with a `curve` holds brushes MapCraft builds from other nodes and rebuilds whenever those nodes or the settings change.
Its children are written as ordinary nodes, so importers treat it like any other group.
`curve.op` says what it builds:

- `sweep` (`{path, faces, segments, twist, scale, bind}`): each face in `faces`, a list of `[node id, face id]` pairs, swept along `path` as a run of convex brushes, `segments` of them per curved span; the cross-section turns `twist` degrees and scales to `scale` by the end.
- `spin` (`{faces, axis, pivot, angle, steps}`): each face turned `angle` degrees about `axis` through `pivot`, one brush per step.
- `array` (`{path, nodes, count, spacing, yaw_only, bind}`): copies of the subtrees under `nodes` along `path`, `count` of them, or one every `spacing` units when that is above zero, each turned with the path or, with `yaw_only`, only about Z.
- `repeat` (`{nodes, copies, offset, turn, pivot}`): `copies` of the subtrees under `nodes`, each one step on from the one before it; a step turns by `turn` degrees about X, then Y, then Z through `pivot`, then moves by `offset`.

`bind` is a 4 by 4 matrix, 16 numbers column by column, that places the sources' center in the frame of the path's start; it is what lets the result follow the path when the path moves.

## Faces

```json
{
  "id": 7,
  "points": [[256, 256, -16], [256, -256, -16], [256, -256, 240]],
  "material": "ramps-orange1",
  "u": {"axis": [0, 1, 0], "offset": 0, "scale": 1},
  "v": {"axis": [0, 0, -1], "offset": 0, "scale": 1},
  "rotation": 0,
  "polygon": [[256, 256, -16], [256, 256, 240], [256, -256, 240], [256, -256, -16]]
}
```

- `points` define the face plane.
  Seen from outside the brush they run clockwise, so the outward normal is `normalize((p0 - p1) x (p2 - p1))`.
- `polygon` is the face's convex polygon, counter-clockwise seen from outside (so it is front-facing for a right-handed, counter-clockwise renderer).
  MapCraft writes it for importers and ignores it when reading the file.
  Faces of invalid brushes have no polygon.
- `covered: true` marks a face wholly hidden by the opposite faces of world brushes that touch it, such as the joins between the pieces of a ramp.
  Importers can leave such faces out of meshes and triangle collision; they still bound the brush.
  Only world brushes, not brushes of entities, cover or are covered, and tool materials and displaced brushes take no part.
  Like `polygon`, it is written for importers and ignored on load.
- Texture coordinates in texels: `u = dot(p, u.axis) / u.scale + u.offset`, likewise for `v`.
  Divide by the texture's width and height for normalized UVs.
  This is the Valve220 and VMF convention.
- `rotation` is informational; the axes already include it.
- `attrs` holds per-face game attributes such as `lightmapscale` or `smoothing_groups` as strings.
  `contents` holds content flags, which the editor's face transfer leaves alone.
  `anti_tile` set to `macro` or `hex` hides the texture's repetition in MapCraft's views and in the Godot importer; any other value, or none, means off, and writers leave the key out rather than writing `off`.
- Face `id`s are unique within a map and stable across saves.

## Displacements

A face with four corners may carry a `disp`: Hammer-style displacement that turns it into a grid of raised vertices.

```json
"disp": {"power": 2, "start": [1024, -128, 0], "heights": [0, 0, 0, 0, 0, 0, 8, 16, 8, 0, ...]},
"disp_vertices": [[1024, -128, 0], [1088, -128, 0], ...]
```

- `power` is 2 to 4; the grid has `2^power + 1` vertices on each side.
- `start` picks the corner the grid starts at: the polygon corner nearest it.
- Vertex `(i, j)` is entry `j * size + i`: `i` steps from the start corner toward the next corner counter-clockwise from outside, and `j` steps from the start corner toward the previous one.
- `heights` has one value per vertex in that order, measured along the face's outward normal.
- `offsets`, when present, has one `[u, v]` per vertex in that order: how far the vertex also moves along the face, `u` toward the next corner and `v` toward the previous one, in map units.
  It is missing when no vertex moves along the face, and maps holding it are schema 5.
- `disp_vertices` is the displaced grid in map space, row by row, written for importers and ignored on read.
- `disp_uv_vertices`, written only when `offsets` is present, is the grid raised by `heights` alone; lay the texture out from these points, so a vertex moved along the face keeps the texture of where it started, as in Source.
  Triangulate cell `(i, j)` with corners `a = (i, j)`, `b = (i + 1, j)`, `c = (i + 1, j + 1)`, `d = (i, j + 1)` as `a b c` and `a c d` when `i + j` is even, else `a b d` and `b c d`; these are counter-clockwise from outside.
- A brush with any displaced face counts only as its displaced faces, as in Source: importers draw and collide with the displaced surfaces and skip the brush's other faces.
  Collide with them as triangles, not as a convex hull.

A displacement can blend a second material into the face's own:

```json
"disp": {"power": 2, "start": [1024, -128, 0], "heights": [...], "blend": [0, 0, 0.5, 1, ...], "blend_material": "nature/grass"}
```

- `blend` has one value per vertex in the same order as `heights`: the second layer's share, 0 for only the face's material and 1 for only the second layer.
  It is missing when every vertex is 0; a missing or short list counts as 0 past its end, and values outside 0 to 1 are clamped.
- `blend_material` names the second layer.
  It counts only when it is not empty, not the face's own material (ignoring case) and not a `tools/` material; otherwise the face shows its own material alone.
- A face may carry `blend` without `blend_material`: its material blends by vertex weight itself, as a Source WorldVertexTransition material does.
- Copying painted terrain to the clipboard and pasting it into an older MapCraft drops the paint, since clipboard text carries no schema version.

## Decals

A point entity of class `decal` lays a material over the faces its box reaches, without cutting them.

| Key | Meaning |
|---|---|
| `origin` | The middle of the picture. |
| `angles` | Pitch, yaw and roll in degrees: at `0 0 0` the decal faces +X, out of its surface, with the picture's right along +Y and its top along +Z. |
| `material` | The material drawn. |
| `width`, `height` | The picture's size in units; 64 when missing. |
| `depth` | How far the box reaches along the facing direction on each side of `origin`; 8 when missing. |
| `uv` | The left, top, right and bottom of the part of the picture shown, as four numbers from 0 to 1; `0 0 1 1` when missing. |
| `order` | 0 to 3; where decals overlap, importers draw the higher one on top. |

A face takes the decal when it is drawn (no tool material, not part of a clip brush), reaches into the box and has a normal within about 72 degrees of the decal's (a dot product of at least 0.3).
The decal is cut to the box and to each such face, and on a displaced face to its triangles.

MapCraft writes the result on the entity as `decal_polygons`, for importers, and ignores it when reading the file:

```json
"decal_polygons": [
  {
    "normal": [0, 0, 1],
    "points": [[0, 0, 0], [64, 0, 0], [64, 64, 0], [0, 64, 0]],
    "uvs": [[0, 1], [1, 1], [1, 0], [0, 0]],
    "brush": 12,
    "face": 5
  }
]
```

- `points` is a convex polygon lying on the face, counter-clockwise seen from the front, and `uvs` holds each point's normalized texture coordinates.
- `normal` is the normal of the face, or of the displaced triangle.
- `brush` is the node id of the brush and `face` the index of the face in its `faces`, the pair [baked lighting](mclight-format.md) names a face by.
  Both are left out for a derived brush, whose id exists only in the written file.
- A decal that touches no face has an empty list.

## Units and axes

Map space is right-handed with Z up.
One unit is one inch; there are 39.37 units per meter.
Godot importers convert a point with `(x, y, z) -> (x, z, -y) / 39.37`.
