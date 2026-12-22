# Import a SurfsUp SDK map

The **SurfsUp SDK** in this page is SurfsUp's own kit for making maps in Godot, not the one you install in MapCraft.
Did you make a map with it?
Bring it into MapCraft and go on here, with its ramps, zones and spawn point.

## Bring it in

1. Choose **File > New Map** and pick **SurfsUp**.
2. Choose **File > Import > SurfsUp SDK map**.
3. Pick the map's `.pck` file, or its level scene (`.tscn` or `.scn`).

![The File menu with Import open and SurfsUp SDK map picked (2)](img/sdks-import-menu.webp)

It comes in as a new layer.

## Check three things

1. **Is something missing?**
   The **Output** panel (`Ctrl+5`) lists what did not come in.
2. **Are walls one plain color?**
   The game does not have those materials.
   [Swap them](materials.md#swap-one-material-for-another) for SurfsUp's own.
3. **Any problems?**
   Press `Alt+P`.

Then [play it](godot.md).

## More detail

### What comes in

- **Shapes:** boxes, cylinders and polygons become blocks, one group for each, with their Godot names.
  So do simple meshes: planes, prisms and tori.
- **Ramps:** a baked ramp becomes blocks too.
  The surf faces stay exact, and thin ones get 16 units of thickness behind them.
- **Solid or not:** what has collision is solid.
  Everything else becomes `func_illusionary`, which you see but do not touch.
- **Collision you cannot see** becomes player clip.
- **Zones** keep all their settings.
  In older maps they are found by name, such as `StartZone` and `KillBox`.
- **Teleports, the spawn point and SurfsUp's platforms** become the matching entities.
- **The sky and sun** become a `light_environment`.
- **Materials** from SurfsUp keep their names.
  Others become a plain color, named after the map, such as `surf_synthwave/g_pink`.
- **Size** is converted from Godot's meters, with 39.37 units to a meter.

Exported packs work whether their scenes are text or binary, compressed or not.

### What does not

- Encrypted packs.
- Shapes that cut (subtractions and intersections), spheres, tori and meshes made with CSG.
- Imported models, 3D text, particles and lights other than the sun.
- Drawn meshes with more than 4096 triangles.
- Collision shaped to the ground inside a zone; draw a `kill_box` there instead.
- A kill zone that was endless becomes a slab 512 units thick, reaching 4096 units past the map.
- Anything more than 131072 units from the middle is cut off.
