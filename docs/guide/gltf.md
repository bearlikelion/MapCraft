# Blender and glTF

**glTF** (`.glb` and `.gltf` files) is a 3D format that Blender, Godot and most 3D programs can read and write.
Use it to sketch a level in Blender and finish it here, or to send a map the other way.

## From Blender to MapCraft

1. Build with simple shapes: boxes, ramps, wedges.
2. In Blender, choose **File > Export > glTF 2.0** and set **Format** to **glTF Separate**, which makes a `.gltf` file.
3. Drag the `.gltf` file onto the MapCraft window.

Each simple object becomes one block, in a new group.

> [!TIP]
> Do you want to place a finished model, such as a statue, instead of blocks?
> Export a `.glb` and drag that in; see [Props and models](models.md#use-your-own-model).

## From MapCraft to Blender

1. Choose **File > Export > glTF**.
2. In Blender, choose **File > Import > glTF 2.0**.

You get what you see in the views: hidden things stay out, and so do layers with **Leave out of exports**.

## More detail

- An object without dents becomes one block.
  Anything else, such as an L shape, becomes one thin block per side, 1 unit thick, and the Output panel says how many.
- A room whose sides face inward gets walls that grow outward.
- Blocks take the names and texture placement of the object's materials.
  Textures your game does not have are kept as new materials.
- In a game that has no entity for props, a `.glb` comes in as blocks too.
- In the export, each block is its own object, inside one for its group, layer and entity.
  Terrain comes along as you sculpted it.
- Sides with `tools/` materials, and sides hidden between blocks, are left out, and so are point entities and their models.
- Sizes match both ways, so a map you export and import again lands in the same place.
