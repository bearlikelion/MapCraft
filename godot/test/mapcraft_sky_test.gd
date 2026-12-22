class_name MapCraftSkyTest
extends SceneTree

const MAP: String = "res://course.mcmap"
const DIR: String = "user://sky_test/"
const UNITS_PER_METER: float = 39.37
const DEPTH: float = 16.0
const REACH: float = 48.0
const SKY_SCALE: float = 8.0
const CAMERA_ORIGIN: Vector3 = Vector3(64.0, 128.0, -32.0)

var _failures: PackedStringArray = PackedStringArray()


func _initialize() -> void:
	DirAccess.make_dir_recursive_absolute(ProjectSettings.globalize_path(DIR))
	var map: PackedByteArray = _map()
	_save(DIR + "sky.mcpck", _pack(5, [["map.mcmap", map], ["sky.mcsky", _sky()]]))
	var scene: PackedScene = load(DIR + "sky.mcpck") as PackedScene
	var level: Node3D = scene.instantiate() as Node3D if scene != null else null
	_expect(level != null, "a version 5 pack with a sky loads")
	if level != null:
		_check_windows(level)
		_check_skybox(level)
		var window: ShaderMaterial = (level.get_node("SkyView") as MapCraftSkyView).sky_window_material
		_expect(window.get_shader_parameter("has_sky_pvs") != true, \
				"a version 1 sky keeps the depth rule")
		root.add_child(level)
		await process_frame
		await process_frame
		_check_view(level)
		level.queue_free()

	_save(DIR + "pvs.mcpck", _pack(5, [["map.mcmap", map], ["sky.mcsky", _sky(2)]]))
	scene = load(DIR + "pvs.mcpck") as PackedScene
	level = scene.instantiate() as Node3D if scene != null else null
	_expect(level != null and level.get_node_or_null("SkyView") != null, "a version 2 sky loads")
	if level != null:
		_check_pvs(level)
		level.free()

	_save(DIR + "short.mcpck", _pack(5, [["map.mcmap", map], ["sky.mcsky", _sky(2).slice(0, -1)]]))
	scene = load(DIR + "short.mcpck") as PackedScene
	level = scene.instantiate() as Node3D if scene != null else null
	_expect(level != null and level.get_node_or_null("SkyView") == null, \
			"a version 2 sky with its PVS cut short is left out")
	if level != null:
		level.free()

	_save(DIR + "old.mcpck", _pack(4, [["map.mcmap", map], ["sky.mcsky", _sky()]]))
	_expect(load(DIR + "old.mcpck") == null, "a version 4 pack cannot carry a sky")

	_save(DIR + "cut.mcpck", _pack(5, [["map.mcmap", map], ["sky.mcsky", _sky().slice(0, 40)]]))
	scene = load(DIR + "cut.mcpck") as PackedScene
	level = scene.instantiate() as Node3D if scene != null else null
	_expect(level != null and level.get_node_or_null("SkyView") == null, \
			"a damaged sky is left out and the map still builds")
	if level != null:
		level.free()

	for file: String in DirAccess.get_files_at(DIR):
		DirAccess.remove_absolute(ProjectSettings.globalize_path(DIR + file))
	for failure: String in _failures:
		printerr("FAIL: ", failure)
	print("mapcraft sky test: %d failures" % _failures.size())
	quit(1 if _failures.size() > 0 else 0)


func _check_windows(level: Node3D) -> void:
	var view: MapCraftSkyView = level.get_node_or_null("SkyView") as MapCraftSkyView
	_expect(view != null, "a map with a sky gets a MapCraftSkyView")
	if view == null:
		return
	var window: MeshInstance3D = view.get_node_or_null("SkyWindow") as MeshInstance3D
	var flat: MeshInstance3D = view.get_node_or_null("SkyWindow2D") as MeshInstance3D
	_expect(window != null and flat != null, "3D and 2D sky faces get a mesh each")
	if window == null or flat == null:
		return
	var arrays: Array = window.mesh.surface_get_arrays(0)
	var points: PackedVector3Array = arrays[Mesh.ARRAY_VERTEX]
	var hidden: PackedVector2Array = arrays[Mesh.ARRAY_TEX_UV2]
	var reaches: PackedFloat32Array = arrays[Mesh.ARRAY_CUSTOM0]
	var normals: PackedVector3Array = arrays[Mesh.ARRAY_NORMAL]
	_expect(points.size() == 4 and (arrays[Mesh.ARRAY_INDEX] as PackedInt32Array).size() == 6, \
			"a four corner face is two triangles")
	_expect(is_equal_approx(hidden[0].x, DEPTH / UNITS_PER_METER) and hidden[0].y == 0.0, \
			"UV2 carries the depth a face hides, in meters, and its vis row")
	_expect(is_equal_approx(reaches[0], REACH / UNITS_PER_METER), "CUSTOM0 carries the reach")
	# Godot stores mesh normals compressed, so they come back a little off.
	_expect(normals[0].dot(Vector3.DOWN) > 0.999, "normals turn to Godot's axes")
	var corner: Vector3 = points[0] + window.position
	_expect(corner.is_equal_approx(Vector3(0.0, 256.0, 0.0) / UNITS_PER_METER), \
			"corners turn to Godot's axes and meters")
	_expect(window.cast_shadow == GeometryInstance3D.SHADOW_CASTING_SETTING_OFF \
			and window.gi_mode == GeometryInstance3D.GI_MODE_DISABLED, "the sun shines through sky faces")
	var material: ShaderMaterial = window.mesh.surface_get_material(0) as ShaderMaterial
	_expect(material != null and material == view.sky_window_material \
			and material.render_priority == Material.RENDER_PRIORITY_MIN, \
			"sky faces draw first among transparents")
	var modes: String = material.shader.code.get_slice("render_mode", 1).get_slice(";", 0) \
			if material != null else ""
	_expect(modes.contains("depth_draw_always") and not modes.contains("depth_test_disabled"), \
			"sky faces write the depth that hides see-through surfaces behind them")
	_expect(flat.mesh.surface_get_material(0) == view.sky_2d_material \
			and view.sky_2d_material != view.sky_window_material, "2D sky faces get their own material")
	var vis: Texture2D = material.get_shader_parameter("sky_vis") as Texture2D
	_expect(vis != null and vis.get_image().get_format() == Image.FORMAT_RG8 \
			and vis.get_image().get_data() == PackedByteArray([1, 0]) \
			and material.get_shader_parameter("has_sky_vis") == true, "the vis picture reaches the shader")
	_expect(view.view_cluster(Vector3.UP) == 0 and view.view_cluster(Vector3.DOWN) == -1, \
			"the vis tree finds a point's cluster")


func _check_pvs(level: Node3D) -> void:
	var view: MapCraftSkyView = level.get_node("SkyView") as MapCraftSkyView
	for material: ShaderMaterial in [view.sky_window_material, view.sky_2d_material]:
		var tree: Texture2D = material.get_shader_parameter("vis_tree") as Texture2D
		var leaves: Texture2D = material.get_shader_parameter("vis_leaves") as Texture2D
		var pvs: Texture2D = material.get_shader_parameter("sky_pvs") as Texture2D
		_expect(material.get_shader_parameter("has_sky_pvs") == true and tree != null \
				and leaves != null and pvs != null, "the tree and PVS reach both sky materials")
		if tree == null or leaves == null or pvs == null:
			continue
		var image: Image = tree.get_image()
		_expect(image.get_pixel(0, 0).g > 0.999 and is_equal_approx(image.get_pixel(0, 1).g, -2.0), \
				"a node's plane in Godot axes sits over its children")
		_expect(is_equal_approx(leaves.get_image().get_pixel(0, 0).r, 0.0) \
				and is_equal_approx(leaves.get_image().get_pixel(1, 0).r, -1.0), "leaves keep their clusters")
		_expect(pvs.get_image().get_data() == PackedByteArray([1]), "the PVS rows reach the shader")


func _check_skybox(level: Node3D) -> void:
	var skybox: Node3D = level.get_node_or_null("Skybox3D") as Node3D
	_expect(skybox != null, "the group holding the sky_camera is built")
	if skybox == null:
		return
	var origin: Vector3 = Vector3(CAMERA_ORIGIN.x, CAMERA_ORIGIN.z, -CAMERA_ORIGIN.y) / UNITS_PER_METER
	_expect(skybox.transform.is_equal_approx( \
			Transform3D(Basis.IDENTITY.scaled(Vector3.ONE * SKY_SCALE), -origin * SKY_SCALE)), \
			"the 3D skybox is scaled about its camera")
	_expect(skybox.find_children("*", "CollisionShape3D", true, false).is_empty(), \
			"nothing collides with the 3D skybox")
	_expect(not skybox.find_children("*", "MeshInstance3D", true, false).is_empty(), \
			"the 3D skybox keeps its faces")


func _check_view(level: Node3D) -> void:
	var view: MapCraftSkyView = level.get_node_or_null("SkyView") as MapCraftSkyView
	var viewport: SubViewport = view.get_node_or_null("SkyboxViewport") as SubViewport \
			if view != null else null
	_expect(viewport != null and viewport.own_world_3d and viewport.use_hdr_2d, \
			"the 3D skybox renders in a world of its own")
	if viewport == null:
		return
	_expect(viewport.get_node_or_null("Skybox3D") != null \
			and level.get_node_or_null("Skybox3D") == null, "the 3D skybox leaves the map's world")
	var camera: Camera3D = viewport.get_node_or_null("SkyboxCamera") as Camera3D
	var environment: Environment = camera.environment if camera != null else null
	_expect(environment != null and environment.tonemap_mode == Environment.TONE_MAPPER_LINEAR \
			and environment.fog_enabled and environment.fog_mode == Environment.FOG_MODE_DEPTH, \
			"the skybox camera gets a linear copy of the environment with the sky_camera's fog")
	_expect(viewport.find_children("*", "DirectionalLight3D", false, false).size() == 1, \
			"the sun shines in the skybox too")
	_expect(view.sky_window_material.get_shader_parameter("has_skybox_view") == true, \
			"3D sky faces show the skybox render")


func _map() -> PackedByteArray:
	var doc: Dictionary = JSON.parse_string(FileAccess.get_file_as_string(MAP))
	var world: Array = doc["map"]["root"]["children"]
	var brush: Dictionary = {}
	for node: Dictionary in world:
		if node["type"] == "brush":
			brush = node.duplicate(true)
			break
	brush["id"] = 993
	world.append({"id": 990, "type": "entity", "classname": "light_environment", "properties": []})
	world.append({"id": 991, "type": "group", "name": "Skybox3D", "children": [
		{"id": 992, "type": "entity", "classname": "sky_camera", "properties": [
			["origin", "%d %d %d" % [CAMERA_ORIGIN.x, CAMERA_ORIGIN.y, CAMERA_ORIGIN.z]],
			["scale", str(SKY_SCALE)],
			["fogenable", "1"],
		]},
		brush,
	]})
	return JSON.stringify(doc).to_utf8_buffer()


# One 3D and one 2D sky face on a ceiling, a single vis cluster, and a tree split at height zero.
func _sky(version: int = 1, row: int = 0) -> PackedByteArray:
	var out: StreamPeerBuffer = StreamPeerBuffer.new()
	out.put_data("MCSK".to_ascii_buffer())
	out.put_u32(version)
	out.put_u32(2)
	for kind: int in [1, 2]:
		out.put_u32(kind)
		out.put_float(DEPTH)
		out.put_float(REACH)
		out.put_32(row)
		out.put_u32(4)
		var east: float = 128.0 * (kind - 1)
		for corner: Vector2 in [Vector2(0, 0), Vector2(64, 0), Vector2(64, 64), Vector2(0, 64)]:
			for value: float in [corner.x + east, corner.y, 256.0, 0.0, 0.0, -1.0]:
				out.put_float(value)
	out.put_u32(1)
	out.put_u32(1)
	out.put_data(PackedByteArray([1, 0]))
	out.put_32(0)
	out.put_u32(1)
	for value: float in [0.0, 0.0, 1.0, 0.0]:
		out.put_float(value)
	out.put_32(-1)
	out.put_32(-2)
	out.put_u32(2)
	out.put_32(0)
	out.put_32(-1)
	if version == 2:
		out.put_u32(1)
		out.put_data(PackedByteArray([1]))
	return out.data_array


func _pack(version: int, entries: Array) -> PackedByteArray:
	var offset: int = 12
	for entry: Array in entries:
		offset += 18 + (entry[0] as String).length()
	var out: StreamPeerBuffer = StreamPeerBuffer.new()
	out.put_data("MCPK".to_ascii_buffer())
	out.put_u32(version)
	out.put_u32(entries.size())
	for entry: Array in entries:
		var data: PackedByteArray = entry[1]
		out.put_u16((entry[0] as String).length())
		out.put_data((entry[0] as String).to_ascii_buffer())
		out.put_u64(offset)
		out.put_u64(data.size())
		offset += data.size()
	for entry: Array in entries:
		out.put_data(entry[1])
	return out.data_array


func _save(path: String, bytes: PackedByteArray) -> void:
	var file: FileAccess = FileAccess.open(path, FileAccess.WRITE)
	file.store_buffer(bytes)
	file.close()


func _expect(condition: bool, what: String) -> void:
	if not condition:
		_failures.append(what)
