# For developers

These pages are for when you want to go deeper than making maps: build MapCraft from source, add a game to it, write plugins, or read `.mcmap` files in your own tools.
If you only want to make maps, start with the [user guide](guide/README.md).

## Build and automate

- [Building from source](building.md): compile the editor, its plugins and the release packages yourself.

## Add a game

- [SDK manifests](sdk-format.md): write the `sdk.toml` that describes a game to MapCraft.
- [SDK registries](sdk-registry.md): publish your SDKs so anyone can install them from the SDK Manager.
- [TrenchBroom and func_godot import](trenchbroom-import.md): how a TrenchBroom game config and func_godot's map settings turn into an `sdk.toml`.
- [BSP import](bsp-import.md): what the Source BSP importer reads, and how it turns a map into one for SurfsUp.
- [Plugin API](plugin-api.md): write a WebAssembly plugin in any language.
- [Lit preview](lighting.md): the light keys and material maps the Lit render mode reads.
- [Surf mapping](surf-mapping.md): the geometry rules that make a ramp surfable.

## Files and internals

- [The .mcmap format](mcmap-format.md): the map file, for anyone writing an importer or a game tool.
- [The .mcpck format](mcpck-format.md): the pictures and models a map ships beside itself, with its limits and threat model.
- [The .mcsky format](mcsky-format.md): what the sky faces of a ported Source map hide.
- [Godot addon](../godot/README.md): the GDExtension's import plugin, runtime loader and entity maps.
- [Architecture](architecture.md): how the code fits together, from crate layers and brushes to the document model, undo and coordinates.
