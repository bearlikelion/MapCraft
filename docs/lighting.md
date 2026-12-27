# Lit preview

The Lit render mode (`Ctrl+Alt+4`) shows lighting and materials in the 3D view without compiling.
This page lists the keys and maps it reads, for people who make SDKs and materials.
To light a map, see [Light your map](guide/lighting.md) in the User Guide.

## Which light you see

| The map has | Lit shows |
|---|---|
| No lights | The [stand-in rig](#the-stand-in-rig) |
| `light`, `light_spot` or `light_environment` entities | Those lights, live |
| An SDK that bakes its own lighting | [Baked light](#baked-lighting) as well |

### What it can and cannot do

- Faces are shaded the way Godot shades them: metallic and roughness maps, normal maps, and ambient occlusion that darkens ambient light in creases.
- A faint ambient light keeps dark corners readable.
- Only the 64 lights nearest the camera shine at once.
- Live lights cast no shadows, so a sun also lights faces indoors.
- Entity boxes stay unlit.

<a id="shading"></a>

## Light keys

Lit reads the usual Source and Quake keys, so it works with any SDK whose lights follow either.

### Which entities are lights

| Classname | Read as |
|---|---|
| `light` or `light_*` | A light |
| `light_spot` | A spotlight |
| `light_environment` | The sun |
| Any entity with `_light` | A light too |

### Brightness and color

| Key | Read as |
|---|---|
| `_light` | Source color and brightness, `r g b brightness`; a lone number is a Quake brightness |
| `light` | Quake brightness, 300 when missing |
| `_color` | Quake color, `r g b` from 0 to 255 or 0 to 1 |
| `_ambient` | Ambient color and brightness, `r g b brightness` |

### Direction and cone

| Key | Read as |
|---|---|
| `angles`, `pitch` | Source spotlight and sun aim; pitch -90 points straight down |
| `_cone`, `_inner_cone` | Source spotlight cone, in degrees from its axis |
| `mangle`, `angle`, `_softangle` | Quake spotlight aim (yaw, pitch, roll) and cone |

### Falloff

Source lights fall off with the inverse square of distance.
Quake lights follow these keys:

| Key | Read as |
|---|---|
| `wait` | Scales the distance the light falls off over |
| `delay` | The curve: 0 linear, 1 inverse, 2 inverse square, 3 none, 5 softened inverse square |
| `_anglescale` | How much the light dims on faces it strikes at an angle, 0 to 1 |

### Worldspawn keys

These follow ericw-tools:

| Key | Read as |
|---|---|
| `light` or `_minlight`, `_minlight_color` | Minimum Quake light level and its color |
| `_sunlight`, `_sunlight_color` | Sun brightness and color |
| `_sunlight_mangle` or `_sun_mangle` | Sunlight direction (yaw, pitch, roll); straight down when missing |
| `_anglescale` | The sun's angle scale |

## Quake lights

A light is a Quake light when it has a lone brightness instead of Source's `r g b brightness`.
Quake values are lightmap levels, so Lit adds them up the way ericw-tools fills a lightmap and a Quake engine shows it.

- **Close up:** a face right next to a `light 255` shows its texture as it is.
  Where lights overlap it gets up to twice as bright, as Quake's overbright lighting does.
- **Falloff:** linear over `light / wait` units by default.
  The inverse and inverse square curves (`delay` 1, 2 and 5) are scaled by 128 units divided by `wait`.
- **At an angle:** a face keeps at least half the light (`_anglescale`, 0.5 by default), so floors under wall torches stay bright.
- **Minimum:** worldspawn `light` or `_minlight` sets the lowest level.
  Lit never shows a Quake map darker than a faint minimum of its own.
- **Sun:** worldspawn `_sunlight` adds ericw-tools' sun.
  `_sunlight2`, `_sunlight3`, bounce and dirt are not previewed.

Baked lighting uses the same math with shadows, and adds:

- **Sky light:** worldspawn `_sunlight2` and `_sunlight3`, from above and from below.
- **Soft shadows:** `_sunlight_penumbra` on the world and `_deviance` on a light.
- **Brightness:** worldspawn `_range`, 0.5 unless set.
- **Suns:** a light with `_sun 1`.
- **No other light:** a map with Quake lights leaves its `light_environment` to players and models, so no other sun or sky reaches its walls.

Not baked: `_surface` lights, projected textures and `_gamma`.
A `light` with a Source `_light` key is never read as a Quake light, so the two can stand in one map.

In Lit, without shadows, light from the next room shines through walls and floors.
So a map whose long inverse falloffs are stopped by walls in the game looks brighter in Lit.

## The stand-in rig

A map without light entities gets a stand-in rig, so you can still judge materials:

- a warm sun from high above at +X +Y, where the Textured mode's light comes from;
- a weaker cool fill from the opposite side;
- sky and ground ambient, bluish from above and brownish from below.

Once the map has a light, Lit uses only the map's lights.

## Godot sky and sun

A `light_environment` without `_light` is read the way the MapCraft Godot addon builds its sky and sun (see [Sky and sun](../godot/README.md#sky-and-sun)).
So changing its keys in the inspector previews the look the game gets.

- **Sky:** Lit draws Godot's procedural sky behind the map from `sky_top_color`, `sky_horizon_color` and `ground_color`, with a glow around the sun.
- **Sun:** it shines along `angles`, with `sun_color` and `sun_energy`.
  Pitch is its height above the horizon in degrees, and yaw the way its light travels.
- **Sky light:** surfaces take light from the sky scaled by `ambient_energy`.
- **Fog, tonemapping and color** are drawn too; [Sky, fog and color](environment-effects.md) lists the keys.

Keys you don't set take the addon's defaults.

### Source keys on the same entity

These win, in baked light and in Godot, so a ported map's props and players are lit by the sun the map was compiled with:

| Source key | Replaces |
|---|---|
| `pitch`, where negative points down | The pitch in `angles` |
| `_light "r g b brightness"` | `sun_color` and `sun_energy` |
| `_ambient` | The sky's light |

## Baked lighting

SDKs with a `[lightmaps]` section bake with MapCraft's own baker, from `light`, `light_spot` and `light_environment` entities.

- **While you edit,** the Lit view follows with quick draft bakes.
- **Run > Bake Lighting** makes the full one and saves it beside the map as a [`.mclight`](mclight-format.md) file.
- **`mapcraft-cli bake`** does the same from the command line.
  Its `--luxel`, `--bounces`, `--rays`, `--extra` and `--soft` win over the map's keys.

A luxel is one pixel of a lightmap.
These worldspawn keys set the bake:

### Sharpness

| Key | Default | Read as |
|---|---|---|
| `_lightmap_scale` | 64 | World units per luxel, not a texture size: smaller is sharper, and 1 is the smallest |
| `_lightmap_extra` | 1 | 2 or 4 bakes 2 x 2 or 4 x 4 samples per luxel and averages them, for smoother shadow edges |
| `_lightmap_soft` | 0 | Luxels on every side each luxel is averaged with, 0 to 8 |
| `_lightmap_bias` | 0.5 | How far off a surface light is measured |

- A face's own lightmap scale wins over `_lightmap_scale`.
- Draft bakes always take one sample.
- Raise `_lightmap_bias` against dark specks, and lower it against leaks through thin brushes.

### Bounced light

| Key | Default | Read as |
|---|---|---|
| `_bounce` | 1 | How many times light bounces, 0 to 16 |
| `_bouncecolorscale` | 1 | How much of a surface's color tints the light it bounces, 0 to 1 |
| `_bouncescale` | 1 | How many times as much light every surface bounces, 0 to 100 |

A surface bounces as much light as its texture is bright: a dark brick that reflects 5% of its light gains about 5% from any number of bounces.
Raise `_bouncescale` to brighten closed rooms with dark walls.
No surface bounces more than 95% of the light on it, so the light always fades.
Strong bounces also spread the walls' color through the room; lower `_bouncecolorscale` to keep the light white.

A material's emission lights the room around it, and changing its strength marks the bake out of date.
Glow, on the `light_environment`, only blurs what is already bright on screen and adds nothing to the bake.

### Dark corners

ericw-tools calls ambient occlusion "dirt":

| Key | Default | Read as |
|---|---|---|
| `_dirt` | 0 | 1 darkens corners and crevices |
| `_dirtdepth` | 128 | How far a surface looks for what crowds it, in world units |
| `_dirtscale` | 1 | Strength: 0.5 is fainter, 2 is much darker |
| `_dirtgain` | 1 | Lower values darken it and stretch it further from corners |
| `_dirtangle` | 88 | The cone it is measured over, 1 to 90 degrees; lower it to keep dirt off arches and the insides of pipes |

### Minimum light

| Key | Default | Read as |
|---|---|---|
| `_minlight` | 0 0 0 0 | Color and brightness no baked surface falls below |
| `_minlight_exclude` | | Materials whose faces take no minimum light, separated by commas |

Dirt is not applied to minimum light.

### Phong shading

`_phong 1` on a brush entity smooths the shading where its brush faces meet, so a ramp or pipe built from segments looks round.
On worldspawn it covers the brushes outside entities.

Faces meeting at up to `_phong_angle` degrees (89 unless set) share their normals, and sharper edges stay hard.
The Lit view, the baker and the Godot importer all follow it.

### Ported maps

A map ported from a `.bsp` keeps the lightmaps it was compiled with as `compiled.lighting` in its asset folder: VRAD's for a Source map, and those of ericw-tools or another light tool for a Quake map.
Ports made before v0.9.5 call the file `vrad.lighting`, which still works.

- Every face that still lies where a lit face of the BSP did takes that light as it is.
- Only faces that moved, are new, or that the game never drew are baked.
  In a Quake map they are baked as [Quake lights](#quake-lights), to match the faces around them.
- The bake reports how many faces kept their light.

Set `_lightmap_scale` to 16, the usual luxel size of both games, to keep the shadows as sharp as in the game.
The `.mclight` gets about eight times as big.

## Material maps

The maps come from the SDK's material plugin (see [PBR maps](plugin-api.md#pbr-maps)) and are read when a map first uses the material.

| Material | Maps |
|---|---|
| Godot materials (`.tres`) | From the material's own settings, below |
| Loose image sets with no `.tres` | From the file names, below |
| Source and Quake materials | None; they draw fully rough and not metallic |

Normal and roughness maps are loaded at up to 1024 pixels on a side.

### From a Godot material

- `normal_texture`, when `normal_enabled` is on.
- `ao_texture`, when `ao_enabled` is on.
- `roughness_texture` and `metallic_texture`, with their channels.
- The `roughness` and `metallic` values, which multiply their maps and default to 1 and 0 as in Godot.

### From file names

Files are named as ambientCG names them.
Beside `Bricks_Color.jpg`:

| File | Holds |
|---|---|
| `Bricks_NormalGL` | OpenGL normal map, green pointing up the picture, as Godot expects |
| `Bricks_NormalDX` | DirectX normal map; it is flipped, and `NormalGL` wins when a set has both |
| `Bricks_Roughness` | Roughness |
| `Bricks_Metalness` | Metallic |
| `Bricks_AmbientOcclusion` | Ambient occlusion |
| `Bricks_ORM` or `Bricks_ARM` | Occlusion, roughness and metallic, packed in red, green and blue |
