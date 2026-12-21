# Mirror groups

Many maps are the same on both sides: a surf ramp that arches over the middle, or a level for two teams.
With a mirror group you build one half, and MapCraft builds the other half for you.
Change your half, and the other follows right away.

## Make one

1. Build one half, up to the middle line.
2. Select it all.
3. Press `Ctrl+Shift+M` (**Tools > Organize > Make Mirror Group**).

The other half appears.
Now keep building on your own half as usual.

![A curved surf ramp made into a mirror group: its mirrored copy completes an arch in the 3D and Top views, with the mirror plane drawn between the halves](img/mirror-group.webp)

Clicking the mirrored half selects the piece it was copied from.

## Move the middle line

Select the mirror group and look at the inspector:

| Setting | Does |
|---|---|
| **Axis** | X mirrors left and right, Y front and back, Z up and down |
| **Plane at** | Where the middle line is |
| **Carry textures** | On, textures are mirrored too; off, they line up as on your half |

![The Mirror section of the inspector: Axis X, Y or Z, Plane at, Carry textures and Make real](img/mirror-settings.webp)

## Make the halves different

Do you want a door on one side only?
Select the mirror group and click **Make real** in the inspector.
The other half becomes ordinary blocks, and stops following.

> [!WARNING]
> Do not use **Ungroup** for this.
> It throws the mirrored half away.

## More detail

- The line starts at the edge of your half nearest to the middle of the map, or at 0 when your half crosses the middle.
- If you select one group, that group becomes the mirror group; otherwise your selection goes into a new group named Mirror.
- **Carry textures** starts the same as [texture lock](materials.md#texture-lock).
- You can mirror twice: build a quarter, mirror it, select the mirror group, mirror it again, and set the outer one's **Axis** to Y.
- Moving the group moves the line with it.
- A block that touches the line meets its copy with no gap.
  One that crosses the line adds only the part that is missing.
- Entities turn to face the way a reflection would.
  One that stands on the line is not doubled.
- Prefabs are turned, not flipped.
- **Check** looks at the mirrored half too, and shows its problems on your half.
- The saved map holds both halves, so games need not know about mirrors.
  For importer authors: [the .mcmap format](../mcmap-format.md#mirror-groups).
