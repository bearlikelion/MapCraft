# Import a BSP map

Import a compiled Source map, such as a Counter-Strike: Source surf map, to zone it for SurfsUp.
A compiled map is the `.bsp` file the game plays, so you can bring in maps whose source files you do not have.

## Before you import

- Use an SDK that loads the Source BSP plugin, such as SurfsUp or Counter-Strike: Source.
  Without one, **File > Import** is grayed out.
- For the map's stock textures, set **Counter-Strike: Source game folder** (the `cstrike` folder) in **File > SDK Settings**.

MapCraft then reads the game's packages from that folder and from the `hl2` folder beside it.
Textures packed into the map itself load without it.

![SurfsUp SDK Settings with the Counter-Strike: Source game folder row highlighted](img/bsp-settings.webp#wide)

## Import

Choose **File > Import > Source BSP** and pick a `.bsp` file.

- Everything goes into a new layer named after the file, as one undo step, and the views frame it.
- The Output panel (`Ctrl+5`) sums up what came in: world brushes and how many are ramps, entities, brush entities, static props, decals, dropped brushes, displacements, and how many textures came from the map, from the game or were missing.
- When textures are missing because the Counter-Strike: Source folder is not set, it says so.

![The File menu with Import open, showing Source BSP](img/bsp-import.webp)

## What comes in

- **Versions:** BSP versions 19 to 21 (Counter-Strike: Source, Half-Life 2, Garry's Mod).
  Other versions are refused with a message naming the version.
  Compressed (LZMA) lumps are read.
- **Brushes:** rebuilt as solids from the brush planes the compiler kept, not as compiled faces, with their materials and texture alignment.
  Sides with no texture get `tools/toolsnodraw`.
  A world brush players pass through in Source, such as water or a hint brush, gets `collision` set to `none` on its faces, and the world gets `collision` set to `convex`, so the game collides brush by brush as Source does.
- **Brush entities:** their brushes, placed by the entity's origin and angles, with every key except `model`.
  One that Source starts non-solid, such as a `func_brush` with `Solidity` 1, a door with the Passable flag or a `func_wall_toggle` that starts invisible, gets `collision` set to `none`.
  One that starts disabled, or has `rendermode` 10, gets `visible` set to `0`.
- **Point entities:** with all their keys.
- **Displacements:** as brushes whose top face carries the grid, with each vertex's height, its move along the face and its blend alpha.
  A WorldVertexTransition material's `$basetexture2` becomes the face's blend material.
  A displacement with No Hull Collision set, or one players pass through, gets `collision` set to `none` on its face.
  The world gets `texture_blend` set to `linear`, so the game mixes the two textures by the vertex alpha alone, on the same UVs, as Source does.
- **Static props:** as `prop_static` point entities with `model`, `origin`, `angles`, `skin` and `solid`, and `fademindist` and `fademaxdist` when the prop fades out.
  A prop collides only when its `solid` is 2 or 6, as in Source; any other gets `collision` set to `none`.
  A `prop_dynamic` follows the same rule and also lets players through when its collision is disabled; a `prop_physics` collides unless it is debris, a `prop_physics_multiplayer` never does, and a `prop_door_rotating` always does.
  A solid prop collides with the convex pieces of its `.phy` file, not with its drawn triangles.
  **Tools > Brush > Collision to Brushes** turns those pieces into clip brushes, so a prop ramp's collision can be reshaped like any brush.
  A prop VRAD lit per vertex gets a `vertex_light` key naming that light in the map's lighting (see [Lighting](#lighting)).
- **Overlays and decals:** each overlay comes in as a [decal](materials.md#decals) in the port's `Decals` group, with its material, size, picture part and render order.
  Each `infodecal` that Source stamps when the map loads comes in the same way, at its texture's size times its material's `$decalscale`, on the world faces within 4 units of it.
  A decal draws on every face inside its box, so an overlay that Source limits to some of the faces under it can also show on their neighbors; trim its **Width**, **Height** or **Depth** if one does.
  An overlay that is not a rectangle comes in as the rectangle nearest its shape, and the Output panel counts those.
  An `infodecal` with a name, which Source stamps only when told to, stays an `infodecal` entity, and so does one that lies on no world face.
- **Materials:** faces keep their Source material names (lower case, without `materials/`), and patched cubemap copies go back to their base material.
  A texture's alpha shows through only when its material sets `$translucent`, `$alphatest` or an `$alpha` below 1; otherwise Source uses it as a shine mask, so it comes in opaque.
  An `$alphatest` material comes in cut out as Source cuts it: each pixel is fully solid or fully clear, split at the material's `$alphatestreference`, or at 0.7 of full alpha when it sets none, so a soft edged cutout such as a leaf or a lily pad draws solid in the game and not blended.
  An `$additive` material is not alpha tested.
- **Water:** a face whose material draws with Source's `Water` shader is read as the game reads it, through its patches, its `Water_DX90` block and its proxies.
  A port turns that into a water shader on the brush (see [Ported maps keep their own textures and models](#ported-maps-keep-their-own-textures-and-models)); any other import leaves the face its material.
- **Sky:** worldspawn's `skyname` is kept, and its six `skybox/<name>` faces come in as materials.
- **Game mode:** a map named `surf_`, `bhop_`, `kz_`, `climb_`, `jump_` or `strafe_` gets the world's `game_mode` set to match, unless the open map's world already has one.

Pictures come from the map's own packed files first, then from the game's packages, shrunk to fit in memory.
They are saved as PNG files in the `materials` folder of MapCraft's data folder (`~/.local/share/mapcraft/materials` on Linux), so they show in the Materials tab in later sessions too.

### Ported maps keep their own textures and models

When the import converts the map to another SDK, such as a CS:S map imported into SurfsUp, the map's textures and models become the map's own assets, so it plays like the original:

- A folder named after the `.bsp` is written beside it, such as `surf_x/` beside `surf_x.bsp`, and added to the map's asset folders.
- Every texture the map uses, from its packed files or the game's packages, is saved there at full size as `<material>.png`.
- Every prop model is saved there as `models/<path>.glb` with its textures inside, and the props point at it.
- The world gets a sky shader that draws the six `skybox/<name>` faces as Source does.
- Each water brush gets SurfsUp's Source water shader, set up as SurfsUp's SourceGD importer sets it up: the animated normal map and its scroll, the refraction and reflection amounts and tints, the fog color and range, and the cubemap.
  The normal map's frames are saved as one picture named `<texture>_frames`, and the cubemap as `<cubemap>_panorama`.
  In the game the water refracts and mirrors the scene and fogs with its depth; the 3D views have no depth to read, so there it is half its fog range deep everywhere and the cubemap stands in for the mirror.
  The surface draws from above only, and the port adds no volume to swim in.
- What the map's sky brushes hide is saved there as `sky.mcsky` (see [Sky](#sky)).
- Saving and playing the map packs all of it into the map's `.mcpck`.

### How the layer is sorted

The layer follows the tree SurfsUp's SourceGD importer builds, so a map looks the same in MapCraft and in the game.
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

Counter-Strike's spawns become one `info_player_start` at the top of the layer.
It stands where SurfsUp spawns the player: the teleport destination named like the map's start (`td_mapstart`, `map_start`, `s1_start` and so on), or else the first spawn in the map.

Faces of visible brushes that the game never draws are often `tools/toolsnodraw`, which walls off the inside of a compiled map.
Turn off **View > Show > Nodraw** to see past them.
A drawn brush's clip sides, such as the player clip under a surf ramp, come in as nodraw, since one clip face would hide the whole brush.
A brush that is player clip on every side comes in as `tools/toolsplayerclip` (`tools/clip` in a SurfsUp port) though VBSP compiled its sides to nodraw, so the map's invisible walls read as clips and collide as they did in Source.

### Lighting

A port keeps the map's VRAD lightmaps in its asset folder, and the Lit view and Bake Lighting use them on every face that has not moved (see [Baked lighting](../lighting.md#baked-lighting)).
Displacements keep theirs too, blended terrain included.
Faces you move or add are baked from the map's lights, so the rest of the map keeps the light it had in Counter-Strike: Source.

The port is lit the way SurfsUp's SourceGD importer lights a map, so it looks the same in the game:

- A map without HDR lighting has its luxels run through the curve Source shows them by, which lifts the dark end and caps the bright one.
- The world gets `lightmap_mode` set to `unshaded` and `lightmap_gain` set to `2`: the game draws lightmapped faces unlit, as their texture times twice their lightmap, with no `LightmapGI`.
- The `light_environment` gets the look as keys: Reinhard tonemapping at exposure 1.35 and white 4, saturation 1.1, an ambient color in the hue of the lightmaps at energy 0.3, a sun energy of a hundredth of the `_light` brightness kept between 0.1 and 0.6, sun shadows off (turn on **Shadows** in its inspector to get them, out to 400 meters), auto exposure, and glow when the map has HDR lighting.
  An `env_fog_controller` with fog enabled adds depth fog with its color, start, end and density.
- A static prop keeps the color VRAD gave each of its vertices (the map's `sp_<n>.vhv` files), and the game draws it unlit by them.
  A prop whose flags turn that light off keeps the scene's light.
- An `UnlitGeneric` prop material, such as the colored face of a surf ramp, shows its texture as it is, with no light at all.
  A `$selfillum` one keeps the scene's light and glows by its texture on top.
  Materials that are additive or fogless, cutouts that draw one side and translucent ones that draw both keep the scene's light.
- The [Lit view](views.md#lit) draws the port the same way: faces as their texture times twice their lightmap, and props by their vertex colors or their own look.
- Prop materials have no specular shine.

## Refresh a port

A port keeps what MapCraft read from the `.bsp` at the time, and a newer MapCraft may read the same file better, such as lighting a prop an older version left dark.
**File > Import > Refresh Port…** reads the `.bsp` again for the map that is open and leaves your edits alone:

1. Pick the `.bsp` the map was ported from; it must still lie beside the port's asset folder.
2. Its pictures, models, lightmaps and sky are written over the ones in the asset folder.
3. Each prop takes the vertex light the fresh read gives the prop in its place, and a prop you moved keeps the light it had.

Brushes, entities and everything else you changed stay as they are.

> [!NOTE]
> Undo puts the props' `vertex_light` keys back but not the files, so refresh again rather than undoing one.

## Limits

- Brushes with no volume, and brushes with more than 2048 sides, are dropped.
- Water overlays are not read.
- The Counter-Strike: Source SDK has no `decal` class: decals draw in its views, **Check for Problems** lists each as an unknown class, and a `.vmf` export does not turn them back into overlays.
- Without a conversion, models are drawn from the game's packages but stay `.mdl` files the SDK cannot pack.
- Textures that were not found show as MapCraft's missing texture checkerboard.
- Without a conversion, Godot looks for materials in its own material folder, not in MapCraft's data folder.
  To see the textures in Godot, copy the PNG files from there into that folder, keeping their subfolders.

## Zone a CS:S surf map for SurfsUp

Zones are the areas SurfsUp acts on, such as the start, the finish and stage teleports.
Importing a `.bsp` while the map uses the SurfsUp SDK converts it to SurfsUp as it comes in, by the rules in the SDK's `convert/cstrike.toml` (see [SDK manifests](../sdk-format.md#converting-maps)):

- one `info_player_start` stands in for Counter-Strike's spawns;
- `trigger_teleport` becomes `teleport_zone`, its `target` the zone's destination and its `landmark` the zone's **Offset from**, so a landmark teleport still carries the player's offset over, and `info_teleport_destination` becomes `teleport_destination`;
- `trigger_push` becomes `zone_booster` and `trigger_hurt` becomes `kill_box`;
- `func_wall`, `func_brush`, doors and the other solid brush entities keep their class and keys, and the game makes each a static body that follows its `collision` and `visible` keys;
- buy zones, bomb targets and other Counter-Strike game modes are removed.

The status line counts what changed; undo once to keep the map as it came.
A map already open in the Counter-Strike: Source SDK converts the same way from **File > Switch SDK…** with **Convert** beside SurfsUp.

What is left is done by hand:

1. Save the map as a `.mcmap`.
2. Switch to **Objects** (`Alt+2`) or **Solids** (`Alt+3`), since in Groups mode a click selects a whole import group.
3. **Start and finish:** CS:S surf maps keep these in the server's timer, not in the map.
   With the server's SurfTimer zone file for the map (`surf_x.zon`), choose **File > Import > SurfTimer zones**: each course's start and finish come in as `zone_start` and `zone_finish`, bonuses with their `course_id`, and the main course's stages and checkpoints as `zone_split` in order.
   With the map's Momentum Mod zone file (`surf_x.json`), choose **File > Import > Momentum Mod zones** instead: every track's start, finish and checkpoints come in the same way, bonus checkpoints as that course's `zone_split`s, and the areas that allow bunny hopping as `bhop_zone`s.
   A zone drawn as an outline keeps its shape, and one made of several regions is one entity with a brush for each; cancel zones are left out, since SurfsUp has none.
   Without either, click `zone_start` in the Entities tab, select the start platform and choose **Tools > Organize > Zone from Selection**, then do the same with `zone_finish`.
4. Run **Tools > Check for Problems** (`Alt+P`) and fix what is left; it lists every class the SurfsUp SDK does not define.

![The class list at the top of the inspector, open on a SurfsUp zone, listing zone_start, zone_finish, kill_box, teleport_zone and the other brush classes](img/bsp-class.webp)

> [!NOTE]
> SurfsUp maps collide as one triangle mesh in Godot, so seams between ramp brushes cannot catch players; see [Play it in Godot](godot.md#import-options).
> [Entities and zones](entities.md) covers the inspector and Zone from Selection in more detail.

### Sky

Source never draws a sky brush.
It shows the sky in its place, and leaves out the rooms its visibility data says cannot be seen from where the player stands.
A game that draws the whole map shows other stages through the sky instead, so a port brings what the game needs to hide them, the way SurfsUp's SourceGD importer does:

- Every sky face of the compiled map comes along with how far behind it its sky brush ends, and with which parts of the map see past it.
  They are kept in the port's asset folder as `sky.mcsky` ([the format](../mcsky-format.md)) and packed with the map.
- In the game those faces draw the sky and hide whatever lies behind their brush, except from the places Source would have shown it from.
- The group holding the `sky_camera`, Skybox3D, is the map's 3D skybox: the game draws it behind the map at the camera's `scale`, around the camera, with the camera's fog.
- A `tools/toolsskybox2d` face shows only the six sky pictures, never the 3D skybox.

The sky faces are read from the compiled map, not from the brushes, so they stay where they were when a sky brush is moved or deleted; import the `.bsp` again after changing the map's sky.
MapCraft's own views draw the sky brushes as they are, and the 3D skybox at its own small size.
