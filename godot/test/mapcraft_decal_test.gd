class_name MapCraftDecalTest
extends SceneTree

const PATH: String = "user://mapcraft_decal_test.mcmap"
const UNITS_PER_METER: float = 39.37
const TOP: float = 64.0
const LIFT: float = 0.1

var _failures: int = 0


func _initialize() -> void:
	var map: MapCraftMap = _build("checker", 2)
	var decals: MeshInstance3D = map.get_node_or_null("Decals") as MeshInstance3D
	_expect(decals != null, "a decal's polygons become the Decals mesh")
	if decals != null:
		_expect(decals.cast_shadow == GeometryInstance3D.SHADOW_CASTING_SETTING_OFF, \
				"decals cast no shadows")
		var mesh: Mesh = decals.mesh
		_expect(mesh.get_surface_count() == 1, "one surface per material and order")
		var drawn: Material = mesh.surface_get_material(0)
		_expect(drawn != null and drawn.render_priority == 3, \
				"a decal draws after the face under it, in its order")
		var arrays: Array = mesh.surface_get_arrays(0)
		var vertices: PackedVector3Array = arrays[Mesh.ARRAY_VERTEX]
		var uvs: PackedVector2Array = arrays[Mesh.ARRAY_TEX_UV]
		_expect(vertices.size() == 6, "a four cornered piece is two triangles")
		var height: float = (TOP + LIFT) / UNITS_PER_METER
		var lifted: bool = true
		for vertex: Vector3 in vertices:
			lifted = lifted and is_equal_approx(vertex.y, height)
		_expect(lifted, "a decal sits a hair above its face")
		if vertices.size() == 6:
			var facing: Vector3 = (vertices[2] - vertices[0]).cross(vertices[1] - vertices[0])
			_expect(facing.y > 0.0, "a decal faces out of its surface")
		_expect(uvs.has(Vector2(0, 0)) and uvs.has(Vector2(1, 1)), "the piece keeps its UVs")
	var world: MeshInstance3D = map.get_node_or_null("WorldMesh") as MeshInstance3D
	_expect(world != null and world.mesh.surface_get_material(0).render_priority == 0, \
			"the face keeps its own material")
	map.free()

	map = _build("no_such_material", 0)
	_expect(map.get_node_or_null("Decals") == null, "a decal of a missing material draws nothing")
	map.free()

	DirAccess.remove_absolute(ProjectSettings.globalize_path(PATH))
	print("mapcraft decal test: %d failures" % _failures)
	quit(1 if _failures > 0 else 0)


func _build(material: String, order: int) -> MapCraftMap:
	var brush: Dictionary = {
		"id": 10, "type": "brush",
		"faces": [{
			"id": 100, "material": "checker",
			"u": {"axis": [1, 0, 0], "offset": 0, "scale": 1},
			"v": {"axis": [0, -1, 0], "offset": 0, "scale": 1},
			"polygon": [[0, 0, TOP], [64, 0, TOP], [64, 64, TOP], [0, 64, TOP]],
		}],
	}
	var decal: Dictionary = {
		"id": 20, "type": "entity", "classname": "decal",
		"properties": [["material", material], ["order", str(order)]],
		"decal_polygons": [
			{
				"normal": [0, 0, 1],
				"points": [[16, 16, TOP], [48, 16, TOP], [48, 48, TOP], [16, 48, TOP]],
				"uvs": [[0, 1], [1, 1], [1, 0], [0, 0]],
				"brush": 10, "face": 0,
			},
			{"normal": [0, 0, 1], "points": [[0, 0, TOP]], "uvs": []},
			"garbage",
		],
	}
	var root: Dictionary = {
		"id": 1, "type": "world", "classname": "worldspawn", "children": [brush, decal],
	}
	var doc: Dictionary = {"format": "mapcraft.map", "schema_version": 4, "map": {"root": root}}
	var map: MapCraftMap = MapCraftMap.new()
	var file: FileAccess = FileAccess.open(PATH, FileAccess.WRITE)
	if file == null:
		_expect(false, "cannot write test map")
		return map
	file.store_string(JSON.stringify(doc))
	file.close()
	map.map_file = PATH
	_expect(map.build() == OK, "map builds")
	return map


func _expect(value: bool, label: String) -> void:
	if not value:
		_failures += 1
		printerr("FAIL: ", label)
