# Light your map

Light sets the mood of a map, and it shows players where to go.
This page takes one house from a plain look to a warm window in the night.

![The same house at noon, in the evening, and at night with a lamp inside](img/light-time.webp#wide)

## See the light while you build

1. Point at the 3D view and press `Ctrl+Alt+4`.

![The house in the normal look, and with light and shadow after pressing Ctrl+Alt+4 (1)](img/light-lit.webp)

This look is called **Lit**, and you can keep building in it.
`Ctrl+Alt+1` goes back.

## Add the sun

1. Press `N`, and click `light_environment` in the **Entities** tab (`Ctrl+4`).
2. Click anywhere in your map.

![light_environment picked in the Entities tab with the Entity tool on (1), and the yellow cube it places beside the house (2)](img/light-sun.webp)

This one cube is the sun and the sky for the whole map.
It does not matter where it stands.

## Choose the time of day

Click the sun, and change it in the inspector:

1. **Angles, P** is how high the sun stands.
   90 is straight up, and 10 is almost gone.
2. Open **Sun** and pick its color.
3. Open **Sky** and pick the colors above you and at the horizon.
4. **Ambient light** is how bright the shadows are.

![The sun's settings for an evening: P at 14 (1), an orange Sun color (2), the Sky and Horizon colors (3), and Ambient light at 0.5 (4)](img/light-settings.webp)

To get close to the pictures at the top, type these numbers in:

| | Noon | Evening | Night |
|---|---|---|---|
| **P** | 55 | 14 | 40 |
| **Sun color** | leave it | 255 150 80 | 130 160 255 |
| **Sun brightness** | 1 | 1.1 | 0.12 |
| **Sky color** | leave it | 74 78 130 | 8 10 26 |
| **Horizon color** | leave it | 255 158 96 | 24 30 58 |
| **Ambient light** | 1 | 0.5 | 0.12 |

For a sky that moves, or one you draw yourself, [add a sky shader](shaders.md#give-your-map-its-own-sky).

## Put a lamp in a room

1. Click `light` in the **Entities** tab, and click the floor.
   Press `Q`, and drag the lamp up to the ceiling in the Front view.
2. Under **Color and brightness** in the inspector, pick a warm color.
   The last number is how bright it is.
3. **Range** is how far the light reaches.

![A lamp under the ceiling of a room (1), and its Color and brightness (2) and Range (3) in the inspector](img/light-lamp.webp)

Several weak lamps look better than one strong one.

## Point a light at something

Use a spotlight to show players a door, a button or the next jump.

1. Place a `light_spot` near the ceiling.
2. **Angles, P** tips it: -90 points straight down.
   **Y** turns it around.
3. **Outer cone** is how wide the beam is.

![A spotlight on a pillar in a dark room (1), with P at -45 (2) and Outer cone at 30 (3)](img/light-spot.webp)

## Make the shadows sharp

While you build, MapCraft draws quick, soft shadows.
Do this when your map is almost done:

1. Click an empty spot, so that nothing is selected.
2. In the inspector, open **Lightmap** and set **Lightmap scale** to **16**.
3. Choose **Run > Bake Lighting**, and wait until it is done.

![Sunlight on a floor: soft on the left, and sharp on the right after making Lightmap scale smaller (2)](img/light-sharp.webp)

A smaller number is sharper, but it takes longer and makes the map file bigger.

## Is it too dark?

- Raise **Ambient light** on the sun first.
- Add a weak lamp in the dark corner.
- In a closed room with dark walls, select nothing, set **Light bounces** to **8** and raise **Bounce scale** until it looks right.
  If the room takes on the color of its walls, lower **Bounce color**.
- For the whole map, select nothing and make **Minimum light** a little brighter.

![The same closed room with dark brick walls: Bounce scale at 1 on the left, and raised on the right](img/light-bounce.webp)

## More detail

- A map without a `light_environment` gets a clear daytime sky.
- **Y** under **Angles** is the way the sunlight travels across the map.
- **Sun size** makes the edges of baked shadows softer.
- **Fog**, on the sun, fades far things: 0.002 is a light haze.
  The Lit look shows it too.
- **Run > Automatic Light Bake** is the switch for the quick shadows you see while you build.
- **Bake Lighting** saves the light beside your map, and playing the map sends it along.
- **Light bounces**, in the map's settings, lets light come off walls and floors: more bounces, softer rooms.
- **Dirt**, in the same place, darkens corners.
- Materials that glow light the room around them.
- [Lit preview](../lighting.md) lists every light setting MapCraft reads.
