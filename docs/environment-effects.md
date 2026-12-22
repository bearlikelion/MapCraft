# Sky, fog and color

<a id="godot-environment-rendering-in-mapcraft"></a>

One entity, `light_environment`, sets a map's sun, sky, fog, tonemapping, color and glow.
The Godot addon turns its keys into a `WorldEnvironment`, and the editor's Lit view draws most of them too.
The SurfsUp SDK lists them all in the inspector.

The Lit view is MapCraft's own renderer, not Godot's.
It matches Godot closely for some effects, comes near for others, and leaves some out.

<a id="implemented-controls"></a>

## Sun and sky

| Key | Default | Range | What it does |
|---|---|---|---|
| `angles` | | | Where the sun points |
| `sun_color` | `255 245 230` | 0 to 255 each | The sun's color |
| `sun_energy` | 1 | 0 to 64 | The sun's brightness |
| `sky_top_color` | `77 122 191` | 0 to 255 each | The sky overhead |
| `sky_horizon_color` | `184 204 224` | 0 to 255 each | The sky at the horizon |
| `ground_color` | `51 54 59` | 0 to 255 each | The sky below the horizon |
| `sky_curve` | 0.15 | 0.001 to 1 | How fast the sky fades to the horizon |
| `ground_curve` | 0.02 | 0.001 to 1 | The same, for the ground |
| `sky_energy_multiplier` | 1 | 0 to 64 | Brightness of the sky and its light |
| `ground_energy_multiplier` | 1 | 0 to 64 | The same, for the ground |
| `ambient_energy` | 1 | 0 to 64 | How much the sky lights what the sun misses |

In the Lit view the sun is a directional light, as in Godot.
The sky and its ambient light are close to Godot's procedural sky.

## Fog

Fog turns on by itself when `fog_density` or `fog_height_density` is set.
Set `fog_enabled` to `0` to turn it off; `-1` or `auto` is the same as leaving it out.

| Key | Default | Range | What it does |
|---|---|---|---|
| `fog_mode` | `0` | `0` or `1` | How it builds up: `0` (`exponential`) by density, `1` (`depth`) between two distances |
| `fog_density` | 0 | 0 to 1 | How thick it is, per meter |
| `fog_color` | The horizon's color | 0 to 255 each | Its color |
| `fog_light_energy` | 1 | 0 to 64 | Its brightness |
| `fog_sun_scatter` | 0 | 0 to 1 | How much it glows toward the sun |
| `fog_sky_affect` | 1 | 0 to 1 | How much it covers the sky |
| `fog_aerial_perspective` | 0 | 0 to 1 | How much it takes the sky's color |

These keys count only in depth mode:

| Key | Default | Range | What it does |
|---|---|---|---|
| `fog_depth_begin` | 10 | 0 to 4000 meters | Where the fog starts |
| `fog_depth_end` | 100 | 0 to 4000 meters | Where it is thickest; 0 uses 4000 |
| `fog_depth_curve` | 1 | 0.00001 to 16 | How it builds up in between |

And these add fog that lies low or hangs high:

| Key | Default | Range | What it does |
|---|---|---|---|
| `fog_height` | 0 | -1024 to 1024 meters | The height it starts from, above map Z 0 |
| `fog_height_density` | 0 | -16 to 16 | How thick it is |

Depth and height fog use Godot's own formulas.
Sun scatter is close to Godot's, and aerial perspective blends toward the procedural sky, not Godot's blurred one.

## Tonemapping and color

| `tonemap_mode` | In the Lit view |
|---|---|
| `0` or `linear` | As in Godot |
| `1` or `reinhardt` | As in Godot (extended Reinhard) |
| `2` or `filmic` (the default) | As in Godot |
| `3` or `aces` | Close to Godot's ACES, not an exact match |
| `4` or `agx` | As in Godot, at its default white 16.29 and contrast 1.25 |

| Key | Default | Range | What it does |
|---|---|---|---|
| `tonemap_exposure` | 1 | 0 to 64 | Brightness before tonemapping |
| `tonemap_white` | 1 | 0.001 to 64 | The brightest value, for Reinhard and filmic |
| `adjustment_enabled` | off | | Turns on the three below |
| `adjustment_brightness` | 1 | 0 to 8 | Brightness after tonemapping |
| `adjustment_contrast` | 1 | 0 to 8 | Contrast |
| `adjustment_saturation` | 1 | 0 to 8 | Saturation |

## Glow

Glow shows only in Godot, not in the Lit view.
The defaults are Godot's own.

| Key | Default | Range |
|---|---|---|
| `glow_enabled` | off | |
| `glow_intensity` | 0.3 | 0 to 8 |
| `glow_strength` | 1 | 0 to 2 |
| `glow_bloom` | 0 | 0 to 1 |
| `glow_hdr_threshold` | 1 | 0 to 64 |
| `glow_hdr_scale` | 2 | 0 to 4 |
| `glow_hdr_luminance_cap` | 12 | 0 to 256 |
| `glow_mix` | 0.05 | 0 to 1 |
| `glow_blend_mode` | `1` | `0` additive, `1` screen, `2` softlight, `3` replace, `4` mix |

## What it applies to

- Fog and color change lit faces, baked faces and the sky, but not the editor's own lines and gizmos.
- Textured, Flat, Wireframe and 2D views keep their plain look for editing.

### Wrong values

- A number outside its range moves to the nearest limit.
- Something that is not a number uses the default.
- Broken sun angles and colors use the default too.

Each gives a warning in the Output panel.

<a id="remaining-godot-environment-work"></a>

## Not supported yet

Turning on one of these gives a warning, and nothing is drawn: `ssao_enabled`, `ssil_enabled`, `ssr_enabled`, `sdfgi_enabled`, `volumetric_fog_enabled`, `adjustment_color_correction` and `auto_exposure_enabled`.
The addon does not set them up in Godot either.
Its own `auto_exposure` key does work in the game (see [Sky and sun](../godot/README.md#sky-and-sun)).

## More detail

## What the Lit view needs for each

| Effect | The renderer needs |
|---|---|
| Panorama and physical skies, sky cover, sky rotation, custom FOV and energy modes | More sky resources, panorama sampling, an atmosphere model and a background choice |
| Ambient color, source and sky contribution, and reflection sources | Ambient source mixing, and irradiance and specular cubemaps |
| Sun shadows and contact shadows | Shadow maps, cascade fitting and shadow filtering |
| Glow, glow levels and glow maps | HDR targets, and threshold, downsample, upsample and compositing passes |
| SSAO | Resolved depth and normal textures, spatial samples and denoising |
| SSIL | Screen-space indirect lighting, reprojection and temporal history |
| SSR | Depth-pyramid tracing, hit history, rough reflection filtering and fallbacks |
| SDFGI | Voxelization, cascaded distance fields, irradiance propagation and ray tracing |
| Volumetric fog | Froxel volumes, light injection, integration and temporal reprojection |
| Exact ACES, and AgX white and contrast | Matching color-space transforms, exposure calibration and controls |
| Color correction LUTs | Bounded LUT resources and color-grading sampling |
| Auto exposure, camera exposure and depth of field | Luminance history, CameraAttributes and depth-of-field passes |
| Temporal effects and quality settings | Motion vectors, history per view and renderer quality settings |

Godot's own renderer also varies between Forward+, Mobile and Compatibility.
Its [Environment reference](https://docs.godotengine.org/en/4.6/classes/class_environment.html) has the details.

In the code, warnings travel through `SceneData.environment_warnings` and the renderer log.
