# The .mcmap format

A `.mcmap` file is a MapCraft map, saved as UTF-8 JSON.
This page is for anyone who reads one: an importer for a game engine, or a tool of your own.

## Write an importer

You can ignore most of this page to get a map on screen:

1. Check that `format` is `mapcraft.map` and that you know the `schema_version`.
2. Walk the tree from `map.root` through each node's `children`.
   Skip keys you don't know, and `path` nodes.
3. For each brush, draw each face's `polygon` with its `material`, and work out UVs from `u` and `v`.
   Leave out faces with `covered: true`.
4. For each entity, read its `classname` and `properties`.
5. Convert every point to your engine's axes and scale (see [Units and axes](#units-and-axes)).

MapCraft has already worked out mirror groups, linked copies, boolean groups and curves.
Their results are ordinary `children`, so an importer needs no code for them.

Then add what your maps use: [displacements](#displacements), [decals](#decals), [embedded shaders](#embedded-shaders) and prefabs.

## Units and axes

Map space is right-handed with Z up.
One unit is one inch, and 39.37 units are a meter.

Godot importers convert a point with `(x, y, z) -> (x, z, -y) / 39.37`.

<a id="envelope"></a>

## The top level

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

| Key | Holds |
|---|---|
| `format` | Always `mapcraft.map` |
| `schema_version` | An integer; refuse versions newer than you know |
| `sdk` | The id of the SDK the map was made with; may be missing |
| `map.root` | The tree of nodes |
| `map.tags` | A list of `{id, name, color, parent, hidden}`; nodes list the tag ids they carry |
| `map.cordons` | A list of `{name, bounds: {min, max}, active}` boxes; while one is active, compilers and exporters keep only what touches it |
| `view` | Editor state such as cameras and layout; not part of the map |

Ignore unknown keys, so newer versions can add data without breaking your reader.

### Schema versions

MapCraft writes the lowest number that fits what the map uses.
An older build then refuses a map it would damage by saving it.

| Version | The map has |
|---|---|
| 1 | None of the things below |
| 2 | A displacement with blend data: `blend` weights or a second material |
| 3 | A boolean group |
| 4 | A node with an embedded `shader` |
| 5 | A displacement with `offsets` |
| 6 | A group with `"operation": "subtract"`, or a `repeat` curve |
| 7 | A `tube` curve |

A map that has several takes the highest number.

## Nodes

Every node has an `id` (a unique integer) and a `type`.
It may also have `children`, `tags`, `hidden`, `locked`, `extra`, `shader`, `shader_params`, `derived` and `sources`.

| `type` | Fields | Children |
|---|---|---|
| `world` | `classname` (`worldspawn`), `properties` | anything except `world` |
| `layer` | `name`, `color`, `omit_from_export` | groups, entities, brushes, prefabs, paths |
| `group` | `name`, `generator`, `mirror`, `link`, `curve`, `boolean`, `operation` | groups, entities, brushes, prefabs, paths |
| `entity` | `classname`, `properties`, `connections` | brushes (a brush entity) or none (a point entity) |
| `brush` | `faces`, `operation` | none |
| `prefab` | `path`, `origin`, `angles`, `overrides` | none |
| `path` | `points`, `closed` | none |

### Entity keys

- `properties` is a list of `[key, value]` string pairs in file order.
  Keys can repeat in imported data.
- `connections` is a list of `{output, target, input, param, delay, times_to_fire}`.
  A `times_to_fire` of -1 means every time.

### Prefabs

A prefab's `path` is relative to the map that contains it, and starts with `../` for a map elsewhere in the same project.
Its `angles` are pitch, yaw and roll in degrees.

### Generator groups

A `generator` (`{plugin, command, params, origin, angles, stretch, texture}`) marks a group whose children a plugin made.
Importers treat them as ordinary children.
A `path` among them is the one the output was built along, which the editor keeps when it rebuilds the rest.

`stretch`, when present, is a 3x3 matrix as nine numbers, column by column.
It holds a resize, tilt or mirror that the parameters do not describe, and applies to the plugin's output before `origin` and `angles` place it.

`texture`, when present, is the `{material, scale}` that was picked when the group was placed.
The editor uses it for output that names no material each time it rebuilds the group.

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

| Key | Meaning |
|---|---|
| `id` | Unique within the map and stable across saves |
| `points` | Three points on the face's plane, clockwise seen from outside the brush |
| `polygon` | The face's corners, counter-clockwise seen from outside |
| `material` | The material's name |
| `u`, `v` | The texture axes |
| `rotation` | For information only; the axes already include it |
| `covered` | `true` on a face that touching brushes hide completely |
| `attrs` | Game attributes, such as `lightmapscale` or `smoothing_groups`, as strings |
| `extra` | Notes for the editor: on a generator's face, `part` names the part of the output it is, and `painted` says what was changed by hand (1 material, 2 alignment, 4 attributes, added up) |

### Shape

- The outward normal is `normalize((p0 - p1) x (p2 - p1))`.
- `polygon` is convex, and faces front in a right-handed, counter-clockwise renderer.
  A face of an invalid brush has none.
- MapCraft writes `polygon` and `covered` for importers, and ignores them when it reads the file.

### Covered faces

A covered face lies wholly behind the opposite faces of world brushes that touch it, such as the joins between the pieces of a ramp.
Leave it out of meshes and triangle collision; it still bounds the brush.

Only world brushes cover or are covered, not brushes of entities.
Tool materials and displaced brushes take no part.

### Texture coordinates

In texels, `u = dot(p, u.axis) / u.scale + u.offset`, and the same for `v`.
Divide by the texture's width and height for normalized UVs.
This is the Valve220 and VMF convention.

### Attributes

- `contents` holds content flags, which the editor's face transfer leaves alone.
- `anti_tile` set to `macro` or `hex` hides the texture's repetition, in MapCraft's views and in the Godot importer.
  Any other value, or none, means off; writers leave the key out and never write `off`.

## Displacements

A displacement turns a four-cornered face into a grid of raised points, as Hammer does.
The face carries it as `disp`:

```json
"disp": {"power": 2, "start": [1024, -128, 0], "heights": [0, 0, 0, 0, 0, 0, 8, 16, 8, 0, ...]},
"disp_vertices": [[1024, -128, 0], [1088, -128, 0], ...]
```

An importer can draw `disp_vertices` as they are.

| Key | Meaning |
|---|---|
| `power` | 1 to 4; the grid has `2^power + 1` vertices on each side |
| `start` | The grid starts at the polygon corner nearest this point |
| `heights` | One value per vertex, measured along the face's outward normal |
| `offsets` | When present, one `[u, v]` per vertex: how far it also moves along the face, in map units |
| `disp_vertices` | The finished grid in map space, row by row |
| `disp_uv_vertices` | Written only with `offsets`: the grid raised by `heights` alone |

MapCraft writes `disp_vertices` and `disp_uv_vertices` for importers and ignores them when it reads the file.

### Vertex order

Vertex `(i, j)` is entry `j * size + i`.

- `i` steps from the start corner toward the next corner, counter-clockwise from outside.
- `j` steps from the start corner toward the previous corner.
- In `offsets`, `u` goes toward the next corner and `v` toward the previous one.

### Triangles

Give cell `(i, j)` the corners `a = (i, j)`, `b = (i + 1, j)`, `c = (i + 1, j + 1)` and `d = (i, j + 1)`.

| `i + j` | Triangles |
|---|---|
| Even | `a b c` and `a c d` |
| Odd | `a b d` and `b c d` |

These are counter-clockwise from outside.

- **Textures:** lay them out from `disp_uv_vertices` when they are present.
  A vertex moved along the face then keeps the texture of where it started, as in Source.
- **The rest of the brush:** a brush with any displaced face counts only as its displaced faces, as in Source.
  Draw and collide with those, and skip its other faces.
- **Collision:** use the triangles, not a convex hull.

### Blend a second material

```json
"disp": {"power": 2, "start": [1024, -128, 0], "heights": [...], "blend": [0, 0, 0.5, 1, ...], "blend_material": "nature/grass"}
```

- `blend` has one value per vertex, in the same order as `heights`: 0 shows only the face's material and 1 only the second one.
  It is missing when every vertex is 0.
  Past the end of a short list the value is 0, and values outside 0 to 1 are clamped.
- `blend_material` names the second material.
  It counts only when it is not empty, not the face's own material (ignoring case) and not a `tools/` material.
- A face may have `blend` without `blend_material`.
  Its material then blends by vertex weight itself, as a Source WorldVertexTransition material does.

Clipboard text carries no schema version, so painted terrain copied into an older MapCraft loses its paint.

## Decals

A point entity of class `decal` lays a material over the faces its box reaches, without cutting them.

| Key | Meaning |
|---|---|
| `origin` | The middle of the picture |
| `angles` | Pitch, yaw and roll in degrees |
| `material` | The material drawn |
| `width`, `height` | The picture's size in units; 64 when missing |
| `depth` | How far the box reaches along the facing direction on each side of `origin`; 8 when missing |
| `uv` | The left, top, right and bottom of the part of the picture shown, from 0 to 1; `0 0 1 1` when missing |
| `order` | 0 to 3; where decals overlap, draw the higher one on top |

At angles `0 0 0` a decal faces +X, out of its surface, with the picture's right along +Y and its top along +Z.

### Which faces take it

A face takes the decal when all of these hold:

- It is drawn: no tool material, and not part of a clip brush.
- It reaches into the box.
- Its normal is within about 72 degrees of the decal's (a dot product of at least 0.3).

The decal is cut to the box and to each such face, and on a displaced face to its triangles.

### The finished pieces

MapCraft writes the cut pieces on the entity as `decal_polygons`, so an importer only has to draw them.
It ignores them when it reads the file.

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

| Key | Meaning |
|---|---|
| `points` | A convex polygon on the face, counter-clockwise seen from the front |
| `uvs` | Each point's normalized texture coordinates |
| `normal` | The normal of the face, or of the displaced triangle |
| `brush`, `face` | The brush's node id and the face's index in its `faces`, as [baked lighting](mclight-format.md) names a face |

`brush` and `face` are left out for a derived brush, whose id exists only in the written file.
A decal that touches no face has an empty list.

## Embedded shaders

A node's `shader` is the full source text of a Godot shader (`.gdshader`).

| On | Kind | What it does |
|---|---|---|
| The `world` node | `shader_type sky;` | Replaces the sky |
| A `brush` | `shader_type spatial;` | Draws all of that brush's faces in place of their materials |

MapCraft ignores `shader` on other node types.

- Source is at most 256 KiB, and MapCraft refuses longer edits.
- A longer or broken shader in a file still loads, and shows its error in the editor.
- A `shader` that is not a string is dropped on load, and the map still opens.

### Shader parameters

`shader_params` maps uniform names to values that replace the shader's own defaults, as a Godot `ShaderMaterial`'s parameters do:

```json
"shader_params": { "water_color": [0.05, 0.25, 0.6, 0.55], "ripple_strength": 0.08, "ripple_noise": "materials/ripple_noise", "on": true }
```

| Uniform | Value |
|---|---|
| `float`, `int`, `uint` | A number |
| `bool` | `true` or `false` |
| `vec2` to `vec4`, `ivec`, `uvec`, colors | An array of numbers, one per component; `source_color` values are sRGB, as in Godot |
| `sampler2D` | A material's name, exactly as faces name theirs; the shader samples its albedo picture |

- A missing entry means the shader's default.
- An entry the shader does not declare, or whose value does not fit, is kept as data and ignored when drawing.
- Materials named here are found through the SDK and the map's asset folders, and packed into `.mcpck` like face materials.
- At most 256 entries; names are at most 256 bytes, strings at most 1024 bytes and arrays 1 to 16 finite numbers.
  Entries outside these bounds, nulls and objects are dropped on load.
- Removing a node's shader removes its parameters.

### In an importer

Compile the source with your engine's own shader compiler if it has one, and fall back to the face materials when it cannot.

The Godot addon does this:

- The world's shader becomes the sky material of the map's environment.
  A map without an environment gets a `WorldEnvironment`.
- A brush's shader draws every face of that brush.
  Brushes whose source and `shader_params` match share it.
- A shader over 256 KiB or of the wrong `shader_type` is skipped with a warning, and the default sky or the face materials stay.
- A `shader_params` entry the shader does not declare, or whose value does not fit, is skipped too.

## More detail

## How derived nodes work

Some groups hold brushes MapCraft works out from others.
The writer adds the results as ordinary nodes flagged `"derived": true`, with ids and face ids numbered after the map's own.

Importers treat derived nodes like any others.
MapCraft drops them when it reads a file and builds them again from the originals.

The next four sections say how each kind is made.
You need them only to edit such groups yourself.

## Mirror groups

A group with a `mirror` (`{axis, offset, texture_lock}`) is kept symmetric.
Its children are the edited half.
MapCraft copies them across the plane where coordinate `axis` (`"x"`, `"y"` or `"z"`) equals `offset`, and writes the copy after the originals.

- **Brushes** are reflected exactly, so one that touches the plane meets its copy with no gap.
  One that crosses the plane adds only the part of its reflection it does not already fill, so nothing overlaps.
- **Textures** are mirrored with `texture_lock`; without it the copies keep the originals' texture axes.
- **Point entities** get the mirrored `origin`, and their `angles` (or `angle`) turn to face as the reflection does.
  Yaw is reflected across an X or Y plane, and pitch is negated across a Z plane.
- **Prefabs** are copied as instances at the mirrored origin with mirrored angles; their contents are turned, not flipped.
- **On the plane:** point entities and prefabs lying on it are not copied, so a light on the middle line is not doubled.
- **A mirror group inside another** is copied as a mirror group across the reflected plane, with its own derived half.

## Linked copies

A group with a `link` (`{source, frame}`) takes part in linked copies.
`frame` is a 4 by 4 matrix, 16 numbers in column order.

- Without `source` the group is an original, and `frame` moves with it.
- With `source` (a group id) the group is a copy.
  Its children are the source's children moved by `frame` times the inverse of the source's frame.

A copy of a group that holds copies gets those copies' contents too, and a copy inside a mirror group is mirrored with it.

## Boolean groups

A group with `"boolean": true` cuts and adds brushes.
Each brush and group in it has an `operation`: `"add"` (the default, left out) or `"subtract"`.
The group stands for everything that adds, less everything that subtracts.

### In the file

- The result is written as convex brushes flagged `"derived": true`.
  Each piece is among the `children` of the group its Add brush is in: the boolean group itself, or a group inside it.
- The brushes it was made from go in `sources`, a list of nodes beside `children` that importers skip.
  A group inside that held only cutters goes in `sources` whole.

Walking `children` as usual gives the result and never a Subtract brush.
MapCraft reads `sources` back as the group's first children, drops the derived ones, and builds the result again.

### How the result is made

- A group inside takes part with every brush it stands for, its mirrored half or linked contents included.
  One that is itself a boolean group is worked out first and takes part with its result.
- Every brush of a group whose `operation` is `"subtract"` cuts.
  In any other group each brush does what its own `operation` says.
- Each brush that adds is cut by each one that subtracts, and the order does not matter.
- Add brushes are not merged, so two that overlap give pieces that overlap.
- A face opened by a cut is the Subtract brush's face turned around, with its material and texture axes.
- Entities, prefabs and paths in it, at any depth, are written as usual and take no part.
- A linked copy of a boolean group cuts its copied brushes the same way.

`operation` means nothing outside a boolean group.

## Paths and curve groups

A `path` is a curve that builds nothing by itself, so importers can skip it.

`points` is a list of `{pos, in, out}`: a point and its two handles, all in map space.
Span `i` is a cubic Bezier from `points[i].pos` to `points[i + 1].pos`, with control points `points[i].out` and `points[i + 1].in`.
A `closed` path has one more span, from the last point back to the first.
A handle lying on its point makes a sharp corner.

### Curve groups

A group with a `curve` holds brushes MapCraft builds from other nodes, and rebuilds whenever those nodes or the settings change.
Its children are written as ordinary nodes.

| `curve.op` | Settings | Builds |
|---|---|---|
| `sweep` | `{path, faces, segments, twist, scale, bind}` | Each face swept along `path` as a run of convex brushes |
| `spin` | `{faces, axis, pivot, angle, steps}` | Each face turned `angle` degrees about `axis` through `pivot`, one brush per step |
| `array` | `{path, nodes, count, spacing, yaw_only, bind}` | Copies of `nodes` along `path` |
| `repeat` | `{nodes, copies, offset, turn, pivot}` | `copies` of `nodes`, each one step on from the one before |
| `tube` | `{path, width, height, sides, wall, opening, floor, segments, inside, outside, scale}` | A hollow tube along `path` |

- `faces` is a list of `[node id, face id]` pairs, and `nodes` a list of subtrees.
- **Sweep:** each curved span gets `segments` brushes.
  The cross-section turns `twist` degrees and scales to `scale` by the end.
- **Array:** there are `count` copies, or one every `spacing` units when that is above zero.
  Each turns with the path or, with `yaw_only`, only about Z.
- **Repeat:** a step turns by `turn` degrees about X, then Y, then Z through `pivot`, then moves by `offset`.
- **Tube:** `sides` walls, `wall` thick, stand inside a cross-section `width` by `height`, with `segments` brushes per curved span.
  `opening` degrees are cut out of the top.
  Walls flatter than `floor` degrees make way for a V that reaches below `height`.
  `inside` and `outside` are materials, and `scale` is their texture scale.
  The `path` is usually a child of the group.
- `bind` is a 4 by 4 matrix, 16 numbers column by column.
  It places the sources' center in the frame of the path's start, which lets the result follow the path when the path moves.
