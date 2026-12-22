# For developers

Add your own game to MapCraft, write a plugin, load its maps in your engine, or work on MapCraft itself.
If you only want to make maps, start with the [User Guide](guide/README.md).

## Add a game

- [SDK manifests](sdk-format.md): write the `sdk.toml` that tells MapCraft about your game. Start here.
- [TrenchBroom and func_godot import](trenchbroom-import.md): make that SDK from a TrenchBroom game or a func_godot project you already have.
- [SDK registries](sdk-registry.md): publish your SDK so anyone can install it.

## Write a plugin

- [Plugin API](plugin-api.md): add shape generators, importers, exporters, materials and models, in any language that builds to WebAssembly.

<a id="files-and-internals"></a>

## Load maps in your game

- [Godot addon](../godot/README.md): import maps into a Godot project, or load them while the game runs.
- [The .mcmap format](mcmap-format.md): read the map file in your own engine or tool.
- [The .mcpck format](mcpck-format.md): read the pictures and models a map ships with.
- [The .mclight format](mclight-format.md): read a map's baked lighting.
- [The .mcsky format](mcsky-format.md): read what the sky of a ported Source map hides.

## What MapCraft reads

- [Lit preview](lighting.md): light keys, bake settings and material maps.
- [Sky, fog and color](environment-effects.md): the `light_environment` keys, and what each one does in the editor and in Godot.
- [Shaders](shader-graphs.md): Godot shaders on brushes and the sky, their settings, and the shader graph.
- [BSP import](bsp-import.md): what comes in from a compiled Source map, and how it becomes a SurfsUp map.
- [Surf ramps](surf-mapping.md): the numbers that make a ramp surfable.

<a id="build-and-automate"></a>

## Work on MapCraft

- [Building from source](building.md): build the editor, its plugins and the release packages.
- [Architecture](architecture.md): how the code fits together.

## Words these pages use

| Word | Meaning |
|---|---|
| SDK | A folder that describes one game to MapCraft: its entities, materials, plugins and how to start it |
| Plugin | A WebAssembly file with the code a game needs, such as an importer or a ramp generator |
| Registry | A list of SDKs that MapCraft can download |
| FGD | A text file that lists a game's entity classes and their keys |
| Brush | A solid block with flat sides and no dents, the building piece of a map |
| Entity | Anything with a class and keys: a light, a spawn point, a trigger |
| Worldspawn | The entity that is the map itself; its keys are the map's settings |
| Displacement | A brush face turned into a grid of points you can raise, for terrain |
| Luxel | One pixel of a lightmap |
| Port | A map imported from one game and converted to another game's SDK |
| Unit | One inch; 39.37 units are a meter, and Z is up |
