# Surf ramps

<a id="surf-mapping-with-the-surfsup-sdk"></a>

The numbers behind a ramp that players can surf in SurfsUp.
To build one step by step, see [Surf ramps and bhop](guide/surf.md) in the User Guide.

## At a glance

| Rule | Value |
|---|---|
| Steepness a player slides on | More than 45.573 degrees; anything flatter is floor |
| Turn per piece of a curve | 5 degrees or less |
| Pieces in a 90 degree turn | 18 or more |
| Height of a zone | 256 units or more |
| Time between checkpoints | About ten seconds or more |

## The surf face

A ramp's angle is `atan(height / width)`.
The generator warns when a ramp is too flat to surf.

| Rise | Run | Angle | Feels |
|---|---|---|---|
| 512 | 480 | 46.9 degrees | The nicest flat ramp |
| 512 | 416 | 50.9 degrees | The default: a middle ground that fits a grid of 32 |
| 512 | 384 | 53.1 degrees | Steep, good for sharp flicks |

The tip is a slab under the wedge, below the surf face's low edge.
It keeps the face from thinning to a knife edge that players can slip through, and never changes the angle.

<a id="making-things"></a>

## Generators

Pick the Block tool (`B`).
The shape bar lists the generators next to the plain shapes.

| Shape | Makes |
|---|---|
| Surf Ramp | Straight, curved, spiral, S-curve, dip and arc ramps, solid or thin |
| Bhop Platforms | Lines, grids and spirals of box, triangle or round platforms |

While one is picked, its settings are in the inspector and a ghost follows the pointer; click to place it.
Select a placed one to change its settings at any time, and its brushes are rebuilt live.
Faces you painted or aligned by hand keep that.
Applying a material to a whole ramp sets its Surf material and leaves its other parts alone.

## Ramp parameters

| Parameter | Effect |
|---|---|
| Drop | The ramp loses this much height over its length; on a straight ramp it makes a slide |
| Ridge | A flat top on the peak, or the floor of an Inside ramp |
| Surf side | Left, Right, Both, or Inside for a trough of two ramps facing each other |
| Gap | Breaks the ramp into pieces this far apart, a broken ramp to strafe across |
| End slope | Straight ramps only: the base reaches past the top at each end; a negative value undercuts, and length 0 makes a pyramid |
| Face angle | Sets the width from the height; 45.573 degrees is the flattest that surfs, and 0 uses Width |
| Cap | Closes both ends of any ramp but a loop: Round turns the surf face around the end, Point makes a nose, Slope and Undercut lean the end out at its base or its top; it takes the place of End slope |
| Cap length | How far a cap reaches; 0 matches the ramp's width, which keeps a round cap at the angle of the surf face |
| Placement | Add puts the caps past the ends; Cut shapes them within the ramp's length |
| Cap material | Empty uses the ramp's materials |
| Surf, Side material | The surf faces, and the sides a clip cuts; empty uses the material that was picked when the ramp was placed |
| Ridge material | The flat top, or a trough's floor; empty uses the surf material |
| Tip material | The strip along the surf face's low edge; empty uses the side material, or the bottom one on a thin ramp |
| Back, End, Bottom material | The long side behind the surf face, the faces that close the ends, and the underside; empty uses the side material |
| Clip | Cut away removes what lies inside a convex outline over the cross-section, and Keep inside removes the rest; Keep as trim leaves the removed part as a `func_illusionary` in the trim material |
| Lead in, Lead out | Straight runs before and after a curve |
| Bank | Leans a curve into its turn |

## Curves and seams

Curves are built from straight pieces, and a seam between two can catch a player and stop them.

- Keep each piece to 5 degrees of turn or less.
  The generator warns above that.
- MapCraft joins pieces exactly, with no grid rounding, so seams come only from the game's collision.
- In Godot, turn on Trimesh collision in the MapCraft import options or on a `MapCraftMap` node.
  The whole world then collides as one triangle mesh instead of one convex shape per brush.

## Zones

To make a zone over a platform:

1. Right click the platform, in a view or in the Scene tab.
2. Pick the zone under **Generate Zone**, such as **Start**.
   The zone has the shape of the platform's top and stands 80 units tall.
3. Set **Height** and **Grow sides** under **Zone Shape** in the inspector.

Then check these:

- Zones are at least 256 units tall, so players cannot jump over them.
- Start zones are big enough to strafe in before leaving.
- Each stage takes about ten seconds or more between checkpoints.
- Every `teleport_destination` points the way the stage goes on, so players arrive facing forward.
- There is a kill zone under every stage.

## Symmetric maps

Build one half, select it, and use **Tools > Organize > Make Mirror Group** (`Ctrl+Shift+M`).
The other half follows every edit.
The saved map holds both halves, so the game sees a whole map.

## Terrain

- **Make it:** turn the top faces of floor brushes into displacements with the Face tool's Displacement section.
- **Shape it:** use the Sculpt tool (`D`) or a heightmap picture.
- **Paint it:** add a second material with the Sculpt tool's Paint mode (`6`), or fill it by slope in the Displacement section, such as rock on the steep parts of a hill.
- **Big surfaces:** set **Anti-tiling** to **Variation** in the Brushes section, so textures on big ramps and floors stop showing a grid.
