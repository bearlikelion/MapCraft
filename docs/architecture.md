# Architecture

MapCraft is a stack of Rust crates: math at the bottom, the window at the top.
This page says what each part does and where to find it.

## How an edit travels

1. A menu, a shortcut or the command line runs a command by its id.
2. The command makes a list of node changes, and `engine::Session::apply` makes them as one transaction.
3. The map changes, and the scene the views draw is rebuilt from it.
4. Undo swaps the old nodes back.

## Layers

A crate may use only crates in the layers below it.
`cargo xtask layers` checks this table; add a new crate to it and to `LAYERS` in `xtask/src/main.rs`.

| Layer | Crates | Notes |
|---|---|---|
| L0 | `geom` | Math and the brush kernel |
| L1 | `map`, `fgd` | Document model, entity definitions |
| L2 | `format`, `light`, `sdk` | `.mcmap` files, lightmap baking, SDK manifests and assets |
| L3 | `plugin-host`, `render` | WebAssembly plugins, wgpu renderer |
| L4 | `engine` | Session, commands, undo, selection |
| L5 | `sdk-manager` | SDK registries, installs, packaging and checks |
| L6 | `ui` | egui shell |
| L7 | `mapcraft`, `cli` | Binaries |

Nothing below L6 may depend on egui, eframe, egui-wgpu, winit, rfd, muda or craft-ui.

## The map

### Document model

A map is a tree of nodes owned by `map::Map`.
Each node has a stable `NodeId`.

| Node | What it is |
|---|---|
| `World` | The root, worldspawn |
| `Layer` | A top-level folder, directly under the world; a node is in one at most |
| `Group` | Groups anything; it can carry a generator (plugin, command, params) |
| `Entity` | Keys, I/O connections and, for brush entities, brushes |
| `Brush` | Faces |
| `Prefab` | An instance of another `.mcmap`, with a transform and changes per node |

- **Tags** are labels; a node can have many (Hammer visgroups, Godot groups).
- **Faces** have stable ids, because Source overlays refer to them.
- **`extra`** maps on the map, nodes and faces keep data a plugin needs back but the core does not know.
- **Decals** are point entities of class `decal`.
  `map::decal` cuts the rectangle to the drawn brush faces inside its box.
  The renderer, the `.mcmap` writer (as `decal_polygons`) and every importer use that one projection.

### Brushes

A brush is a convex solid stored as its faces.
Each face has three points that define its plane, plus its material and texture axes.

When a file is read, only the plane points count.
Each face's polygon is worked out from them, by clipping a world-sized cube by every face plane (`geom::Polyhedron`).
A face whose plane cuts nothing away is dropped.

### Coordinates

Map space is right-handed with Z up, as in Source, Quake and SurfsUp.
1 unit is 1 inch, and 39.37 units are a meter.
The Godot extension maps `(x, y, z)` to `(x, z, -y) / 39.37`.

## Groups that build themselves

Some groups hold brushes that MapCraft works out from others.
The results are worked out from the originals each time, so they are never out of date and undo needs nothing extra.

They expand in this order:

1. Mirror groups, innermost to outermost.
2. Linked copies.
3. Boolean groups.

So a group inside a boolean group takes part with everything it stands for.

| Function | Gives |
|---|---|
| `map::mirror::expand` | The map as games get it, and which original each derived node copies |
| `map::mirror::expand_live` | The map as the views draw it, with boolean groups' own brushes kept |
| `engine::flatten` | `expand_live`, with prefabs expanded, for the views |
| `engine::flatten_for_game` | What exports, compiles and plugin checks get; plugins never see a Subtract brush |

### Prefabs

A `Prefab` node names another `.mcmap`, relative to the map that holds it, plus an origin, angles and changed keys.

- `engine::flatten` copies the map with every instance expanded into a group of its contents, moved into place.
  The editor draws and picks that copy, and maps hits back to the instance.
- Nested prefabs expand up to 16 levels, and a prefab that contains itself is refused.
- Make Local runs the same expansion on the real map.

### Mirror groups

A group can carry a `Mirror`: an axis and the plane's position along it.
Its children are the edited half, and `map::mirror` derives the other half.

- A click on the mirrored half reaches the original or its group.
- The `.mcmap` writer saves the derived half as children flagged `derived`, so importers need nothing new, and the reader drops them.
- Validators check the expanded map.
- Moving a mirror group moves its plane.
- Make Mirror Real puts the derived half into the map as ordinary nodes, in one undo step.

### Boolean groups

A group can carry the `boolean` flag.
Each brush and group inside it has an `Operation`, Add or Subtract, which reshaping keeps (`map::boolean`).
The result is everything that adds less everything that subtracts, as convex pieces.
A boolean group inside another is worked out before the outer one uses its result.

**For games,** the pieces replace the brushes they came from, each in the same group.
The writer saves them as `derived` children with the group's own brushes in `sources`, which the reader turns back into children.

**In the views,** the own brushes stay as outlines, and the pieces go in a derived group beside them.
A click on a piece reaches the Add brush it came from.

## Editing

### Undo

Every edit is a list of node changes (insert, remove, replace), applied by `engine::Session::apply` as one transaction.
The transaction keeps the previous value of each touched node, so undo swaps them back.

The History tab and Undo in Selection can undo one step out of order:

- This never edits the stack.
  It applies a new step that puts back the fields that step changed.
- When a later step changed the same field of the same node, that is a conflict, and the undo is refused.
- The new step remembers which one it took back, so the history can show that one as undone and redo it.

### Open maps

`ui::tabs` keeps one `Session` per open map.
The shown one is the app's own, and the others wait with their cameras, selection and undo history.

A copy is a `.mcmap` fragment (`format::Clip`) on the system clipboard, so it pastes into any open map or another MapCraft window.

## Plugins

Code for one game lives in WebAssembly plugins (`plugin-host`; see the [Plugin API](plugin-api.md)).

- The host compiles each plugin with wasmtime.
  WASI is linked with no folders, environment or network, and the SDK's asset folders are read-only.
- Plugin output arrives as `format::Fragment` trees, the type the clipboard uses, so the engine inserts it like a paste.
- A generator group keeps the plugin, command, parameters and placement in its `Generator`.
  When a parameter changes, the UI runs the plugin again and the engine swaps the group's children in one undo step.
- A resize or tilt the placement cannot hold goes in the generator's `stretch`.
  When a resize ends, the UI asks the plugin to fold it into the parameters, and rebuilds the group in the same undo step.
- What a user paints or aligns on a generator's faces outlives a rebuild (`engine::hand_paint`).
  `Session::apply` marks those faces in their `extra`, and a rebuild puts the marked material, alignment or attributes on the new face in the same place.
  A plugin names the place in a face's `part` attribute: a name without spaces, then where the face starts and ends along that part and across it, from 0 to 1, such as `surf 0.25 0.5 0 1`.
  Both ranges are optional, and an empty `part` is a face nobody sees.
  Without names, a new brush takes the paint of the old one with the same number, on the sides that face the same way.
- A rebuild fills empty materials with the texture picked when the group was placed, kept in the generator's `texture`, not with the one picked now.

## Viewports

Each viewport draws into its own offscreen texture (`render::Target`, 4x MSAA), which egui shows as an image.
The scene is rebuilt from the map whenever it changes, and brush faces are batched by material.

### Floor heights in 2D

2D views fill floors by height (`render::heights`).

- Each pixel steps down through the surfaces under it until one has headroom.
  Brushes with no such floor, such as walls, are gray, and only the void is black.
- A small picture of the whole map decides whether it has a roof, how many surfaces deep its roofs go, and which heights the colors span.
  It is taken again only once a drag ends, so the colors hold still while something moves.

### Dark corners in Flat mode

Flat mode darkens corners (`render::ao`), before triggers, outlines and gizmos draw.
One pass reads the view's depth to find what rises above each pixel's face.
A second blurs that and multiplies the picture.

## glTF

`render::export_glb` and `render::import_gltf` move whole maps to and from glTF 2.0.
They sit beside the loader that reads the same files as point entity models.

glTF `(x, y, z)` in meters is map `(x, -z, y)` times the SDK's `units_per_meter`, both ways.

**Export** writes a node per visible brush, with a primitive per material.
They sit under nodes for the layers, groups and brush entities that hold them.
Tool materials and faces hidden between brushes stay out.

**Import** makes brushes from each mesh node:

- One brush, when every triangle lies on the mesh's convex hull facing out.
  Hull sides no triangle covers are closed.
- Otherwise one brush per triangle or flat quad, 1 unit thick behind it.
- Texture axes are fitted so each triangle's corners land on their UVs.
