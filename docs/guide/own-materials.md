# Your own materials

You can use any picture as a material: a photo, something you drew, or a texture you downloaded.
MapCraft keeps it with your game's materials, so every map can use it.

> [!NOTE]
> Only use pictures you are allowed to share, since they travel with your map.

## Add a picture

1. Drag the picture from your file manager onto the MapCraft window.
   **File > Add Material** does the same.
2. Give it a name.
3. Click **Create**.

It is now in the Materials panel, in the **Custom** folder.

For a good result, use a picture that repeats without a visible edge (search for "seamless texture"), with sides such as 512 by 512 or 1024 by 1024 dots.

## Make it shiny or bumpy

Many texture sites give you several pictures for one material.
Together they are called **PBR**, and each does one job:

| Picture | Often named | Does |
|---|---|---|
| Albedo | `_albedo`, `_basecolor`, `_diffuse` | The color |
| Normal | `_normal` | Small bumps |
| Roughness | `_roughness` | Dull or shiny |
| Metallic | `_metallic`, `_metalness` | Metal or not |
| Emission | `_emission`, `_glow` | Parts that glow |
| Height | `_height`, `_displacement` | Depth |

Choose **File > Add Material** and pick them all at once.
MapCraft puts each in the right place by the end of its name.
If one is wrong, pick another beside its row.

To see the result, point at the 3D view and press `Ctrl+Alt+4` for **Lit**.

## Change it later

1. Right click the material in the Materials panel and choose **Inspect Material**.
2. Drag the settings, and watch the 3D view change.
3. Let go, and it is saved.

| Setting | Does |
|---|---|
| **Albedo tint** | Colors the whole material |
| **Roughness** | 0 is a mirror, 1 is chalk |
| **Metallic** | 0 for most things, 1 for bare metal |
| **Emission color**, **Emission energy** | Makes it glow |
| **Normal strength** | Stronger or weaker bumps |
| **Height scale** | How deep the height picture goes |

**Revert Material** (the curved arrow) puts back how it was when you opened it.

## More detail

### How a plain picture looks in Lit

Your game's own materials can have bumps and shine too.
MapCraft finds their pictures by name, for example `Bricks_NormalGL.png` beside `Bricks.png`, or Poly Haven's `bricks_rough_1k.jpg` beside `bricks_diff_1k.jpg`.

To choose others, pick the material and open **Lit maps** in the Materials panel:

- Each list offers the pictures in the same folder, **Found automatically** or **None**.
- **Roughness** and **Metallic** make their picture stronger or weaker, or work alone when there is none.
- **Reset** goes back to what was found.

Your choices are kept for every map of that game.
The game uses them too when you play a map that packs those pictures.

### Turn a picture into a PBR material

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

The current material's settings are also in the Materials panel, under **Material**.
To use a whole folder of pictures without adding them one by one, see [Texture folders](sdks-and-plugins.md#texture-folders).

### Models

**File > Add Model** does the same for a `.glb` model; see [Props and models](models.md).
