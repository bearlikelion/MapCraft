# Install MapCraft

This page gets MapCraft running and ready to make maps for your game.
It takes a few minutes, and there are three parts: get MapCraft, add your game, and check that it works.

MapCraft is free, and runs on Windows, Linux and macOS.

## 1. Get MapCraft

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

## 2. Add your game

MapCraft can make maps for several games.
Each game comes as an **SDK**, a small package that tells MapCraft about the game's materials, spawn points and so on.
You need one before you can start.

The first time you open MapCraft, the **Add an SDK** window shows the games you can pick.

1. Click **Install…** under your game.
   Not sure which one? Pick **SurfsUp**, which the tutorial uses.
2. Read what it installs, and click **Install**.
3. **SDK Settings** opens when it is done.
   This is where you tell MapCraft where the game is on your computer; [the Tutorial](../tutorial/README.md#tell-it-where-your-game-is) shows how.
   You can close it for now and build first.

This needs the internet.
If the list stays empty, check your connection and click **Retry**.

Want another game later?
Choose **File > SDK Manager** and open its **Available** tab.

## 3. Check that it works

1. Choose **File > SDK Manager**.
2. Click **Test** (the play icon) next to your game.

A sample map opens.
For SurfsUp it is a small course with a curved orange ramp.
If you see it, you are ready for the [Tutorial](../tutorial/README.md).

![The SDK Manager listing Counter-Strike: Source, Quake and SurfsUp, with the Test button next to SurfsUp highlighted](img/install-sdk-manager.webp)

![The SurfsUp sample map open in MapCraft: a curved orange ramp over a lava floor in the 3D view, and the course from above in the Top view](img/install-sample.webp)

An SDK without a sample map runs a check instead and lists what it found.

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
  Your game needs the MapCraft addon; see [Play your map](godot.md#for-your-own-godot-game).
- **Want to build MapCraft yourself?**
  See [Building from source](../building.md).
- **Keep SDKs in a folder of your own?**
  See [SDKs and plugins](sdks-and-plugins.md#where-mapcraft-looks-for-sdks).
