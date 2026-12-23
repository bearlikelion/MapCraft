# MapCraft for Godot

This addon loads MapCraft maps (`.mcmap`) in Godot 4.4 and newer, from GDScript or C#.
It is a C++ GDExtension.

To play your map in SurfsUp from the editor, see [Play it in Godot](../docs/guide/godot.md) in the User Guide.

## Install

1. Download `MapCraft-godot-addon.zip` from the [latest MapCraft release](https://github.com/bearlikelion/MapCraft/releases/latest), or [build it yourself](#building).
2. Put its `addons/mapcraft` folder in your Godot project.
3. Open the project in the Godot editor once, so Godot registers the extension.

## Load a map

| You want to | Do this |
|---|---|
| Use a map from your project | [Import it as a scene](#import-as-a-scene) |
| Change a map in Godot | [Make an inherited or editable scene](#edit-a-map-in-godot) |
| Load a map a player made or downloaded | [Load it at runtime](#load-at-runtime) |

### Import as a scene

Every `.mcmap` in the project imports as a scene, so you can instance, open or load it like any `.tscn`.
The scene uses only Godot's built-in nodes, so the game needs neither this extension nor any script to load it.

To change how a map imports, use the Import dock.
The User Guide lists the [import options](../docs/guide/godot.md#import-options).

### Edit a map in Godot

Godot opens an imported map read-only.
There are two ways to keep changes made in the editor:

| | Inherited scene | Editable scene |
|---|---|---|
| Make it | Double-click the map and pick **New Inherited**, or use **Scene > New Inherited Scene** | Right-click a `.mcmap` or `.mcpck` in the FileSystem dock and pick **Save as Editable Scene...** |
| You can | Add nodes and scripts, and change properties such as a light's energy | Move, delete, script or relight anything |
| You cannot | Move or delete the map's own nodes | Get later changes from MapCraft |
| Exporting from MapCraft | Still comes through | Changes nothing; save it again to start over from the map |

An editable scene is a plain `.tscn` (or `.scn`) that the project owns.
A pack's pictures and models have no files of their own, so its editable scene carries them.

From a script, `MapCraftMap.save_as_scene(map_path, scene_path)` makes an editable scene and returns an `Error`.

### Load at runtime

Use this for maps in user folders or downloads.
There is no import step.

- **`load()`** turns any `.mcmap` path, inside or outside the project, into a scene, built like an import with the default options.
- **A `MapCraftMap` node** (`Node3D`) builds a map as its children.
  Set `map_file`, then call `build()` or leave `build_on_ready` on.

> [!WARNING]
> Use a `MapCraftMap` node for maps downloaded from players, not `load()`.
> See [Maps from players](#maps-from-players).

More about `MapCraftMap`:

- It has the importer's settings.
  Set `entity_map` yourself: unlike an import, it does not pick the SDK's entity map on its own.
- It emits `entity_built(node, classname, properties)` for each entity, so a game can finish it off.
- `build()` first removes the node's children, and `clear()` does only that.

#### Show what a load is doing

Godot's own progress number stays at 0.5 while a map builds, so ask the loader instead.
`MapCraftLoader.get_load_status(path)` works for any path passed to `load()` or `load_threaded_request()`.
It returns an empty dictionary when that path is not loading, and otherwise:

| Key | Value |
|---|---|
| `step` | `Reading map file`, `Reading baked lighting`, `Building world`, `Building meshes and collision` or `Packing scene` |
| `detail` | The material or model being read, if any |
| `done`, `total` | Map nodes built and to build, both 0 before `Building world` and in `Packing scene` |
| `step_msec`, `elapsed_msec` | Time in this step and in the whole load |

Each load also prints how long every step took.

> [!IMPORTANT]
> While a threaded load runs, call `ResourceLoader.load_threaded_get_status()` in a loop for a few milliseconds each frame.
> Some render calls wait for the main thread, so with one call per frame a big map takes several times longer.

## How maps become nodes

| In MapCraft | In Godot |
|---|---|
| Layer or group | A `Node3D` with its name, nested as in MapCraft |
| Brushes outside any group | One mesh, `WorldMesh`, and one body, `WorldCollision` |
| Brushes in a layer or group | Its `Mesh` and `Collision` children |
| Point entity | A `Marker3D` at its origin, facing the way the entity faces |
| Brush entity | An `Area3D` centered on its brushes, with a collision shape per brush |
| `decal` entity | Triangles in a `Decals` mesh (see [Decals](#decals)) |
| Prefab | A `Node3D` with its name, built from the prefab's `.mcmap` file |
| Entity keys | Metadata on the node, typed as numbers, vectors, booleans or text |

- An [entity map](#entity-maps) can make an entity a different node, a scene, a model or part of the world.
- Maps are Z up in inches; Godot gets Y up in meters, at 39.37 units per meter by default.
- Prefabs nest up to 16 deep and 256 copies per map.
  A prefab that contains itself is left out.
- Everything outside an active cordon is left out.

### What is drawn and what collides

| Brush or face | Drawn | Collides |
|---|---|---|
| An ordinary brush | Yes | Yes |
| Faces with `tools/nodraw`, `tools/skip`, `tools/trigger` or another `tools/` material | No | Yes |
| A brush with `tools/clip` on any face | No | Yes |
| A face whose `attrs` set `collision` to `none` | Yes | No |
| A `static` brush entity with `collision` set to `none` | Yes | No; it becomes a plain `Node3D` |
| A brush entity with `visible` set to `0` | No | As its class does |

A brush made only of faces without collision gets no shape, and a displacement on such a face is left out of the collision.

### Collision

- **Convex** collision gives each brush its own shape.
- **Trimesh** collision (`trimesh_collision`) joins every world brush, grouped or not, into one triangle mesh in `WorldCollision`.
  Seams between ramp pieces in different groups then cannot catch players.

The world's `collision` key overrides the import's choice for its map: `convex` or `trimesh`.

- Displaced world faces collide as one two-sided triangle mesh, so the edges between them cannot catch a player either.
- Of two convex world brushes that fill the same space, such as a ramp and the player clip around it, only the first collides.

### Meshes and culling

- A mesh has a surface per material.
- It is cut into chunks of 2048 map units, and lightmap slices, so Godot can skip what the camera cannot see.
  The first chunk is the mesh, and the rest are its `Chunk` children.
- A world that would fill more than 32 chunks doubles their size until it fits, since each chunk costs a draw call per material.
- Surfaces that blend, and those drawn by a map's own shader, stay in 2048 unit chunks, since Godot sorts blended meshes back to front as wholes.
- Large opaque brushes outside entities become one `Occluders` node (`OccluderInstance3D`), as SurfsUp's SourceGD importer does.
  They must be closed on every side and at least 2 meters across their middle dimension.
  Turn on `rendering/occlusion_culling/use_occlusion_culling` in the project, and Godot hides what they cover.
- A model with `fademaxdist` fades out between `fademindist` and `fademaxdist` from the camera, as Source props do.

## Materials

A face's material name is looked up under the `material_root` import option, `res://Assets/Textures` by default:

1. `<name>.tres`, `.res` or `.material`.
2. An image (`png`, `jpg`, `jpeg`, `webp`, `tga`, `bmp`), which becomes a `StandardMaterial3D`.

A map's own shaders ([the format](../docs/mcmap-format.md#embedded-shaders)) become a `ShaderMaterial`.
The world's sky shader is the environment's sky, and a brush's spatial shader draws all of that brush's faces.
Their `shader_params` set the uniforms.
A `sampler2D` parameter names a material and gets its albedo picture, from the map's pack first and then the game.

### Anti-tiling

Anti-tiling hides the repeat of a texture across a big surface.
You set it with the **Anti-tiling** row of the face panel (see [Hide a repeating pattern](../docs/guide/materials.md#hide-a-repeating-pattern)), which stores a value in the face's `anti_tile` attribute:

| Value | In MapCraft | What it draws |
|---|---|---|
| `macro` | **Variation** | The texture under gentle light and dark patches a few meters across |
| `hex` | **Hex tiling** | The same patches, over the texture broken into hexagons about one repeat across, each shifted and turned at random and blended into its neighbors |

MapCraft's Textured and Lit views draw the same patches and tiles in the same places as the game.

- Hex tiling costs more: it reads the albedo and normal maps three times where a plain face reads them once.
  The other maps are still read once.
- A face whose material, or a blend's second material, uses a Nearest filter draws `hex` as `macro`, in the game and in the views.
  Blended hexagons of big pixels would read as double images.

The views differ from the game in two cases:

- A material with a UV scale or a UV offset has its tiles elsewhere in the game.
- Inside a prefab, the game places the patches by the prefab's own origin, so they repeat with each copy.

### Blended terrain

A displacement can [blend a second material](../docs/guide/displacements.md#paint-grass-over-rock) into its own, such as grass over rock.
It looks the same in the game as in MapCraft's views.

Each vertex's share of the second material is in the vertex color's alpha, and the addon's shader mixes the two by it.
Brighter parts of each texture show through first, and each material keeps its own texture size.

- Faces with the same pair of materials share one mesh surface, named like `rock|grass`.
- A displaced face whose `blend_material` is empty, its own material or a `tools/` material imports with one material, as MapCraft draws it.
- Godot's Output panel warns when the second material uses a different texture filter group from the face's own, since the blend draws both with the face's filter.

## Decals

A `decal` point entity draws its material over the faces it covers.
MapCraft cuts the decal to those faces when it saves the map and writes the pieces as `decal_polygons` ([the format](../docs/mcmap-format.md#decals)), so the addon only has to draw them.

- **Where they go:** a layer or group's decals become its `Decals` mesh and the rest the root's, cut into chunks and lightmap slices like any mesh, with shadow casting off.
- **Which is on top:** each piece sits 0.1 map units off its face and draws with a copy of its material at `render_priority` 1 plus the decal's `order` (0 to 3).
  A decal wins over the face under it, and a higher order over a lower one, as in SurfsUp's SourceGD importer.
- **Light:** a piece on a face with baked lighting takes that face's lightmap coordinates, so it is lit like the surface under it.
- **Material:** looked up like a face's, in the map's pack first.
  A decal whose material is missing draws nothing.

The entity itself gets no node.
An [entity map](#entity-maps) that maps `decal` to `skip` leaves decals out.

Decals are part of the built map: they do not follow a brush entity a game moves.

## Map packs

A map built from a file picks up `<map>.mcpck` beside it.
The pack's pictures become the map's materials, and its `.glb` models stand in for `model` paths, for that map only.
Without one the addon looks for `<map>.mcpack`, the name older MapCraft versions wrote.

A version 3 pack can hold the map too.
Load it with `load("<name>.mcpck")`, or a `MapCraftMap` node whose `map_file` is the pack.

The pack is read into memory and checked first; nothing in it is extracted, given a path or cached.
A broken pack is ignored with an error in the log, and an entry that fails its checks draws as missing.
[The format](../docs/mcpck-format.md) lists what a pack may hold, every limit and the threat model.

### Maps from players

- Build them with a `MapCraftMap` node, not `load()`.
  Godot's `load()` follows a `.remap` or `.import` file beside the path to any resource, scripts included.
- Do not mount a player's `.pck` into `res://`.
  It can add scenes and resources, scripts included, that a map can then name.

The addon refuses model paths, material names and SDK names with `..`, `.` or empty segments, a backslash, a colon or a control character before it builds any path from them.

## Entity maps

A `MapCraftEntityMap` resource says what each entity class becomes.
Its `classes` maps a classname to a dictionary:

| Key | Meaning |
|---|---|
| `node` | What the entity becomes, from the list below |
| `name` | Node name instead of the targetname |
| `scene` | Scene to instance for `scene` |
| `key` | The key holding the model path for `model`; `model` by default |
| `meta` | Extra metadata set on the node |
| `properties` | `false` to leave key values off the node |
| `visible` | `true` to draw a brush entity's brushes |
| `collision_layer`, `collision_mask` | Physics layers for an `area` or `static` node, as bit masks |
| `strings` | Keys whose values stay text even when they look like numbers or vectors |
| `root` | `true` to put the node at the scene's root, for nodes a game looks up by path |

| `node` | The entity becomes |
|---|---|
| `marker` | A `Marker3D` |
| `node` | A plain node |
| `area` | An `Area3D` |
| `static` | A `StaticBody3D`, with its brushes drawn |
| `world` | Part of the world's geometry |
| `scene` | An instance of `scene` |
| `model` | An instance of the entity's model |
| `environment` | The sky and sun (see [Sky and sun](#sky-and-sun)) |
| `skip` | Nothing |

Classes not listed use `point_default` or `solid_default`, which are `marker` and `area` unless you change them.

### Which entity map is used

When an import does not name one, the addon uses `res://addons/mapcraft/sdks/<sdk>.tres` for the map's SDK.

- `sdks/surfsup.tres` ships with the addon.
- An SDK made with **Include Godot entities** in MapCraft's SDK Manager has its own in `godot/<id>.tres`.
  Copy it into `addons/mapcraft/sdks` and add your game's classes to it.

### Sky and sun

An `environment` entity becomes a `WorldEnvironment` with a procedural sky, and a `Sun` `DirectionalLight3D` that shines along the entity's `angles`.
With `default_environment` on, a map without one gets one with the default values.

| Keys | Set |
|---|---|
| `sun_color`, `sun_energy` | The sun; they win over `_light` |
| `shadows`, `shadow_distance` | The sun's shadows, and how far they reach in meters (1000 by default) |
| `sky_top_color`, `sky_horizon_color`, `ground_color` | The sky |
| `ambient_energy` | The sky's light |
| `ambient_color` | A flat ambient color in place of the sky's light, at `ambient_energy` |
| `fog_density`, `fog_color` | Fog |
| `auto_exposure` | `1` turns on auto exposure, through a `CameraAttributesPractical` |
| `auto_exposure_luminance` | Its scale (0.055 by default) |
| `auto_exposure_speed` | How fast it follows |
| `auto_exposure_max` | How many times it may brighten a dark view; it never darkens one |

Colors are `R G B` from 0 to 255.
[Sky, fog and color](../docs/environment-effects.md) lists the rest: fog, tonemapping, color and glow.

A map ported from Source keeps its sun and ambient light.
`_light "r g b brightness"` sets the sun's color and energy, and `_ambient` a flat ambient color, with a brightness of 255 as energy 1.

MapCraft's Lit view previews this sky and sun from a `light_environment` with the same keys.

## SurfsUp

The SurfsUp SDK's Run menu copies the map to SurfsUp's `Maps/<map>.mcmap` and starts the game with `+map <map>`.
SurfsUp loads the file at runtime, so nothing is imported or packed.
For games that load packs, `tools/pack_map.gd` packs an imported map into a `.pck`.

The SurfsUp entity map gives SurfsUp v2 and v3 what their custom maps expect:

| In the map | In SurfsUp |
|---|---|
| The player start | A root `SpawnPoint` marker, wherever it sits in the map's layers and groups |
| Zones | Plain `Area3D` nodes tagged with `sdk_zone`: `StartZone`, `FinishZone`, kill boxes, splits, distance zones, checkpoints, teleports, boosters, respawns and point teleports |
| Teleport destinations | Named by their targetname |
| `bhop_zone` | The same checkpoint area SurfsUp's own bhop zones use |
| `func_illusionary`, such as a Surf Ramp's trim, and `func_water_analog` | Drawn without collision |
| `func_wall`, `func_brush`, doors, buttons, breakables and Source's other solid brush entities | Static bodies |
| `func_ladder` | A static body tagged with `source_ladder`, which SurfsUp climbs |
| `starting_platform`, `finish_line` | The game's `Levels/Utilities/starting_platform.tscn` and `landing_platform.tscn` |

- Zone keys arrive as metadata named and typed for the zone's script, which SurfsUp copies onto the script's properties.
- Zones watch only collision layer 2, where SurfsUp keeps the player, so world brushes they touch never set them off.

## More detail

## Building

You need CMake 3.25, Ninja, Python 3 and a C++17 compiler.

```sh
./build.sh linux                     # or windows, macos; add template_release for release builds
GODOT_CPP=/path/to/godot-cpp ./build.sh linux   # use a local godot-cpp instead of downloading it
./test.sh                            # imports test/course.mcmap in headless Godot and checks the scene
```

Libraries land in `addons/mapcraft/bin/<platform>/`.

- **Windows** builds cross-compile with MinGW.
- **macOS** builds make one library for both Apple Silicon and Intel.
  Off a Mac they cross-compile with [osxcross](https://github.com/tpoechtrager/osxcross): set `OSXCROSS` to its `target` folder, or keep osxcross beside the MapCraft checkout, where `build.sh` looks by default.

Godot 4.7.2 crashes on exit when `--import` finds a GDExtension it has not seen before.
`test.sh` avoids this by listing the extension in `.godot/extension_list.cfg` first; opening the project in the editor once does the same.

## Shader wrappers

To draw anti-tiling and blends, the addon wraps the face's material in one of its shaders in `addons/mapcraft/shaders`.
Your game needs that folder too.
An older addon without it draws these faces plain.

Only a plain `StandardMaterial3D` with Godot's default modes can be wrapped:

- per-pixel shading, back-face culling, Mix blending, Burley diffuse, Schlick GGX specular and texture repeat;
- no transparency;
- no features other than normal and ambient occlusion maps.

A blend needs both of its materials to qualify.
Any other material draws as it is, without its blend or anti-tiling, and Godot's Output panel names the reason:

| Reason | Named as |
|---|---|
| The second material is missing from the material root | `not found` |
| The material's class | Such as `ShaderMaterial` |
| A mode | `unshaded`, `per-vertex shading`, `cull mode`, `transparency`, `blend mode`, `depth draw`, `diffuse mode`, `specular mode`, `billboard`, `distance fade`, `proximity fade`, `grow` or `no texture repeat` |
| A feature | `emission`, `rim`, `clearcoat`, `anisotropy`, `heightmap`, `subsurface scattering`, `transmittance`, `backlight`, `refraction` or `detail` |
| A flag | `triplanar`, `vertex color`, `forced sRGB`, `ambient occlusion on UV2`, `no depth test`, `no shadows`, `no ambient light`, `no fog`, `shadow to opacity`, `point size`, `fixed size`, `particle trails` or `MSDF` |

Emission is fine when it gives off no light: black with no emission texture, or energy 0.

What the wrapper copies: albedo, UV scale and offset, roughness, metallic, specular, normal and ambient occlusion maps, and next pass.

It keeps the texture filter: Nearest stays pixelated, Nearest Mipmap and Nearest Mipmap Anisotropic stay pixelated with mipmaps, and every other filter draws smooth with mipmaps.
Anisotropic filtering is not kept.

> [!TIP]
> The copy is built into the imported scene, so reimport the map after changing a material that anti-tiled or blended faces use.
> Each wrapper shader compiles the first time a map uses it; a game can move that wait to its loading screen by loading the six shaders there.

## Godot materials in the views

MapCraft reads each material's `.tres` so the views draw it the way the game does:

| In the material | In MapCraft's views |
|---|---|
| UV scale (`uv1_scale`) | Tiles as densely as in the game |
| UV scale on a triplanar material | Not used, since it counts in world space; the texture keeps its own size |
| UV offset (`uv1_offset`) | Not shown, so the texture sits shifted against the game |
| Nearest, Nearest Mipmap or Nearest Mipmap Anisotropic filter | Draws pixelated |

A material the shader wrappers cannot take cannot be a blend layer, so the Sculpt tool's Paint mode refuses it.

## A ported map's sky

When MapCraft ports a Source BSP, the pack holds a `sky.mcsky` ([the format](../docs/mcsky-format.md)).
The map then gets a `MapCraftSkyView` node named `SkyView`, which does what SurfsUp's SourceGD importer does with a map's sky.

**Sky faces.**
Its `SkyWindow` and `SkyWindow2D` meshes are the compiled map's sky faces, drawn through `shaders/mapcraft_sky_window.gdshader`.

- A face shows the sky and writes the depth of the back of its sky brush, so whatever lies farther away is hidden, as Source never draws it.
- A face hides nothing from a camera whose cluster, a part of the map that Source treats as one place, sees past it.
  The view finds each camera's cluster every frame.
- `tools/toolsskybox2d` faces, the `SkyWindow2D` mesh, show only the six sky pictures.

**The 3D skybox.**
The group holding a `sky_camera` entity is the 3D skybox, scaled by the camera's `scale` (16 without one) around the camera's origin.

- When the game runs, the view moves it into a `SubViewport` with a world of its own.
  Its camera follows the player's, and the 3D sky faces show that render.
- That world gets a copy of the map's environment, linear and without effects, and a copy of the sun without shadows.
  Its fog comes from the camera's `fogenable`, `fogcolor`, `fogstart`, `fogend` and `fogmaxdensity` keys.
- A map with its six sky pictures also shows that render as its own sky, through `shaders/mapcraft_sky_view.gdshader`, so the skybox is behind the whole view.
- A camera in the `skybox_viewers` group gets a skybox render of its own, as the panes of a split screen need.
  The viewport's camera and up to two more are served.
- In the editor the view does nothing, so the 3D skybox sits in the map's world at its scale.

<a id="details"></a>

## Names, models and baked light

### Names, places and metadata

- A map point `(x, y, z)` becomes `(x, z, -y) / units_per_meter`.
- Point entities look down -Z along the entity's facing.
- A node is named by its class's `name`, else its `targetname`, else its classname; duplicates get a number (`FinishZone2`).

| A key's value | Metadata type |
|---|---|
| `true` or `false` | `bool` |
| A whole number | `int` |
| Another number | `float` |
| Three numbers | `Vector3`, turned into Godot axes when the key ends in `direction` |
| Anything else | `String` |

### Model entities

- An entity mapped to `model` instances the `.glb` or `.gltf` its model key names; `res://` is added when missing.
- It is turned by its `angles` and scaled by its `scale` or `modelscale`, without the -Z turn markers get, so the model sits as MapCraft draws it.
- A `.glb` that lists `mapcraft_hulls` in its root `extras` collides with those convex pieces in place of its meshes when its `collision` is `convex`.
  Each is a flat list of corners in meters, and an empty list collides with nothing.
- A model material whose `extras` set `mapcraft_specular` gets that as its specular, so models converted from a game's own formats have no shine.

### Surfaces and shaders

- Texture coordinates use the albedo texture's size, or 64 texels when the material has no texture, the same sizes MapCraft draws with.
- Meshes get a surface per material, blend layer and anti-tiling mode, named like `rock`, `rock#macro`, `rock#hex` or `rock|grass`.

| Face | Shader |
|---|---|
| `anti_tile` set to `macro` or `hex` | `shaders/mapcraft_single_<filter>.gdshader` |
| A blended displacement | `shaders/mapcraft_blend_<filter>.gdshader` |

`<filter>` follows the face's own material: `nearest` for Nearest, `nearest_mipmap` for both Nearest Mipmap filters, and `linear` for the rest.

- **Anti-tiling** multiplies albedo by low-frequency noise in map space, the same noise MapCraft's views draw.
  With `hex`, `hex_tiling` also samples every map as randomly shifted and turned hex tiles.
- **Blends** read their weights from vertex color alpha, where missing values are 0, and `uv_ratio_b` keeps the second material's texel density.
- When the world's `texture_blend` key is `linear`, the two materials mix by that weight alone and share the first one's UVs, as Source's WorldVertexTransition does.

### Baked light

When the world's `lightmap_mode` key is `unshaded`, a map with baked lighting gets no `LightmapGI`.
Each lightmapped face is drawn unlit, as its texture times its lightmap times the world's `lightmap_gain` (1 by default).

A model entity whose `vertex_light` key names an entry of the baked lighting's vertex light is drawn unlit by it:

- On a surface with a second UV set, each vertex takes the color whose index is its U, times the world's `lightmap_gain`.
  Surfaces without one keep the scene's light.
- The light of every such model sits in one texture, which a shader made from each material reads at the instance's `light_offset`.
  So the props of one model share its mesh, and Godot draws them in one call.
- Godot keeps room for 4096 instances with such a value by default, and the addon takes half.
  Props past that get a material of their own, which looks the same and costs a draw call each.

For a map with more lit props, raise **Rendering > Limits > Global Shader Variables > Buffer Size** in the project settings.
