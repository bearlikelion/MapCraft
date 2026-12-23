# Building from source

Most people should use the [downloads](guide/installing.md).
Build from source to change MapCraft, or to run it before a release.

MapCraft is a Rust workspace.
Its first-party plugins are a second workspace, built for WebAssembly.

<a id="requirements"></a>

## What you need

- Rust 1.95 or newer, with the `wasm32-wasip2` target for the plugins.
- A graphics driver with Vulkan, DirectX 12 or OpenGL.
- On Debian and Ubuntu, the windowing headers:

```sh
sudo apt-get install pkg-config libxkbcommon-dev libwayland-dev \
  libx11-dev libxcursor-dev libxrandr-dev libxi-dev libgl1-mesa-dev
```

## Build and run

```sh
git clone --recursive https://github.com/bearlikelion/MapCraft.git
cd MapCraft
rustup target add wasm32-wasip2
cargo xtask plugins
cargo run --release -p mapcraft
```

- **No SDKs in `sdks/`?** It is the [MapCraftSDKs](https://github.com/bearlikelion/MapCraftSDKs) repository as a git submodule.
  In a clone made without `--recursive`, run `git submodule update --init` first.
- **`cargo xtask plugins`** builds the plugins in `plugins/` and copies each into the SDKs that list it, as `plugins/<id>.wasm`.
- **SDKs:** a build run from the source tree finds the ones in `sdks/` by itself.
  A debug build uses them ahead of any installed copy with the same id.
- **App launcher on Linux:** `cargo xtask desktop [path to the mapcraft binary]` installs a desktop entry and icons.

The command line tools are in `mapcraft-cli`:

```sh
cargo build --release -p mapcraft-cli
```

### More SDK folders

MapCraft also reads SDKs from:

- each folder in the `MAPCRAFT_SDK_PATH` environment variable, a path list like `PATH`;
- the extra SDK folders in **Edit > Preferences…**.

[Where SDKs are found](sdk-format.md#where-sdks-are-found) has the full search order.

## Checks

Run this before every commit:

```sh
cargo xtask ci
```

It runs rustfmt, clippy with warnings as errors, the tests, and the layer check described in [Architecture](architecture.md#layers).

## Release packages

The packaging scripts write to `dist/`.
The first three build the editor first.

| Script | Writes | Needs |
|---|---|---|
| `packaging/appimage.sh` | `MapCraft-x86_64.AppImage` | `appimagetool` on `PATH`, or its path in `APPIMAGETOOL` |
| `packaging/windows-zip.sh [target]` | `MapCraft-windows-x86_64.zip` | MinGW; it cross builds for `x86_64-pc-windows-gnu` unless given a target |
| `packaging/macos-app.sh` | `MapCraft-macos.zip` | The `aarch64-apple-darwin` and `x86_64-apple-darwin` Rust targets; off a Mac also [osxcross](https://github.com/tpoechtrager/osxcross), with `OSXCROSS` set to its `target` folder, and `rcodesign` |
| `packaging/godot-addon.sh` | `MapCraft-godot-addon.zip`, from `godot/addons/mapcraft` | `godot/build.sh` run first, to build its libraries |

- **macOS:** the script joins the two builds into one universal `MapCraft.app` for Apple Silicon and Intel with `lipo`.
  It signs the app ad hoc, since Apple Silicon only runs signed code.
- **No SDKs inside:** on its first launch MapCraft offers to install one from the [SDK registry](sdk-registry.md#the-first-launch).
  So you do not need the plugins or the `sdks/` submodule to package it.

### The Release workflow

Pushing a `v*` tag builds and publishes a GitHub release with:

- the AppImage, built on Ubuntu 22.04 to keep the glibc requirement low;
- the Windows zip, cross-compiled on the build server with MinGW;
- the macOS app, cross-compiled on the build server with osxcross;
- the Godot addon with its Linux, Windows and macOS libraries.

Run the workflow by hand to build everything without publishing, to try a release first.
