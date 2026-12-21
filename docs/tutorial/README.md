# Tutorial: your first room

In this tutorial you build a small room, give it textures and a sun, and walk around in it.
You need no experience.
It takes about 20 minutes.

Do each step before you read the next one.
The orange numbers on the pictures match the numbered steps.

![The finished room in the 3D view's Lit mode: a stone floor, four walls and an open sky above](img/tutorial-result.webp#wide)

Three things to know first:

- **You cannot break anything.**
  `Ctrl+Z` takes back your last step, as many times as you like.
- **Point before you press.**
  Many keys act on the view your mouse is over.
- **Read the bottom of the window** when you are stuck.
  It has a hint for the tool you are using.

New words are explained as they come up, and all of them are in [Words to know](../guide/words.md).

## 1. Start a new map

First [install MapCraft](../guide/installing.md) if you have not yet.

The first time you open it, the **Add an SDK** window asks which game you want to make maps for.
An **SDK** is a package that tells MapCraft about one game.

1. Click **Install…** on the **SurfsUp** card, then **Install**.
2. Wait for the download.
   MapCraft starts an empty map for you and opens **SDK Settings**.

**Already have SurfsUp installed?**
Choose **File > New Map** (`Ctrl+N`), pick **SurfsUp** in the list and click **Create**.

![The New Map window with the SDK list open and SurfsUp outlined](img/first-new-map.webp)

### Tell it where your game is

You only need this to play your map, so you can skip it now and come back before step 12.

1. In **SDK Settings** (**File > SDK Settings**, `Ctrl+Shift+Comma`), click **Browse…** next to **SurfsUp game executable** and pick the game.
2. Click **Apply**.

If the path turns red, MapCraft cannot find that file.
Leave the Counter-Strike: Source folder empty.

## 2. Look around

You see four **views** of the same map:

- **3D** (top left) is a camera you fly.
- **Top** (top right) looks straight down, like a floor plan.
- **Front** and **Side** (bottom) look at it from two sides.

The map is empty, so there is not much to see yet.
Try this anyway:

1. Over the 3D view, hold the right mouse button and move the mouse to look around.
2. Keep holding it and press `W`, `A`, `S` and `D` to fly.
3. Over the Top view, scroll to zoom, and hold the right button to slide the map.

![The four views of the sample surf map, with the 3D view marked 1 and the Top view marked 3](img/tutorial-views.webp)

> [!TIP]
> Lost?
> Press `Home` and every view shows your whole map again.

## 3. Check the grid

The lines in the flat views are the **grid**.
What you draw jumps to these lines, so your walls line up by themselves.

The grid size is on the top bar.
It should say **16**.
If it does not, press `[` to make it smaller or `]` to make it bigger.

![The top bar with the grid size and its Smaller grid and Larger grid buttons highlighted](../guide/img/views-grid.webp)

A **unit** is one inch, so 16 units are about 40 centimeters.
A player is 72 units tall.

## 4. Draw a block

Everything solid in a map starts as a block, called a **brush**.

1. Press `B` for the Block tool.
2. In the Top view, hold the left button and drag a square.
   Watch the labels, and let go when both sides read about **512**.

You now have a flat slab, 64 units thick.
Its sides say **SKIP**: that means "no texture yet", and you add those in step 8.

![The Block tool marked 1, and a 512 by 512 block being dragged in the Top view with its size labels, marked 2](img/tutorial-block.webp)

> [!TIP]
> Not happy with it?
> Press `Ctrl+Z` and draw it again.

## 5. Make it taller

Your room needs to be higher than a player.

First press `Shift+L`.
This turns off **texture lock** (the padlock on the top bar), so your textures will not come out stretched later.

1. Press `Q` for the Select tool.
2. In the Front view, drag the white square on the top edge of the block upward.
   Let go when the label reads **256**.

![The Select tool marked 1, and the block's top handle dragged up in the Front view until the label reads 256, marked 2](img/tutorial-resize.webp)

## 6. Hollow it into a room

Right now it is a solid block.
Take the inside out and you have a room.

1. Make sure the block is still selected: it has a red outline.
   If it does not, click it.
2. Press `Ctrl+H`, or right click it and choose **Hollow**.

Your block is now six thin brushes: a floor, a ceiling and four walls.

![The hollowed block in the Top view, its four walls marked 1, and the right click menu with Hollow marked 2](img/tutorial-hollow.webp)

## 7. Look inside

The ceiling is in the way, so hide it while you work.

1. Click an empty spot so nothing is selected, then click the ceiling in the 3D view.
2. Press `H` to hide it.

Now you can look down into the room.
The ceiling is still there, you just do not see it.
Press `U` whenever you want to see everything again.

![The 3D view looking down into the room with its ceiling hidden, marked 1](img/tutorial-inside.webp)

## 8. Give it textures

A **material** is the picture on a brush, such as stone or metal.

1. Open the **Materials** tab in the lower left panel, or press `Ctrl+3`.
2. Click the floor in the 3D view.
3. Click a material you like.
   The floor changes right away.
4. Now the walls: click one wall, then hold `Ctrl` and click the other three.
   Click another material.

Leave the ceiling as it is.
Sides that still say **SKIP** are not drawn in the game, so you will see the sky there.

![The Materials tab (1), a floor to click (2), a material to pick (3) and the painted walls (4)](img/tutorial-materials.webp)

## 9. Add a spawn point

The game needs to know where the player appears.
That is a **spawn point**, and it is your first **entity**: something in a map that is more than a plain block.

1. Press `N` for the Entity tool.
   It is already set to `info_player_start`, the spawn point.
2. Click on the floor in the 3D view.

![The Entity tool marked 1, and an info_player_start standing on the room's floor, marked 2](img/tutorial-spawn.webp)

## 10. Add a sun

1. Open the **Entities** tab, or press `Ctrl+4`.
2. Click `light_environment` in the list.
   This entity is the sun and the sky.
3. Click on the floor in the 3D view.
   It can stand anywhere: it lights the whole map.
4. With the mouse over the 3D view, press `Ctrl+Alt+4`.

The last step switches the view to **Lit**, which shows your map with its lights on.

![The room in the Lit mode under a blue sky, with the render mode menu open in the 3D view's bar (4)](img/tutorial-lit.webp)

> [!TIP]
> Select the `light_environment` and look at the inspector on the right.
> You can change the direction of the sun and the colors of the sky there.

## 11. Save and check

1. Press `Ctrl+S`, choose a folder and give your map a name.
2. Press `Alt+P`, or click **Check** on the top bar.

**Check** looks for mistakes, such as a missing spawn point, and lists them below the views.
Click one to see where it is.
**Fix** repairs it when MapCraft knows how.
Red ones are errors, and yellow ones are warnings you may be fine with.

![The Check button on the top bar (2), and the Issues tab below the views listing three yellow warnings: the map has no maker, and two zones are shorter than 256 units](img/first-check.webp)

## 12. Play it

This needs the game: see [Tell it where your game is](#tell-it-where-your-game-is).

1. Click the orange play button at the right of the top bar, and pick **Play in SurfsUp**.
2. The first time, MapCraft asks **Run this SDK's programs?**
   Click **Allow** to let it start the game.

MapCraft saves your map, sends it to the game and starts the game on it.
Walk around in your room!

![The Run menu open with Play in SurfsUp outlined, and Bake Lighting, Run Last Profile and Cancel below it](img/first-run.webp)

Changed something?
Press `F9` to play again.
Build a little, play, build a little more: that is how most maps get made.

If the game does not start, read the **Output** panel below the views, and see [Play your map](../guide/godot.md#if-it-does-not-work).

## You made a map

Drawing, resizing, hollowing, painting and placing entities are most of what mapping is.
Try one of these next, on the same map:

- **Cut a doorway or a window:** [Boolean groups](../guide/boolean-groups.md).
- **Add a surf ramp outside:** [Surf ramps and bhop](../guide/surf.md).
- **Add a start and a finish, so the timer runs:** [Entities and zones](../guide/entities.md#make-a-zone).
- **Put a crate in the corner:** [Props and models](../guide/models.md).

Or read [Getting around](../guide/views.md) and [Tools](../guide/tools.md) to learn what else your mouse can do.
