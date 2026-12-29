# Install MapCraft

This page gets MapCraft running and ready to make maps for your game.
It takes a few minutes, and there are three parts: get MapCraft, add your game, and check that it works.

MapCraft is free, and runs on Windows, Linux and macOS.

<a id="1-get-mapcraft"></a>

## Get MapCraft

### Windows

1. Download `MapCraft-windows-x86_64.zip` from the [latest release](https://github.com/bearlikelion/MapCraft/releases/latest).
2. Right click it and choose **Extract All**, for example into your Documents folder.
3. Open the new folder and double click `MapCraft.exe`.

If Windows says the app comes from an unknown publisher, click **More info**, then **Run anyway**.

### Linux

1. Download `MapCraft-x86_64.AppImage` from the [latest release](https://github.com/bearlikelion/MapCraft/releases/latest).
2. Right click it, open **Properties**, and allow it to run as a program.
   In a terminal, `chmod +x MapCraft-x86_64.AppImage` does the same.
3. Double click it.

The first start also adds MapCraft to your app menu, which gives its window the right icon in the taskbar.

> [!TIP]
> Nothing happens?
> Your system may lack FUSE.
> Start it from a terminal with `./MapCraft-x86_64.AppImage --appimage-extract-and-run`.

### macOS

1. Download `MapCraft-macos.zip` from the [latest release](https://github.com/bearlikelion/MapCraft/releases/latest).
2. Double click it, and drag `MapCraft.app` into your Applications folder.
3. Double click `MapCraft.app`.

The first time, macOS says it cannot check the app for malicious software, because Apple has not signed it yet.
Click **Done**, open **System Settings > Privacy & Security**, and click **Open Anyway** next to MapCraft.
You only do this once.

MapCraft needs macOS 11 or newer, on Apple Silicon or Intel.

<a id="2-add-your-game"></a>

## Add your game

The first time you open MapCraft, it asks which game you want to make maps for.

- **SurfsUp**, or not sure yet?
  The [tutorial](../tutorial/README.md#1-start-a-new-map) starts right there, so go on with that.
- **Another game?**
  Click **Install…** under it, and then [tell MapCraft where it is](sdks-and-plugins.md#tell-mapcraft-where-your-game-is).

This needs the internet.
If the list stays empty, check your connection and click **Retry**.

<a id="3-check-that-it-works"></a>

## Check that it works

1. Choose **File > SDK Manager**.
2. Click **Test** (the play icon) next to your game.

A sample map opens.
For SurfsUp it is a small course with a curved orange ramp.
If you see it, you are ready for the [Tutorial](../tutorial/README.md).

![The SDK Manager, with the Test button beside SurfsUp (2)](img/install-sdk-manager.webp)

An SDK without a sample map runs a check instead and lists what it found.

## Choose what Discord shows

While Discord runs on your computer, your friends see that you are in MapCraft, and the name of the map you have open.
To show less:

1. Open **Edit > Preferences** (`Ctrl+Comma`).
2. Under **Discord**, turn off **Show the name of the open map**.
   Your friends then see "Editing a map".
3. To show nothing at all, turn off **Show MapCraft as the game you are playing**.

![The Preferences key (1), and under Discord the box for the map's name (2) and the one for the game (3)](img/discord.webp)

Only the file's name is shown, never its folder, and a change shows right away.

## If something goes wrong

- **It does not start.**
  MapCraft needs a graphics driver with Vulkan, DirectX 12, Metal or OpenGL.
  Updating your graphics driver often fixes it.
- **You closed the Add an SDK window.**
  It comes back the next time you start MapCraft, until a game is installed.
- **You want to report a bug.**
  **Help > About MapCraft** shows your version, plugins and SDKs; please include them.

## More detail

- **Making maps for your own Godot game?**
  Your game needs the MapCraft addon; see [Play and share your map](godot.md#for-your-own-godot-game).
- **Want to build MapCraft yourself?**
  See [Building from source](../building.md).
- **Keep SDKs in a folder of your own?**
  See [Add another game](sdks-and-plugins.md#where-mapcraft-looks-for-sdks).
