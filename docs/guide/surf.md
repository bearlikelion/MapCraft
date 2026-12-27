# Surf ramps and bhop

**Surfing** is sliding along a steep ramp to gain speed.
**Bhop** (bunny hop) is jumping from platform to platform without stopping.
In SurfsUp maps you do not build either by hand: you choose the settings, and MapCraft makes the blocks.

## Place a ramp

1. Press `B`, and click **Surf Ramp** on the top bar.
2. To turn it a quarter, click the curved arrow beside **Facing** in the inspector.
3. Click in a view.
   The yellow outline shows where the ramp goes.

![Surf Ramp picked on the top bar (1), Facing in the inspector (2), and the outline of the ramp in the Top view (3)](img/surf-place.webp)

This ramp is ready to surf.
Place one, play it, change one setting, and play it again: that is how you learn what feels good.

## Change a ramp

Press `Q`, click the ramp, and change it in the inspector.
It rebuilds while you type.

1. **Shape** makes it straight, curved, a dip or a spiral.
2. **Length or radius** is how long it is, or how wide the curve.
3. **Angle** is how far a curve turns.
4. **Surf side** is the side players surf on: left, right or both.
5. **Width** and **Height** make it flatter or steeper.

![A ramp that curves to the left, and its Shape (1), Length or radius (2), Angle (3), Surf side (4), Width and Height (5) in the inspector](img/surf-settings.webp)

> [!WARNING]
> If you cut or move a ramp's blocks by hand, that work is lost when you change a setting.
> Press `Ctrl+U` first to turn the ramp into plain blocks.
> Painting is safe: see [Paint one side by hand](#paint-one-side-by-hand).

## Pick a shape

![Nine orange ramps, one for each shape: Straight, Left, Right, Up, Down, Dip, Arc, Spiral and S-Curve](img/surf-shapes.webp)

**Dip** goes down and up again, and **Arc** goes up and down again.
A **Spiral** climbs by the number in **Rise**.

## Draw your own ramp

<a id="turn-a-path-into-a-ramp"></a>

None of the shapes fit?
Draw a line, and MapCraft builds the ramp along it.

1. Press `P`, and click a few points in the Top view.
   The ramp rounds the corners for you.
2. Click **Surf Ramp Along Path** in the inspector.
3. Drag the points.
   The ramp follows while you drag.

![Four points of a path in the Top view (1), Surf Ramp Along Path in the inspector (2), and the ramp along the path with its points (3)](img/surf-path.webp)

Drag the points at the end down in the Front or Side view, so that players go downhill and gain speed.
To make the ramp longer, click it, press `P`, and click where it should go on.

## Make it steep enough

<a id="three-rules-for-a-good-ramp"></a>

On a ramp that is too flat, players stand still.

1. Point at the 3D view and press `Ctrl+Alt+5`.
   Blue sides can be surfed, and green ones can not.

![A steep ramp colored blue beside a flatter one colored green, with Color by Slope on (1)](img/surf-steep.webp)

Is yours green?
Make it taller or narrower.
Press `Ctrl+Alt+5` again to get the normal colors back.

## Make curves smooth

A curve is made of straight pieces.
With too few, players bump into the corners and lose their speed.

![The same curve in the Top view, made of 4 pieces on the left and of 18 on the right](img/surf-smooth.webp "Left: 4 segments. Right: 18 segments.")

Give a quarter turn 18 **Segments**, and a half turn 36.

> [!TIP]
> Start the next ramp a little lower than the end of this one, so players land on it instead of flying into its side.

## Give each part its own material

Let the settings paint the ramp, so you never have to click its sides one by one.

1. Press `Q`, and click the ramp.
2. In the inspector, scroll to **Materials**, where each part of the ramp has its own row.
3. Drag a material from the **Materials** tab onto a row, such as **Back material**.

![A ramp with its own material on every part (1), and the rows under Materials in the inspector (2), with a material dragged onto Back material (3)](img/surf-materials.webp)

Every piece of the ramp has it at once, and it stays when you change the shape.
For the surf side alone, just click a material while the ramp is selected: the back, the trim and every other part keep theirs.
Leave a part empty, and it looks like the surf side or the sides.
Rest the pointer on its name to see which.

## Paint one side by hand

For a single arrow, sign or stripe, paint just that side.

1. Press `Shift+F`, and click the side in the 3D view.
2. Click a material in the **Materials** tab.
3. Press `Q`, click the ramp, and change its settings as usual.
   What you painted stays where it was, and the rest follows the settings.
4. To undo your painting later, click the arrow beside **Painted by hand** at the top of the inspector.

![A ramp with one side painted by hand (1), and the same ramp longer and with more segments, still with that side painted (3), and Painted by hand in the inspector (4)](img/surf-paint.webp)

If the new shape has no such side anymore, the status bar tells you how many were lost, and `Ctrl+Z` brings them back.

> [!TIP]
> Ramps from an older version of MapCraft can have every side painted by hand, and then their material settings do not show.
> Click the arrow beside **Painted by hand** to get them back.

## Close the ends

A ramp that stops in a flat wall looks unfinished, and players who come in low run into it.

1. Select the ramp.
2. In the inspector, pick a **Cap** under **Ends**.

![The Cap setting on Round (1), and ramps with a round (2), a pointed (3) and a sloped cap (4)](img/surf-caps.webp)

- **Round** turns the surf side around the end.
- **Point** ends in a nose.
- **Slope** leans the end out at the bottom, and **Undercut** leans it out at the top.

**Cap length** is how far it sticks out; 0 fits the width of the ramp.
Set **Placement** to **Cut** when the ramp must stay as long as it is.

## Cover a ramp

You can pull blocks out of a whole ramp at once, for a wall along its ridge or the cover of a covered surf.

1. Press `Q`, hold `Shift`, and click a side of the first piece, such as its flat top.
2. Still holding `Shift`, click the same side of the last piece.
   The pieces in between are selected too.
3. Hold `Ctrl+Alt+Shift`, and drag one of the selected sides out.

![A curved ramp with its first (1) and last top clicked (2), and the blocks pulled out of all the tops (3)](img/surf-cover.webp)

The new blocks meet in clean corners all along the curve.
They do not belong to the ramp, so they stay when you change its settings, but they do not follow it: finish the ramp first.
Press `Ctrl+G` to keep them together.

> [!TIP]
> Give the ramp a **Ridge** for a flat top to build on.

## Place bhop platforms

1. Press `B`, and click **Bhop Platforms** on the top bar.
2. Pick a **Pattern** in the inspector: a row, a grid or a spiral.
3. Click in a view.

![Bhop Platforms picked on the top bar (1), Spiral picked as the Pattern (2), and the platforms climbing in a spiral (3)](img/surf-bhop.webp)

- **Platforms** is how many you get.
- **Spacing** is how far players have to jump.
- **Size variation** and **Jitter** make them uneven, which looks more natural.

On a surf map, touching a platform ends the run.
Turn on **Bhop zones** to allow it.

## Finish the course

<a id="zones"></a>
<a id="tell-the-game-what-kind-of-map-it-is"></a>
<a id="save-yourself-work"></a>
<a id="send-players-to-the-next-stage"></a>

- Put a [start zone and a finish zone](entities.md#make-a-zone) on your course, and a `kill_box` under every ramp.
- Make zones at least **256 tall**, so nobody jumps over them, and **64 thick**, because fast players can skip through a thin one.
- Send players to the next stage with a [teleport](entities.md#send-players-somewhere-with-a-teleport).
- Click an empty spot, and set **Game mode** in the inspector to **Surf** or **Bhop**.
- Press `Alt+P` to check your work.

## More detail

### How steep, how smooth

- Under about 46 degrees, players stand on a ramp and stop.
- The normal ramp is 512 tall and 416 wide, which is about 51 degrees.
- Give a curve one **Segment** for every 5 degrees it turns.
- The **Output** panel (`Ctrl+5`) warns when a ramp is too flat or a curve too rough.
- The next ramp you place starts with the settings of the last one.

### Every ramp setting

The inspector sorts them under **Path**, **Profile**, **Ends**, **Clip**, **Materials** and **Trim**.

| Setting | Does |
|---|---|
| **Style** | **Wedge** is solid; **Thin** is only a slab |
| **Surf side** | Left, Right, Both, or Inside: two ramps facing each other, like a trough |
| **Tip** | A slab under a wedge, so its low edge is not knife thin and players cannot slip through |
| **Thickness** | Of a thin ramp's slab |
| **Face angle** | How steep the surf side is; sets the width from the height, and 0 goes back to **Width** |
| **Ridge** | A flat top on the peak, or the floor of a trough |
| **Bank** | Leans a curve into its turn |
| **Drop** | How much height the ramp loses along its length |
| **Gap** | Cuts the ramp into pieces with space between them |
| **End slope** | Straight ramps: slants the ends; below 0 cuts in underneath, and with length 0 you get a pyramid |
| **Lead in**, **Lead out** | A straight piece before and after a curve |
| **Surf material** | Clicking a material with the ramp selected sets it; empty uses the material that was picked when you placed the ramp |
| **Side material** | Clipped sides, and every side without its own material; empty uses the material that was picked when you placed the ramp |
| **Ridge material** | The flat top, or the floor of a trough; empty uses the surf material |
| **Tip material** | The strip along the low edge of the surf side; empty uses the side material, or the bottom material on a thin ramp |
| **Back material** | The long side behind the surf side; empty uses the side material |
| **End material** | The two ends of the ramp; empty uses the side material |
| **Bottom material** | Empty uses the side material |
| **UV scale** | How big the texture is |
| **Skip hidden faces** | Leaves out the sides between pieces, so a see-through ramp does not show its insides |

Turn **Skip hidden faces** off only when players can fall under a ramp and should see its bottom.

### What painting by hand keeps

- Material, alignment (offset, scale and rotation) and lightmap settings are kept apart: a side you only aligned still gets a new material from the settings.
- A straight ramp is one piece, so each of its sides is painted from end to end.
- More segments or a clip can cut a painted side into pieces, and all of them keep the paint.
- With fewer segments, a piece keeps the paint when it covers about a third of it or more.
- Switching **Surf side** or **Style** changes which sides there are, so paint on sides that are gone is lost.
- Clicking a material with the whole ramp selected leaves painted sides alone, unless every surf side is painted: then they all take the new material.
- To give back only some sides, pick them with the Face tool, and choose **Tools > Material > Reset Painted Faces**.
- Bhop platforms and other shapes from plugins keep it too, platform by platform.
- In a map from before MapCraft kept this, the first change of a setting finds the painted sides by their material; their alignment is not found.

### Ramps along a path

- With the Path tool (`P`), click the line to add a point there, and `Ctrl+click` a point to remove it.
- Click the first point, which is green, to make the ramp a loop.
- Every corner becomes an even bend.
  To shape one yourself, hold `Alt` and drag its point: that pulls out [handles](curves.md#paths).
- The path runs along the middle of the ramp's base.
- **Segment angle** is how far the ramp turns before a new piece starts, so tight bends get more pieces and straight parts get one.
  Leave it at 5 or lower.
- **Bank** leans the ramp most in the tightest bend.
- The other settings are the same as those of a normal ramp.
- If a bend is tighter than the ramp is wide, the ramp keeps its last shape and the status bar tells you why.
- Your path moves into the ramp in the **Scene** tab.
  Moving, turning, copying or resizing the ramp takes its path along.
- `Ctrl+U` turns the ramp into plain blocks and gives you the path back.
- You can also start from the right click menu, under **Curves**, or from the **Plugins** menu.

### Clip the shape

A clip cuts the whole ramp along its length, such as to flatten the peak or to run a groove down its side.

1. Set **Clip** to **Cut away** to remove what is inside the clip shape, or to **Keep inside** to keep only that.
2. Type the corners of the shape in **Shape**, such as `-416 384, 416 384, 416 512, -416 512`.
   Each corner is two numbers: how far across, and how far up from the middle of the ramp's base.

![The Clip setting on Cut away (1) and the corners in Shape (2), a ramp with a groove down its side, and one with its peak cut flat](img/surf-clip.webp)

The shape has to be convex, which means without dents.
**Keep as trim** leaves the removed part in place, in the trim material, but players pass through it.
The sides that a clip cuts take the **Side material**.

### Trim

Trim is a strip of another material along the top or bottom of the ramp, such as a metal edge.

| Setting | Does |
|---|---|
| **Trim top**, **Trim bottom** | How wide the strip is; 0 is none |
| **Trim depth** | How far it sticks out; keep it small, since players' feet sink into it |
| **Trim material** | Empty uses the side material |

It is only for looks: players surf on the ramp underneath (it is a `func_illusionary` in the ramp's group).

### Your own defaults

- **Set as default** under the settings keeps them as your own.
- The arrow beside a setting puts back its default, and **Use default** does it for all.
- **Forget default** goes back to the original ones.

### Resizing by hand

When you drag a ramp bigger, its settings follow:

- Its length sets **Length or radius**, **Gap**, **Lead in**, **Lead out** and **End slope**.
- Its width sets **Width** and **Ridge**, and **Face angle** when you use it.
- **Cap length** and the clip **Shape** stretch along.
- Its height sets **Height**, **Tip** and **Drop**, and **Rise** on a spiral.
- **Thickness** and **Trim depth** follow the slab, and **Trim top** and **Trim bottom** the surf face.
- **Angle**, **Bank**, **Shape** and **Segments** stay.

A curve stays round, so making it longer also makes it wider.
A taller or narrower ramp is steeper, so check the angle after a big change.
A ramp you mirrored, tilted, or resized at an angle keeps that change on top of its settings, and the inspector says so.
Moving and turning change nothing.

### The exact angle

A side can be surfed when it is steeper than 45.573 degrees.
The angle is `atan(height / width)`, and the tip does not count.
[Surf mapping](../surf-mapping.md) explains more.

In SurfsUp the seams between pieces cannot catch players, because its maps collide as one mesh.

### More about bhop

- The settings of the pattern you picked are under its own name, and the platforms' size and look are under **Platform**.
- **Shape** makes boxes, triangles or cylinders, and **Face the path** turns each toward the next.
- **Rise** climbs per platform, and a spiral uses **Radius** and **Rise per turn**.
- **Bhop zones** gives each platform a `bhop_zone` 80 units tall, which is what SurfsUp needs to catch a landing.
  Maps with another **Game mode** than Surf do not need them.
- A group you resized keeps its new size when you change a setting.

### More about zones

- Leave about ten seconds or more between checkpoints.
- A `zone_start` with **Course** 1 or higher starts a bonus.
  Tick **Bhop bonus** when it is for bunny hopping.
  Then the floors do not reset the run, the ground keeps its friction, and W Guard stays off (the SurfsUp setting that ignores the forward key during a surf run).
- For a teleport nobody notices, set **Offset from** to an entity that stands where the destination stands on the other side.
  Players keep their place, view and speed.
- Without a **Game mode**, SurfsUp looks at the map's name: `bhop_`, `kz_`, `climb_`, `jump_` and `strafe_` maps are not surf maps.
- The **Plugins** menu makes ramps and platforms from a window.
