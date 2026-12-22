# Use your own pictures

A photo, something you drew, a texture you downloaded: any picture can go on your walls.

> [!NOTE]
> Only use pictures you are allowed to share, since they travel with your map.

## Add a picture

1. Drag the picture from your file manager onto the MapCraft window.
2. Give it a name.
3. Click **Create**.

![The New Material window with the name tiles (2) and the Create button (3)](img/own-add.webp)

It is now in the **Materials** tab, in the **Custom** folder, for every map you make.

It looks best with a picture that repeats without a visible edge.
Search for "seamless texture", and take one of 512 by 512 or 1024 by 1024 pixels.

## Make it shiny or bumpy

Texture sites often give you several pictures for one material: one for the color, one for the bumps, one for the shine.

1. Choose **File > Add Material**, and pick them all at once.
2. MapCraft fills in the rows by the end of each file's name, such as `_normal` or `_roughness`.
   Is one wrong?
   Pick another in its row.
3. Click **Create**.

![The New Material window with an albedo, a normal and a roughness picture filled in (2), and the Create button (3)](img/own-pbr.webp)

- **Albedo** is the color.
- **Normal** adds small bumps.
- **Roughness** says which parts are dull and which are shiny.
- **Metallic** says which parts are bare metal.
- **Emission** makes parts glow.
- **Height** adds depth, such as the gaps between bricks.

## Change it later

1. Right click it in the **Materials** tab, and choose **Inspect Material**.
2. Drag the settings, and watch the 3D view.
   When you let go, it is saved.

![Glazed tiles on the floor of a lit room, and the material's settings, from Albedo tint to Height scale (2)](img/own-change.webp)

To see shine and bumps, point at the 3D view and press `Ctrl+Alt+4` for **Lit**.
Your map needs [a light](lighting.md) for that.

Went too far?
**Revert Material**, the curved arrow, puts it back.

## More detail

### What the settings do

| Setting | Does |
|---|---|
| **Albedo tint** | Colors the whole material |
| **Roughness** | 0 is a mirror, 1 is chalk |
| **Metallic** | 0 for most things, 1 for bare metal |
| **Emission color**, **Emission energy** | Makes it glow |
| **Normal strength** | Stronger or weaker bumps |
| **Height scale** | How deep the height picture goes |

The name endings MapCraft knows: `_albedo`, `_basecolor` and `_diffuse`; `_normal`; `_roughness`; `_metallic` and `_metalness`; `_emission` and `_glow`; `_height` and `_displacement`.

### How a plain picture looks in Lit

Your game's own materials can have bumps and shine too.
MapCraft finds their pictures by name, for example `Bricks_NormalGL.png` beside `Bricks.png`, or Poly Haven's `bricks_rough_1k.jpg` beside `bricks_diff_1k.jpg`.

To choose others, pick the material and open **Lit maps** in the **Materials** tab:

- Each list offers the pictures in the same folder, **Found automatically** or **None**.
- **Roughness** and **Metallic** make their picture stronger or weaker, or work alone when there is none.
- **Reset** goes back to what was found.

Your choices are kept for every map of that game.
The game uses them too when you play a map that packs those pictures.

### Turn a picture into a PBR material

A **PBR** material is one made of several pictures, so it can be shiny or bumpy.

Right click a plain picture and choose **Inspect Material**.
**New Material** opens with that picture and its name, and **Create** makes a PBR material that takes its place.

Adding a material with the name of an existing one updates it.

### Where they are kept

Your materials are in the `custom/<game>` folder of MapCraft's data folder (**Edit > Open Data Folder**).
For SurfsUp that is `~/.local/share/mapcraft/custom/surfsup` on Linux and `%LOCALAPPDATA%\mapcraft\custom\surfsup` on Windows.

- Pictures go in `textures`, and each material's settings in a small `materials/<name>.json` file.
- When you play a map, only the ones it uses are packed with it.
- A single `_orm` or `_arm` picture holds roughness in green and metallic in blue, and MapCraft splits it.
- Tick **Height is depth** when the height picture is white where the surface is lowest.
- A value the file cannot hold is refused with a message in red, and the old one stays.

The current material's settings are also in the **Materials** tab, under **Material**.
To use a whole folder of pictures without adding them one by one, see [Texture folders](sdks-and-plugins.md#texture-folders).

### Models

**File > Add Model** does the same for a `.glb` model; see [Props and models](models.md).
