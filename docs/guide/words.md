# Words to know

Mapping has its own words.
Here is what they mean, in the order you are likely to meet them.
You do not need to learn them all now: come back when you meet one you do not know.

## The first seven

<a id="the-first-six"></a>

These seven are enough for the tutorial.

| Word | What it means |
|---|---|
| **Map** | The level you build. It is saved as a `.mcmap` file. |
| **Brush** | A solid block. Floors, walls, ramps and pillars are all brushes. It has nothing to do with painting. The User Guide mostly says **block**. |
| **Entity** | Anything in a map that is more than a plain block: a spawn point, a light, a zone, a crate. |
| **Zone** | A box that makes something happen when a player is in it, such as starting the timer. |
| **Material** | The picture on the side of a brush, such as bricks or grass. Also called a **texture**. |
| **SDK** | What MapCraft needs to know about one game: its entities, its materials and how to start it. You install one for each game you make maps for. |
| **Unit** | How MapCraft measures. One unit is one inch, so a meter is about 39 units. |

## How big is a unit?

These sizes help when you start building:

| Thing | Size in units |
|---|---|
| A SurfsUp player | 32 wide, 72 tall |
| A step of the grid when you start MapCraft | 16 |
| A doorway | about 64 wide, 112 tall |
| A normal room's ceiling | 128 to 192 high |
| A big room or hall | 512 or more on each side |

A room that feels right on paper often feels cramped in the game.
When you are not sure, build it bigger.

## Shapes

| Word | What it means |
|---|---|
| **Face** | One flat side of a brush. A box has six. The User Guide mostly says **side**. |
| **Edge** | The line where two faces meet. |
| **Vertex** | A corner. Several corners are **vertices**. |
| **Convex** | With no dents or hollows. A box and a pyramid are convex; an L shape and a doughnut are not. Every brush is convex, so an L shaped wall is two brushes. |
| **Displacement** | A face turned into bendy ground, for hills and rocks. Also called **terrain**. |
| **Boolean** | Blocks that cut or join each other, in a way you can still change. Doors and windows are made like this. |
| **Sweep**, **spin** | Many small blocks built along a line, such as a road, or around a point, such as an arch. |
| **Clip** (the tool) | Cuts a brush in two along a line. |
| **Clip** (the material) | An invisible wall. |

## Entities

| Word | What it means |
|---|---|
| **Class** | What kind of entity it is, such as `info_player_start` (where the player appears). |
| **Point entity** | An entity that sits at one spot, such as a light or a spawn point. |
| **Brush entity** | An entity made of brushes, such as a door or a zone. |
| **Trigger** | Another word for a zone. |
| **Prop** | A 3D model placed as decoration, such as a crate. |
| **Property**, **key** | One setting of an entity, such as its name or its color. |
| **Spawn** | Where a player appears. |
| **World** | All the plain brushes that belong to no entity. |
| **Output**, **input** | An output is what an entity tells another one when something happens to it, such as a button being pressed. An input is what an entity can be told to do, such as open. |

## Textures

| Word | What it means |
|---|---|
| **UV** | Where a texture sits on a face. U goes across and V goes down, like X and Y. |
| **Texel** | One pixel of a texture. |
| **Tiling** | A texture repeating across a big face. |
| **Decal** | A picture laid on top of a wall or a floor, such as an arrow or a sign. |
| **PBR** | A material made of several pictures, so it can also be shiny, rough or bumpy. |
| **Lightmap** | Light and shadow worked out ahead of time and stored with the map. |

## Working in the editor

| Word | What it means |
|---|---|
| **View** | One of the windows onto your map: 3D, Top, Front or Side. The last three are the **flat views**, or 2D views. |
| **Grid** | The lines in the flat views. Things you draw and move jump to them. |
| **Snap** | That jump. It keeps walls lined up. |
| **Axis** | A direction: X, Y or Z. Z is up. |
| **Origin** | The middle of the map, at 0, 0, 0. An entity's origin is the point it is placed by. |
| **Pivot** | The point something turns around. |
| **Inspector** | The panel on the right, with the settings of what you selected. |
| **Group** | Several things tied together so you can select and move them as one. |
| **Linked copy** | A copy that changes whenever you change the original. |
| **Mirror group** | A group that builds its own other half, as in a mirror. |
| **Layer** | A big part of a map, such as "decoration", that you can hide or lock in one go. |
| **Tag** | A label you put on things anywhere in the map, so you can hide or select them together. |
| **Cordon** | A box that hides everything outside it, so you can work on one part of a big map. |
| **Prefab** | A piece saved in its own file, so you can use it in many maps. |
| **Generator** | Something that builds brushes from settings, such as the Surf Ramp. Change a setting and it builds them again. |

## Getting it into a game

| Word | What it means |
|---|---|
| **Run** | Send the map to the game and start it. |
| **Compile** | Turn a map into the file a game plays. Counter-Strike: Source and Quake need this; SurfsUp does not. |
| **Bake** | Work out the light and shadows ahead of time. |
| **Leak** | A gap in the outside wall of a map. It breaks lighting in Source and Quake maps. |
| **Import**, **export** | Bring in a file from another program, or write one for it. |
| **Port** | A map brought over from another game. |
| **Plugin** | An add-on that teaches MapCraft something new, such as another file type. |
| **FGD** | The file that lists a game's entities. It comes with the SDK. |
