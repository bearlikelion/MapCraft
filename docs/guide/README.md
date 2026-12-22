# Build your own map

<a id="mapcraft-guide"></a>
<a id="user-guide"></a>
<a id="the-window"></a>
<a id="start-here"></a>

You know the basics from the [tutorial](../tutorial/README.md).
Now build something bigger: a street of small houses, with hills behind it.

Do it from top to bottom, or go straight to the part you need.
Every part works in any map.

![The finished street in the evening, with light in the houses and hills behind them](img/home-result.webp)

## Build a house

<a id="build"></a>

Start on a wide, flat block for the ground.

### Make a room

1. Press `B`, and drag a block of **320 by 256** in the Top view.
2. In the Front view, drag its top white square up until it is **144** tall.
3. Press `Ctrl+H` to make it hollow.

![The block being drawn in the Top view (1), its top white square in the Front view (2), and the hollow room with its ceiling hidden (3)](img/home-room.webp)

Want to look inside?
Click the ceiling and press `H`.
`U` brings it back.

**Go further:** [turn, stretch and cut blocks](tools.md), or [make stairs and rows of pillars](brush-commands.md).

### Cut a door and a window

1. Draw a block through the front wall, where the door goes.
2. Make it **112** tall in the Side view.
3. Press `Ctrl+Shift+B`.
   The block becomes a hole.
4. Do the same for a window.

![A block for the door (1) and one for the window (4) in the front wall, the door in the Side view (2), and the two holes they leave (3)](img/home-door.webp)

The hole keeps an orange outline.
Click inside it, and drag to move the door.

**Go further:** [round windows and rows of holes](boolean-groups.md).

### Put a roof on

1. Draw a block on top of the house, a little wider on every side.
2. Press `V`.
   Its corners turn yellow.
3. In the Front view, drag the top left corner to the middle.
4. Drag the top right corner to the same spot.

![The roof block from the front (1), with the Vertex tool on (2) and its two top corners marked (3 and 4), and the finished roof in 3D](img/home-roof.webp)

**Go further:** [slanted walls and round edges](vertex.md).

## Paint it

<a id="paint"></a>

### Paint the walls

1. Hold `Shift` and click the front wall.
2. Click a material in the **Materials** tab (`Ctrl+3`).
3. Hold `Alt` and click that wall to pick up its material.
4. Hold `Alt` and right click the other walls to paint them the same.

![The front wall selected (1) and painted with bricks from the Materials tab (2), and the finished house, painted from its front wall (3) all the way around (4)](img/home-paint.webp)

**Go further:** [line materials up and swap them](materials.md), [place a texture exactly](uv-editor.md), [use your own pictures](own-materials.md), or [add water, lava and a sky of your own](shaders.md).

## Light it

### Add a sun and a lamp

1. Press `N`, click `light_environment` in the **Entities** tab (`Ctrl+4`), and click the grass.
   That is the sun.
2. Click `light`, and click the floor of the house.
   Press `Q`, and drag the lamp up to the ceiling in the Front view.
3. Point at the 3D view and press `Ctrl+Alt+4` to see the light.

![The sun beside the house and light_environment in the Entities tab (1), light in the same list and the lamp under the ceiling (2), and the room after switching to Lit (3)](img/home-light.webp)

`Ctrl+Alt+1` goes back to the normal look.

**Go further:** [make it evening or night, and add spotlights](lighting.md).

## Bring it to life

### Put furniture in

1. Press `Ctrl+6` and click a model.
2. Click the floor to place it.

![A barrel in the Models tab (1), and the same barrel on the floor of the house (2)](img/home-props.webp)

No models in the list?
Drag a `.glb` file from your computer onto the floor.

**Go further:** [choose which props players bump into](models.md).

### Make the door lead somewhere

Draw a tower beside the house first.

1. Press `N`, click `teleport_destination` in the **Entities** tab, and click the top of the tower.
   Name it `tower` in the **inspector**, the panel on the right.
2. Click `teleport_zone`, and draw it in the doorway.
3. In the inspector, pick `tower` as its **Destination**.

![The name tower in the inspector, and the destination on top of the tower (1), the teleport zone in the doorway (2), and its Destination field (3)](img/home-teleport.webp)

Whoever walks through the door now lands on the tower.

**Go further:** [other zones](entities.md), or [buttons that open doors](logic.md).

## Make it a street

<a id="keep-it-tidy"></a>

### Copy the house

1. Press `Ctrl+A` to select everything.
   Hold `Ctrl` and click what is not part of the house, such as the ground, the tower and the sun, to leave it out.
   Press `Ctrl+G` to make the house one group.
2. Press `Alt+D` and drag the copy aside.
   Do it again for a third house.
3. Press `Alt+3`, click one roof, and pick another material.
   **All three roofs change.**

![Three houses beside a road: the first one grouped (1) and its two linked copies (2), and below it the same street after one roof became blue (3)](img/home-street.webp)

Press `Alt+1` afterwards, so clicking works as before.

**Go further:** [use the house in other maps](prefabs.md), or [keep a big map tidy](organizing.md).

### Mirror the street

The other side of the road is the same, so do not build it twice.

1. Double click the first house to select all of it.
   Then hold `Ctrl` and click its two copies.
2. Press `Ctrl+Shift+M`.
3. In the inspector, set **Axis** to **Y**, and drag **Plane at** until the middle is on your road.

![The three houses on one side of the road (1 and 2), Axis and Plane at in the inspector (3), and the street with houses on both sides](img/home-mirror.webp)

Change a house on your side, and the other side follows.

**Go further:** [mirror an arena, or a map with four corners](mirror-groups.md).

## Shape the land

### Put hills behind it

1. Draw a big, flat block behind the houses.
   Press `Shift+F` and click its top.
2. Under **Displacement** in the inspector, click **Make**.
3. Press `D` and drag over the ground to pull up hills.

![The top of a big flat block selected (1), Make in the inspector (2), and hills pulled up behind the houses (3)](img/home-hills.webp)

**Go further:** [flat spots, paths and grass](displacements.md), [roads, pipes and arches](curves.md), or [surf ramps](surf.md).

## Play it

<a id="play-and-share"></a>
<a id="play-it-and-share-it"></a>

### Walk through your street

1. Press `N`, click `info_player_start` in the **Entities** tab, and click the road.
2. Press `Alt+P` to check the map.
   It asks for a start and a finish, but a street is not a race, so skip those.
3. Press `F9`.

![The finished street with a player start on the road (1), and the keys Alt+P (2) and F9 (3)](img/home-play.webp)

**Go further:** [fix what looks wrong, and share your map](godot.md).

## Work faster

- [Get around faster](views.md): find things, and see them the way you want.
- [Keys to learn first](hotkeys.md): the ten that help most, and a sheet to print.
  You can keep your Hammer, TrenchBroom or Blender keys.
- [Get back lost work](saving.md): after a crash, or a change you regret.

## Other games and programs

<a id="bring-in-other-work"></a>

- [Add another game](sdks-and-plugins.md): make maps for more than SurfsUp.
- [Counter-Strike: Source](cstrike.md): make maps for CS:S.
- [Bring a CS:S map to SurfsUp](importing-bsp.md): open a finished `.bsp` map.
- [Import a SurfsUp SDK map](importing-sdk.md): go on with a map you made in Godot.
- [Blender and glTF](gltf.md): trade shapes with Blender.
- [TrenchBroom and func_godot](trenchbroom.md): use MapCraft with a func_godot game.

## Look it up

<a id="how-do-i"></a>

- [Tutorial](../tutorial/README.md): the basics, one step at a time.
- [Words to know](words.md): brush, entity, SDK and the rest, in plain words.
- [Keyboard shortcuts](shortcuts.md): every key, and how to change them.
- [Install MapCraft](installing.md): downloads, and what to do when it does not start.
- [For developers](../README.md): file formats and plugins; you do not need them to make maps.
