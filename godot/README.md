# MapCraft for Godot

A C++ GDExtension that loads MapCraft maps (`.mcmap`) in Godot 4.4 and newer, from GDScript or C#.
For playing your map in SurfsUp from the editor, see the user guide's [Play it in Godot](../docs/guide/godot.md).

## Install

1. Download `MapCraft-godot-addon.zip` from the [latest MapCraft release](https://github.com/bearlikelion/MapCraft/releases/latest), or [build it yourself](#building).
2. Put its `addons/mapcraft` folder in your Godot project.
3. Open the project in the Godot editor once, so Godot registers the extension.

## Load a map

### Import as a scene

Every `.mcmap` in the project imports as a scene, so you can instance, open or load it like any `.tscn`.
The scene uses only Godot's built-in nodes, so the game needs neither this extension nor any script to load it.
To change how a map imports, use the Import dock; the guide lists the [import options](../docs/guide/godot.md#import-options).

### Edit a map in Godot

Godot opens an imported map read-only, so there are two ways to keep changes made in the editor:

- **Inherited scene:** double-click the map and pick **New Inherited**, or use **Scene > New Inherited Scene**.
  Scripts, added nodes and changed properties, such as a light's energy, are saved in the new scene, and every export from MapCraft still comes through.
  Godot does not let an inherited scene move or delete the map's own nodes.
- **Editable scene:** right-click a `.mcmap` or `.mcpck` in the FileSystem dock and pick **Save as Editable Scene...**.
  It writes a plain `.tscn` (or `.scn`) the project owns and opens it, so anything can be moved, deleted, scripted or relit.
  Exporting from MapCraft does not change it; save it again to start over from the map.
  A pack's pictures and models have no files of their own, so its editable scene carries them.

From a script, `MapCraftMap.save_as_scene(map_path, scene_path)` does the same and returns an `Error`.

### Load at runtime

For maps in user folders or downloads, with no import step:

- `load()` turns any `.mcmap` path, inside or outside the project, into a scene, built like an import with the default options.
- A `MapCraftMap` node (`Node3D`) builds a map as its children: set `map_file`, then call `build()` or leave `build_on_ready` on.
  It has the importer's settings and emits `entity_built(node, classname, properties)` for each entity, so a game can finish it off.
  Unlike an import, it does not pick the SDK's entity map on its own, so set `entity_map`.
  `build()` first removes the node's children, and `clear()` does only that.

## How maps become nodes

- Layers and groups become `Node3D` nodes named after them, nested as they are in MapCraft, so the scene keeps the map's hierarchy.
- Brushes outside any group become one mesh, `WorldMesh`, with a surface per material, and one collision body, `WorldCollision`, with a shape per brush.
  A layer or group's own brushes become its `Mesh` and `Collision` children instead.
- A mesh is cut into chunks of 2048 map units, and lightmap slices, with the first chunk as the mesh and the rest as its `Chunk` children, so Godot culls what the camera cannot see piece by piece.
  A world that would fill more than 32 chunks doubles their size until it fits, since each chunk costs a draw call per material.
  Surfaces that blend, and those drawn by a map's own shader, stay in 2048 unit chunks, since Godot sorts blended meshes back to front as wholes.
- Large opaque brushes outside entities, closed on every side and at least 2 meters across their middle dimension, become one `Occluders` node (`OccluderInstance3D`), as SurfsUp's SourceGD importer does.
  Turn on `rendering/occlusion_culling/use_occlusion_culling` in the project for Godot to hide what they cover.
- With trimesh collision, every world brush, grouped or not, collides as one triangle mesh in `WorldCollision`, so seams between ramp pieces in different groups cannot catch players.
- The world's `collision` key overrides the import's choice for its map: `convex` for a shape per brush, `trimesh` for one triangle mesh.
- A face whose `attrs` set `collision` to `none` lets players through: a brush made only of such faces gets no shape, and a displacement on one is left out of the collision.
- Displaced world faces collide as one two-sided triangle mesh, so the edges between them cannot catch a player crossing from one to the next.
- Of two convex world brushes that fill the same space, such as a ramp and the player clip around it, only the first collides.
- Faces with `tools/` materials (`tools/nodraw`, `tools/skip`, `tools/trigger`) collide but are not drawn.
- A brush with `tools/clip` on any face collides but draws none of its faces.
- Point entities become `Marker3D` nodes at their origin, facing the way the entity faces.
- A `decal` entity becomes triangles in a `Decals` mesh (see [Decals](#decals)).
- Brush entities become `Area3D` nodes centered on their brushes, with a collision shape per brush.
- A `static` brush entity with `collision` set to `none` becomes a plain `Node3D` with no shapes, and any brush entity with `visible` set to `0` is not drawn.
- An [entity map](#entity-maps) can make an entity a different node, a scene, a model or part of the world instead.
- A model with `fademaxdist` fades out between `fademindist` and `fademaxdist` from the camera, as Source props do.
- Entity keys become metadata on the node, typed as numbers, vectors, booleans or text (see [Details](#details)).
- Prefab instances are built from the prefab's `.mcmap` file into a `Node3D` named after it, up to 16 prefabs deep and 256 copies per map; a prefab that contains itself is left out.
- Everything outside an active cordon is left out.
- Maps are Z up in inches; Godot gets Y up in meters, at 39.37 units per meter by default.

## Materials

A face's material name is looked up under the `material_root` import option (`res://Assets/Textures` by default).
It finds `<name>.tres`, `.res` or `.material` first, then an image (`png`, `jpg`, `jpeg`, `webp`, `tga`, `bmp`) that becomes a `StandardMaterial3D`.

Anti-tiled faces and blended displacements draw through the addon's shaders in `addons/mapcraft/shaders`, so the game needs that folder too.
Only a plain `StandardMaterial3D` can take these shaders; any other material draws as it is, with a warning.
A map's embedded shaders ([the format](../docs/mcmap-format.md#embedded-shaders)) become a `ShaderMaterial`: the world's sky shader is the environment's sky, and a brush's spatial shader draws all of that brush's faces.
Their `shader_params` set the uniforms, and a `sampler2D` parameter names a material and gets its albedo picture, from the map's pack first and then the game.

### Anti-tiling

Anti-tiling hides the repeat of a texture across a big surface, so a long ramp or wall stops showing the same tile over and over.
You set it with the **Anti-tiling** row of the face panel (see [Anti-tiling](../docs/guide/materials.md#hide-a-repeating-pattern)), which stores one of two values in the face's `anti_tile` attribute:

- `macro` (**Variation**) draws the texture under gentle light and dark patches a few meters across.
- `hex` (**Hex tiling**) draws the same patches over hex tiling: the texture breaks into hexagons about one repeat across, each shifted and turned at random and blended into its neighbors.

MapCraft's Textured and Lit views draw the same patches and tiles in the same places, so the editor shows what the game will.

> [!NOTE]
> - Hex tiling costs more: it reads the albedo and normal maps three times where a plain face reads them once.
>   The other maps are still read once.
> - The views differ from the game on a material with a UV scale, which the views do not show yet, or a UV offset: their tiles sit elsewhere in the game.
> - A face whose material, or a blend's second material, uses a Nearest filter draws `hex` as `macro`, since blended hexagons of big texels (texture pixels) read as double images.
>   The views do the same.
> - Inside a prefab, the game places the patches by the prefab's own origin, so they repeat with each copy and differ from the views.

### Blended terrain

A displacement (a face sculpted into uneven ground) can [blend a second material](../docs/guide/displacements.md#paint-grass-over-rock) into its own, such as grass over rock.
It looks the same in the game as in MapCraft's views.
The map imports with each vertex's share of the second material in the vertex color's alpha, and the addon's shader mixes the two materials by it, brighter parts of each texture showing through first.
Each material keeps its own texture size, so the second material tiles in the game as it does in the views.

- Faces with the same pair of materials share one mesh surface, named like `rock|grass`.
- A displaced face whose `blend_material` is empty, its own material or a `tools/` material imports with one material, as MapCraft draws it.
- Godot's Output panel warns when the second material uses a different texture filter group from the face's own, since the blend draws both with the face's filter.

### Shader wrappers

To draw anti-tiling and blends, the addon wraps the face's material in one of its shaders in `addons/mapcraft/shaders`.
Your game needs that folder too; an older addon without it draws these faces plain.

Only a plain `StandardMaterial3D` with Godot's default modes can be wrapped:

- per-pixel shading, back-face culling, Mix blending, Burley diffuse, Schlick GGX specular and texture repeat;
- no transparency;
- no features other than normal and ambient occlusion maps.

A blend needs both of its materials to qualify.
Any other material draws as it is, without its blend or anti-tiling, and Godot's Output panel names the reason:

- `not found`, for a second material missing from the material root;
- the material's class, such as `ShaderMaterial`;
- a mode: `unshaded`, `per-vertex shading`, `cull mode`, `transparency`, `blend mode`, `depth draw`, `diffuse mode`, `specular mode`, `billboard`, `distance fade`, `proximity fade`, `grow` or `no texture repeat`;
- a feature: `emission` (unless it gives off no light: black with no emission texture, or energy 0), `rim`, `clearcoat`, `anisotropy`, `heightmap`, `subsurface scattering`, `transmittance`, `backlight`, `refraction` or `detail`;
- a flag: `triplanar`, `vertex color`, `forced sRGB`, `ambient occlusion on UV2`, `no depth test`, `no shadows`, `no ambient light`, `no fog`, `shadow to opacity`, `point size`, `fixed size`, `particle trails` or `MSDF`.

The wrapper copies the material's albedo, UV scale and offset, roughness, metallic, specular, normal and ambient occlusion maps and next pass.
It keeps the material's texture filter: Nearest stays pixelated, Nearest Mipmap and Nearest Mipmap Anisotropic stay pixelated with mipmaps, and every other filter draws smooth with mipmaps.
Anisotropic filtering is not kept.

> [!TIP]
> The copy is built into the imported scene, so after changing a material that anti-tiled or blended faces use, reimport the map.
> Each wrapper shader compiles the first time a map uses it; a game can move that wait to its loading screen by loading the six shaders there.

### Godot materials in the views

MapCraft reads each material's `.tres` so the views draw it the way the game does:

- A material's UV scale (`uv1_scale`) tiles its texture as densely in the views as in the game.
- A triplanar material's UV scale counts in world space, so the views keep such a material at its own texture size.
- A material's UV offset (`uv1_offset`) is not shown: the views tile every texture from offset 0, so a material with an offset sits shifted against the game.
- A material with a Nearest, Nearest Mipmap or Nearest Mipmap Anisotropic texture filter draws pixelated.
- A material the shader wrappers cannot take, for one of the reasons above, cannot be a blend layer, so the Sculpt tool's Paint mode refuses it.

## Decals

A `decal` point entity draws its material over the faces it covers.
MapCraft cuts the decal to those faces when it saves the map and writes the pieces as `decal_polygons` ([the format](../docs/mcmap-format.md#decals)), so the addon only triangulates them:

- The pieces of a layer or group's decals become its `Decals` mesh and the rest the root's, cut into chunks and lightmap slices like any mesh, with shadow casting off.
- Each piece sits 0.1 map units off its face and draws with a copy of its material at `render_priority` 1 plus the decal's `order` (0 to 3), the way SurfsUp's SourceGD importer draws Source overlays, so a decal wins over the face under it and a higher order wins over a lower one.
- A piece on a face with baked lighting takes that face's lightmap coordinates, so a decal is lit like the surface under it.
- The material is looked up like a face's, in the map's pack first; a decal whose material is missing draws nothing.
- No node is made for the entity itself, and an [entity map](#entity-maps) that maps `decal` to `skip` leaves decals out.

Decals are part of the built map: they do not follow a brush entity a game moves.

## Map packs

A map built from a file picks up `<map>.mcpck` beside it: its pictures become the map's materials and its `.glb` models stand in for `model` paths, for that map only.
The pack is read into memory and checked first; nothing in it is extracted, given a path or cached, a pack with a broken container is ignored with an error in the log, and an entry that fails its checks draws as missing.
A map without one uses `<map>.mcpack`, the name older MapCraft versions wrote.
A version 3 pack can hold the map too: `load("<name>.mcpck")` or a `MapCraftMap` node whose `map_file` is the pack builds that map with the pack's own pictures and models.
[The format](../docs/mcpck-format.md) lists what a pack may hold, every limit and the threat model.

For maps downloaded from players, build them with a `MapCraftMap` node rather than `load()`: Godot's `load()` follows a `.remap` or `.import` file planted beside the path to any resource, scripts included.
Model paths, material names and SDK names with `..`, `.` or empty segments, a backslash, a colon or a control character are refused before any path is built from them.
Mounting a player's `.pck` into `res://` lets it add scenes and resources a map can then name, scripts included, so do not mount packs from untrusted sources.

## Entity maps

A `MapCraftEntityMap` resource says what each entity class becomes.
Its `classes` maps a classname to a dictionary:

| Key | Meaning |
|---|---|
| `node` | `marker`, `node`, `area`, `static`, `world` (merge into world geometry), `scene`, `model` (instance the entity's model), `environment` (sky and sun, below) or `skip` |
| `name` | Node name instead of the targetname |
| `scene` | Scene to instance for `scene` |
| `key` | The key holding the model path for `model`, `model` by default |
| `meta` | Extra metadata set on the node |
| `properties` | `false` to leave key values off the node |
| `visible` | `true` to draw a brush entity's brushes |
| `collision_layer`, `collision_mask` | Physics layers for an `area` or `static` node, as bit masks |
| `strings` | Keys whose values stay text even when they look like numbers or vectors |
| `root` | `true` to put the node at the scene's root, even when the entity is inside a layer or group, for nodes a game looks up by path |

Classes not listed use `point_default` or `solid_default`, `marker` and `area` by default.
With `trimesh_collision` on, world brushes collide as one triangle mesh, so seams between ramp pieces cannot catch players.

When an import does not name an entity map, the addon uses `res://addons/mapcraft/sdks/<sdk>.tres` for the map's SDK.
`sdks/surfsup.tres` ships with the addon.
An SDK made with **Include Godot entities** in MapCraft's SDK Manager has its own in `godot/<id>.tres`; copy it into `addons/mapcraft/sdks` and add your game's classes to it.

### Sky and sun

An `environment` entity becomes a `WorldEnvironment` with a procedural sky, and a `Sun` `DirectionalLight3D` shining along the entity's `angles`.
It reads the keys `sun_color`, `sun_energy`, `shadows`, `sky_top_color`, `sky_horizon_color`, `ground_color`, `ambient_energy`, `fog_density` and `fog_color`.
Colors are `R G B` from 0 to 255.
A map ported from Source keeps its sun and ambient light: `_light "r g b brightness"` sets the sun's color and energy, and `_ambient` a flat ambient color in place of the sky's light, with a brightness of 255 as energy 1.
An `ambient_color` key sets that flat ambient color outright, at `ambient_energy`, and `sun_color` and `sun_energy` win over `_light`.
`shadow_distance` is how far the sun's shadows reach, in meters (1000 by default).
`auto_exposure` set to `1` gives the scene auto exposure through a `CameraAttributesPractical`: `auto_exposure_luminance` is its scale (0.055 by default), `auto_exposure_speed` how fast it follows, and `auto_exposure_max` how many times it may brighten a dark view; it never darkens one.
With `default_environment` on, a map with no such entity gets one with the default values.
MapCraft's Lit view previews this sky and sun from a `light_environment` with the same keys.

### A ported map's sky

A pack holding `sky.mcsky` ([the format](../docs/mcsky-format.md)), which MapCraft writes when it ports a Source BSP, gives the map a `MapCraftSkyView` node named `SkyView`.
It does what SurfsUp's SourceGD importer does with a map's sky:

- Its `SkyWindow` and `SkyWindow2D` meshes are the compiled map's sky faces, drawn through `shaders/mapcraft_sky_window.gdshader`.
  A face shows the sky and writes the depth of the back of its sky brush, so whatever lies farther away is hidden, as Source never draws it.
  A camera whose vis cluster sees past a face is hidden nothing by it; the view finds each camera's cluster in the map's vis tree every frame.
- The group holding a `sky_camera` entity is the 3D skybox, scaled by the camera's `scale` (16 without one) around the camera's origin.
  When the game runs, the view moves it into a `SubViewport` with a world of its own, whose camera follows the player's, and the 3D sky faces show that render.
  That world gets a copy of the map's environment, linear and without effects, with fog from the camera's `fogenable`, `fogcolor`, `fogstart`, `fogend` and `fogmaxdensity` keys, and a copy of the sun without shadows.
  A map with its six sky pictures also shows that render as its own sky, through `shaders/mapcraft_sky_view.gdshader`, so the skybox is behind the whole view.
- `tools/toolsskybox2d` faces, the `SkyWindow2D` mesh, show only the six sky pictures.
- A camera in the `skybox_viewers` group gets a skybox render of its own, as the panes of a split screen need; the viewport's camera and up to two more are served.
- In the editor the view does nothing, so the 3D skybox sits in the map's world at its scale.

## SurfsUp

The SurfsUp entity map gives SurfsUp v2 and v3 what their custom maps expect:

- The player start becomes a root `SpawnPoint` marker, wherever it sits in the map's layers and groups.
- Zones become plain `Area3D` nodes tagged with `sdk_zone`: `StartZone`, `FinishZone`, kill boxes, splits, distance zones, checkpoints, teleports, boosters, respawns and point teleports.
- Zone keys arrive as metadata named and typed for the zone's script, which SurfsUp copies onto the script's properties.
- Zones watch only collision layer 2, where SurfsUp keeps the player, so world brushes they touch never set them off.
- Teleport destinations are named by their targetname.
- `bhop_zone` becomes the same checkpoint area SurfsUp's own bhop zones use.
- `func_illusionary`, such as a Surf Ramp's trim, is drawn without collision.
- Source's solid brush entities, such as `func_wall`, `func_brush`, doors, buttons and breakables, become static bodies, and `func_water_analog` is drawn without collision.
- `func_ladder` becomes a static body tagged with `source_ladder`, which SurfsUp climbs.
- `starting_platform` and `finish_line` instance the game's `Levels/Utilities/starting_platform.tscn` and `landing_platform.tscn`.

The SurfsUp SDK's Run menu copies the map to SurfsUp's `Maps/<map>.mcmap` and starts the game with `+map <map>`.
SurfsUp loads the file at runtime, so nothing is imported or packed.
For games that load packs, `tools/pack_map.gd` packs an imported map into a `.pck`.

## Building

You need CMake 3.25, Ninja, Python 3 and a C++17 compiler.
Windows builds cross-compile with MinGW.
The macOS build makes one library for both Apple Silicon and Intel.
Off a Mac it cross-compiles with [osxcross](https://github.com/tpoechtrager/osxcross): set `OSXCROSS` to its `target` folder, or keep osxcross beside the MapCraft checkout, where `build.sh` looks by default.

```sh
./build.sh linux                     # or windows, macos; add template_release for release builds
GODOT_CPP=/path/to/godot-cpp ./build.sh linux   # use a local godot-cpp instead of downloading it
./test.sh                            # imports test/course.mcmap in headless Godot and checks the scene
```

Libraries land in `addons/mapcraft/bin/<platform>/`.

Godot 4.7.2 crashes on exit when `--import` finds a GDExtension it has not seen before.
`test.sh` avoids this by listing the extension in `.godot/extension_list.cfg` first; opening the project in the editor once does the same.

## Details

- A map point `(x, y, z)` becomes `(x, z, -y) / units_per_meter`.
- Point entities look down -Z along the entity's facing.
- A brush entity mapped to `static` becomes a `StaticBody3D`, and its brushes are drawn.
- A node is named by its class's `name`, else its `targetname`, else its classname; duplicates get a number (`FinishZone2`).
- Metadata types: `true` and `false` become `bool`, whole numbers `int`, other numbers `float`, three numbers a `Vector3` (turned into Godot axes when the key ends in `direction`), and anything else a `String`.
- An entity mapped to `model` instances the `.glb` or `.gltf` its model key names (`res://` is added when missing).
  It is turned by its `angles` and scaled by its `scale` or `modelscale`, without the -Z turn markers get, so the model sits as MapCraft draws it.
- Texture coordinates use the albedo texture's size, or 64 texels when the material has no texture, the same sizes MapCraft draws with.
- Meshes get a surface per material, blend layer and anti-tiling mode, named like `rock`, `rock#macro`, `rock#hex` or `rock|grass`.
- A face whose `attrs` set `anti_tile` to `macro` or `hex` draws through `shaders/mapcraft_single_<filter>.gdshader`, which multiplies albedo by low-frequency noise in map space, the same noise MapCraft's views draw.
  With `hex`, its `hex_tiling` also samples every map as randomly shifted and turned hex tiles; a Nearest filter of any kind on either material keeps `macro`.
- A blended displacement stores its `blend` weights in vertex color alpha (missing values read as 0) and draws through `shaders/mapcraft_blend_<filter>.gdshader`, whose `uv_ratio_b` keeps the second material's texel density.
  When the world's `texture_blend` key is `linear`, the two materials mix by that weight alone and share the first one's UVs, as Source's WorldVertexTransition does.
- When the world's `lightmap_mode` key is `unshaded`, a map with baked lighting gets no `LightmapGI`: each lightmapped face is drawn unlit, as its texture times its lightmap times the world's `lightmap_gain` (1 by default).
- A model whose `.glb` lists `mapcraft_hulls` in its root `extras`, each a flat list of corners in meters, collides with those convex pieces in place of its meshes when its `collision` is `convex`; an empty list collides with nothing.
- A model material whose `extras` set `mapcraft_specular` gets that as its specular, so the models MapCraft converts from a game's own formats have no shine.
- A model entity whose `vertex_light` key names an entry of the baked lighting's vertex light is drawn unlit by it: each surface with a second UV set takes the color its U coordinate counts to, times the world's `lightmap_gain`, and surfaces without one keep the scene's light.
  The light of every such model sits in one texture, which a shader made from each material reads at the instance's `light_offset`, so the props of one model share its mesh and Godot draws them in one call.
  Godot keeps room for 4096 instances with such a value by default, of which the addon takes half; props past that get a material of their own, which looks the same and costs a draw call each.
  Raise **Rendering > Limits > Global Shader Variables > Buffer Size** in the project settings for a map with more lit props.
- `<filter>` follows the face's own material: `nearest` for Nearest, `nearest_mipmap` for both Nearest Mipmap filters, and `linear` for the rest.
