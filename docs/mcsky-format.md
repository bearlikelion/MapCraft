# The .mcsky sky format

A `.mcsky` file holds what the sky faces of a compiled map hide, read from a Source BSP when MapCraft imports it (`plugins/source-bsp`).
Source never draws a sky face: it shows the sky there, and leaves out the parts of the map its visibility data says cannot be seen from where the player stands.
A game that draws the whole map needs the same facts, or other parts of the map show through the sky.
A port keeps the file in its asset folder as `sky.mcsky`, and it goes into the map's `.mcpck` package under that name.

All numbers are little endian.
Points, normals and distances are in map space: inches, Z up.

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
A face without a row always does: nothing open lies right behind its brush.
A face with one hides nothing from a view whose cluster sees past it (see below).
A view whose cluster sees the face's displacement is hidden only what lies past the reach, since Source draws a displacement whole once any leaf it touches is seen.

## Visibility picture

| Bytes | Type | Field |
|---|---|---|
| 4 | u32 | Width: the map's cluster count divided by 8, rounded up; at most 16384 |
| 4 | u32 | Row count, at most 16384 |
| 2 x width x rows | bytes | Pixels row by row, two bytes each |

Bit `c % 8` of a row's pixel `c / 8` stands for a view in cluster `c`.
In the pixel's first byte it is set when that cluster sees the cluster behind the row's faces.
In the second byte it is set when that cluster sees a leaf the faces' deepest displacement touches.
Faces behind which the same cluster and displacement lie share a row.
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

A child below zero is leaf `-(child + 1)`.
Walking down from the head node, by which side of each plane a point is on, ends at the point's leaf, and so finds the cluster a camera is in.
A point on a plane counts as in front of it.
A map compiled without visibility has no nodes and no leaves.
A version 1 file ends with the last leaf.

## Cluster visibility (version 2)

| Bytes | Type | Field |
|---|---|---|
| 4 | u32 | Cluster count, at most 16384; 0 without vis |
| count x ceil(count / 8) | bytes | Each cluster's PVS, row by row: bit `c % 8` of byte `c / 8` is set when the row's cluster sees cluster `c` |

The file ends with the last row.
With these rows a sky face hides exactly what Source leaves undrawn behind it: whatever lies in a cluster the view's cluster does not see.
The depth, reach and visibility picture still decide for a point in solid, and for a version 1 file.
