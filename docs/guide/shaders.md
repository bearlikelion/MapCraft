# Shaders and skies

A **shader** is a tiny program that draws a surface.
It can make water ripple, lava glow, or colors move across the sky.
You do not have to write one: MapCraft comes with eleven, and there are many more on the web.

![A house under a night sky with green northern lights, a pool with rippling water, and posts with glowing stripes: the sky, the water and the stripes are shaders](img/shader-result.webp#wide)

## Fill a pool with water

1. Draw a thin block where the water goes.
2. In the inspector, click **Shader library** and choose **Water**.

![A block in a pool (1), and Shader library with Water in the inspector (2), and below it the same pool with water](img/shader-water.webp)

Players can stand on it.
To let them fall in, click **illusionary** under **Type** in the inspector.

> [!TIP]
> A new block is painted with the current material when you give it a shader, so all its sides show water.
> Give a side the `tools/skip` material to leave the water off it.

## Pick another ready-made shader

The other ten work the same way.
You can also find them under **Tools > Shader > Library**.

![Eleven cubes with their names: Water, Lava, Flowing Texture, Frosted Glass, Crystal, Portal, Force Field, Hologram, Heat Haze, Grid and Arrows](img/shader-library.webp#wide)

- **Flowing Texture** moves the block's own material along, for a waterfall or a conveyor belt.
- **Heat Haze** is see-through and bends what is behind it.
- **Arrows** shows players which way to go, for example on a booster.
  Raise **Count** under **Shader Parameters** for smaller arrows.

## Change how it looks

1. Click the block.
2. Under **Shader Parameters** in the inspector, pick other colors and drag the sliders.

![The pool with blue water (1), its colors and ripples changed under Shader Parameters (2), and the pool with rough green water](img/shader-settings.webp)

You see each change right away.
The round arrow beside a setting puts it back.

## Give your map its own sky

1. Click an empty spot, so that nothing is selected.
2. In the inspector, click **Add sky shader** under **Shader**.
3. Pick the two colors under **Shader Parameters**.

![An empty spot in the 3D view (1), Add sky shader in the inspector (2), and Sky Top and Horizon changed to purple and pink (3)](img/shader-sky.webp)

The shader takes the place of the normal sky.
Sunlight still comes from your [`light_environment`](lighting.md#add-the-sun).

## Use a shader from the web

[Godot Shaders](https://godotshaders.com/) is a big collection that anyone can use.
Look under [Spatial](https://godotshaders.com/shader-type/spatial/) for blocks, and under [Sky](https://godotshaders.com/shader-type/sky/) for the sky.

1. Open a shader you like, and copy all of its code.
2. In MapCraft, click a block, click **Add shader**, and then **Edit shader**.
   For a sky, select nothing and click **Add sky shader** instead.
3. Click in the code, press `Ctrl+A`, and then `Ctrl+V`.
4. Click **Viewport** to see it on your map.

![A post selected in the 3D view, with Add shader and then Edit shader in the inspector (2), the code in the Script tab (3), and Viewport above it (4)](img/shader-web.webp)

Do you have a `.gdshader` file instead?
Click **Import .gdshader…** above the code.

The first line of the code is `shader_type` and one more word.
That word tells you where it works:

| It says | Use it on |
|---|---|
| `spatial` | Blocks |
| `sky` | The sky |
| `canvas_item` | Nothing in a map: it is for 2D games |
| `particles` | Nothing in a map: it is for particles |

> [!TIP]
> Before you share your map, read the license at the bottom of the shader's page.
> **CC0** is free to use, and **MIT** asks you to keep the author's copyright notice with it.
> Others ask for more, so read the site's [license page](https://godotshaders.com/license/) first.
> Pictures on the page are not part of the license.

## Write your own sky

Start with something that works, and change it.

1. Select nothing, click **Add sky shader**, and then **Edit shader**.
2. Replace the code with the [lines below](#the-code-for-the-sky).
3. Click **Viewport**.

![The sky's code in the Script tab (2), Viewport above it (3), and the green northern lights it draws over the house](img/shader-write.webp)

### The code for the sky

```glsl
shader_type sky;

uniform vec3 horizon : source_color = vec3(0.1, 0.35, 0.5);
uniform vec3 top : source_color = vec3(0.02, 0.02, 0.12);
uniform vec3 glow : source_color = vec3(0.2, 1.0, 0.6);

void sky() {
	// EYEDIR.y is 0 at the horizon and 1 straight up.
	COLOR = mix(horizon, top, clamp(EYEDIR.y * 2.0, 0.0, 1.0));

	// A band of light that sways slowly.
	float band = 0.35 + 0.08 * sin(EYEDIR.x * 6.0 + TIME * 0.5);
	COLOR += glow * (1.0 - smoothstep(0.0, 0.15, abs(EYEDIR.y - band)));
}
```

- Each `uniform` line becomes a setting under **Shader Parameters**.
- `COLOR` is what you see in the sky.
- Try other numbers: `6.0` is how many waves the band has, and `0.15` is how wide it is.

## Write one for a block

This one draws the glowing stripes on the posts at the top of this page.
Click a block, click **Add shader** and **Edit shader**, and replace the code:

```glsl
shader_type spatial;

uniform vec3 color : source_color = vec3(0.1, 0.8, 1.0);
uniform float speed = 1.0;

void fragment() {
	// UV is the spot on the texture, and TIME counts seconds.
	float stripe = step(0.5, fract(UV.y * 16.0 - TIME * speed));
	ALBEDO = vec3(0.05);
	EMISSION = color * stripe;
}
```

- `ALBEDO` is the color of the surface, and `EMISSION` is how it glows.
- A bigger number than `16.0` makes more stripes.
- **Texture scale** on the block changes their size too.

## Put one shader on many blocks

1. Click the block that has the shader, then hold `Ctrl` and click the others.
2. Click **Add shader**.

![Four posts selected, one of them with stripes (1), and Add shader in the inspector (2), and below it all four posts with the same stripes](img/shader-many.webp)

The others get the same shader with the same settings.

To change them all later, click one, click **Select same shader**, and then change a setting or the code.
**Remove shader** takes it off, and the blocks show their materials again.

## Fix a shader that does not work

1. Press `Ctrl+7` for the **Shaders** tab, and click the red name.
2. Read the red line above the code.
   It tells you which line to look at.
3. Fix that line, or the end of the line above it.
   Here a `;` is missing.

![A red Brush #22 in the Shaders tab (1), the message Line 10: Expected Semicolon above the code (2), and line 9 without its semicolon (3)](img/shader-error.webp)

Some other messages, and what to do:

| It says | Do this |
|---|---|
| **A brush takes a spatial shader** | This is a sky shader: put it on the sky |
| **The world takes a sky shader** | This is a shader for blocks: put it on a block |
| **not canvas_item** or **not particles** | Look for another shader |
| **hint_color is from Godot 3; use source_color** | Change `hint_color` to `source_color` in the line it names |
| **Unknown variable: SCREEN_TEXTURE** | It was made for Godot 3: look for a newer one |

Until it works, the 3D views show the block's own material, or the normal sky.

## Learn more

- [Your first 3D shader](https://docs.godotengine.org/en/stable/tutorials/shaders/your_first_shader/your_first_3d_shader.html) is Godot's own lesson for beginners.
- [Introduction to shaders](https://docs.godotengine.org/en/stable/tutorials/shaders/introduction_to_shaders.html) explains how they work.
- [Spatial shaders](https://docs.godotengine.org/en/stable/tutorials/shaders/shader_reference/spatial_shader.html) lists what a shader for blocks can use, such as `ALBEDO`.
- [Sky shaders](https://docs.godotengine.org/en/stable/tutorials/shaders/shader_reference/sky_shader.html) does the same for skies.
- [Shading language](https://docs.godotengine.org/en/stable/tutorials/shaders/shader_reference/shading_language.html) has every word and rule.
- [Godot Shaders](https://godotshaders.com/) has shaders to try, take apart and learn from.

## More detail

- **The game can do more than the 3D views.**
  The views skip `vertex()`, so a shader that moves the shape of a block stands still there.
  They run `light()` for one light only, so toon shading looks a little different in the game.
  They do not know how deep the water is, so foam at the shore shows only in the game.
  Press `F9` to see the real thing.
- Only shaders for Godot 4 work.
- `#include` lines do not work: paste the code of that file in their place.
- A shader that needs a picture shows a slot for it under **Shader Parameters**.
  Drag a material onto it.
- In the game, the colors of the sky also tint the shadows.
- A shader draws every side of its block, except sides with a `tools/` material such as SKIP.
- The 3D views draw up to 64 different shaders at once.
  The same shader with other settings counts as another one.
- Shaders are saved in your map file, so there is nothing extra to send along.
- `Ctrl+Z` undoes a change to a shader, like any other.
- **Export .gdshader…** above the code saves it as a file for another map or a Godot game.
- [Shaders](../shader-graphs.md) for developers has every detail, and the shader graph, where you build one from boxes instead of code.
