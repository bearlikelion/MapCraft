# Keyboard shortcuts

This page lists every key and shows how to change them.
New here? [Hotkeys](hotkeys.md) has the few worth learning first.

## Find a key

- Press `F1` for a list of every key, with a search box.
- Menus and button hints show the key too, so you learn them as you go.

![The Keyboard Shortcuts window with its search box and the File shortcuts at the top](img/shortcuts-f1.webp)

## Search commands

You know what you want, but not where it is?
Press `F3` (**Edit > Search Commands**), type part of the name, such as `drop` or `hollow`, and press `Enter`.

- `Up` and `Down` move through the list, and `Escape` closes it.
- The first letters of the words work too: `dtf` finds Drop to Floor.
- Gray ones cannot run right now, usually because nothing is selected.
- Hover one to see which menu it lives in.

## Change a shortcut

1. Open **Edit > Preferences** (`Ctrl+Comma`).
2. Under **Shortcuts**, pick a **Preset**: MapCraft, Hammer, TrenchBroom or Blender.
3. To change a single key, open **Key bindings** and type the new one beside the command, such as `Ctrl+Shift+K`.
   Empty the field to give it no key.

![Preferences (1) with the Preset menu of its Shortcuts section open on MapCraft, Hammer, TrenchBroom and Blender (2), and Key bindings below (3)](img/shortcuts-preferences.webp)

- The round arrow beside a key puts the preset's key back.
- For two keys on one command, put a comma between them: `Ctrl+Shift+Z, Ctrl+Y`.
- A key MapCraft does not understand turns red.
- Your own keys stay when you switch presets.

> [!NOTE]
> Some keys mean something else in one place, and win there:
> - the UV editor's keys, with the mouse over a UV editor;
> - the Vertex tool's keys, in the Vertex and Edge tools;
> - `Delete`, which takes back the last point in the Clip tool.

## Show your keys on screen

Recording a video?
Pick a corner under **Show pressed keys** in **Edit > Preferences**, and MapCraft shows each shortcut you press.

- It shows the keys and the command, such as `Ctrl+Shift+D`, and fades after a second and a half.
- The last four stay in view, and pressing one again counts it, such as `x3`.
- What you type into text fields is not shown.

## All shortcuts

These are the MapCraft preset's keys.
The tables come from the editor itself, so they match the version this page was built from.

<!-- shortcuts:start -->

### File

| Action | Shortcut |
|---|---|
| New Map | `Ctrl+N` |
| Open | `Ctrl+O` |
| Save | `Ctrl+S` |
| Save As | `Ctrl+Shift+S` |
| Revert | *none* |
| Close Map | `Ctrl+W` |
| Next Map | `Ctrl+Tab` |
| Previous Map | `Ctrl+Shift+Tab` |
| Export glTF | *none* |
| Export Custom Asset Pack | *none* |
| Add Material | *none* |
| Add Model | *none* |
| Reload Assets | `F5` |
| Refresh Port | *none* |
| SDK Settings | `Ctrl+Shift+Comma` |
| Switch SDK | *none* |
| SDK Manager | *none* |
| Quit | `Ctrl+Q` |

### Edit

| Action | Shortcut |
|---|---|
| Search Commands | `F3` |
| Preferences | `Ctrl+Comma` |
| Open Data Folder | *none* |
| Undo | `Ctrl+Z` |
| Redo | `Ctrl+Shift+Z, Ctrl+Y` |
| Undo in Selection | `Ctrl+Alt+Z` |
| Redo in Selection | `Ctrl+Alt+Shift+Z, Ctrl+Alt+Y` |
| Delete | `Delete` |
| Duplicate | `Ctrl+D` |
| Duplicate Linked | `Alt+D` |
| Select All | `Ctrl+A` |
| Select None | `Ctrl+Shift+A` |
| Select Faces by Material | *none* |
| Select Brushes by Material | *none* |
| Select Groups | `Alt+1` |
| Select Objects | `Alt+2` |
| Select Solids | `Alt+3` |

### Tools

| Action | Shortcut |
|---|---|
| Select Tool | `Q` |
| Move Tool | `W` |
| Extrude Tool | `E` |
| Rotate Tool | `R` |
| Scale Tool | `T` |
| Block Tool | `B` |
| Entity Tool | `N` |
| Clip Tool | `C` |
| Vertex Tool | `V` |
| Edge Tool | `Shift+E` |
| Face Tool | `Shift+F` |
| Sculpt Tool | `D` |
| Path Tool | `P` |

### Tool options

| Action | Shortcut |
|---|---|
| Smart Edit | `Ctrl+Alt+E` |
| Only Changed Settings | *none* |
| Next Block Shape | `Alt+B` |
| Next Clip Side | `Ctrl+Enter` |
| Remove Last Clip Point | `Delete` |

### Brushes and organizing

| Action | Shortcut |
|---|---|
| Shader Editor | *none* |
| Shader Material: Graph | *none* |
| Shader Material: Script | *none* |
| Transform | `Ctrl+M` |
| Move to Pointer | `Shift+G` |
| Grab | `G` |
| Rotate with Pointer | *none* |
| Scale with Pointer | *none* |
| Duplicate and Grab | *none* |
| Place Pivot | `Shift+C` |
| Array | `Ctrl+Shift+D` |
| Randomize Transform | *none* |
| Replace Materials | *none* |
| Collision to Brushes | *none* |
| Roll 90° Clockwise | *none* |
| Roll 90° Counter-Clockwise | *none* |
| Pitch 90° Clockwise | *none* |
| Pitch 90° Counter-Clockwise | *none* |
| Yaw 90° Clockwise | *none* |
| Yaw 90° Counter-Clockwise | *none* |
| Check for Problems | `Alt+P` |
| New Layer | `Ctrl+Shift+N` |
| Rename Layer or Group | `F2` |
| Edit Linked Copy Here | *none* |
| Make Linked Copy Real | *none* |
| Carve | `Ctrl+Shift+C` |
| Subtract | `Ctrl+Shift+B` |
| Add | `Ctrl+Alt+B` |
| Release from Boolean | *none* |
| Apply Boolean | *none* |
| Hollow | `Ctrl+H` |
| Zone from Selection | *none* |
| Snap Selection to Grid | `Ctrl+B` |
| Snap Vertices to Integers | *none* |
| Extrude to Top Level | *none* |
| Group | `Ctrl+G` |
| Ungroup | `Ctrl+U` |
| Make Mirror Group | `Ctrl+Shift+M` |
| Make Mirror Real | *none* |
| Sweep Along Path | `Ctrl+Alt+S` |
| Spin | `Ctrl+Alt+N` |
| Array Along Path | `Ctrl+Alt+D` |
| Make Curve Real | *none* |
| Tie to Entity | `Ctrl+T` |
| Drop to Floor | `End` |
| Move to World | `Ctrl+Shift+W` |
| Center Origins | *none* |
| Rotate 90° Clockwise | `Ctrl+R` |
| Rotate 90° Counter-Clockwise | `Ctrl+Shift+R` |
| Flip X | `Ctrl+L` |
| Flip Y | `Ctrl+I` |
| Flip Z | `Ctrl+Alt+L` |
| Merge Brushes | `Ctrl+J` |
| Fix Z-Fighting | *none* |
| Apply Current Material | `Shift+T` |
| Clear Material | *none* |
| Place Decal | `Shift+P` |
| Texture Lock | `Shift+L` |

### Prefabs

| Action | Shortcut |
|---|---|
| Save Selection as Prefab | `Ctrl+Shift+P` |
| Insert Prefab | `Ctrl+Alt+P` |
| Make Prefab Local | `Ctrl+Shift+U` |
| Reload Prefabs | `Ctrl+Alt+R` |

### View

| Action | Shortcut |
|---|---|
| Maximize View | `Space` |
| Link 2D Zoom | `Shift+Z` |
| Next Render Mode | `Z` |
| Textured | `Ctrl+Alt+1` |
| Flat Shaded | `Ctrl+Alt+2` |
| Wireframe | `Ctrl+Alt+3` |
| Lit | `Ctrl+Alt+4` |
| Show Sky | *none* |
| Show Nodraw | *none* |
| Show Triggers in Lit | *none* |
| Show Grid in 3D | *none* |
| Heights in 2D Views | *none* |
| Color Brushes by Object | `Ctrl+Alt+C` |
| Show FPS | *none* |
| Color by Slope | `Ctrl+Alt+5` |
| Frame All | `Home` |
| Go to Origin | `Shift+Home` |
| One View Layout | `Shift+Space` |
| Two View Layout | *none* |
| Focus Selection | `F` |
| Find Entities | `Ctrl+F` |
| Snap to Grid | `Shift+W` |
| Snap to Corners | `Shift+Q` |
| Snap to Surfaces | `Shift+R` |
| Align to Surface | *none* |
| Pivot at Center | *none* |
| Pivot at Origin | *none* |
| Pivot Where Placed | *none* |
| Local Axes | `Shift+O` |
| Paste at Pointer | *none* |
| Lock Selected | `Ctrl+Alt+K` |
| Unlock All | `Ctrl+Alt+Shift+K` |
| Hide Selected | `H` |
| Isolate Selected | `I` |
| Show All | `U` |
| Smaller Grid | `[` |
| Larger Grid | `]` |

### Panels

| Action | Shortcut |
|---|---|
| Scene Panel | `Ctrl+1` |
| Search Scene | `Ctrl+Shift+F` |
| Tags Panel | `Ctrl+2` |
| Maps Panel | `Ctrl+9` |
| Materials Panel | `Ctrl+3` |
| Entities Panel | `Ctrl+4` |
| Models Panel | `Ctrl+6` |
| Shaders Panel | `Ctrl+7` |
| History Panel | `Ctrl+8` |
| Output Panel | `Ctrl+5` |
| Logic Graph | *none* |

### Run

| Action | Shortcut |
|---|---|
| Bake Lighting | *none* |
| Automatic Light Bake | *none* |
| Run Last Profile | `F9` |
| Cancel Run | `Shift+F9` |
| Load Leak Trail | *none* |
| Unload Leak Trail | *none* |
| Next Leak Point | `Period` |
| Previous Leak Point | `Comma` |

### Help

| Action | Shortcut |
|---|---|
| Keyboard Shortcuts | `F1` |
| About MapCraft | *none* |
| Check for Updates | *none* |
| Changelog | *none* |

### UV editor

| Action | Shortcut |
|---|---|
| UV Grab | `G` |
| UV Rotate | `R` |
| UV Scale | `S` |
| Fit UV View | `F` |
| Unwrap | `U` |
| Project from View | *none* |
| Cube Projection | *none* |
| Reset UVs | *none* |

### Vertex tool

| Action | Shortcut |
|---|---|
| Vertex Select Mode | `1` |
| Edge Select Mode | `2` |
| Face Select Mode | `3` |
| Merge Vertices | `M` |
| Merge Vertices by Distance | `Alt+M` |
| Bevel Edges | `Ctrl+B` |
| Delete Vertices or Dissolve Faces | `Delete` |
| Set Origin to Selected Corners | *none* |
| Select Edge Loop | *none* |

### Other

| Action | Shortcut |
|---|---|
| Inspect Material | *none* |
| Revert Material | *none* |
| Sculpt: Raise | `1` |
| Sculpt: Lower | `2` |
| Sculpt: Smooth | `3` |
| Sculpt: Flatten | `4` |
| Sculpt: Noise | `5` |
| Sculpt: Paint | `6` |
| Sculpt: Blur | `7` |
| Select Face Loop | *none* |
| Add Shader | *none* |
| Remove Shader | *none* |
| Select Brushes With Same Shader | *none* |
| Water Shader | *none* |
| Lava Shader | *none* |
| Flowing Texture Shader | *none* |
| Frosted Glass Shader | *none* |
| Crystal Shader | *none* |
| Portal Shader | *none* |
| Force Field Shader | *none* |
| Hologram Shader | *none* |
| Heat Haze Shader | *none* |
| Grid Shader | *none* |
| Arrows Shader | *none* |
| Merge Faces | *none* |
| Blend Current Material | *none* |
| Remove Blend Material | *none* |
| Fill Blend | *none* |
| Invert Blend | *none* |
| Clear Blend | *none* |

### Mouse and fixed keys

These cannot be rebound.

| Action | Keys |
|---|---|
| Copy, or copy the active face in the Face tool | `Ctrl+C` |
| Cut | `Ctrl+X` |
| Paste, or paste a face on the picked faces in the Face tool | `Ctrl+V` |
| Paste where it was copied, in this map or another tab's | `Ctrl+Shift+V` |
| Keep a grab, turn or scale to an axis, or with Shift to the other two | `X, Y, Z` |
| Move, turn or scale by an exact amount | `Type a number during a grab` |
| Apply a grab, turn or scale | `Click, Enter` |
| Cancel a grab, turn or scale | `Escape, Right Click` |
| Cancel the current drag or tool step, leave the tool, then deselect | `Escape` |
| Apply the clip | `Enter` |
| Extrude a face | `Shift+Drag` |
| Slide a face, keeping its shape | `Alt+Shift+Drag` |
| Extrude into a new brush | `Ctrl+Shift+Drag` |
| Extrude a new brush along a face's normal | `Ctrl+Alt+Shift+Drag` |
| Pick a face's material, unless a face is picked in the Face tool | `Alt+Click` |
| Transfer the active face's material and alignment as it is, in the Face tool | `Alt+Click, Alt+Drag, Alt+Double-click` |
| Transfer the active face's material and alignment wrapped around corners, in the Face tool | `Alt+Shift+Click, Alt+Shift+Drag, Alt+Shift+Double-click` |
| Transfer only the active face's material, in the Face tool | `Ctrl+Alt+Click, Ctrl+Alt+Drag, Ctrl+Alt+Double-click` |
| Apply or wrap the picked material | `Alt+Right Click, Alt+Shift+Right Click` |
| Fly the 3D camera | `Right Drag + WASD` |
| Change the fly speed | `Right Drag + Scroll` |
| Lock a UV grab or scale to U or V | `X, Y` |
| Snap a UV grab, rotate or scale | `Ctrl` |
| Apply a UV grab, rotate or scale | `Click, Enter` |
| Cancel a UV grab, rotate or scale | `Escape, Right Click` |
| Move the picked faces' UVs | `Drag a picked face in a UV editor` |
| Scale UVs; Shift keeps a corner's aspect | `Drag a square handle in a UV editor` |
| Rotate UVs | `Drag the round handle in a UV editor` |
| Nudge the picked faces' UVs one grid step, or one texel with Shift | `Arrow keys over a UV editor` |
| Change a bevel's segments while sizing it | `Scroll` |
| Apply a bevel being sized | `Click, Enter` |
| Cancel a bevel being sized | `Escape, Right Click` |
| Move a 3D vertex handle or block height up and down | `Shift+Drag, Alt+Drag` |
| Move the selection up and down in the 3D view | `Alt+Drag` |
| Add a third clip point that tilts the cut | `Click in another view` |
| Clip along a face | `Double-click the face in the 3D view` |
| Move a clip point | `Drag the point` |
| Move a brush entity's origin | `Drag its handle in a 2D view` |
| Nudge the selection one grid step, or the picked handles in the Vertex tool | `Arrow keys` |
| Nudge the selection along the ground or up and down, whichever the 3D view's arrows do not | `Alt+Up, Alt+Down` |
| Nudge the selection one unit | `Shift+Arrow keys` |
| Nudge a copy of the selection, leaving the original | `Ctrl+Arrow keys` |
| Move a copy of the selection, leaving the original | `Ctrl+Drag` |
| Pick a face from the Select or Move tool | `Shift+Click in the 3D view` |
| Select the loop of edges through an edge in the Edge tool | `Double-click the edge` |
| Select the loop of faces through a face in the Face tool, across its edge nearest the pointer | `Double-click the face` |
| Orbit the 3D camera around the point under the pointer | `Alt+Right Drag` |

### Presets

These actions change when you pick a preset; everything else keeps the keys above.

| Action | Hammer | TrenchBroom | Blender |
|---|---|---|---|
| Select Tool | `Shift+S` | `Q` | `Q` |
| Block Tool | `Shift+B` | `B` | `B` |
| Entity Tool | `Shift+E` | *none* | `N` |
| Clip Tool | `Shift+X` | `C` | `C` |
| Vertex Tool | `Shift+V` | `V` | `Tab, V` |
| Edge Tool | `Alt+E` | `Shift+E` | `Shift+E` |
| Face Tool | `Shift+A` | `Shift+F` | `Shift+F` |
| Carve | `Ctrl+Shift+C` | `Ctrl+K` | `Ctrl+Shift+C` |
| Hollow | `Ctrl+H` | `Ctrl+Shift+K` | `Ctrl+H` |
| Ungroup | `Ctrl+U` | `Ctrl+Shift+G` | `Ctrl+U` |
| Flip Y | `Ctrl+I` | *none* | `Ctrl+I` |
| Tie to Entity | `Ctrl+T` | *none* | `Ctrl+T` |
| Isolate Selected | `I` | `Ctrl+I` | `Slash, I` |
| Hide Selected | `H` | `Ctrl+Alt+I` | `H` |
| Show All | `U` | `Ctrl+Shift+I` | `Alt+H, U` |
| Smaller Grid | `[` | `Minus` | `[` |
| Larger Grid | `]` | `Plus` | `]` |
| Roll 90° Clockwise | *none* | `Alt+Up` | *none* |
| Roll 90° Counter-Clockwise | *none* | `Alt+Down` | *none* |
| Pitch 90° Clockwise | *none* | `Alt+PageUp` | *none* |
| Pitch 90° Counter-Clockwise | *none* | `Alt+PageDown` | *none* |
| Yaw 90° Clockwise | *none* | `Alt+Left` | *none* |
| Yaw 90° Counter-Clockwise | *none* | `Alt+Right` | *none* |
| Rotate with Pointer | *none* | *none* | `R` |
| Scale with Pointer | *none* | *none* | `S` |
| Duplicate and Grab | *none* | *none* | `Shift+D` |
| Rotate Tool | `R` | `R` | *none* |
| Delete | `Delete` | `Delete` | `Delete, X` |
| Delete Vertices or Dissolve Faces | `Delete` | `Delete` | `Delete, X` |
| Remove Last Clip Point | `Delete` | `Delete` | `Delete, X` |
| Select All | `Ctrl+A` | `Ctrl+A` | `A, Ctrl+A` |
| Select None | `Ctrl+Shift+A` | `Ctrl+Shift+A` | `Alt+A, Ctrl+Shift+A` |

<!-- shortcuts:end -->
