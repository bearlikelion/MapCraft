# BSP import

**File > Import > Source or Quake BSP** reads a compiled map and can turn it into a map for another game.
This page lists exactly what comes across from a Source map; [Quake maps](#quake-maps) are at the end.
To bring a map in step by step, see [Bring a CS:S map to SurfsUp](guide/importing-bsp.md) in the User Guide.

## Before you import

- Use an SDK that loads the Source BSP plugin.
- Set **Counter-Strike: Source game folder** in SDK Settings.
  The import reads the game's packages from it, and from the `hl2` folder beside it.
  Textures packed into the map itself load without them.
- The map must be BSP version 19 to 21: Counter-Strike: Source, Half-Life 2 or Garry's Mod.
  Other versions are refused with a message that names the version.
  Compressed (LZMA) maps work.

## Plain import or port

What you get depends on the SDK of the map that is open:

| Open map's SDK | You get |
|---|---|
| The game the `.bsp` is from, such as Counter-Strike: Source | A plain import: brushes, entities and the game's own models |
| Another game with rules for it, such as SurfsUp | A port: the same, converted to that game, with its own copies of the textures, models, light and sky |

## What comes in

### Brushes

Brushes are rebuilt as solids from the planes the compiler kept, with their materials and texture alignment.
Sides with no texture get `tools/toolsnodraw`.

The game collides brush by brush, as Source does:

- The world gets `collision` set to `convex`.
- A world brush players pass through in Source, such as water or a hint brush, gets `collision` set to `none` on its faces.

### Entities

- **Point entities** come in with all their keys.
- **Brush entities** come in with their brushes, placed by the entity's origin and angles, and every key except `model`.
- One that Source starts non-solid gets `collision` set to `none`: a `func_brush` with `Solidity` 1, a door with the Passable flag, or a `func_wall_toggle` that starts invisible.
- One that starts disabled, or has `rendermode` 10, gets `visible` set to `0`.

### Terrain

A displacement becomes a brush whose top face carries the grid: each vertex's height, its move along the face and its blend alpha.

- A WorldVertexTransition material's `$basetexture2` becomes the face's second material.
- The world gets `texture_blend` set to `linear`, so the game mixes the two by the vertex alpha alone, on the same UVs, as Source does.
- One with No Hull Collision set, or that players pass through, gets `collision` set to `none` on its face.

### Props

A static prop becomes a `prop_static` with `model`, `origin`, `angles`, `skin` and `solid`.
It also gets `fademindist` and `fademaxdist` when it fades out.

Which props collide, as in Source:

| Prop | Collides |
|---|---|
| `prop_static` | When its `solid` is 2 or 6; any other gets `collision` set to `none` |
| `prop_dynamic` | The same, unless its collision is disabled |
| `prop_physics` | Unless it is debris |
| `prop_physics_multiplayer` | Never |
| `prop_door_rotating` | Always |

A solid prop collides with the convex pieces of its `.phy` file, not with the triangles you see.
**Tools > Brush > Collision to Brushes** turns those pieces into clip brushes, so you can reshape a prop ramp's collision like any brush.

A prop that VRAD lit per vertex gets a `vertex_light` key, which names that light in the map's lighting (see [Lighting](#lighting)).

### Overlays and decals

Each overlay becomes a [decal](guide/materials.md#decals) in the port's `Decals` group, with its material, size, picture part and render order.

- **`infodecal`:** one that Source stamps when the map loads comes in the same way, at its texture's size times its material's `$decalscale`, on the world faces within 4 units of it.
  One with a name, or that lies on no world face, stays an `infodecal` entity.
- **Too wide:** a decal draws on every face inside its box, so an overlay that Source limits to some faces can also show on their neighbors.
  Trim its **Width**, **Height** or **Depth** if one does.
- **Not a rectangle:** such an overlay comes in as the nearest rectangle, and the Output panel counts them.

### Materials

Faces keep their Source material names, in lower case and without `materials/`.
Patched cubemap copies go back to their base material.

Whether a texture has see-through parts follows its material, as in Source:

| Material sets | Comes in |
|---|---|
| `$translucent`, or an `$alpha` below 1 | See-through |
| `$alphatest` | Cut out: each pixel is fully solid or fully clear |
| `$additive` | Not cut out, even with `$alphatest` |
| None of these | Opaque, since Source uses the alpha as a shine mask |

A cutout splits at the material's `$alphatestreference`, or at 0.7 of full alpha without one.
So a soft edged leaf or lily pad draws solid in the game, not blended.

Pictures come from the map's own packed files first, then from the game's packages, shrunk to fit in memory.
They are saved as PNG files in the `materials` folder of MapCraft's data folder (`~/.local/share/mapcraft/materials` on Linux), so they show in the Materials tab later too.

### Water, sky and game mode

- **Water:** a material with Source's `Water` shader is read as the game reads it, through its patches, its `Water_DX90` block and its proxies.
  A port turns it into a water shader on the brush; any other import leaves the face its material.
- **Sky:** worldspawn's `skyname` is kept, and its six `skybox/<name>` faces come in as materials.
- **Game mode:** a map named `surf_`, `bhop_`, `kz_`, `climb_`, `jump_` or `strafe_` gets the world's `game_mode` set to match, unless the open map's world already has one.

## Ported maps keep their own textures and models

A port takes its textures and models with it, so it plays like the original.
The import writes a folder named after the `.bsp` beside it, such as `surf_x/` beside `surf_x.bsp`, and adds it to the map's asset folders.

| Saved there | As |
|---|---|
| Every texture the map uses, at full size | `<material>.png` |
| Every prop model, with its textures inside | `models/<path>.glb`, and the props point at it |
| What the map's sky brushes hide | `sky.mcsky` (see [Sky](#sky)) |

Saving and playing the map packs all of it into the map's `.mcpck`.
The world also gets a sky shader that draws the six `skybox/<name>` faces as Source does.

### Water in a port

Each water brush gets SurfsUp's Source water shader, set up as the SourceGD importer sets it up: the animated normal map and its scroll, the refraction and reflection amounts and tints, the fog color and range, and the cubemap.

- **In the game** the water refracts and mirrors the scene, and fogs with its depth.
- **In the 3D views** there is no depth to read, so it is half its fog range deep everywhere, and the cubemap stands in for the mirror.
- The surface draws from above only, and the port adds no volume to swim in.
- The normal map's frames are saved as one picture named `<texture>_frames`, and the cubemap as `<cubemap>_panorama`.

## Converting to SurfsUp

Importing a `.bsp` while the map uses the SurfsUp SDK converts it as it comes in, by the rules in the SDK's `convert/cstrike.toml` (see [Converting maps](sdk-format.md#converting-maps)):

- one `info_player_start` stands in for Counter-Strike's spawns;
- `trigger_teleport` becomes `teleport_zone`, its `target` the zone's destination and its `landmark` the zone's **Offset from**, so a landmark teleport still carries the player's offset over, and `info_teleport_destination` becomes `teleport_destination`;
- `trigger_push` becomes `zone_booster` and `trigger_hurt` becomes `kill_box`;
- triggers whose flags never let players in, such as a push for physics objects only, are removed;
- `func_wall`, `func_brush`, doors and the other solid brush entities keep their class and keys, and the game makes each a static body that follows its `collision` and `visible` keys;
- buy zones, bomb targets and other Counter-Strike game modes are removed.

The status bar counts what changed; undo once to keep the map as it came.

A map already open in the Counter-Strike: Source SDK converts the same way: **File > Switch SDK…**, then **Convert** beside SurfsUp.

## Limits

- Brushes with no volume, and brushes with more than 2048 sides, are dropped.
- Water overlays are not read.
- Textures that were not found show as MapCraft's missing texture checkerboard.
- The Counter-Strike: Source SDK has no `decal` class.
  Decals draw in its views, **Check for Problems** lists each as an unknown class, and a `.vmf` export does not turn them back into overlays.

Without a conversion:

- Models are drawn from the game's packages but stay `.mdl` files the SDK cannot pack.
- Godot looks for materials in its own material folder, not in MapCraft's data folder.
  To see the textures in Godot, copy the PNG files from there into that folder, keeping their subfolders.

## More detail

## How the layer is sorted

The import makes one layer, with the same tree SurfsUp's SourceGD importer builds, so a map looks the same in MapCraft and in the game.
Empty groups are left out.

| Group | Holds |
|---|---|
| World | World brushes with a face the game draws |
| Skybox3D | Brushes and entities in the 3D skybox, the part of the map `sky_camera` sees |
| BrushCollision | World brushes made only of tool materials, such as clips, nodraw and skybox walls; starts hidden |
| LadderCollision | Ladder brushes, each a `func_ladder` entity; starts hidden |
| SourceEntities | Triggers, brush entities, teleport destinations and every other entity |
| Props | `prop_` entities, static props included |
| SourceEnvironment | Lights, `env_sun`, fog, tonemap and shadow controllers |

### The spawn

Counter-Strike's spawns become one `info_player_start` at the top of the layer.
It stands where SurfsUp spawns the player: the teleport destination named like the map's start (`td_mapstart`, `map_start`, `s1_start` and so on), or else the first spawn in the map.

### Nodraw and clip

- Faces that the game never draws are often `tools/toolsnodraw`, which walls off the inside of a compiled map.
  Turn off **View > Show > Nodraw** to see past them.
- A drawn brush's clip sides, such as the player clip under a surf ramp, come in as nodraw, since one clip face would hide the whole brush.
- A brush that is player clip on every side comes in as `tools/toolsplayerclip`, or `tools/clip` in a SurfsUp port.
  VBSP compiled its sides to nodraw, but this way the map's invisible walls read as clips and collide as they did in Source.

## Lighting

A port keeps the map's VRAD lightmaps in its asset folder.
The Lit view and Bake Lighting use them on every face that has not moved, blended terrain included (see [Baked lighting](lighting.md#baked-lighting)).
Faces you move or add are baked from the map's lights, so the rest keeps the light it had in Counter-Strike: Source.

The port is lit the way SurfsUp's SourceGD importer lights a map, so it looks the same in the game.
The [Lit view](guide/views.md#lit) draws it that way too.

### Faces

- The world gets `lightmap_mode` set to `unshaded` and `lightmap_gain` set to `2`.
  The game then draws lightmapped faces unlit, as their texture times twice their lightmap, with no `LightmapGI`.
- A map without HDR lighting has its luxels run through the curve Source shows them by, which lifts the dark end and caps the bright one.

### Sun, fog and tone

The `light_environment` gets the look as keys:

| Setting | Value |
|---|---|
| Tonemapping | Reinhard, exposure 1.35, white 4 |
| Saturation | 1.1 |
| Ambient | A color in the hue of the lightmaps, at energy 0.3 |
| Sun energy | A hundredth of the `_light` brightness, kept between 0.1 and 0.6 |
| Sun shadows | Off; turn on **Shadows** in its inspector to get them, out to 400 meters |
| Auto exposure | On |
| Glow | On when the map has HDR lighting |

An `env_fog_controller` with fog enabled adds depth fog with its color, start, end and density.

### Props

- A static prop keeps the color VRAD gave each of its vertices (the map's `sp_<n>.vhv` files), and the game draws it unlit by them.
  A prop whose flags turn that light off keeps the scene's light.
- An `UnlitGeneric` material, such as the colored face of a surf ramp, shows its texture as it is, with no light at all.
- A `$selfillum` material keeps the scene's light and glows by its texture on top.
- These keep the scene's light too: additive materials, ones without fog, cutouts that draw one side, and translucent ones that draw both.
- Prop materials have no specular shine.

## Sky

Source never draws a sky brush.
It shows the sky in its place, and leaves out the rooms its visibility data says cannot be seen from where the player stands.
A game that draws the whole map would show other stages through the sky instead.

So a port brings what the game needs to hide them, the way SurfsUp's SourceGD importer does:

- **Sky faces:** every sky face of the compiled map comes along, with how far behind it its sky brush ends and which parts of the map see past it.
  They are kept as `sky.mcsky` ([the format](mcsky-format.md)) and packed with the map.
- **In the game** those faces draw the sky and hide whatever lies behind their brush, except from the places Source would have shown it from.
- **3D skybox:** the group holding the `sky_camera`, Skybox3D, is drawn behind the map at the camera's `scale`, around the camera, with the camera's fog.
- **`tools/toolsskybox2d`** faces show only the six sky pictures, never the 3D skybox.

The sky faces are read from the compiled map, not from the brushes, so they stay where they were when you move or delete a sky brush.
Import the `.bsp` again after changing the map's sky.

MapCraft's own views draw the sky brushes as they are, and the 3D skybox at its own small size.

## Quake maps

The same menu item reads Quake maps: version 29, BSP2 and 2PSB files.
Half-Life maps (version 30) are refused with a message that says so.

### Before you import a Quake map

Set **Quake folder** in SDK Settings to the folder that holds `id1`.
A Quake map carries its textures, but their colors are in the game's `id1/pak0.pak`.
Without it the textures come in gray; set the folder and use **File > Import > Refresh Port…** to color them.

### Quake brushes

A Quake map keeps no brushes, only the planes that split it into solid and empty space.

- The import rebuilds convex brushes from the solid space, cuts them where the texture changes, and joins them as far as they stay solid, so a ramp comes back as one face.
- A map compiled with its brush list (`BRUSHLIST`) uses that list instead.
- Sides that nothing was drawn on get `tools/toolsnodraw`.
- Walls that only players feel, such as clip brushes, come in as `tools/clip` in the hidden group **Collision**.
  They are rebuilt from what Quake's players collide with, so they can be split differently than the mapper drew them.
- Faces with air on both sides, such as cobwebs, become brushes one unit thick that players pass through.
- Water, slime and lava are brushes players pass through, in the group **Liquids**.
  Lava also gets a `kill_box`.
- One unit stays one unit.
  Gravity, step height and the player's width are the same in Quake and SurfsUp, but SurfsUp's player is 72 units tall and Quake's is 56, so gaps between the two need a crouch.

### Quake textures

- Materials are named `quake/<texture>`, with `_` for signs a map pack cannot hold: `*lava1` is `quake/_lava1`.
- A `{` texture is cut out where Quake leaves it clear.
- An entity's `alpha` is part of its material, as in `quake/window_alpha40`.
  Glass is a little darker in its picture than in Quake, since SurfsUp blends light where Quake blends screen colors.
- Animated textures, warping liquids and scrolling skies stand still, and pixels that glow in the dark do not glow.

### Quake sky

The two layers of the map's largest sky texture are drawn into six pictures, bent over the player as Quake does.
Players stand on sky brushes, as in Quake.

### Quake light

The map's lightmaps are kept, in color when the file has them (`RGBLIGHTING`), and are shown as Quake shows them.
Many Quake clients brighten the picture on top of that; raise `lightmap_gain` on the world to do the same.
A map without lightmaps is fully bright, as are liquids.
A `.lit` file beside the map is not read.

Faces you move or add are baked from the map's own lights with the math ericw-tools uses, so they match the faces around them (see [Quake lights](lighting.md#quake-lights)).

- Lights keep their Quake keys: `light`, `wait`, `delay`, `_color`, `mangle`, `angle` and the rest.
  A light aimed at a `target` gets the `mangle` that points there.
- The world keeps its sun, sky light, dirt and bounce keys.
  Light does not bounce unless the map asks for it, as in ericw-tools.
- In a map without lightmaps, new faces are fully bright too.
- Lights with a `_surface` key are left out, since they only light the faces with that texture, which the lightmaps already show.

### Quake entities

| In Quake | In SurfsUp |
|---|---|
| `race_route_start`, or the `info_player_start` nearest the start line | `info_player_start` |
| `trigger_teleport`, `info_teleport_destination` | `teleport_zone`, `teleport_destination` |
| `trigger_hurt` | `kill_box` |
| `trigger_push`, and Slide's `trigger_zip` and `point_zip` | `zone_booster` |
| Slide's `trigger_start`, `trigger_check`, `trigger_end` and their `point_` forms | `zone_start`, `zone_split`, `zone_finish` |
| `race_route_start` and its `race_route_marker` chain | The same zones, a course for each route |
| `func_illusionary`, `func_door`, `func_door_secret` | `func_illusionary`, so players pass through |
| Every other `func_` with a model | `func_detail`, standing where it was built |
| `light` and every `light_` class | `light` |

- A zone thinner than 64 units is widened to 64, so fast players do not skip it.
- A route that starts where another one does is left out.
- A map not named `surf_`, `bhop_` and so on gets `game_mode` set to `bhop`, since its players run on floors.
- Anything else, such as items, monsters and sounds, is left out, and the Output panel lists it.
