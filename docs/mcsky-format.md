# The .mcsky sky format

A `.mcsky` file says what the sky faces of a compiled Source map hide.
MapCraft makes one when it imports a `.bsp` (`plugins/source-bsp`), keeps it in the port's asset folder as `sky.mcsky`, and packs it into the map's `.mcpck` under that name.

## Why it exists

Source never draws a sky face.
It shows the sky there, and leaves out the parts of the map its visibility data says cannot be seen from where the player stands.

A game that draws the whole map needs the same facts, or other parts of the map show through the sky.

## What the file holds

In this order:

1. [Header](#header): the version and the face count.
2. [Faces](#faces): each sky face, and how far behind it things are hidden.
3. [Visibility picture](#visibility-picture): from where each face hides nothing.
4. [Cluster tree](#cluster-tree): finds which part of the map a camera is in.
5. [Cluster visibility](#cluster-visibility-version-2): which parts see each other.

All numbers are little endian.
Points, normals and distances are in map space: inches, Z up.

A **cluster** is a part of the map that Source's visibility data treats as one place.

## Header

| Bytes | Type | Field |
|---|---|---|
| 4 | `MCSK` | Magic |
| 4 | u32 | Version, currently 2; readers take 1 and 2 and refuse any other |
| 4 | u32 | Face count |

## Faces

One record per sky face of the world, leaving out those inside the 3D skybox:

| Bytes | Type | Field |
|---|---|---|
| 4 | u32 | Kind: 1 shows the 3D skybox, 2 (`tools/toolsskybox2d`) only the sky pictures |
| 4 | f32 | Depth: how far behind the face its sky brush ends, or -1 when the face hides nothing |
| 4 | f32 | Reach: how far behind the face its deepest displacement lies, or 0 without one |
| 4 | i32 | The face's row of the visibility picture, or -1 without one |
| 4 | u32 | Corner count, 3 to 32767 |
| 24 per corner | 6 f32 | The corner's point, then its normal; corners run clockwise seen from the front |

A face shows the sky and hides whatever lies farther behind it than its depth.

- **Without a row**, it always does: nothing open lies right behind its brush.
- **With a row**, it hides nothing from a view whose cluster sees past it.
- **With a displacement** behind it, and a view whose cluster sees that displacement, it hides only what lies past the reach.
  Source draws a displacement whole once any leaf it touches is seen.

## Visibility picture

| Bytes | Type | Field |
|---|---|---|
| 4 | u32 | Width: the map's cluster count divided by 8, rounded up; at most 16384 |
| 4 | u32 | Row count, at most 16384 |
| 2 x width x rows | bytes | Pixels row by row, two bytes each |

Bit `c % 8` of a row's pixel `c / 8` stands for a view in cluster `c`.

| Byte of the pixel | The bit is set when that cluster sees |
|---|---|
| First | The cluster behind the row's faces |
| Second | A leaf the faces' deepest displacement touches |

Faces with the same cluster and displacement behind them share a row.

A map compiled without visibility has a width and row count of 0.
Source draws all of such a map, so a face with open space behind its brush has a depth of -1.

## Cluster tree

| Bytes | Type | Field |
|---|---|---|
| 4 | i32 | Head node |
| 4 | u32 | Node count |
| 24 per node | 4 f32, 2 i32 | The node's plane (normal, then distance) and its children, the one in front of the plane first |
| 4 | u32 | Leaf count |
| 4 per leaf | i32 | The leaf's cluster, -1 in solid |

To find the cluster a camera is in:

1. Start at the head node.
2. Go to the front child when the point is in front of the plane or on it, else to the other.
3. Stop at a child below zero: it is leaf `-(child + 1)`.

A map compiled without visibility has no nodes and no leaves.
A version 1 file ends with the last leaf.

## Cluster visibility (version 2)

| Bytes | Type | Field |
|---|---|---|
| 4 | u32 | Cluster count, at most 16384; 0 without visibility data |
| count x ceil(count / 8) | bytes | One row per cluster: bit `c % 8` of byte `c / 8` is set when it sees cluster `c` |

These rows are Source's PVS (its list of what each cluster can see), and the file ends with the last one.

With them a sky face hides exactly what Source leaves undrawn behind it: whatever lies in a cluster the view's cluster does not see.
The depth, reach and visibility picture still decide for a point in solid, and for a version 1 file.
