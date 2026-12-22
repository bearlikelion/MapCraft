class_name MapCraftSkyPixelsTest
extends MapCraftSkyTest

const VIEW_SIZE: Vector2i = Vector2i(320, 320)
const CAMERA: Vector3 = Vector3(32.0, 32.0, 200.0)
const IN_FRONT: float = 230.0
const BEHIND: float = 300.0
const TILE: float = 18.0
const TOLERANCE: float = 0.02
const BLEND_SHADER: String = "shader_type spatial;\nrender_mode unshaded;\n" \
		+ "void fragment() { ALBEDO = vec3(1.0, 0.0, 1.0); ALPHA = 0.6; }"


# Every kind of surface behind a sky face must leave no trace, so this needs a real renderer.
func _initialize() -> void:
	if RenderingServer.get_rendering_device() == null:
		print("mapcraft sky pixels test: skipped, no rendering device")
		quit()
		return
	DirAccess.make_dir_recursive_absolute(ProjectSettings.globalize_path(DIR))
	_save(DIR + "pixels.mcpck", _pack(5, [["map.mcmap", _map()], ["sky.mcsky", _sky(1, -1)]]))
	var scene: PackedScene = load(DIR + "pixels.mcpck") as PackedScene
	_expect(scene != null, "the sky map loads")
	if scene != null:
		await _check_pixels(scene.instantiate() as Node3D)
	DirAccess.remove_absolute(ProjectSettings.globalize_path(DIR + "pixels.mcpck"))
	for failure: String in _failures:
		printerr("FAIL: ", failure)
	print("mapcraft sky pixels test: %d failures" % _failures.size())
	quit(1 if _failures.size() > 0 else 0)


func _check_pixels(level: Node3D) -> void:
	var viewport: SubViewport = SubViewport.new()
	viewport.size = VIEW_SIZE
	viewport.own_world_3d = true
	viewport.render_target_update_mode = SubViewport.UPDATE_ALWAYS
	root.add_child(viewport)
	viewport.add_child(level)
	# The course's ceiling lies between the camera and the sky face.
	(level.get_node("WorldMesh") as MeshInstance3D).visible = false
	var camera: Camera3D = Camera3D.new()
	viewport.add_child(camera)
	camera.look_at_from_position(_to_godot(CAMERA), _to_godot(CAMERA) + Vector3.UP, Vector3.FORWARD)
	camera.fov = 50.0
	camera.make_current()

	var materials: Dictionary[String, Material] = _materials()
	var kinds: Array[String] = materials.keys()
	var behind: Node3D = Node3D.new()
	viewport.add_child(behind)
	for i: int in kinds.size():
		behind.add_child(_tile(materials[kinds[i]], _spot(i, BEHIND)))
	var in_front: MeshInstance3D = _tile(materials["alpha"], _spot(4, IN_FRONT))
	viewport.add_child(in_front)
	var window: MeshInstance3D = level.get_node("SkyView/SkyWindow") as MeshInstance3D

	in_front.visible = false
	var hidden: Image = await _shot(viewport)
	window.visible = false
	var open: Image = await _shot(viewport)
	behind.visible = false
	var background: Image = await _shot(viewport)
	window.visible = true
	var sky: Image = await _shot(viewport)
	in_front.visible = true
	var covered: Image = await _shot(viewport)
	for i: int in kinds.size():
		var pixel: Vector2i = Vector2i(camera.unproject_position(_to_godot(_spot(i, BEHIND))))
		_expect(_differ(open, background, pixel), kinds[i] + " shows without the sky face")
		_expect(not _differ(hidden, sky, pixel), "a sky face hides " + kinds[i] + " behind it")
	var front_pixel: Vector2i = Vector2i(camera.unproject_position(in_front.position))
	_expect(_differ(covered, sky, front_pixel), "a see-through surface in front of a sky face shows")
	viewport.queue_free()


func _materials() -> Dictionary[String, Material]:
	var out: Dictionary[String, Material] = {}
	var transparencies: Dictionary[String, BaseMaterial3D.Transparency] = {
		"opaque": BaseMaterial3D.TRANSPARENCY_DISABLED,
		"alpha": BaseMaterial3D.TRANSPARENCY_ALPHA,
		"alpha scissor": BaseMaterial3D.TRANSPARENCY_ALPHA_SCISSOR,
		"antialiased alpha scissor": BaseMaterial3D.TRANSPARENCY_ALPHA_SCISSOR,
		"alpha hash": BaseMaterial3D.TRANSPARENCY_ALPHA_HASH,
		"alpha depth pre-pass": BaseMaterial3D.TRANSPARENCY_ALPHA_DEPTH_PRE_PASS,
		"additive": BaseMaterial3D.TRANSPARENCY_ALPHA,
		"decal": BaseMaterial3D.TRANSPARENCY_ALPHA,
	}
	for kind: String in transparencies:
		var material: StandardMaterial3D = StandardMaterial3D.new()
		material.shading_mode = BaseMaterial3D.SHADING_MODE_UNSHADED
		material.cull_mode = BaseMaterial3D.CULL_DISABLED
		material.transparency = transparencies[kind]
		material.albedo_color = Color(1.0, 0.0, 1.0, 0.9)
		out[kind] = material
	(out["antialiased alpha scissor"] as StandardMaterial3D).alpha_antialiasing_mode = \
			BaseMaterial3D.ALPHA_ANTIALIASING_ALPHA_TO_COVERAGE
	(out["additive"] as StandardMaterial3D).blend_mode = BaseMaterial3D.BLEND_MODE_ADD
	out["decal"].render_priority = 1
	var shaded: ShaderMaterial = ShaderMaterial.new()
	shaded.shader = Shader.new()
	shaded.shader.code = BLEND_SHADER
	out["blending shader"] = shaded
	return out


# The middle of tile i of a three by three grid over the camera, in map space.
func _spot(i: int, height: float) -> Vector3:
	var step: float = TILE * 1.2 * (height - CAMERA.z) / (BEHIND - CAMERA.z)
	return Vector3(CAMERA.x + (i % 3 - 1) * step, CAMERA.y + (floori(i / 3.0) - 1) * step, height)


func _tile(material: Material, spot: Vector3) -> MeshInstance3D:
	var mesh: PlaneMesh = PlaneMesh.new()
	mesh.size = Vector2.ONE * TILE * (spot.z - CAMERA.z) / (BEHIND - CAMERA.z) / UNITS_PER_METER
	mesh.flip_faces = true
	mesh.material = material
	var tile: MeshInstance3D = MeshInstance3D.new()
	tile.mesh = mesh
	tile.position = _to_godot(spot)
	return tile


func _to_godot(point: Vector3) -> Vector3:
	return Vector3(point.x, point.z, -point.y) / UNITS_PER_METER


func _shot(viewport: SubViewport) -> Image:
	for frame: int in 3:
		await process_frame
	await RenderingServer.frame_post_draw
	return viewport.get_texture().get_image()


func _differ(one: Image, other: Image, pixel: Vector2i) -> bool:
	var a: Color = one.get_pixelv(pixel)
	var b: Color = other.get_pixelv(pixel)
	return maxf(absf(a.r - b.r), maxf(absf(a.g - b.g), absf(a.b - b.b))) > TOLERANCE
