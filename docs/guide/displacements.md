# Hills and terrain

Blocks are flat, but the ground outside is not.
Here you turn a flat block into hills, make a level spot for a house, and paint a path to it.

Mappers call this kind of ground a **displacement**.

## Turn a flat block into terrain

<a id="terrain"></a>
<a id="make-the-ground-soft"></a>

Draw a big, flat block first, such as 1024 by 1024.

1. Press `Shift+F`, and click only the **top** of the block.
2. In the inspector, open **Displacement** and click **Make**.

![The Face tool with the top of a flat block selected (1), and Make in the Displacement section of the inspector (2)](img/terrain-make.webp)

It still looks flat, but now you can shape it.

## Pull up a hill

<a id="make-your-first-hill"></a>
<a id="the-sculpt-brushes"></a>

1. Press `D`.
2. Drag over the ground to pull it up.
   Hold `Ctrl` to push it down.
3. Too bumpy?
   Press `3` for **Smooth**, and drag over it.

![The Sculpt tool (1), the round brush on a hill (2), and the seven brushes on the top bar (3)](img/terrain-sculpt.webp)

Make the big shapes first, and the small ones last.
**radius** on the top bar is the size of the brush, and **strength** is how fast it works.

## Make a flat spot for a house

1. With the Sculpt tool on, press `4` for **Flatten**.
2. Press the mouse button at the height you want, and drag around.
   Everything you touch goes to that height.
3. Put your house on it.

![The Flatten brush (1) on a spot halfway up a hill (2), and a house standing on the level ground (3)](img/terrain-flat.webp)

## Paint a path

<a id="paint-grass-over-rock"></a>
<a id="paint-a-grass-path"></a>

Click an empty spot first, so that nothing is selected.

1. Click the material for the path in the **Materials** tab.
2. Press `D`, and then `6` for **Paint**.
3. Drag over the ground.

![A grass material picked in the Materials tab (1), the Sculpt tool's Paint brush (2), and a strip of grass painted over sandy hills (3)](img/terrain-paint.webp)

Painted too far?
Hold `Ctrl` and drag to bring the ground back.

## Let MapCraft make the hills

<a id="let-mapcraft-shape-it"></a>

For a whole landscape, you do not have to pull up every hill.

1. Press `Shift+F` and click the ground.
2. Open **Noise** in the inspector, and click **Hills**, **Mountains**, **Dunes**, **Craters** or **Mesas**.
3. Change **Seed** for other hills, or **White height** to make them higher or lower.
   Then click **Apply noise**.

![Hills made from flat ground (1), the ready made shapes (2), and White height and Seed (3)](img/terrain-noise.webp)

This replaces the shape you had, so do it first and sculpt after.

## Leave the steep sides bare

<a id="put-grass-on-the-flat-parts-only"></a>

On a real mountain, grass grows only where it is not too steep.
MapCraft can paint that for you.

Pick a grass material first, with nothing selected.

1. Press `Shift+F` and click the ground.
2. Click the bucket beside **Blend material** in the inspector, to use your grass.
3. Set **Blend fill** to **Slope**, and type 40 in **From** and 25 in **To**.
   Ground steeper than 40 degrees stays bare, and ground flatter than 25 gets full grass.
4. Click **Fill blend**.

![Hills with grass on the flat parts and bare rock on the steep ones (1), and Blend material (2), Blend fill (3) and Fill blend (4) in the inspector](img/terrain-slope.webp)

## More detail

### Displacements

- Only sides with exactly four corners can become terrain.
- **Power** is how fine it is: 2 has 5 by 5 points, 3 has 9 by 9, and 4 has 17 by 17.
  On something that is terrain already, **Make** reads **Set power** and keeps its shape as well as it can.
- The trash can (**Remove displacement**) makes it flat again.
- A block with terrain on it shows only the terrain, as in Source games.
- Pieces next to each other stay joined while you sculpt.
- Terrain moves, turns and flips with its block.
- Cutting or joining a block so that a terrain side changes shape makes that side flat, and the status bar says how many were hit.

### The Sculpt tool

- `1` **Raise** pulls up, `2` **Lower** pushes down, `3` **Smooth** takes bumps away, `4` **Flatten** makes it level, `5` **Noise** adds bumps, `6` **Paint** paints a second material, and `7` **Blur** softens its edge.
- It works in every view; in a flat view it shapes the topmost terrain under the mouse.
- **radius** goes from 8 to 4096 units and starts at 128.
- **strength** goes from 1 to 4096 and starts at 256: that many units per second in the middle of the brush.
- **falloff** is how the brush fades to its edge: **Smooth**, **Linear**, **Sharp**, or **Constant** for no fading.
- Holding still keeps working, and one click makes a small dab.
- A whole stroke is one undo step.
- To protect parts, select the sides you do want to change with the Face tool first, or hide the rest with `H`.

### Heightmaps

A **heightmap** is a gray picture of a landscape: black is low, white is high.
You can draw one, or make one in another program.

1. Select the terrain with the Face tool.
2. Set **Black height** and **White height**.
3. Click **Load heightmap** and pick a PNG, JPEG, TGA, BMP, TIFF or EXR picture.

![A new displacement grid on a flat block, with Black height 0, White height 512 and Load heightmap outlined in the inspector](img/terrain-heightmap.webp#wide)

- The picture is spread over everything you selected.
- You can still change the two heights right after, until you do something else.
- On a floor, the picture's left is the low X side and its top is the high Y side.
  On a wall, its top is up.

### Noise

These are the settings of Godot's FastNoiseLite, and every change shows right away.

- **Frequency**: higher gives more, smaller bumps.
- **Offset** slides the pattern.
  Both count in pixels of a 512 pixel picture laid over the terrain, as in Godot's NoiseTexture2D.
- **Fractal**, with **Octaves**, **Lacunarity**, **Gain** and **Weighted strength**, adds small detail to big shapes.
- **Edge falloff** brings the edges down, so it meets the ground around it.
- **Terraces** turns slopes into steps.
- The same settings and seed always give the same shape.

### Blending textures

- The first dab makes the current material the second one of that side.
  Painting never changes the shape.
- **flow** is how much one dab paints, **opacity** the most one stroke can paint, and **spacing** the distance between dabs.
- **Show weights** (the eye) shows in cyan where the second material is.
- The status bar shows the mix under the mouse, such as `rock031 + grass: 62%`.
- The brighter parts of each picture show through first, so edges look natural.
- `Alt`+click on terrain picks up the material that shows most there.
- A side can blend only two materials.
  To change the second one, select the side and use **Tools > Displacement > Blend Current Material**.
- Not every material can blend: `tools/` materials, skies and Godot shader materials cannot.
- When a stroke paints nothing, the status bar says why.

### Filling a blend

| **Blend fill** | Puts the second material |
|---|---|
| **Amount** | Everywhere, this much |
| **Slope** | On steep ground: it starts at **From** degrees and is full at **To**. For flat ground, make **From** the higher number |
| **Height** | Between two heights |
| **Noise** | In patches about **Size** wide; **Seed** gives others |

- **Invert blend** swaps the two, and **Clear blend** removes the second.
- **Load blend mask…** uses a gray picture, white for the second material.
- You can also drag a material onto the **Blend material** row, and its trash can takes the material away.
- **Tools > Displacement** has the same commands; **Fill Blend** there always fills 100 %.

### In the game

- Godot draws the blend as the views do, when both materials are plain; the [Godot addon](../../godot/README.md#blended-terrain) page has the exact rules.
- Counter-Strike: Source needs a special material for it; see [Counter-Strike: Source](cstrike.md#terrain).
- Sides with the same two materials join smoothly.
  Next to another material there is a hard edge.
