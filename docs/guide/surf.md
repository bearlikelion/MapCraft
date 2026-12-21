# Surf ramps and bhop

**Surfing** is sliding along a steep ramp to gain speed.
**Bhop** (bunny hop) is jumping from platform to platform without stopping.
The SurfsUp SDK builds both for you: you choose the settings, and MapCraft makes the blocks.

New to this?
Place one ramp, play it, change one setting, and play it again.
You learn more from ten tries than from reading.

## Place a ramp

1. Press `B` for the Block tool, and click **Surf Ramp** on the top bar.
2. Set **Facing** in the inspector, or click the curved arrow to turn it a quarter.
3. Click in a view to place it.
   The yellow outline shows where it goes.

![Surf Ramp picked in the top bar (1), the quarter-turn icon next to Facing (2) and the yellow ghost in the Top view (3)](img/first-ramp.webp)

The ramp you get is ready to surf.

## Change a ramp

Press `Q`, click the ramp, and change its settings in the inspector.
It rebuilds while you type.
The first ones to try:

| Setting | Does |
|---|---|
| **Shape** | Straight, curved, dip, spiral and more |
| **Length or radius** | How long it is, or how wide a curve |
| **Angle** | How far a curve turns, in degrees |
| **Surf side** | Which side you surf: left, right or both |
| **Height**, **Width** | How big it is, and so how steep |

![A curved ramp selected in the Top and Side views, with its Shape, Turn, Length, Angle, Rise, Bank and Segments outlined in the inspector](img/surf-ramp-settings.webp)

You can also drag its white squares to resize it.

> [!WARNING]
> Changes you make to a ramp's blocks by hand, such as cutting off a corner, are lost the next time you change a setting.
> Ungroup it first (`Ctrl+U`) if you want to work by hand.

## Pick a shape

![Nine orange ramps, one for each shape: Straight, Left, Right, Up, Down, Dip, Arc, Spiral and S-Curve](img/surf-shapes.webp)

| Shape | Follows |
|---|---|
| **Straight** | A straight line |
| **Left**, **Right** | A turn |
| **Up**, **Down** | A bend upward or downward |
| **Dip** | Down, then up again |
| **Arc** | Up, then down again |
| **Spiral** | A turn that climbs by **Rise** |
| **S-Curve** | One way, then the other |

## Three rules for a good ramp

1. **Steep enough.**
   Under about 46 degrees, players stand on it and stop.
   The normal ramp is 512 tall and 416 wide, about 51 degrees.
   Too flat? Make it taller or narrower.
2. **Smooth curves.**
   A curve is made of straight pieces.
   Give it one **Segment** for every 5 degrees: a 90 degree turn needs 18.
3. **Somewhere to land.**
   Start the next ramp a little lower than the end of this one.

The **Output** panel (`Ctrl+5`) warns about the first two.
To see it with your own eyes, press `Ctrl+Alt+5`: blue sides can be surfed, green ones cannot.

![A curved ramp in the Top view built from 16 pieces, with Segments outlined in the inspector](img/surf-segments.webp)

## Place bhop platforms

1. Press `B` and click **Bhop Platforms** on the top bar.
2. Pick a **Pattern**: **Linear** (a row), **Grid** or **Spiral**.
3. Click in a view.

![Thirty orange platforms climbing in a spiral, with the Spiral pattern outlined in the inspector](img/surf-bhop.webp)

- **Platforms** is how many you get.
- **Spacing** is how far you have to jump.
- **Size variation** and **Jitter** make them uneven, which looks more natural.

> [!TIP]
> On a surf map, landing on a platform ends the run.
> Turn on **Bhop zones** to allow it.

## Zones

A map needs a start, a finish, and something that catches players who fall.
[Entities and zones](entities.md#make-a-zone) shows how to make them.

| Zone | Tip |
|---|---|
| `zone_start` | Big enough to run up in, with the player's spawn inside it |
| `zone_finish` | Where nobody can miss it |
| `kill_box` | Under every ramp |
| `zone_split` | One between stages, for halfway times |

Make every zone at least **256 tall**, so nobody jumps over it, and at least **64 thick**, because fast players can skip through a thin one.
**Check** (`Alt+P`) warns you when a zone is too small.

![A zone_start over a platform with the player start inside it, and its settings and description in the inspector](img/surf-zone.webp)

## Send players to the next stage

1. Put a `teleport_destination` where the next stage starts, and name it, such as `stage2`.
2. Put a `teleport_zone` where this stage ends.
3. Set the zone's **Destination** to `stage2`.

Turn the destination so players arrive looking the right way.

![A teleport_zone selected, with a yellow line to its destination and Destination set to stage2 in the inspector](img/surf-teleport.webp)

## Tell the game what kind of map it is

Select nothing, and set **Game mode** in the inspector: Surf, Bhop, Climb, Long Jump or Strafe.
SurfsUp then plays the map by that mode's rules.

## Save yourself work

- Build half and [mirror](mirror-groups.md) it.
- Put rocky ground around it with [Terrain](displacements.md).
- The next ramp starts with the settings of the last one, so get the first one right.

## More detail

You can skip the rest until you need it.

### Every ramp setting

The inspector sorts them under **Path**, **Profile**, **Materials** and **Trim**.

| Setting | Does |
|---|---|
| **Style** | **Wedge** is solid; **Thin** is only a slab |
| **Surf side** | Left, Right, Both, or Inside: two ramps facing each other, like a trough |
| **Tip** | A slab under a wedge, so its low edge is not knife thin and players cannot slip through |
| **Thickness** | Of a thin ramp's slab |
| **Ridge** | A flat top on the peak, or the floor of a trough |
| **Bank** | Leans a curve into its turn |
| **Drop** | How much height the ramp loses along its length |
| **Gap** | Cuts the ramp into pieces with space between them |
| **End slope** | Straight ramps: slants the ends; below 0 cuts in underneath, and with length 0 you get a pyramid |
| **Lead in**, **Lead out** | A straight piece before and after a curve |
| **Surf**, **Side** and **Bottom material** | Empty uses the current material; the bucket fills it in |
| **UV scale** | How big the texture is |
| **Skip hidden faces** | Leaves out the sides between pieces, so a see-through ramp does not show its insides |

Turn **Skip hidden faces** off only when players can fall under a ramp and should see its bottom.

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
- Its width sets **Width** and **Ridge**.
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
  Tick **Bhop bonus** when it is for bunny hopping: the floors do not reset the run, the ground keeps its friction and W Guard stays off.
- For a teleport nobody notices, set **Offset from** to an entity that stands where the destination stands on the other side.
  Players keep their place, view and speed.
- Without a **Game mode**, SurfsUp looks at the map's name: `bhop_`, `kz_`, `climb_`, `jump_` and `strafe_` maps are not surf maps.
- The **Plugins** menu makes ramps and platforms from a window.
