# Terrain

For hills, cliffs and rocky ground, you turn the top of a block into a bendy sheet and push it into shape.
Mappers call such a sheet a **displacement**.

![Sculpted rock mountains around a surf course, in the Lit 3D view](img/terrain-mountains.webp)

## Make your first hill

1. Draw a big flat block, such as 1024 by 1024, with the Block tool (`B`).
2. Press `Shift+F` and click only its **top**.
3. In the inspector, open **Displacement** and click **Make**.

![The Face tool with a flat block's top picked (2), and the Displacement section in the inspector with Power 3 and Make outlined (3)](img/terrain-make.webp#wide)

4. Press `D` for the Sculpt tool.
   A yellow ring shows your brush.
5. Drag over the ground to pull it up.
   Hold `Ctrl` to push it down.

![The Sculpt tool raising hills on a displacement, with the yellow brush ring in the 3D and Top views and the modes, radius and strength on the top bar](img/terrain-sculpt.webp#wide)

> [!WARNING]
> Only the top should turn cyan in step 2.
> If the sides are picked too, click the top once more, or they become terrain as well.

## The sculpt brushes

Pick one on the top bar, or press its number:

| Key | Brush | Does |
|---|---|---|
| `1` | **Raise** | Pulls up |
| `2` | **Lower** | Pushes down |
| `3` | **Smooth** | Evens out bumps |
| `4` | **Flatten** | Makes it level, at the height where you started |
| `5` | **Noise** | Makes it rough |
| `6` | **Paint** | Paints a second material |
| `7` | **Blur** | Softens the edge of what you painted |

**radius** is the size of the brush, and **strength** how fast it works.

A good order: big shapes with Raise, then Smooth, then a little Noise.

## Paint grass over rock

Real ground is rarely one material.
Give your terrain a second one, and paint it where you want it:

1. Click an empty spot so nothing is selected.
2. Click the second material, such as grass, in the Materials panel.
3. Press `D`, then `6`.
4. Drag over the ground.

Hold `Ctrl` as you start a stroke to paint the first material back.

## Let MapCraft shape it

Do you want a whole mountain range at once?

1. Pick the terrain with the Face tool.
2. Open **Noise** in the inspector and click **Hills**, **Mountains**, **Dunes**, **Craters** or **Mesas**.
3. Change **Seed** for another version, and **White height** for higher peaks.

It replaces the shape you had, and you can sculpt further afterwards.

## Put grass on the flat parts only

1. Make grass the current material, as above.
2. Pick the terrain with the Face tool.
3. Click the bucket on the **Blend material** row in the inspector.
4. Set **Blend fill** to **Slope**, and **From** higher than **To**, such as 40 and 25.
5. Click **Fill blend**.

## More detail

You can skip the rest until you need it.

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

- It works in every view; in a flat view it shapes the topmost terrain under the mouse.
- **radius** goes from 8 to 4096 units and starts at 128.
- **strength** goes from 1 to 4096 and starts at 256: that many units per second in the middle of the brush.
- **falloff** is how the brush fades to its edge: **Smooth**, **Linear**, **Sharp**, or **Constant** for no fading.
- Holding still keeps working, and one click makes a small dab.
- A whole stroke is one undo step.
- To protect parts, pick the sides you do want with the Face tool first, or hide the rest with `H`.

### Heightmaps

A **heightmap** is a gray picture of a landscape: black is low, white is high.
You can draw one, or make one in another program.

1. Pick the terrain with the Face tool.
2. Set **Black height** and **White height**.
3. Click **Load heightmap** and pick a PNG, JPEG, TGA, BMP, TIFF or EXR picture.

![A new displacement grid on a flat block, with Black height 0, White height 512 and Load heightmap outlined in the inspector](img/terrain-heightmap.webp#wide)

- The picture is spread over everything you picked.
- You can still change the two heights right after, until you do something else.
- On a floor, the picture's left is the low X side and its top is the high Y side.
  On a wall, its top is up.

### Noise

These are the settings of Godot's FastNoiseLite, and every change shows right away.

- **Frequency**: higher gives more, smaller bumps.
- **Offset** slides the pattern.
  Both count in dots of a 512 dot picture laid over the terrain, as in Godot's NoiseTexture2D.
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
  To change the second one, pick the side and use **Tools > Displacement > Blend Current Material**.
- Not every material can blend: `tools/` materials, skies and Godot shader materials cannot.
- When a stroke paints nothing, the status bar says why.

### Filling a blend

| **Blend fill** | Puts the second material |
|---|---|
| **Amount** | Everywhere, this much |
| **Slope** | Where the ground is steeper than **From**, fully at **To**; swap them for flat ground |
| **Height** | Between two heights |
| **Noise** | In patches about **Size** wide; **Seed** gives others |

- **Invert blend** swaps the two, and **Clear blend** removes the second.
- **Load blend mask…** uses a gray picture, white for the second material.
- You can also drag a material onto the **Blend material** row, and its trash can takes the material away.
- **Tools > Displacement** has the same commands; **Fill Blend** there always fills 100 %.

### In the game

- Godot draws the blend as the views do, when both materials are plain; the technical [Godot addon](../../godot/README.md#blended-terrain) page has the exact rules.
- Counter-Strike: Source needs a special material for it; see [Counter-Strike: Source](cstrike.md#terrain).
- Sides with the same two materials join smoothly.
  Next to another material there is a hard edge.
