# Tutorial: your first map

You build a small **long jump** map for the game SurfsUp, and then you play it.
Players run, jump over a gap, and the game tells them how far they flew.

You need no experience with maps, 3D programs or code.
There are 15 short steps.
Do each one before you read the next.

These are the five things you make:

1. The **runway**, where players run.
2. The **landing**, on the other side of the gap.
3. The **start zone**, in green.
   Leaving it starts the run.
4. The **distance zone**, in purple.
   The jump is measured from here.
5. The **kill box**, in red.
   Falling into it puts players back at the start.

The three colored boxes are not solid.
Players run and fly right through them.

![The finished map in 3D: a wooden runway inside a green box (1 and 3), a thin purple box in the gap (4), a blue landing (2) and a wide red box below everything (5)](img/tutorial-result.webp)

## Before you start

- **You cannot break anything.**
  `Ctrl+Z` takes back your last step, as many times as you like.
- **Point before you press.**
  Many keys act on the part of the window your mouse is over.
- **Follow the numbers.**
  The numbers on a picture match the numbered steps.
  Point at either one to see where to look.
- **Press the big keys.**
  A key in a dark box on a picture, such as **B** for the Block tool, is one to press.
- **Click a picture** to see it bigger.

New words are explained as they come up, and all of them are in [Words to know](../guide/words.md).

## 1. Start a new map

First [install MapCraft](../guide/installing.md) if you have not yet.

The first time you open it, the **Add an SDK** window asks which game you want to make maps for.
An **SDK** is a package that tells MapCraft about one game.

1. Find **SurfsUp** at the end of the list, click its **Install…** button, then **Install**.
2. Wait for the download.
   MapCraft starts an empty map for you and opens **SDK Settings**.
   Close that window for now: you only need it in step 13.

**Already have SurfsUp installed?**
Choose **File > New Map** (`Ctrl+N`), pick **SurfsUp** in the list and click **Create**.

![The Add an SDK window scrolled to the end, at the Install button of SurfsUp (1)](img/tutorial-sdk.webp)

## 2. Look around

The middle of the window shows your map four times.
These are the four **views**:

- **3D** is a camera you fly.
- **Top** looks straight down, like a floor plan.
- **Front** and **Side** look at the map from two sides.

The picture shows the finished map, so you can see how they fit together.
Yours is still empty, but try moving anyway:

1. Over the 3D view, hold the right mouse button and move the mouse to look around.
2. Keep holding it and press `W`, `A`, `S` and `D` to fly.
3. Over the Top view, turn the mouse wheel to zoom, and hold the right button to slide the map.

![The four views of the finished map: the 3D view (1), the Top view (3), and the Front and Side views below them](img/tutorial-views.webp)

> [!TIP]
> Lost?
> Press `Home` and every view shows your whole map again.

## 3. Make the grid bigger

The lines in the flat views are the **grid**.
Everything you draw snaps to these lines, so your blocks line up by themselves.
Big squares make that easy.

1. Press `]` twice, until the number on the top bar says **64**.
   Went too far?
   `[` makes it smaller again.
2. Over the Top view, turn the mouse wheel to zoom out until about 25 squares fit side by side.

From here on, you only have to count squares.

![The top bar with the grid size at 64, and the key \] shown pressed twice (1)](img/tutorial-grid.webp)

A **unit** is one inch, so one square is 64 inches: a bit more than one and a half meters.
A player is half a square wide and a little taller than one square.

## 4. Draw the runway

Everything solid in a map is made of blocks, called **brushes**.

1. Press `B` for the Block tool.
2. In the Top view, start near the left edge.
   Hold the left button and drag a block that is **8 squares wide and 4 squares high**.
   The labels say **X:&nbsp;512** and **Y:&nbsp;256** when it is right.

You now have a flat slab.
You can see how thick it is in the Side view.

![The key B for the Block tool (1), and the Top view with a block being dragged, 512 by 256 units (2)](img/tutorial-runway.webp)

> [!TIP]
> Not quite right?
> Press `Ctrl+Z` and draw it again.

## 5. Draw the landing

The Block tool is still on, so you can draw the next block right away.

1. Count **3 empty squares** to the right of the runway.
   That is your gap.
2. From there, drag a second block of the same size, level with the first.
3. Press `Home` to see all of it.

The new block has the same height as the last one by itself, so the runway and the landing are level.

![The Top view with the runway, a gap of three squares (1), the landing being dragged (2), and the key Home (3)](img/tutorial-landing.webp)

## 6. Give them a texture

Both blocks say **SKIP** in the 3D view.
That means "no texture yet", and players would not see them.
A **material** is the picture on a block, such as wood or brick.

1. Press `Q` for the Select tool, and `Ctrl+3` to open the **Materials** tab in the lower left panel.
2. Click the runway in the 3D view.
   A red outline shows that it is selected.
3. Click a material you like.
   The runway changes right away.
4. Do the same for the landing, with a different material.

Two materials that look different make the edge easy to spot when you run at it.

![The keys Q and Ctrl+3 (1) over the 3D view with the runway (2) and the landing (4), next to the Materials tab (1) with a material to click (3)](img/tutorial-paint.webp)

## 7. Place the player

The game needs to know where players appear.
That is a **spawn point**, and it is your first **entity**: something in a map that is more than a plain block.

1. Press `N` for the Entity tool.
   It is already set to `info_player_start`, the spawn point.
2. In the 3D view, click on the runway, at the end far from the gap.

A small figure stands there now.
Players start facing the gap, because it is on the right in the Top view.

![The key N and the Entity tool in the tool column (1), and the figure standing at the far end of the runway (2)](img/tutorial-spawn.webp)

## 8. Add the start zone

A **zone** is a box that makes something happen when a player is in it.
The first one covers the runway: when a player jumps out of it, the run starts.

1. Press `Q`, and click the runway in the 3D view.
2. Press `Ctrl+4` to open the **Entities** tab in the lower left panel, and click `zone_start`.
3. In the menu at the top, choose **Tools > Organize > Zone from Selection**.

A see-through box now stands on your runway, exactly as big as the runway.
It is red while it is selected, and green when it is not.

![The key Q and the runway (1), the key Ctrl+4 and the Entities tab with zone_start picked (2), and the Tools menu open on Organize, at Zone from Selection (3)](img/tutorial-start.webp)

## 9. Add the distance zone

The game measures a jump from where the player enters this zone to where they land.

1. In the **Entities** tab, click `zone_distance`.
   This also turns on the Block tool: the next block you draw becomes this zone.
2. In the Top view, drag over the **middle column of the gap**: 1 square wide and 4 squares high.

Leave one empty square between this zone and the runway.
If players touch it before they jump, their jump is measured as nothing.

![The Top view with the distance zone being dragged in the middle of the gap, 64 by 256 units (2)](img/tutorial-distance.webp)

## 10. Catch players who fall

Without this step, a missed jump means falling forever.
A **kill box** puts players who touch it back at the start.

1. In the **Entities** tab, click `kill_box`.
   In the Top view, drag a box around everything, about 3 squares bigger on every side.
2. Press `Q` for the Select tool.
3. In the Side view, drag the box straight down, until it is one square below your blocks.
   It is still selected, so you can grab it anywhere inside its outline.

![The kill box drawn around everything in the Top view (1), the key Q (2), and the box dragged below the two blocks in the Side view (3)](img/tutorial-kill.webp)

## 11. Set the game mode

SurfsUp has several kinds of maps, so tell it which one this is.

1. In the upper left panel, click **World** at the top of the list.
   The panel on the right, the **inspector**, now shows the settings of your whole map.
2. Set **Game mode** to **Long Jump**.
3. Type your name next to **Created by**, and press `Enter`.

![The inspector twice: the Game mode list open at Long Jump (2), and a name filled in next to Created by (3)](img/tutorial-mode.webp)

## 12. Save and check

1. Press `Ctrl+S`, choose a folder, and give your map a name, such as `my_first_jump`.
2. Press `Alt+P`, or click **Check** on the top bar.

**Check** looks for mistakes, and lists them below the views.
You want to see **No problems found**.

If something is missing, the list names it:

- `info_player_start` is the spawn point from step 7.
- `zone_start` is the start zone from step 8.
- `zone_distance` is the distance zone from step 9.
- `zone_finish` means the map is not set to Long Jump yet: see step 11.

![The key Ctrl+S (1), the key Alt+P and the Check button on the top bar (2), and the Issues tab saying No problems found](img/tutorial-check.webp)

## 13. Find your game

MapCraft starts SurfsUp for you, so it has to know where the game is on your computer.

1. Choose **File > SDK Settings**, or press `Ctrl+Shift+Comma`.
2. Look at **SurfsUp game executable**.
   If it is already filled in, you are done.
   If not, click **Browse…** next to it and pick the game.
3. Click **Apply**, and close the window.

If the path turns red, MapCraft cannot find that file.
Leave the other boxes empty.

![The key Ctrl+Shift+Comma (1), and the SDK Settings window with the SurfsUp game executable row (2) and the Apply button (3)](img/tutorial-settings.webp)

## 14. Play it

1. Click the orange play button at the right of the top bar, and pick **Play in SurfsUp**.
2. The first time, MapCraft asks **Run this SDK's programs?**
   Click **Allow** to let it start the game.
3. Hold `W` to run at the gap, and press `Space` right at the edge.

When you land, the game shows how far you jumped, in meters.
Press `R` to go back to the start and try to beat it.

![The orange play button at the right end of the top bar (1), with Play in SurfsUp in its menu](img/tutorial-play.webp)

If the game does not start, read the **Output** panel below the views, and see [Play your map](../guide/godot.md#if-it-does-not-work).

## 15. Make it harder

A gap of 3 squares is a warm-up.
Move the landing one square away and try again.

1. Go back to MapCraft, and click the landing in the 3D view.
2. In the Top view, drag it **one square to the right**.
3. Press `F9` to save and play again.

At 4 squares you have to jump at the very last moment.
To fly further, turn while you are in the air: hold `D` and move the mouse smoothly to the right, or `A` and to the left.

![The Top view with the landing moved, so the gap is now four squares wide (2), and the key F9 (3)](img/tutorial-harder.webp)

> [!TIP]
> Build a little, play, build a little more.
> That is how most maps get made.

## You made a map

You drew blocks, gave them textures, placed entities and made zones.
Every SurfsUp map is built from those four things.

Try one of these next:

- **Give it a sun and a sky:** [Add light](../guide/entities.md#add-light).
- **Build a surf ramp:** [Surf ramps and bhop](../guide/surf.md).
- **Put crates and props around it:** [Props and models](../guide/models.md).
- **Let other people play it:** [Share it](../guide/godot.md#share-it).

Or read [Getting around](../guide/views.md) and [Tools](../guide/tools.md) to learn what else your mouse can do.
