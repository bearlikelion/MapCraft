#include "mapcraft_builder.h"

#include <godot_cpp/classes/animation.hpp>
#include <godot_cpp/classes/array_occluder3d.hpp>
#include <godot_cpp/classes/geometry_instance3d.hpp>
#include <godot_cpp/classes/occluder_instance3d.hpp>
#include <godot_cpp/classes/animation_library.hpp>
#include <godot_cpp/classes/animation_player.hpp>
#include <godot_cpp/classes/area3d.hpp>
#include <godot_cpp/classes/array_mesh.hpp>
#include <godot_cpp/classes/base_material3d.hpp>
#include <godot_cpp/classes/camera_attributes_practical.hpp>
#include <godot_cpp/classes/collision_object3d.hpp>
#include <godot_cpp/classes/collision_shape3d.hpp>
#include <godot_cpp/classes/concave_polygon_shape3d.hpp>
#include <godot_cpp/classes/convex_polygon_shape3d.hpp>
#include <godot_cpp/classes/directional_light3d.hpp>
#include <godot_cpp/classes/environment.hpp>
#include <godot_cpp/classes/file_access.hpp>
#include <godot_cpp/classes/gltf_document.hpp>
#include <godot_cpp/classes/gltf_node.hpp>
#include <godot_cpp/classes/importer_mesh.hpp>
#include <godot_cpp/classes/importer_mesh_instance3d.hpp>
#include <godot_cpp/classes/skin.hpp>
#include <godot_cpp/classes/gltf_state.hpp>
#include <godot_cpp/classes/image.hpp>
#include <godot_cpp/classes/image_texture.hpp>
#include <godot_cpp/classes/json.hpp>
#include <godot_cpp/classes/light3d.hpp>
#include <godot_cpp/classes/lightmap_gi.hpp>
#include <godot_cpp/classes/lightmap_gi_data.hpp>
#include <godot_cpp/classes/texture2d_array.hpp>
#include <godot_cpp/templates/rb_map.hpp>
#include <godot_cpp/classes/marker3d.hpp>
#include <godot_cpp/classes/mesh_instance3d.hpp>
#include <godot_cpp/classes/packed_scene.hpp>
#include <godot_cpp/classes/procedural_sky_material.hpp>
#include <godot_cpp/classes/resource_loader.hpp>
#include <godot_cpp/classes/project_settings.hpp>
#include <godot_cpp/classes/shader.hpp>
#include <godot_cpp/classes/shader_material.hpp>
#include <godot_cpp/classes/sky.hpp>
#include <godot_cpp/classes/standard_material3d.hpp>
#include <godot_cpp/classes/static_body3d.hpp>
#include <godot_cpp/classes/surface_tool.hpp>
#include <godot_cpp/classes/texture2d.hpp>
#include <godot_cpp/classes/world_environment.hpp>
#include <godot_cpp/templates/hash_map.hpp>
#include <godot_cpp/templates/hash_set.hpp>
#include <godot_cpp/variant/utility_functions.hpp>

#include "mapcraft_pack.h"
#include "mapcraft_sky_view.h"

#include <cstring>

namespace godot {

namespace {

const char *MATERIAL_EXTENSIONS[] = { "tres", "res", "material" };
const char *IMAGE_EXTENSIONS[] = { "png", "jpg", "jpeg", "webp", "tga", "bmp" };
const double DEFAULT_TEXTURE_SIZE = 64.0;
const int MAX_DEPTH = 256;
const int MAX_PREFAB_DEPTH = 16;
const int MAX_PREFABS = 256;
// mapcraft_map::MAX_SHADER_BYTES.
const int64_t MAX_SHADER_SIZE = int64_t(256) << 10;
const int MAX_SHADER_PARAMS = 256;
const int64_t MAX_NAME_LENGTH = 1024;
const char *HULLS_META = "mapcraft_hulls";
// The most light a vertex color holds; the material's color scales it back up.
const double VERTEX_LIGHT_PEAK = 8.0;
// The editor's MACRO_AMOUNT in mapcraft_geom::noise.
const double MACRO_AMOUNT = 0.15;
const char *SHADER_DIR = "res://addons/mapcraft/shaders/";
const char *SKY_FACES[6] = { "rt", "bk", "lf", "ft", "up", "dn" };
const int64_t MAX_SKY_CORNERS = 32767;
// Godot's largest texture side.
const int64_t MAX_SKY_VIS_SIDE = 16384;
// Texels across the sky window's tree and leaf textures.
const int64_t MAX_SKY_TREE_COLUMNS = 4096;

// Column form of (x, y, z) -> (x, z, -y), a rotation, so windings keep their sense.
const Basis TO_GODOT(Vector3(1, 0, 0), Vector3(0, 0, -1), Vector3(0, 1, 0));

using Surfaces = HashMap<String, Ref<SurfaceTool>>;

enum class AntiTile {
	OFF,
	MACRO,
	HEX,
};

const struct {
	BaseMaterial3D::Feature feature;
	const char *name;
} FEATURE_NAMES[] = {
	{ BaseMaterial3D::FEATURE_EMISSION, "emission" },
	{ BaseMaterial3D::FEATURE_RIM, "rim" },
	{ BaseMaterial3D::FEATURE_CLEARCOAT, "clearcoat" },
	{ BaseMaterial3D::FEATURE_ANISOTROPY, "anisotropy" },
	{ BaseMaterial3D::FEATURE_HEIGHT_MAPPING, "heightmap" },
	{ BaseMaterial3D::FEATURE_SUBSURFACE_SCATTERING, "subsurface scattering" },
	{ BaseMaterial3D::FEATURE_SUBSURFACE_TRANSMITTANCE, "transmittance" },
	{ BaseMaterial3D::FEATURE_BACKLIGHT, "backlight" },
	{ BaseMaterial3D::FEATURE_REFRACTION, "refraction" },
	{ BaseMaterial3D::FEATURE_DETAIL, "detail" },
};

const struct {
	BaseMaterial3D::Flags flag;
	const char *name;
} FLAG_NAMES[] = {
	{ BaseMaterial3D::FLAG_DISABLE_DEPTH_TEST, "no depth test" },
	{ BaseMaterial3D::FLAG_ALBEDO_FROM_VERTEX_COLOR, "vertex color" },
	{ BaseMaterial3D::FLAG_USE_POINT_SIZE, "point size" },
	{ BaseMaterial3D::FLAG_FIXED_SIZE, "fixed size" },
	{ BaseMaterial3D::FLAG_UV1_USE_TRIPLANAR, "triplanar" },
	{ BaseMaterial3D::FLAG_UV1_USE_WORLD_TRIPLANAR, "triplanar" },
	{ BaseMaterial3D::FLAG_AO_ON_UV2, "ambient occlusion on UV2" },
	{ BaseMaterial3D::FLAG_ALBEDO_TEXTURE_FORCE_SRGB, "forced sRGB" },
	{ BaseMaterial3D::FLAG_DONT_RECEIVE_SHADOWS, "no shadows" },
	{ BaseMaterial3D::FLAG_DISABLE_AMBIENT_LIGHT, "no ambient light" },
	{ BaseMaterial3D::FLAG_USE_SHADOW_TO_OPACITY, "shadow to opacity" },
	{ BaseMaterial3D::FLAG_PARTICLE_TRAILS_MODE, "particle trails" },
	{ BaseMaterial3D::FLAG_ALBEDO_TEXTURE_MSDF, "MSDF" },
	{ BaseMaterial3D::FLAG_DISABLE_FOG, "no fog" },
};

Vector3 read_vec3(const Variant &p_value) {
	if (p_value.get_type() != Variant::ARRAY) {
		return Vector3();
	}
	Array a = p_value;
	if (a.size() < 3) {
		return Vector3();
	}
	return Vector3(double(a[0]), double(a[1]), double(a[2]));
}

bool parse_vec3(const String &p_text, Vector3 &r_out) {
	PackedStringArray parts = p_text.strip_edges().split(" ", false);
	if (parts.size() != 3) {
		return false;
	}
	for (int i = 0; i < 3; i++) {
		if (!parts[i].is_valid_float()) {
			return false;
		}
		r_out[i] = parts[i].to_float();
	}
	return true;
}

// Hammer order: yaw about Z, pitch about Y, roll about X, with +X forward.
Basis map_angles(const Vector3 &p_degrees) {
	return Basis(Vector3(0, 0, 1), Math::deg_to_rad(p_degrees.y)) * Basis(Vector3(0, 1, 0), Math::deg_to_rad(p_degrees.x)) *
			Basis(Vector3(1, 0, 0), Math::deg_to_rad(p_degrees.z));
}

Basis godot_basis(const Basis &p_map) {
	return TO_GODOT * p_map * TO_GODOT.transposed();
}

// p_frame places the prefab in the outermost map, whose space origin overrides are in.
void apply_overrides(const Dictionary &p_doc, const Array &p_overrides, const Transform3D &p_frame) {
	if (p_overrides.is_empty()) {
		return;
	}
	HashMap<int64_t, Dictionary> entities;
	Array stack;
	stack.push_back(Dictionary(p_doc.get("map", Dictionary())).get("root", Dictionary()));
	while (!stack.is_empty()) {
		const Dictionary node = stack.pop_back();
		if (String(node.get("type", "")) == "entity") {
			entities[int64_t(node.get("id", 0))] = node;
		}
		stack.append_array(node.get("children", Array()));
	}
	for (int i = 0; i < p_overrides.size(); i++) {
		const Dictionary change = p_overrides[i];
		const Variant id = change.get("node", Variant());
		const Variant key = change.get("key", Variant());
		Variant value = change.get("value", Variant());
		const bool removed = value.get_type() == Variant::NIL;
		if ((id.get_type() != Variant::FLOAT && id.get_type() != Variant::INT) || key.get_type() != Variant::STRING || (!removed && value.get_type() != Variant::STRING)) {
			continue;
		}
		Dictionary *entity = entities.getptr(int64_t(id));
		if (entity == nullptr) {
			continue;
		}
		if (String(key) == "classname") {
			if (!removed) {
				(*entity)["classname"] = value;
			}
			continue;
		}
		Vector3 origin;
		if (!removed && String(key) == "origin" && parse_vec3(value, origin)) {
			origin = p_frame.affine_inverse().xform(origin);
			value = String::num(origin.x) + " " + String::num(origin.y) + " " + String::num(origin.z);
		}
		Array pairs = entity->get("properties", Array());
		for (int64_t k = pairs.size() - 1; k >= 0; k--) {
			const Array pair = pairs[k];
			if (pair.size() == 2 && String(pair[0]) == String(key)) {
				pairs.remove_at(k);
			}
		}
		if (!removed) {
			pairs.push_back(Array::make(key, value));
		}
		(*entity)["properties"] = pairs;
	}
}

// Colors are "R G B" from 0 to 255, as FGD color255 keys store them.
Color color_key(const Dictionary &p_properties, const String &p_key, const Color &p_default) {
	Vector3 rgb;
	if (!parse_vec3(p_properties.get(p_key, ""), rgb)) {
		return p_default;
	}
	return Color(rgb.x / 255.0, rgb.y / 255.0, rgb.z / 255.0);
}

double number_key(const Dictionary &p_properties, const String &p_key, double p_default) {
	String text = String(p_properties.get(p_key, "")).strip_edges();
	return text.is_valid_float() ? text.to_float() : p_default;
}

// Map units across one mesh chunk, so the camera culls the world piece by piece.
const double CHUNK_SIZE = 2048.0;
// A world in more chunks than this doubles their size until it fits, since each chunk is a draw call per material.
const int MAX_CHUNKS = 32;
// Texels across the texture of every prop's baked vertex light, and the most rows it grows to.
const int VERTEX_LIGHT_WIDTH = 2048;
const int VERTEX_LIGHT_ROWS = 16384;
// Godot keeps 16 entries of its global shader buffer for each instance with an instance uniform; 32 leaves the game half.
const int BUFFER_ENTRIES_PER_INSTANCE = 32;
// Map units a decal sits above its face, as SourceGD lifts overlays so they never flicker.
const double DECAL_LIFT = 0.1;
const int MAX_DECAL_ORDER = 3;

// Source fades a prop out from fademindist to fademaxdist; Godot fades across end plus or minus margin.
void apply_fade(Node *p_model, const Dictionary &p_properties, double p_scale) {
	const double far = number_key(p_properties, "fademaxdist", 0.0);
	if (!(far > 0.0) || !Math::is_finite(far)) {
		return;
	}
	const double near = CLAMP(number_key(p_properties, "fademindist", 0.0), 0.0, far);
	TypedArray<Node> found = p_model->find_children("*", "GeometryInstance3D", true, false);
	found.push_back(p_model);
	for (int i = 0; i < found.size(); i++) {
		GeometryInstance3D *g = Object::cast_to<GeometryInstance3D>(found[i]);
		if (g != nullptr) {
			g->set_visibility_range_end((near + far) * 0.5 * p_scale);
			g->set_visibility_range_end_margin(MAX((far - near) * 0.5 * p_scale, 0.01));
			g->set_visibility_range_fade_mode(GeometryInstance3D::VISIBILITY_RANGE_FADE_SELF);
		}
	}
}

// Source tints a brush entity's faces by rendercolor, and outside the normal render mode blends them by renderamt.
void apply_render_color(Node *p_mesh, const Dictionary &p_properties) {
	if (p_mesh == nullptr) {
		return;
	}
	const Color tint = color_key(p_properties, "rendercolor", Color(1, 1, 1));
	const double amount = number_key(p_properties, "renderamt", 255.0);
	const double alpha = Math::is_finite(amount) ? CLAMP(amount / 255.0, 0.0, 1.0) : 1.0;
	const bool blend = number_key(p_properties, "rendermode", 0.0) != 0.0 || alpha < 0.999;
	if (!blend && tint.is_equal_approx(Color(1, 1, 1))) {
		return;
	}
	TypedArray<Node> found = p_mesh->find_children("*", "MeshInstance3D", true, false);
	found.push_back(p_mesh);
	for (int i = 0; i < found.size(); i++) {
		MeshInstance3D *instance = Object::cast_to<MeshInstance3D>(found[i]);
		if (instance == nullptr || instance->get_mesh().is_null()) {
			continue;
		}
		for (int s = 0; s < instance->get_mesh()->get_surface_count(); s++) {
			const Ref<BaseMaterial3D> base = instance->get_mesh()->surface_get_material(s);
			if (base.is_null()) {
				continue;
			}
			Ref<BaseMaterial3D> tinted = base->duplicate();
			const Color albedo = tinted->get_albedo();
			tinted->set_albedo(Color(albedo.r * tint.r, albedo.g * tint.g, albedo.b * tint.b, albedo.a * (blend ? alpha : 1.0)));
			if (blend) {
				tinted->set_transparency(BaseMaterial3D::TRANSPARENCY_ALPHA);
			}
			instance->set_surface_override_material(s, tinted);
		}
	}
}

// Vectors named like directions are turned into Godot axes.
Variant typed_value(const String &p_key, const String &p_value) {
	String v = p_value.strip_edges();
	if (v == "true" || v == "false") {
		return v == "true";
	}
	if (v.is_valid_int()) {
		return v.to_int();
	}
	if (v.is_valid_float()) {
		return v.to_float();
	}
	Vector3 vec;
	if (parse_vec3(v, vec)) {
		return p_key.ends_with("direction") ? TO_GODOT.xform(vec) : vec;
	}
	return p_value;
}

// Metadata names must be identifiers.
String meta_name(const String &p_key) {
	String out;
	for (int i = 0; i < p_key.length(); i++) {
		char32_t c = p_key[i];
		bool ok = (c >= 'a' && c <= 'z') || (c >= 'A' && c <= 'Z') || c == '_' || (i > 0 && c >= '0' && c <= '9');
		out += ok ? String::chr(c) : String("_");
	}
	return out.is_empty() ? String("_") : out;
}

Vector3 newell_normal(const PackedVector3Array &p_points) {
	Vector3 n;
	for (int i = 0; i < p_points.size(); i++) {
		const Vector3 &a = p_points[i];
		const Vector3 &b = p_points[(i + 1) % p_points.size()];
		n += Vector3((a.y - b.y) * (a.z + b.z), (a.z - b.z) * (a.x + b.x), (a.x - b.x) * (a.y + b.y));
	}
	return n.normalized();
}

AntiTile anti_tile_of(const Dictionary &p_face) {
	Dictionary attrs = p_face.get("attrs", Dictionary());
	const String mode = String(attrs.get("anti_tile", "")).strip_edges();
	if (mode.nocasecmp_to("macro") == 0) {
		return AntiTile::MACRO;
	}
	return mode.nocasecmp_to("hex") == 0 ? AntiTile::HEX : AntiTile::OFF;
}

// A map's name for a file under a folder: relative, with no . or .. segment, no \ : or control character, and no segment Windows would trim.
bool inside_folder(const String &p_path) {
	for (int64_t i = 0; i < p_path.length(); i++) {
		const char32_t c = p_path[i];
		if (c < 0x20 || c == 0x7F || c == '\\' || c == ':') {
			return false;
		}
	}
	const PackedStringArray segments = p_path.split("/");
	for (int64_t i = 0; i < segments.size(); i++) {
		const String segment = segments[i];
		if (segment.is_empty() || segment.ends_with(".") || segment.ends_with(" ")) {
			return false;
		}
	}
	return true;
}

// Rust's eq_ignore_ascii_case, which leaves non-ASCII letters unfolded.
bool equal_ignore_ascii_case(const String &p_a, const String &p_b) {
	if (p_a.length() != p_b.length()) {
		return false;
	}
	const auto fold = [](char32_t c) { return c >= 'A' && c <= 'Z' ? char32_t(c - 'A' + 'a') : c; };
	for (int64_t i = 0; i < p_a.length(); i++) {
		if (fold(p_a[i]) != fold(p_b[i])) {
			return false;
		}
	}
	return true;
}

// The map crate's blend_layer rule.
String blend_layer_of(const String &p_material, const Dictionary &p_disp) {
	const Variant layer = p_disp.get("blend_material", Variant());
	if (layer.get_type() != Variant::STRING) {
		return String();
	}
	const String name = layer;
	if (name.is_empty() || equal_ignore_ascii_case(name, p_material) || equal_ignore_ascii_case(name.substr(0, 6), "tools/")) {
		return String();
	}
	return name;
}

String anti_tile_suffix(AntiTile p_mode) {
	switch (p_mode) {
		case AntiTile::MACRO:
			return "#macro";
		case AntiTile::HEX:
			return "#hex";
		default:
			return "";
	}
}

// Escaped so a material name holding '|' or '#' cannot land on another face's surface.
String surface_key(const String &p_a, const String &p_b, AntiTile p_mode) {
	const auto escape = [](const String &p_name) {
		return p_name.replace("\\", "\\\\").replace("|", "\\|").replace("#", "\\#");
	};
	return escape(p_a) + (p_b.is_empty() ? String() : String("|") + escape(p_b)) + anti_tile_suffix(p_mode);
}

// Godot adds the emission texture to the color, then scales both by the energy.
bool emits(const StandardMaterial3D *p_material) {
	const Color color = p_material->get_emission();
	const bool lit = color.r > 0.0 || color.g > 0.0 || color.b > 0.0 || p_material->get_texture(BaseMaterial3D::TEXTURE_EMISSION).is_valid();
	return lit && p_material->get_emission_energy_multiplier() > 0.0;
}

// Why the shader wrapper would drop part of a material's look, or empty when it would not.
String wrap_refusal(const Ref<Material> &p_material) {
	if (p_material.is_null()) {
		return "not found";
	}
	StandardMaterial3D *m = Object::cast_to<StandardMaterial3D>(p_material.ptr());
	if (m == nullptr) {
		return p_material->get_class();
	}
	if (m->get_shading_mode() == BaseMaterial3D::SHADING_MODE_UNSHADED) {
		return "unshaded";
	}
	if (m->get_shading_mode() != BaseMaterial3D::SHADING_MODE_PER_PIXEL) {
		return "per-vertex shading";
	}
	if (m->get_cull_mode() != BaseMaterial3D::CULL_BACK) {
		return "cull mode";
	}
	if (m->get_transparency() != BaseMaterial3D::TRANSPARENCY_DISABLED) {
		return "transparency";
	}
	if (m->get_blend_mode() != BaseMaterial3D::BLEND_MODE_MIX) {
		return "blend mode";
	}
	if (m->get_depth_draw_mode() == BaseMaterial3D::DEPTH_DRAW_DISABLED) {
		return "depth draw";
	}
	if (m->get_diffuse_mode() != BaseMaterial3D::DIFFUSE_BURLEY) {
		return "diffuse mode";
	}
	if (m->get_specular_mode() != BaseMaterial3D::SPECULAR_SCHLICK_GGX) {
		return "specular mode";
	}
	if (m->get_billboard_mode() != BaseMaterial3D::BILLBOARD_DISABLED) {
		return "billboard";
	}
	if (m->get_distance_fade() != BaseMaterial3D::DISTANCE_FADE_DISABLED) {
		return "distance fade";
	}
	if (m->is_proximity_fade_enabled()) {
		return "proximity fade";
	}
	if (m->is_grow_enabled()) {
		return "grow";
	}
	if (!m->get_flag(BaseMaterial3D::FLAG_USE_TEXTURE_REPEAT)) {
		return "no texture repeat";
	}
	for (const auto &known : FLAG_NAMES) {
		if (m->get_flag(known.flag)) {
			return known.name;
		}
	}
	for (int i = 0; i < BaseMaterial3D::FEATURE_MAX; i++) {
		const BaseMaterial3D::Feature feature = BaseMaterial3D::Feature(i);
		if (feature == BaseMaterial3D::FEATURE_NORMAL_MAPPING || feature == BaseMaterial3D::FEATURE_AMBIENT_OCCLUSION || !m->get_feature(feature)) {
			continue;
		}
		if (feature == BaseMaterial3D::FEATURE_EMISSION && !emits(m)) {
			continue;
		}
		for (const auto &known : FEATURE_NAMES) {
			if (known.feature == feature) {
				return known.name;
			}
		}
		return "feature " + itos(i);
	}
	return String();
}

String filter_group(BaseMaterial3D::TextureFilter p_filter) {
	switch (p_filter) {
		case BaseMaterial3D::TEXTURE_FILTER_NEAREST:
			return "nearest";
		case BaseMaterial3D::TEXTURE_FILTER_NEAREST_WITH_MIPMAPS:
		case BaseMaterial3D::TEXTURE_FILTER_NEAREST_WITH_MIPMAPS_ANISOTROPIC:
			return "nearest_mipmap";
		default:
			return "linear";
	}
}

Vector4 channel_vector(BaseMaterial3D::TextureChannel p_channel) {
	switch (p_channel) {
		case BaseMaterial3D::TEXTURE_CHANNEL_RED:
			return Vector4(1, 0, 0, 0);
		case BaseMaterial3D::TEXTURE_CHANNEL_GREEN:
			return Vector4(0, 1, 0, 0);
		case BaseMaterial3D::TEXTURE_CHANNEL_BLUE:
			return Vector4(0, 0, 1, 0);
		case BaseMaterial3D::TEXTURE_CHANNEL_ALPHA:
			return Vector4(0, 0, 0, 1);
		default:
			return Vector4(1.0 / 3.0, 1.0 / 3.0, 1.0 / 3.0, 0);
	}
}

// Missing maps stay null, so the uniforms' defaults make them no-ops.
void copy_layer(const Ref<ShaderMaterial> &p_to, StandardMaterial3D *p_from, const String &p_suffix) {
	auto set = [&](const char *p_name, const Variant &p_value) {
		p_to->set_shader_parameter(String(p_name) + p_suffix, p_value);
	};
	set("albedo", p_from->get_albedo());
	set("albedo_texture", p_from->get_texture(BaseMaterial3D::TEXTURE_ALBEDO));
	set("uv1_scale", p_from->get_uv1_scale());
	set("uv1_offset", p_from->get_uv1_offset());
	set("roughness", p_from->get_roughness());
	set("roughness_texture", p_from->get_texture(BaseMaterial3D::TEXTURE_ROUGHNESS));
	set("roughness_channel", channel_vector(p_from->get_roughness_texture_channel()));
	set("metallic", p_from->get_metallic());
	set("metallic_texture", p_from->get_texture(BaseMaterial3D::TEXTURE_METALLIC));
	set("metallic_channel", channel_vector(p_from->get_metallic_texture_channel()));
	set("specular", p_from->get_specular());
	if (p_from->get_feature(BaseMaterial3D::FEATURE_NORMAL_MAPPING)) {
		set("normal_texture", p_from->get_texture(BaseMaterial3D::TEXTURE_NORMAL));
		set("normal_scale", p_from->get_normal_scale());
	}
	if (p_from->get_feature(BaseMaterial3D::FEATURE_AMBIENT_OCCLUSION)) {
		set("ao_texture", p_from->get_texture(BaseMaterial3D::TEXTURE_AMBIENT_OCCLUSION));
		set("ao_channel", channel_vector(p_from->get_ao_texture_channel()));
		set("ao_light_affect", p_from->get_ao_light_affect());
	}
}

// A convex hull, or with `triangles` a triangle soup such as a displaced surface.
struct Shape {
	PackedVector3Array points;
	bool triangles = false;
	bool two_sided = false;
	// Kept for an entity's bounds, without a shape.
	bool passes = false;
};

// A colliding world brush in map space, for finding hulls that coincide.
struct Solid {
	uint64_t id = 0;
	Vector3 lo;
	Vector3 hi;
	PackedVector3Array points;
	Vector<Plane> planes;
};

// Inside an instanced scene only nodes the builder added, which have no owner yet, are claimed; true when any were.
bool own(Node *p_node, Node *p_owner, bool p_instanced = false) {
	const bool claimed = !p_instanced || p_node->get_owner() == nullptr;
	if (claimed) {
		p_node->set_owner(p_owner);
	}
	const bool instance = !p_node->get_scene_file_path().is_empty();
	bool inside = false;
	for (int i = 0; i < p_node->get_child_count(); i++) {
		inside = own(p_node->get_child(i), p_owner, p_instanced || instance) || inside;
	}
	// PackedScene skips an instance's insides unless it is an editable instance.
	if (instance && inside) {
		p_owner->set_editable_instance(p_node, true);
	}
	return (p_instanced && claimed) || inside;
}

// The nodes Builder::walk visits.
int64_t count_nodes(const Dictionary &p_node, int p_depth) {
	const String type = p_node.get("type", "");
	if (p_depth > MAX_DEPTH) {
		return 0;
	}
	if (type == "brush" || type == "entity" || type == "prefab" || (type == "layer" && bool(p_node.get("omit_from_export", false)))) {
		return 1;
	}
	int64_t count = 1;
	const Array children = p_node.get("children", Array());
	for (int64_t i = 0; i < children.size(); i++) {
		count += count_nodes(children[i], p_depth + 1);
	}
	return count;
}

// A model's physics hulls from its glTF extras, each a flat list of corners.
Array hull_shapes(const Variant &p_hulls) {
	Array shapes;
	const Array hulls = p_hulls.get_type() == Variant::ARRAY ? Array(p_hulls) : Array();
	for (int64_t i = 0; i < hulls.size(); i++) {
		const Array flat = hulls[i].get_type() == Variant::ARRAY ? Array(hulls[i]) : Array();
		PackedVector3Array points;
		for (int64_t k = 0; k + 2 < flat.size(); k += 3) {
			points.push_back(Vector3(double(flat[k]), double(flat[k + 1]), double(flat[k + 2])));
		}
		if (points.size() < 4) {
			continue;
		}
		Ref<ConvexPolygonShape3D> shape;
		shape.instantiate();
		shape->set_points(points);
		shapes.push_back(shape);
	}
	return shapes;
}

void set_layers(CollisionObject3D *p_body, const Dictionary &p_config) {
	if (p_config.has("collision_layer")) {
		p_body->set_collision_layer(int64_t(p_config["collision_layer"]));
	}
	if (p_config.has("collision_mask")) {
		p_body->set_collision_mask(int64_t(p_config["collision_mask"]));
	}
}

// Gives every mesh in a model a static body shaped as one convex hull per mesh, or as its exact triangles; p_modes overrides p_mode per mesh, and r_shapes reuses a shared mesh's shape.
void add_model_collision(Node3D *p_model, const String &p_mode, const Dictionary &p_config, const HashMap<Node *, String> &p_modes, HashMap<uint64_t, Ref<Shape3D>> &r_shapes) {
	// A model that lists its own hulls collides with those alone, as a Source prop does with its .phy.
	if (p_model->has_meta(HULLS_META)) {
		const Array hulls = p_model->get_meta(HULLS_META);
		p_model->remove_meta(HULLS_META);
		if (p_mode == "convex") {
			StaticBody3D *body = hulls.is_empty() ? nullptr : memnew(StaticBody3D);
			for (int64_t i = 0; i < hulls.size(); i++) {
				CollisionShape3D *holder = memnew(CollisionShape3D);
				holder->set_shape(hulls[i]);
				body->add_child(holder, true);
			}
			if (body != nullptr) {
				set_layers(body, p_config);
				p_model->add_child(body, true);
			}
			return;
		}
	}
	TypedArray<Node> meshes = p_model->find_children("*", "MeshInstance3D", true, false);
	for (int64_t i = 0; i < meshes.size(); i++) {
		MeshInstance3D *mesh = Object::cast_to<MeshInstance3D>(meshes[i]);
		if (mesh == nullptr || mesh->get_mesh().is_null()) {
			continue;
		}
		const String mode = p_modes.has(mesh) ? p_modes[mesh] : p_mode;
		if (mode == "none") {
			continue;
		}
		const bool trimesh = mode == "trimesh";
		if (!trimesh && mode != "convex") {
			UtilityFunctions::push_warning("MapCraft: unsupported collision ", mode, "; using convex");
		}
		const uint64_t key = mesh->get_mesh()->get_instance_id() * 2 + (trimesh ? 1 : 0);
		if (!r_shapes.has(key)) {
			r_shapes[key] = trimesh ? Ref<Shape3D>(mesh->get_mesh()->create_trimesh_shape()) : Ref<Shape3D>(mesh->get_mesh()->create_convex_shape(true, true));
		}
		const Ref<Shape3D> shape = r_shapes[key];
		if (shape.is_null()) {
			continue;
		}
		StaticBody3D *body = memnew(StaticBody3D);
		CollisionShape3D *holder = memnew(CollisionShape3D);
		holder->set_shape(shape);
		body->add_child(holder, true);
		mesh->add_child(body, true);
		set_layers(body, p_config);
	}
}

// One mesh's changes from a prop's mesh.<name>.origin, .angles, .scale, .hidden and .collision keys.
struct MeshEdit {
	Vector3 origin;
	Vector3 angles;
	double scale = 1.0;
	bool hidden = false;
	String collision;
};

bool has_mesh_keys(const Dictionary &p_properties) {
	Array keys = p_properties.keys();
	for (int64_t i = 0; i < keys.size(); i++) {
		if (String(keys[i]).begins_with("mesh.")) {
			return true;
		}
	}
	return false;
}

HashMap<String, MeshEdit> mesh_edits(const Dictionary &p_properties) {
	HashMap<String, MeshEdit> out;
	Array keys = p_properties.keys();
	for (int64_t i = 0; i < keys.size(); i++) {
		const String key = keys[i];
		const int64_t dot = key.rfind(".");
		if (!key.begins_with("mesh.") || dot <= 5) {
			continue;
		}
		const String name = key.substr(5, dot - 5);
		const String field = key.substr(dot + 1);
		const String value = String(p_properties[key]).strip_edges();
		if (!out.has(name)) {
			out[name] = MeshEdit();
		}
		MeshEdit &edit = out[name];
		Vector3 v;
		if (field == "origin" && parse_vec3(value, v)) {
			edit.origin = v;
		} else if (field == "angles" && parse_vec3(value, v)) {
			edit.angles = v;
		} else if (field == "scale" && value.is_valid_float() && value.to_float() > 0.0) {
			edit.scale = value.to_float();
		} else if (field == "hidden") {
			edit.hidden = value != "" && value != "0" && value != "false";
		} else if (field == "collision" && !value.is_empty()) {
			edit.collision = value.to_lower();
		}
	}
	return out;
}

// Matches MapCraft's model loader: a node's glTF name, or #<index> when it has none or shares it.
Vector<String> gltf_node_names(const Ref<GLTFState> &p_state) {
	TypedArray<GLTFNode> nodes = p_state->get_nodes();
	Vector<String> names;
	HashMap<String, int64_t> count;
	for (int64_t i = 0; i < nodes.size(); i++) {
		Ref<GLTFNode> node = nodes[i];
		const String name = node.is_valid() ? node->get_original_name().strip_edges() : String();
		names.push_back(name);
		count[name] = count.has(name) ? count[name] + 1 : 1;
	}
	for (int64_t i = 0; i < names.size(); i++) {
		if (names[i].is_empty() || count[names[i]] > 1) {
			names.set(i, "#" + itos(i));
		}
	}
	return names;
}

Transform3D in_model(Node *p_node, const Node *p_root) {
	Transform3D at;
	for (Node *n = p_node; n != nullptr && n != p_root; n = n->get_parent()) {
		if (Node3D *spatial = Object::cast_to<Node3D>(n)) {
			at = spatial->get_transform() * at;
		}
	}
	return at;
}

// Moves and frees a generated glTF scene's nodes by a prop's mesh keys; r_modes gets each mesh's own collision.
void edit_meshes(const Ref<GLTFState> &p_state, Node3D *p_root, const Dictionary &p_properties, double p_scale, HashMap<Node *, String> &r_modes) {
	const HashMap<String, MeshEdit> edits = mesh_edits(p_properties);
	const Vector<String> names = gltf_node_names(p_state);
	TypedArray<GLTFNode> nodes = p_state->get_nodes();
	const int64_t count = nodes.size();
	Vector<Node *> scene_nodes;
	Vector<Transform3D> rest;
	Vector<Transform3D> moved;
	Vector<int> state;
	for (int64_t i = 0; i < count; i++) {
		// GLTFState's own scene nodes may be freed stand-ins, but the nodes that replace them keep their unique names.
		Ref<GLTFNode> gltf = nodes[i];
		const String name = gltf.is_valid() ? gltf->get_name() : String();
		Node *found = name.is_empty() ? nullptr : (String(p_root->get_name()) == name ? p_root : p_root->find_child(name, true, false));
		scene_nodes.push_back(found);
		rest.push_back(in_model(scene_nodes[i], p_root));
		moved.push_back(Transform3D());
		state.push_back(0);
	}
	// 0 unresolved, 1 placed, 2 hidden; a pass per depth resolves parents before children.
	for (int pass = 0; pass < 64; pass++) {
		bool left = false;
		for (int64_t i = 0; i < count; i++) {
			if (state[i] != 0) {
				continue;
			}
			Ref<GLTFNode> node = nodes[i];
			const int64_t parent = node.is_valid() ? node->get_parent() : -1;
			if (parent >= 0 && parent < count && state[parent] == 0) {
				left = true;
				continue;
			}
			const bool parent_hidden = parent >= 0 && parent < count && state[parent] == 2;
			Transform3D above = parent >= 0 && parent < count ? moved[parent] : Transform3D();
			if (!edits.has(names[i])) {
				moved.set(i, above);
				state.set(i, parent_hidden ? 2 : 1);
				continue;
			}
			const MeshEdit &edit = edits[names[i]];
			if (!edit.collision.is_empty()) {
				r_modes[scene_nodes[i]] = edit.collision;
			}
			const Vector3 pivot = rest[i].origin;
			Basis turn = godot_basis(map_angles(edit.angles));
			turn.scale(Vector3(edit.scale, edit.scale, edit.scale));
			const Vector3 offset = TO_GODOT.xform(edit.origin) * p_scale;
			moved.set(i, above * Transform3D(Basis(), pivot + offset) * Transform3D(turn, Vector3()) * Transform3D(Basis(), -pivot));
			state.set(i, parent_hidden || edit.hidden ? 2 : 1);
		}
		if (!left) {
			break;
		}
	}
	for (int64_t i = 0; i < count; i++) {
		Node3D *spatial = Object::cast_to<Node3D>(scene_nodes[i]);
		if (spatial == nullptr || spatial == p_root || state[i] != 1) {
			continue;
		}
		Node *parent = spatial->get_parent();
		const int64_t j = parent != nullptr ? scene_nodes.find(parent) : -1;
		const Transform3D above = j >= 0 && j < count ? moved[j] * rest[j] : in_model(parent, p_root);
		spatial->set_transform(above.affine_inverse() * moved[i] * rest[i]);
	}
	for (int64_t i = 0; i < count; i++) {
		Ref<GLTFNode> node = nodes[i];
		const int64_t parent = node.is_valid() ? node->get_parent() : -1;
		// A freed node's pointer may still be in the list, so it is only compared, never touched.
		Node *scene = scene_nodes[i];
		const bool top = parent < 0 || parent >= count || state[parent] != 2;
		if (state[i] == 2 && top && scene != nullptr && scene != p_root && scene->get_parent() != nullptr) {
			r_modes.erase(scene);
			scene->get_parent()->remove_child(scene);
			memdelete(scene);
		}
	}
}

// In the editor glTF leaves ImporterMeshInstance3D nodes, which neither draw nor collide.
void convert_importer_meshes(Node *p_root) {
	TypedArray<Node> found = p_root->find_children("*", "ImporterMeshInstance3D", true, false);
	for (int64_t i = 0; i < found.size(); i++) {
		ImporterMeshInstance3D *source = Object::cast_to<ImporterMeshInstance3D>(found[i]);
		if (source == nullptr || source == p_root) {
			continue;
		}
		MeshInstance3D *mesh = memnew(MeshInstance3D);
		mesh->set_name(source->get_name());
		mesh->set_transform(source->get_transform());
		mesh->set_visible(source->is_visible());
		Ref<ImporterMesh> imported = source->get_mesh();
		if (imported.is_valid()) {
			mesh->set_mesh(imported->get_mesh());
		}
		mesh->set_skin(source->get_skin());
		mesh->set_skeleton_path(source->get_skeleton_path());
		Node *owner = source->get_owner();
		source->replace_by(mesh, true);
		mesh->set_owner(owner);
		memdelete(source);
	}
}

// A material's mapcraft_specular extra is its Godot specular, which glTF has no core field for.
void apply_specular(const Ref<GLTFState> &p_state) {
	const Variant described = p_state->get_json().get("materials", Variant());
	const TypedArray<Material> materials = p_state->get_materials();
	for (int64_t i = 0; described.get_type() == Variant::ARRAY && i < Array(described).size() && i < materials.size(); i++) {
		const Variant material = Array(described)[i];
		const Variant extras = material.get_type() == Variant::DICTIONARY ? Dictionary(material).get("extras", Variant()) : Variant();
		const Ref<BaseMaterial3D> base = materials[i];
		if (base.is_valid() && extras.get_type() == Variant::DICTIONARY && Dictionary(extras).has("mapcraft_specular")) {
			base->set_specular(CLAMP(double(Dictionary(extras)["mapcraft_specular"]), 0.0, 1.0));
		}
	}
}

// An empty base path leaves glTF nothing outside these bytes to read.
Node3D *load_glb(const PackedByteArray &p_bytes) {
	Ref<GLTFDocument> document;
	document.instantiate();
	Ref<GLTFState> state;
	state.instantiate();
	state->set_handle_binary_image(GLTFState::HANDLE_BINARY_EMBED_AS_UNCOMPRESSED);
	if (document->append_from_buffer(p_bytes, "", state) != OK) {
		return nullptr;
	}
	apply_specular(state);
	Node *scene = document->generate_scene(state);
	Node3D *node = Object::cast_to<Node3D>(scene);
	if (node == nullptr && scene != nullptr) {
		memdelete(scene);
	}
	if (node != nullptr) {
		convert_importer_meshes(node);
		const Variant extras = state->get_json().get("extras", Variant());
		if (extras.get_type() == Variant::DICTIONARY && Dictionary(extras).has("mapcraft_hulls")) {
			node->set_meta(HULLS_META, hull_shapes(Dictionary(extras)["mapcraft_hulls"]));
		}
	}
	return node;
}

// Plays a copy of the animation from its own library, since an imported model's animations are shared by every instance.
void autoplay(Node3D *p_model, const String &p_animation, const String &p_loop) {
	Animation::LoopMode mode = Animation::LOOP_LINEAR;
	if (p_loop == "pingpong") {
		mode = Animation::LOOP_PINGPONG;
	} else if (p_loop == "none") {
		mode = Animation::LOOP_NONE;
	} else if (!p_loop.is_empty() && p_loop != "linear") {
		UtilityFunctions::push_warning("MapCraft: unsupported animation_loop ", p_loop, "; using linear");
	}
	TypedArray<Node> players = p_model->find_children("*", "AnimationPlayer", true, false);
	for (int64_t i = 0; i < players.size(); i++) {
		AnimationPlayer *player = Object::cast_to<AnimationPlayer>(players[i]);
		String name = p_animation;
		if (player != nullptr && !player->has_animation(name)) {
			name = name.validate_node_name();
		}
		if (player == nullptr || !player->has_animation(name)) {
			continue;
		}
		Ref<Animation> looped = player->get_animation(name)->duplicate();
		looped->set_loop_mode(mode);
		Ref<AnimationLibrary> library;
		library.instantiate();
		library->add_animation("default", looped);
		player->add_animation_library("mapcraft", library);
		player->set_autoplay("mapcraft/default");
		return;
	}
	UtilityFunctions::push_warning("MapCraft: ", p_model->get_name(), " has no animation ", p_animation);
}

// Baked lighting from a .mclight file (docs/mclight-format.md): where each face's luxels are, and the atlas.
struct Lighting {
	struct Face {
		int slice = 0;
		float uv[8] = {};
	};
	HashMap<uint64_t, Face> faces;
	TypedArray<Image> layers;
	Ref<Texture2DArray> texture;
	// RGBE9995 light per model vertex, one entry per entity that names it.
	Vector<PackedByteArray> vertex_light;

	static uint64_t key(uint64_t p_node, uint32_t p_face) {
		return (p_node << 16) ^ uint64_t(p_face & 0xFFFF);
	}

	Error parse(const PackedByteArray &p_bytes, String &r_error) {
		const int64_t total = p_bytes.size();
		if (total < 28 || p_bytes[0] != 'M' || p_bytes[1] != 'C' || p_bytes[2] != 'L' || p_bytes[3] != 'M') {
			r_error = "is not MapCraft baked lighting";
			return ERR_FILE_UNRECOGNIZED;
		}
		if (p_bytes.decode_u32(4) != 2) {
			r_error = "is a lighting version this addon does not read; bake the lighting again";
			return ERR_FILE_UNRECOGNIZED;
		}
		const int64_t size = p_bytes.decode_u32(16);
		const int64_t slices = p_bytes.decode_u32(20);
		const int64_t count = p_bytes.decode_u32(24);
		if (size < 1 || size > 8192 || slices < 1 || slices > 64 || count > 4000000 || 28 + count * 48 + 8 > total) {
			r_error = "has a damaged header";
			return ERR_FILE_CORRUPT;
		}
		int64_t at = 28;
		for (int64_t i = 0; i < count; i++, at += 48) {
			Face face;
			face.slice = int(p_bytes.decode_u32(at + 12));
			bool finite = face.slice < slices;
			for (int k = 0; k < 8; k++) {
				face.uv[k] = float(p_bytes.decode_float(at + 16 + k * 4));
				finite = finite && Math::is_finite(face.uv[k]);
			}
			if (!finite) {
				r_error = "has a face with a bad slice or mapping";
				return ERR_FILE_CORRUPT;
			}
			faces.insert(key(p_bytes.decode_u64(at), p_bytes.decode_u32(at + 8)), face);
		}
		const int64_t packed = int64_t(p_bytes.decode_u64(at));
		at += 8;
		const int64_t layer = size * size * 4;
		const int64_t expected = slices * 4 * layer;
		if (packed < 1 || packed > total - at || expected > (int64_t(1) << 30)) {
			r_error = "has damaged or oversized texels";
			return ERR_FILE_CORRUPT;
		}
		const PackedByteArray texels = p_bytes.slice(at, at + packed).decompress(expected, FileAccess::COMPRESSION_DEFLATE);
		if (texels.size() != expected) {
			r_error = "has texels that do not decompress";
			return ERR_FILE_CORRUPT;
		}
		for (int64_t i = 0; i < slices * 4; i++) {
			Ref<Image> image = Image::create_from_data(int32_t(size), int32_t(size), false, Image::FORMAT_RGBE9995, texels.slice(i * layer, (i + 1) * layer));
			if (image.is_null()) {
				r_error = "has a layer Godot cannot make an image of";
				return ERR_FILE_CORRUPT;
			}
			layers.push_back(image);
		}
		at += packed;
		for (int64_t left = at + 4 <= total ? p_bytes.decode_u32(at) : 0; left > 0 && at + 8 <= total; left--) {
			const int64_t size = int64_t(p_bytes.decode_u32(at + 4)) * 4;
			if (size > total - at - 8) {
				break;
			}
			vertex_light.push_back(p_bytes.slice(at + 8, at + 8 + size));
			at += 4 + size;
		}
		texture.instantiate();
		if (texture->create_from_images(layers) != OK) {
			r_error = "has layers Godot cannot make a texture of";
			return ERR_FILE_CORRUPT;
		}
		return OK;
	}
};

// A ported map's sky (docs/mcsky-format.md), in map space.
struct SkyData {
	struct Face {
		bool flat_sky = false;
		float depth = -1.0f;
		float reach = 0.0f;
		int row = -1;
		PackedVector3Array points;
		PackedVector3Array normals;
	};
	Vector<Face> faces;
	int vis_width = 0;
	int vis_rows = 0;
	PackedByteArray vis;
	int headnode = -1;
	PackedFloat32Array planes;
	PackedInt32Array children;
	PackedInt32Array clusters;
	int pvs_clusters = 0;
	PackedByteArray pvs;

	Error parse(const PackedByteArray &p_bytes, String &r_error) {
		const int64_t total = p_bytes.size();
		if (total < 12 || p_bytes[0] != 'M' || p_bytes[1] != 'C' || p_bytes[2] != 'S' || p_bytes[3] != 'K') {
			r_error = "is not a MapCraft sky";
			return ERR_FILE_UNRECOGNIZED;
		}
		const uint32_t version = p_bytes.decode_u32(4);
		if (version != 1 && version != 2) {
			r_error = "is a sky version this addon does not read";
			return ERR_FILE_UNRECOGNIZED;
		}
		r_error = "is cut short or damaged";
		int64_t at = 12;
		for (int64_t left = p_bytes.decode_u32(8); left > 0; left--) {
			if (total - at < 20) {
				return ERR_FILE_CORRUPT;
			}
			Face face;
			face.flat_sky = p_bytes.decode_u32(at) == 2;
			face.depth = float(p_bytes.decode_float(at + 4));
			face.reach = float(p_bytes.decode_float(at + 8));
			face.row = int(p_bytes.decode_s32(at + 12));
			const int64_t corners = p_bytes.decode_u32(at + 16);
			at += 20;
			if (corners < 3 || corners > MAX_SKY_CORNERS || corners * 24 > total - at || !Math::is_finite(face.depth) || !Math::is_finite(face.reach)) {
				return ERR_FILE_CORRUPT;
			}
			for (int64_t k = 0; k < corners * 2; k++, at += 12) {
				const Vector3 v(p_bytes.decode_float(at), p_bytes.decode_float(at + 4), p_bytes.decode_float(at + 8));
				if (!v.is_finite()) {
					return ERR_FILE_CORRUPT;
				}
				(k % 2 == 0 ? face.points : face.normals).push_back(v);
			}
			faces.push_back(face);
		}
		if (total - at < 8) {
			return ERR_FILE_CORRUPT;
		}
		const int64_t width = p_bytes.decode_u32(at);
		const int64_t rows = p_bytes.decode_u32(at + 4);
		at += 8;
		if (width > MAX_SKY_VIS_SIDE || rows > MAX_SKY_VIS_SIDE || width * rows * 2 > total - at) {
			return ERR_FILE_CORRUPT;
		}
		vis_width = int(width);
		vis_rows = int(rows);
		vis = p_bytes.slice(at, at + width * rows * 2);
		at += width * rows * 2;
		for (const Face &face : faces) {
			if (face.row < -1 || face.row >= rows) {
				return ERR_FILE_CORRUPT;
			}
		}
		if (total - at < 8) {
			return ERR_FILE_CORRUPT;
		}
		headnode = int(p_bytes.decode_s32(at));
		const int64_t nodes = p_bytes.decode_u32(at + 4);
		at += 8;
		if (nodes * 24 > total - at) {
			return ERR_FILE_CORRUPT;
		}
		for (int64_t i = 0; i < nodes; i++, at += 24) {
			for (int k = 0; k < 4; k++) {
				planes.push_back(float(p_bytes.decode_float(at + k * 4)));
			}
			children.push_back(int32_t(p_bytes.decode_s32(at + 16)));
			children.push_back(int32_t(p_bytes.decode_s32(at + 20)));
		}
		const int64_t leaves = total - at >= 4 ? int64_t(p_bytes.decode_u32(at)) : -1;
		at += 4;
		if (leaves < 0 || leaves * 4 > total - at || (version == 1 && leaves * 4 != total - at)) {
			return ERR_FILE_CORRUPT;
		}
		for (int64_t i = 0; i < leaves; i++, at += 4) {
			clusters.push_back(int32_t(p_bytes.decode_s32(at)));
		}
		if (version == 2) {
			const int64_t seers = total - at >= 4 ? int64_t(p_bytes.decode_u32(at)) : -1;
			at += 4;
			if (seers < 0 || seers > MAX_SKY_VIS_SIDE || seers * ((seers + 7) / 8) != total - at) {
				return ERR_FILE_CORRUPT;
			}
			pvs_clusters = int(seers);
			pvs = p_bytes.slice(at);
		}
		r_error = String();
		return OK;
	}
};

// At its scale a 3D skybox would swamp the shadow atlas and the GI, and nothing collides with it.
void quiet_skybox(Node *p_node) {
	if (GeometryInstance3D *drawn = Object::cast_to<GeometryInstance3D>(p_node)) {
		drawn->set_cast_shadows_setting(GeometryInstance3D::SHADOW_CASTING_SETTING_OFF);
		drawn->set_gi_mode(GeometryInstance3D::GI_MODE_DISABLED);
	}
	for (int i = p_node->get_child_count() - 1; i >= 0; i--) {
		Node *child = p_node->get_child(i);
		if (Object::cast_to<CollisionShape3D>(child) != nullptr) {
			p_node->remove_child(child);
			memdelete(child);
		} else {
			quiet_skybox(child);
		}
	}
}

// Normals by quantized map point, shared by faces that meet within the angle.
struct Phong {
	double cos = 1.0;
	HashMap<Vector3i, Vector<Vector3>> at;

	static Vector3i key(const Vector3 &p_map) {
		return Vector3i((p_map * 16.0).round());
	}

	Vector3 normal(const Vector3 &p_map, const Vector3 &p_flat) const {
		const Vector<Vector3> *seen = at.getptr(key(p_map));
		if (seen == nullptr) {
			return p_flat;
		}
		Vector3 sum;
		for (const Vector3 &n : *seen) {
			if (n.dot(p_flat) >= cos) {
				sum += n;
			}
		}
		return sum.is_zero_approx() ? p_flat : sum.normalized();
	}
};

class Builder {
	Node3D *root;
	const MapCraftBuildOptions &options;
	double scale;
	Vector<AABB> cordons;
	HashMap<String, Ref<Material>> materials;
	HashMap<String, Vector2> sizes;
	HashMap<String, Ref<Material>> surface_materials;
	HashMap<String, Ref<Material>> variants;
	// With a gain above zero, lightmapped faces are drawn unlit as their texture times their lightmap page.
	double prelit_gain = 0.0;
	bool linear_blend = false;
	HashMap<uint64_t, Ref<Material>> prelit_materials;
	HashMap<uint64_t, Ref<Material>> vertex_lit_materials;
	HashMap<String, Ref<Shader>> vertex_lit_shaders;
	// The largest vertex light id each model surface counts to, or -1 for a surface with none.
	HashMap<uint64_t, int64_t> model_light_ids;
	Vector<int64_t> vertex_light_starts;
	int64_t vertex_lit_slots = 0;
	Ref<ImageTexture> vertex_light_texture;
	HashMap<int, Ref<Texture2D>> prelit_pages;
	bool warned_missing_shaders = false;
	// The layer or group being built and its brushes; trimesh triangles stay the root's so ramps meet without seams.
	Node3D *parent = nullptr;
	Surfaces world_surfaces;
	Surfaces decal_surfaces;
	HashMap<String, Ref<Material>> decal_materials;
	Vector<Shape> world_hulls;
	PackedVector3Array world_triangles;
	bool trimesh_world = false;
	// World brushes another one with the same bounds encloses; coincident hulls snag players on their seam.
	HashSet<uint64_t> twins;
	// The chunk of the brush being added, appended to its surface keys.
	String chunk;
	String sorted_chunk;
	double chunk_size = CHUNK_SIZE;
	PackedVector3Array occluder_points;
	PackedInt32Array occluder_indices;
	int brush_count = 0;
	bool has_environment = false;
	MapCraftPack pack;
	String pack_path;
	Lighting lighting;
	String lighting_file;
	bool lit = false;
	// Mesh instances drawn with the baked lighting, and the atlas slice each samples.
	Vector<std::pair<MeshInstance3D *, int>> lightmap_users;
	Ref<ShaderMaterial> sky_shader;
	Ref<Sky> world_sky;
	SkyData sky;
	// The group holding the sky_camera is the 3D skybox.
	Node3D *group = nullptr;
	Node3D *skybox = nullptr;
	Dictionary sky_camera;
	// Brush shaders by source, so brushes with the same code share a material and a surface.
	HashMap<String, Ref<ShaderMaterial>> brush_shaders;
	HashMap<String, Node3D *> models;
	HashMap<uint64_t, Ref<Shape3D>> model_shapes;
	std::shared_ptr<int> prefab_budget;
	Phong world_phong;
	const Phong *phong = nullptr;
	String step;
	int64_t nodes_done = 0;
	int64_t nodes_total = 0;

	void report(const String &p_detail = String()) const {
		if (options.on_progress) {
			options.on_progress(step, p_detail, nodes_done, nodes_total);
		}
	}

	void begin_step(const String &p_step) {
		step = p_step;
		report();
	}

	Vector3 to_godot(const Vector3 &p_map) const {
		return TO_GODOT.xform(p_map) * scale;
	}

	bool outside_cordons(const AABB &p_map_bounds) const {
		if (cordons.is_empty()) {
			return false;
		}
		for (const AABB &c : cordons) {
			if (c.grow(0.001).intersects(p_map_bounds)) {
				return false;
			}
		}
		return true;
	}

	Ref<Material> material(const String &p_name, Vector2 &r_size);
	Ref<Material> pack_material(const String &p_name, const PackedByteArray &p_bytes, const String &p_problem);
	bool pack_model(const String &p_path, Node3D *&r_node);
	Node3D *edited_model(const String &p_path, bool p_packed, const Dictionary &p_properties, HashMap<Node *, String> &r_modes);
	Ref<Material> variant(const String &p_a, const String &p_b, AntiTile p_mode, Vector2 &r_size);
	Ref<Material> prelit_material(const Ref<Material> &p_base, int p_slice);
	void apply_vertex_light(Node3D *p_model, const Dictionary &p_properties);
	int64_t vertex_light_start(int64_t p_entry);
	Ref<Material> vertex_lit_material(const Ref<Material> &p_material, int64_t p_offset);
	bool add_brush(const Dictionary &p_brush, Surfaces *p_surfaces, Vector<Shape> *p_hulls, bool p_world = false, bool p_occluder = false, bool p_solid = true);
	void gather_solids(const Dictionary &p_node, Vector<Solid> &r_solids, int p_depth) const;
	void find_twins(const Dictionary &p_world);
	void gather_brush_corners(const Dictionary &p_node, PackedVector3Array &r_corners, int p_depth) const;
	void size_chunks(const Dictionary &p_world);
	void set_chunk(const Vector3 &p_center);
	void add_displacement(const Dictionary &p_face, const Array &p_grid, Surfaces *p_surfaces, PackedVector3Array &r_triangles, uint64_t p_node, int p_index);
	Ref<SurfaceTool> surface_for(Surfaces &p_surfaces, const String &p_key, const Ref<Material> &p_material);
	Ref<ShaderMaterial> embedded_shader(const Dictionary &p_node, Shader::Mode p_mode);
	void set_shader_params(const Ref<ShaderMaterial> &p_material, const Variant &p_params);
	void walk(const Dictionary &p_node, int p_depth);
	bool read_phong(const Dictionary &p_node, Phong &r_phong) const;
	void gather_phong(const Dictionary &p_node, Phong &r_phong, int p_depth) const;
	void add_entity(const Dictionary &p_entity);
	void add_decal(const Dictionary &p_entity, const Dictionary &p_properties);
	void add_prefab(const Dictionary &p_prefab);
	void add_environment(const Dictionary &p_properties);
	void add_container(const Dictionary &p_node, int p_depth);
	void finish_brushes(Node3D *p_into, const String &p_mesh, const String &p_collision, bool p_root);
	MeshInstance3D *make_mesh(Surfaces &p_surfaces, const Vector3 &p_offset);
	void add_shapes(Node *p_parent, const Vector<Shape> &p_hulls, const Vector3 &p_offset);
	void add(Node *p_parent, Node *p_child, bool p_readable_name);
	void load_lighting();
	void add_lightmap();
	void load_sky();
	void add_sky();
	void add_sky_pvs(MapCraftSkyView *p_view, const PackedFloat32Array &p_planes);

public:
	Builder(Node3D *p_root, const MapCraftBuildOptions &p_options) :
			root(p_root), options(p_options), scale(1.0 / (p_options.units_per_meter > 0.0 ? p_options.units_per_meter : 39.37)),
			prefab_budget(p_options.prefab_budget ? p_options.prefab_budget : std::make_shared<int>(MAX_PREFABS)) {}

	~Builder() {
		for (KeyValue<String, Node3D *> &kv : models) {
			if (kv.value != nullptr) {
				memdelete(kv.value);
			}
		}
	}

	Error build(const Dictionary &p_doc, String &r_error);
};

// Clear pixels show through as they do in MapCraft's views: cut out when every pixel is fully on or off, blended otherwise.
void match_alpha(const Ref<StandardMaterial3D> &p_material, const Ref<Image> &p_image) {
	if (p_image.is_null() || p_material->get_transparency() != BaseMaterial3D::TRANSPARENCY_DISABLED) {
		return;
	}
	const Image::AlphaMode alpha = p_image->detect_alpha();
	if (alpha == Image::ALPHA_BIT) {
		p_material->set_transparency(BaseMaterial3D::TRANSPARENCY_ALPHA_SCISSOR);
	} else if (alpha == Image::ALPHA_BLEND) {
		p_material->set_transparency(BaseMaterial3D::TRANSPARENCY_ALPHA);
	}
}

void Builder::add(Node *p_parent, Node *p_child, bool p_readable_name) {
	p_parent->add_child(p_child, p_readable_name);
}

Ref<Material> Builder::material(const String &p_name, Vector2 &r_size) {
	if (materials.has(p_name)) {
		r_size = sizes[p_name];
		return materials[p_name];
	}
	report(p_name);
	ResourceLoader *loader = ResourceLoader::get_singleton();
	String base = options.material_root.path_join(p_name);
	Ref<Material> mat;
	PackedByteArray packed;
	String problem;
	const bool in_pack = !p_name.is_empty() && pack.find("materials/" + p_name, packed, problem);
	if (in_pack) {
		mat = pack_material(p_name, packed, problem);
	}
	const bool look = !in_pack && inside_folder(p_name);
	if (!in_pack && !p_name.is_empty() && !look) {
		UtilityFunctions::push_warning("MapCraft: material ", p_name.c_escape(), " is not a name inside ", options.material_root, ", drawn as missing");
	}
	for (const char *ext : MATERIAL_EXTENSIONS) {
		if (look && mat.is_null() && loader->exists(base + "." + ext)) {
			mat = loader->load(base + "." + ext);
		}
	}
	for (const char *ext : IMAGE_EXTENSIONS) {
		if (look && mat.is_null() && loader->exists(base + "." + ext)) {
			Ref<Texture2D> texture = loader->load(base + "." + ext);
			if (texture.is_valid()) {
				Ref<StandardMaterial3D> generated;
				generated.instantiate();
				generated->set_texture(BaseMaterial3D::TEXTURE_ALBEDO, texture);
				match_alpha(generated, texture->get_image());
				mat = generated;
			}
		}
	}
	Vector2 size(DEFAULT_TEXTURE_SIZE, DEFAULT_TEXTURE_SIZE);
	Ref<BaseMaterial3D> base_mat = mat;
	if (base_mat.is_valid()) {
		Ref<Texture2D> albedo = base_mat->get_texture(BaseMaterial3D::TEXTURE_ALBEDO);
		if (albedo.is_valid() && albedo->get_width() > 0 && albedo->get_height() > 0) {
			size = albedo->get_size();
		}
	}
	materials[p_name] = mat;
	sizes[p_name] = size;
	r_size = size;
	return mat;
}

Ref<Material> Builder::pack_material(const String &p_name, const PackedByteArray &p_bytes, const String &p_problem) {
  if (p_problem.is_empty() && !p_bytes.is_empty() && p_bytes[0] != 0x89 &&
      p_bytes[0] != 0xFF) {
    const Dictionary descriptor =
        JSON::parse_string(p_bytes.get_string_from_utf8());
    Ref<StandardMaterial3D> generated;
    generated.instantiate();
    const Array albedo = descriptor["albedo"];
    const Array emission = descriptor["emission"];
    generated->set_albedo(Color(albedo[0], albedo[1], albedo[2], albedo[3]));
    generated->set_roughness(descriptor["roughness"]);
    generated->set_metallic(descriptor["metallic"]);
    generated->set_emission(Color(emission[0], emission[1], emission[2]));
    generated->set_emission_energy_multiplier(descriptor.get("emission_energy", 1.0));
    generated->set_feature(BaseMaterial3D::FEATURE_EMISSION, true);
    generated->set_normal_scale(descriptor.get("normal_strength", 1.0));
    if (double(albedo[3]) < 1.0) {
      generated->set_transparency(BaseMaterial3D::TRANSPARENCY_ALPHA);
    }
    const Dictionary textures = descriptor["textures"];
    const Array slots = textures.keys();
    for (int i = 0; i < slots.size(); i++) {
      const String slot = slots[i];
      const String name = textures[slot];
      PackedByteArray bytes;
      String problem;
      if (!pack.find(name.get_basename(), bytes, problem) ||
          !problem.is_empty()) {
        UtilityFunctions::push_warning("MapCraft: ", pack_path, ": ", name, " ",
                                       problem);
        return Ref<Material>();
      }
      Ref<Image> image;
      image.instantiate();
      const Error result = name.ends_with(".png")
                               ? image->load_png_from_buffer(bytes)
                               : image->load_jpg_from_buffer(bytes);
      if (result != OK || image->is_empty()) {
        UtilityFunctions::push_warning("MapCraft: ", pack_path, ": ", name,
                                       " cannot be decoded");
        return Ref<Material>();
      }
      image->generate_mipmaps();
      BaseMaterial3D::TextureParam target = BaseMaterial3D::TEXTURE_ALBEDO;
      if (slot == "normal") {
        target = BaseMaterial3D::TEXTURE_NORMAL;
        generated->set_feature(BaseMaterial3D::FEATURE_NORMAL_MAPPING, true);
      }
      if (slot == "roughness") {
        target = BaseMaterial3D::TEXTURE_ROUGHNESS;
        generated->set_roughness_texture_channel(
            BaseMaterial3D::TEXTURE_CHANNEL_RED);
      }
      if (slot == "metallic") {
        target = BaseMaterial3D::TEXTURE_METALLIC;
        generated->set_metallic_texture_channel(
            BaseMaterial3D::TEXTURE_CHANNEL_RED);
      }
      if (slot == "emission") {
        target = BaseMaterial3D::TEXTURE_EMISSION;
      }
      if (slot == "height") {
        target = BaseMaterial3D::TEXTURE_HEIGHTMAP;
        generated->set_feature(BaseMaterial3D::FEATURE_HEIGHT_MAPPING, true);
        generated->set_heightmap_scale(descriptor.get("height_scale", 1.0));
        generated->set_flag(BaseMaterial3D::FLAG_INVERT_HEIGHTMAP, descriptor.get("height_flip", false));
        generated->set_heightmap_deep_parallax(true);
      }
      if (target == BaseMaterial3D::TEXTURE_ALBEDO) {
        match_alpha(generated, image);
      }
      generated->set_texture(target, ImageTexture::create_from_image(image));
    }
    return generated;
  }

	Ref<Image> image;
	image.instantiate();
	Error err = FAILED;
	if (p_problem.is_empty()) {
		err = p_bytes[0] == 0x89 ? image->load_png_from_buffer(p_bytes) : image->load_jpg_from_buffer(p_bytes);
	}
	if (err != OK || image->is_empty()) {
		UtilityFunctions::push_warning("MapCraft: ", pack_path, ": ", p_name, " ", p_problem.is_empty() ? String("cannot be decoded") : p_problem, ", drawn as missing");
		return Ref<Material>();
	}
	image->generate_mipmaps();
	Ref<StandardMaterial3D> generated;
	generated.instantiate();
	match_alpha(generated, image);
	generated->set_texture(BaseMaterial3D::TEXTURE_ALBEDO, ImageTexture::create_from_image(image));
	return generated;
}

// True when the map's pack holds this model; r_node stays null when that entry fails.
bool Builder::pack_model(const String &p_path, Node3D *&r_node) {
	const String extension = p_path.get_extension().to_lower();
	if (extension != "glb" && extension != "gltf") {
		return false;
	}
	const String stem = ("models/" + p_path.get_basename()).to_lower();
	if (!models.has(stem)) {
		report(stem);
		PackedByteArray bytes;
		String problem;
		if (!pack.find(stem, bytes, problem)) {
			return false;
		}
		Node3D *model = problem.is_empty() ? load_glb(bytes) : nullptr;
		if (model == nullptr) {
			UtilityFunctions::push_warning("MapCraft: ", pack_path, ": ", stem, ".glb ", problem.is_empty() ? String("cannot be loaded") : problem);
		}
		models[stem] = model;
	}
	Node3D *model = models[stem];
	r_node = model != nullptr ? Object::cast_to<Node3D>(model->duplicate()) : nullptr;
	return true;
}

// Loads a model's glTF afresh, keeping which node each glTF node became, and applies the prop's mesh keys; null for animated models.
Node3D *Builder::edited_model(const String &p_path, bool p_packed, const Dictionary &p_properties, HashMap<Node *, String> &r_modes) {
	Ref<GLTFDocument> document;
	document.instantiate();
	Ref<GLTFState> state;
	state.instantiate();
	state->set_handle_binary_image(GLTFState::HANDLE_BINARY_EMBED_AS_UNCOMPRESSED);
	Error loaded = FAILED;
	if (p_packed) {
		PackedByteArray bytes;
		String problem;
		const String stem = ("models/" + p_path.trim_prefix("res://").get_basename()).to_lower();
		if (pack.find(stem, bytes, problem) && problem.is_empty()) {
			loaded = document->append_from_buffer(bytes, "", state);
		}
	} else {
		loaded = document->append_from_file(p_path, state);
	}
	if (loaded != OK || state->get_animations().size() > 0) {
		return nullptr;
	}
	Node *scene = document->generate_scene(state);
	Node3D *root = Object::cast_to<Node3D>(scene);
	if (root == nullptr) {
		if (scene != nullptr) {
			memdelete(scene);
		}
		return nullptr;
	}
	convert_importer_meshes(root);
	edit_meshes(state, root, p_properties, scale, r_modes);
	return root;
}

Ref<Material> Builder::variant(const String &p_a, const String &p_b, AntiTile p_mode, Vector2 &r_size) {
	Ref<Material> base = material(p_a, r_size);
	if ((p_b.is_empty() && p_mode == AntiTile::OFF) || base.is_null()) {
		return base;
	}
	const String key = surface_key(p_a, p_b, p_mode);
	if (variants.has(key)) {
		return variants[key];
	}
	variants[key] = base;
	Vector2 size_b;
	const Ref<Material> layer_b = p_b.is_empty() ? Ref<Material>() : material(p_b, size_b);
	String refused = p_a;
	String refusal = wrap_refusal(base);
	if (refusal.is_empty() && !p_b.is_empty()) {
		refused = p_b;
		refusal = wrap_refusal(layer_b);
	}
	if (!refusal.is_empty()) {
		UtilityFunctions::push_warning("MapCraft: ", refused, " cannot blend or hide tiling (", refusal, "); drawn as is");
		return base;
	}
	StandardMaterial3D *a = Object::cast_to<StandardMaterial3D>(base.ptr());
	StandardMaterial3D *b = Object::cast_to<StandardMaterial3D>(layer_b.ptr());
	const String filter = filter_group(a->get_texture_filter());
	const String filter_b = b != nullptr ? filter_group(b->get_texture_filter()) : filter;
	if (filter_b != filter) {
		UtilityFunctions::push_warning("MapCraft: ", p_b, " is drawn with ", p_a, "'s filtering in this blend");
	}
	const String path = String(SHADER_DIR) + String(b != nullptr ? "mapcraft_blend_" : "mapcraft_single_") + filter + ".gdshader";
	Ref<Shader> shader;
	if (ResourceLoader::get_singleton()->exists(path)) {
		shader = ResourceLoader::get_singleton()->load(path);
	}
	if (shader.is_null()) {
		if (!warned_missing_shaders) {
			UtilityFunctions::push_warning("MapCraft: ", path, " is missing; update the MapCraft addon");
			warned_missing_shaders = true;
		}
		return base;
	}
	Ref<ShaderMaterial> wrapped;
	wrapped.instantiate();
	wrapped->set_shader(shader);
	wrapped->set_next_pass(base->get_next_pass());
	copy_layer(wrapped, a, "_a");
	if (b != nullptr) {
		copy_layer(wrapped, b, "_b");
		// UVs are in layer A's texels; layer B keeps its own density unless it shares layer A's UVs.
		wrapped->set_shader_parameter("uv_ratio_b", linear_blend ? Vector2(1, 1) : r_size / size_b);
		wrapped->set_shader_parameter("linear_blend", linear_blend);
	}
	wrapped->set_shader_parameter("macro_amount", p_mode == AntiTile::OFF ? 0.0 : MACRO_AMOUNT);
	// Three blended taps of big nearest texels read as double images.
	wrapped->set_shader_parameter("hex_tiling", p_mode == AntiTile::HEX && filter == "linear" && filter_b == "linear");
	wrapped->set_shader_parameter("map_units", options.units_per_meter > 0.0 ? options.units_per_meter : 39.37);
	variants[key] = wrapped;
	return wrapped;
}

// An unlit copy of a material with its color multiplied by linear light.
Ref<BaseMaterial3D> unlit_copy(const Ref<Material> &p_base, const Vector3 &p_light) {
	Ref<BaseMaterial3D> unlit = p_base->duplicate();
	unlit->set_shading_mode(BaseMaterial3D::SHADING_MODE_UNSHADED);
	Color albedo = unlit->get_albedo().srgb_to_linear();
	albedo.r *= p_light.x;
	albedo.g *= p_light.y;
	albedo.b *= p_light.z;
	unlit->set_albedo(albedo.linear_to_srgb());
	return unlit;
}

// Where an entry of the map's vertex light starts in the texture every vertex-lit material reads, or -1 for one past its last row.
int64_t Builder::vertex_light_start(int64_t p_entry) {
	if (vertex_light_starts.is_empty()) {
		vertex_lit_slots = int64_t(ProjectSettings::get_singleton()->get_setting("rendering/limits/global_shader_variables/buffer_size", 65536)) / BUFFER_ENTRIES_PER_INSTANCE;
		PackedByteArray texels;
		for (const PackedByteArray &light : lighting.vertex_light) {
			const int64_t at = texels.size() / 4;
			const bool fits = at + light.size() / 4 <= int64_t(VERTEX_LIGHT_WIDTH) * VERTEX_LIGHT_ROWS;
			vertex_light_starts.push_back(fits ? at : -1);
			if (fits) {
				texels.append_array(light.slice(0, light.size() / 4 * 4));
			}
		}
		const int64_t filled = texels.size();
		const int64_t rows = (filled / 4 + VERTEX_LIGHT_WIDTH - 1) / VERTEX_LIGHT_WIDTH;
		texels.resize(rows * VERTEX_LIGHT_WIDTH * 4);
		if (texels.size() > filled) {
			memset(texels.ptrw() + filled, 0, texels.size() - filled);
		}
		if (rows > 0) {
			vertex_light_texture = ImageTexture::create_from_image(Image::create_from_data(VERTEX_LIGHT_WIDTH, int32_t(rows), false, Image::FORMAT_RGBE9995, texels));
		}
	}
	return vertex_light_texture.is_valid() ? vertex_light_starts[p_entry] : -1;
}

const char *VERTEX_LIT_SHADER = R"(shader_type spatial;
render_mode $modes;

const int LIGHT_WIDTH = $width;

group_uniforms surface;
uniform vec4 albedo : source_color = vec4(1.0);
uniform sampler2D albedo_texture : source_color, hint_default_white, $filter, $repeat;
uniform vec3 uv1_scale = vec3(1.0);
uniform vec3 uv1_offset = vec3(0.0);
uniform float alpha_scissor_threshold : hint_range(0.0, 1.0) = 0.5;

group_uniforms light;
uniform sampler2D light_texture : hint_default_white, filter_nearest, repeat_disable;
uniform float light_peak = 8.0;
uniform float light_gain = 1.0;
group_uniforms;
$offset int light_offset = 0;

varying vec3 baked_light;


void vertex() {
	UV = UV * uv1_scale.xy + uv1_offset.xy;
	int at = light_offset + int(UV2.x + 0.5);
	vec3 light = texelFetch(light_texture, ivec2(at % LIGHT_WIDTH, at / LIGHT_WIDTH), 0).rgb;
	baked_light = min(light, vec3(light_peak)) * light_gain;
}


void fragment() {
	vec4 color = albedo * texture(albedo_texture, UV);
	ALBEDO = color.rgb * baked_light;
$alpha}
)";

// A material drawn unlit by the baked light UV2 counts to from the instance's light_offset, or from p_offset in a material of its own.
Ref<Material> Builder::vertex_lit_material(const Ref<Material> &p_material, int64_t p_offset) {
	const uint64_t id = p_material->get_instance_id();
	if (p_offset < 0 && vertex_lit_materials.has(id)) {
		return vertex_lit_materials[id];
	}
	const BaseMaterial3D *base = Object::cast_to<BaseMaterial3D>(p_material.ptr());
	static const char *const CULL[] = { "cull_back", "cull_front", "cull_disabled" };
	static const char *const BLEND[] = { "blend_mix", "blend_add", "blend_sub", "blend_mul", "blend_premul_alpha" };
	static const char *const FILTER[] = { "filter_nearest", "filter_linear", "filter_nearest_mipmap", "filter_linear_mipmap", "filter_nearest_mipmap_anisotropic", "filter_linear_mipmap_anisotropic" };
	const BaseMaterial3D::Transparency transparency = base->get_transparency();
	String modes = String("unshaded, ") + CULL[CLAMP(int(base->get_cull_mode()), 0, 2)] + ", " + BLEND[CLAMP(int(base->get_blend_mode()), 0, 4)];
	if (transparency == BaseMaterial3D::TRANSPARENCY_ALPHA_DEPTH_PRE_PASS) {
		modes += ", depth_prepass_alpha";
	}
	if (base->get_flag(BaseMaterial3D::FLAG_DISABLE_FOG)) {
		modes += ", fog_disabled";
	}
	String alpha = transparency == BaseMaterial3D::TRANSPARENCY_DISABLED ? "" : "\tALPHA = color.a;\n";
	if (transparency == BaseMaterial3D::TRANSPARENCY_ALPHA_SCISSOR) {
		alpha += "\tALPHA_SCISSOR_THRESHOLD = alpha_scissor_threshold;\n";
	} else if (transparency == BaseMaterial3D::TRANSPARENCY_ALPHA_HASH) {
		alpha += "\tALPHA_HASH_SCALE = 1.0;\n";
	}
	const String filter = FILTER[CLAMP(int(base->get_texture_filter()), 0, 5)];
	const String repeat = base->get_flag(BaseMaterial3D::FLAG_USE_TEXTURE_REPEAT) ? "repeat_enable" : "repeat_disable";
	const String offset = p_offset < 0 ? "instance uniform" : "uniform";
	const String key = modes + filter + repeat + alpha + offset;
	if (!vertex_lit_shaders.has(key)) {
		Ref<Shader> shader;
		shader.instantiate();
		shader->set_code(String(VERTEX_LIT_SHADER).replace("$modes", modes).replace("$width", itos(VERTEX_LIGHT_WIDTH)).replace("$filter", filter).replace("$repeat", repeat).replace("$alpha", alpha).replace("$offset", offset));
		vertex_lit_shaders[key] = shader;
	}
	Ref<ShaderMaterial> lit;
	lit.instantiate();
	lit->set_shader(vertex_lit_shaders[key]);
	lit->set_name(base->get_name());
	lit->set_shader_parameter("albedo", base->get_albedo());
	lit->set_shader_parameter("albedo_texture", base->get_texture(BaseMaterial3D::TEXTURE_ALBEDO));
	lit->set_shader_parameter("uv1_scale", base->get_uv1_scale());
	lit->set_shader_parameter("uv1_offset", base->get_uv1_offset());
	lit->set_shader_parameter("alpha_scissor_threshold", base->get_alpha_scissor_threshold());
	lit->set_shader_parameter("light_texture", vertex_light_texture);
	lit->set_shader_parameter("light_peak", VERTEX_LIGHT_PEAK);
	lit->set_shader_parameter("light_gain", prelit_gain > 0.0 ? prelit_gain : 1.0);
	if (p_offset < 0) {
		vertex_lit_materials[id] = lit;
	} else {
		lit->set_shader_parameter("light_offset", p_offset);
	}
	return lit;
}

// Draws a model unlit by the light baked for each vertex, which UV2 counts into the entry its vertex_light key names.
void Builder::apply_vertex_light(Node3D *p_model, const Dictionary &p_properties) {
	const int64_t entry = p_properties.has("vertex_light") ? String(p_properties["vertex_light"]).to_int() : -1;
	if (entry < 0 || entry >= lighting.vertex_light.size()) {
		return;
	}
	const int64_t start = vertex_light_start(entry);
	if (start < 0) {
		return;
	}
	const int64_t count = lighting.vertex_light[entry].size() / 4;
	TypedArray<Node> meshes = p_model->find_children("*", "MeshInstance3D", true, false);
	for (int64_t i = 0; i < meshes.size(); i++) {
		MeshInstance3D *instance = Object::cast_to<MeshInstance3D>(meshes[i]);
		const Ref<Mesh> mesh = instance != nullptr ? instance->get_mesh() : Ref<Mesh>();
		if (mesh.is_null()) {
			continue;
		}
		HashMap<int, Ref<Material>> lit;
		for (int s = 0; s < mesh->get_surface_count(); s++) {
			const uint64_t key = mesh->get_instance_id() * 64 + uint64_t(s);
			if (!model_light_ids.has(key)) {
				const Array arrays = mesh->surface_get_arrays(s);
				const PackedVector2Array ids = arrays.size() == Mesh::ARRAY_MAX ? PackedVector2Array(arrays[Mesh::ARRAY_TEX_UV2]) : PackedVector2Array();
				int64_t last = -1;
				for (const Vector2 &id : ids) {
					// An id that is no count can never be in reach, so it is past every entry.
					last = id.x > -0.5 && id.x < 1e9 ? MAX(last, int64_t(id.x + 0.5)) : INT64_MAX;
				}
				model_light_ids[key] = last;
			}
			const int64_t last = model_light_ids[key];
			const Ref<Material> material = instance->get_active_material(s);
			if (last < 0 || Object::cast_to<BaseMaterial3D>(material.ptr()) == nullptr) {
				continue;
			}
			if (last >= count) {
				return;
			}
			lit[s] = material;
		}
		if (lit.is_empty()) {
			continue;
		}
		// ponytail: slots go first come first served; hand them to the most placed models if maps outgrow the buffer.
		const bool shared = vertex_lit_slots-- > 0;
		for (const KeyValue<int, Ref<Material>> &kv : lit) {
			instance->set_surface_override_material(kv.key, vertex_lit_material(kv.value, shared ? -1 : start));
		}
		if (shared) {
			instance->set_instance_shader_parameter("light_offset", start);
		}
	}
}

Ref<Material> Builder::prelit_material(const Ref<Material> &p_base, int p_slice) {
	const uint64_t key = p_base->get_instance_id() * 64 + uint64_t(p_slice);
	if (prelit_materials.has(key)) {
		return prelit_materials[key];
	}
	if (!prelit_pages.has(p_slice)) {
		const Ref<Image> image = p_slice * 4 < lighting.layers.size() ? Ref<Image>(lighting.layers[p_slice * 4]) : Ref<Image>();
		prelit_pages[p_slice] = image.is_valid() ? Ref<Texture2D>(ImageTexture::create_from_image(image)) : Ref<Texture2D>();
	}
	const Ref<Texture2D> page = prelit_pages[p_slice];
	Ref<Material> out = p_base;
	if (page.is_valid() && Object::cast_to<BaseMaterial3D>(p_base.ptr()) != nullptr) {
		Ref<BaseMaterial3D> unlit = unlit_copy(p_base, Vector3(prelit_gain, prelit_gain, prelit_gain));
		// The detail layer is the one slot that multiplies the albedo by a texture on UV2.
		unlit->set_feature(BaseMaterial3D::FEATURE_DETAIL, true);
		unlit->set_detail_uv(BaseMaterial3D::DETAIL_UV_2);
		unlit->set_detail_blend_mode(BaseMaterial3D::BLEND_MODE_MUL);
		unlit->set_texture(BaseMaterial3D::TEXTURE_DETAIL_ALBEDO, page);
		unlit->set_uv2_scale(Vector3(1, 1, 1));
		unlit->set_uv2_offset(Vector3());
		out = unlit;
	} else if (page.is_valid() && Object::cast_to<ShaderMaterial>(p_base.ptr()) != nullptr) {
		Ref<ShaderMaterial> unlit = p_base->duplicate();
		unlit->set_shader_parameter("prelit_lightmap", page);
		unlit->set_shader_parameter("prelit_gain", prelit_gain);
		out = unlit;
	}
	prelit_materials[key] = out;
	return out;
}

Ref<ShaderMaterial> Builder::embedded_shader(const Dictionary &p_node, Shader::Mode p_mode) {
	const Variant code = p_node.get("shader", Variant());
	if (code.get_type() != Variant::STRING) {
		return Ref<ShaderMaterial>();
	}
	const String source = code;
	if (source.utf8().length() > MAX_SHADER_SIZE) {
		UtilityFunctions::push_warning("MapCraft: an embedded shader is larger than 256 KiB and was skipped");
		return Ref<ShaderMaterial>();
	}
	const Variant params = p_node.get("shader_params", Variant());
	const String key = source + String("\n") + (params.get_type() == Variant::DICTIONARY ? JSON::stringify(params) : String());
	if (p_mode == Shader::MODE_SPATIAL && brush_shaders.has(key)) {
		return brush_shaders[key];
	}
	Ref<Shader> shader;
	shader.instantiate();
	shader->set_code(source);
	if (shader->get_mode() != p_mode) {
		UtilityFunctions::push_warning("MapCraft: an embedded shader is not a ", p_mode == Shader::MODE_SKY ? "sky" : "spatial", " shader and was skipped");
		return Ref<ShaderMaterial>();
	}
	Ref<ShaderMaterial> material;
	material.instantiate();
	material->set_shader(shader);
	set_shader_params(material, params);
	if (p_mode == Shader::MODE_SPATIAL) {
		brush_shaders[key] = material;
	}
	return material;
}

void Builder::set_shader_params(const Ref<ShaderMaterial> &p_material, const Variant &p_params) {
	if (p_params.get_type() != Variant::DICTIONARY) {
		return;
	}
	const Dictionary params = p_params;
	if (params.size() > MAX_SHADER_PARAMS) {
		UtilityFunctions::push_warning("MapCraft: an embedded shader has more than ", MAX_SHADER_PARAMS, " parameters; they were skipped");
		return;
	}
	HashMap<String, Dictionary> uniforms;
	const Array list = p_material->get_shader()->get_shader_uniform_list();
	for (int i = 0; i < list.size(); i++) {
		const Dictionary uniform = list[i];
		uniforms[String(uniform.get("name", ""))] = uniform;
	}
	const Array names = params.keys();
	for (int i = 0; i < names.size(); i++) {
		const String name = names[i];
		const Variant value = params[names[i]];
		const Dictionary *uniform = uniforms.getptr(name);
		const auto skip = [&](const String &p_why) {
			UtilityFunctions::push_warning("MapCraft: shader parameter ", name.left(64), " ", p_why, "; skipped");
		};
		if (uniform == nullptr) {
			skip("is not a uniform of the shader");
			continue;
		}
		const int type = int(uniform->get("type", Variant::NIL));
		const bool number = value.get_type() == Variant::FLOAT || value.get_type() == Variant::INT;
		Array numbers;
		bool vector = value.get_type() == Variant::ARRAY && Array(value).size() <= 4;
		if (vector) {
			numbers = value;
			for (int j = 0; j < numbers.size(); j++) {
				const Variant::Type t = numbers[j].get_type();
				vector = vector && (t == Variant::FLOAT || t == Variant::INT) && Math::is_finite(double(numbers[j]));
			}
		}
		const auto component = [&](int p_index) { return float(double(numbers[p_index])); };
		Variant converted;
		if (type == Variant::FLOAT && number && Math::is_finite(double(value))) {
			converted = double(value);
		} else if (type == Variant::INT && number && Math::is_finite(double(value)) && Math::abs(double(value)) < 2147483648.0) {
			converted = int64_t(double(value));
		} else if (type == Variant::BOOL && value.get_type() == Variant::BOOL) {
			converted = value;
		} else if (type == Variant::VECTOR2 && vector && numbers.size() == 2) {
			converted = Vector2(component(0), component(1));
		} else if (type == Variant::VECTOR3 && vector && numbers.size() == 3) {
			converted = Vector3(component(0), component(1), component(2));
		} else if (type == Variant::VECTOR4 && vector && numbers.size() == 4) {
			converted = Vector4(component(0), component(1), component(2), component(3));
		} else if (type == Variant::COLOR && vector && numbers.size() >= 3) {
			converted = Color(component(0), component(1), component(2), numbers.size() == 4 ? component(3) : 1.0f);
		} else if (type == Variant::OBJECT && value.get_type() == Variant::STRING && String(value).length() <= MAX_NAME_LENGTH && inside_folder(value)) {
			Vector2 size;
			const Ref<BaseMaterial3D> source = material(value, size);
			const Ref<Texture2D> texture = source.is_valid() ? source->get_texture(BaseMaterial3D::TEXTURE_ALBEDO) : Ref<Texture2D>();
			if (texture.is_null()) {
				skip("names a material with no picture");
				continue;
			}
			converted = texture;
		} else {
			skip("does not match the uniform's type");
			continue;
		}
		p_material->set_shader_parameter(name, converted);
	}
}

// Godot sorts blended meshes back to front as wholes, so their surfaces stay in small chunks; the addon's own shaders are opaque.
bool sorts_by_depth(const Ref<Material> &p_material) {
	if (const BaseMaterial3D *base = Object::cast_to<BaseMaterial3D>(p_material.ptr())) {
		return base->get_transparency() == BaseMaterial3D::TRANSPARENCY_ALPHA || base->get_transparency() == BaseMaterial3D::TRANSPARENCY_ALPHA_DEPTH_PRE_PASS;
	}
	const ShaderMaterial *shaded = Object::cast_to<ShaderMaterial>(p_material.ptr());
	return shaded != nullptr && shaded->get_shader().is_valid() && !shaded->get_shader()->get_path().begins_with(SHADER_DIR);
}

void Builder::set_chunk(const Vector3 &p_center) {
	const Vector3 c = (p_center / chunk_size).floor();
	const Vector3 s = (p_center / CHUNK_SIZE).floor();
	chunk = vformat("@%d,%d,%d", int64_t(c.x), int64_t(c.y), int64_t(c.z));
	sorted_chunk = chunk_size > CHUNK_SIZE ? vformat("@s%d,%d,%d", int64_t(s.x), int64_t(s.y), int64_t(s.z)) : chunk;
}

Ref<SurfaceTool> Builder::surface_for(Surfaces &p_surfaces, const String &p_key, const Ref<Material> &p_material) {
	const String key = p_key + (sorts_by_depth(p_material) ? sorted_chunk : chunk);
	surface_materials[key] = p_material;
	if (!p_surfaces.has(key)) {
		Ref<SurfaceTool> st;
		st.instantiate();
		st->begin(Mesh::PRIMITIVE_TRIANGLES);
		p_surfaces[key] = st;
	}
	return p_surfaces[key];
}

void Builder::add_displacement(const Dictionary &p_face, const Array &p_grid, Surfaces *p_surfaces, PackedVector3Array &r_triangles, uint64_t p_node, int p_index) {
	const int n = int(Math::round(Math::sqrt(double(p_grid.size()))));
	if (n < 2 || n * n != p_grid.size()) {
		return;
	}
	Vector<Vector3> map_points;
	PackedVector3Array points;
	for (int k = 0; k < p_grid.size(); k++) {
		Vector3 m = read_vec3(p_grid[k]);
		map_points.push_back(m);
		points.push_back(to_godot(m));
	}
	Vector<int> order;
	for (int j = 0; j + 1 < n; j++) {
		for (int i = 0; i + 1 < n; i++) {
			const int a = j * n + i, b = a + 1, c = a + n + 1, d = a + n;
			// Same alternating diagonals as the editor, reversed because Godot's front is clockwise.
			const int tris[6] = { a, c, b, a, d, c };
			const int flipped[6] = { a, d, b, b, d, c };
			for (int t : (i + j) % 2 == 0 ? tris : flipped) {
				order.push_back(t);
			}
		}
	}
	for (int k : order) {
		r_triangles.push_back(points[k]);
	}
	String name = p_face.get("material", "");
	if (p_surfaces == nullptr || name.to_lower().begins_with("tools/")) {
		return;
	}
	const AntiTile mode = anti_tile_of(p_face);
	const Dictionary disp = p_face.get("disp", Dictionary());
	const String layer = blend_layer_of(name, disp);
	Vector2 size;
	const Ref<Material> mat = variant(name, layer, mode, size);
	const Lighting::Face *baked = lit ? lighting.faces.getptr(Lighting::key(p_node, uint32_t(p_index))) : nullptr;
	const String slice = baked != nullptr ? "#lm" + itos(baked->slice) : String();
	Ref<SurfaceTool> st = surface_for(*p_surfaces, surface_key(name, layer, mode) + slice, mat);
	Vector<float> weights;
	// A blend that fell back draws the face's own material, which may read COLOR itself.
	if (!layer.is_empty() && mat != materials[name]) {
		const Array blend = disp.get("blend", Array());
		weights.resize(p_grid.size());
		for (int k = 0; k < p_grid.size(); k++) {
			const double w = k < blend.size() ? double(blend[k]) : 0.0;
			weights.write[k] = Math::is_finite(w) ? CLAMP(w, 0.0, 1.0) : 0.0;
		}
	}
	Dictionary u = p_face.get("u", Dictionary());
	Dictionary v = p_face.get("v", Dictionary());
	Vector3 u_axis = read_vec3(u.get("axis", Array()));
	Vector3 v_axis = read_vec3(v.get("axis", Array()));
	double u_scale = u.get("scale", 1.0), v_scale = v.get("scale", 1.0);
	double u_offset = u.get("offset", 0.0), v_offset = v.get("offset", 0.0);
	u_scale = u_scale == 0.0 ? 1.0 : u_scale;
	v_scale = v_scale == 0.0 ? 1.0 : v_scale;
	// Vertices moved along the face keep the texture and luxels of where they started, as in Source.
	const Array flat = p_face.get("disp_uv_vertices", Array());
	for (int k : order) {
		const int i = k % n, j = k / n;
		Vector3 du = points[j * n + MIN(i + 1, n - 1)] - points[j * n + MAX(i - 1, 0)];
		Vector3 dv = points[MIN(j + 1, n - 1) * n + i] - points[MAX(j - 1, 0) * n + i];
		const Vector3 &m = map_points[k];
		const Vector3 t = flat.size() == p_grid.size() ? read_vec3(flat[k]) : m;
		st->set_normal(du.cross(dv).normalized());
		st->set_uv(Vector2((t.dot(u_axis) / u_scale + u_offset) / size.x, (t.dot(v_axis) / v_scale + v_offset) / size.y));
		if (!weights.is_empty()) {
			st->set_color(Color(1, 1, 1, weights[k]));
		}
		if (baked != nullptr) {
			const float *r = baked->uv;
			st->set_uv2(Vector2(r[0] * t.x + r[1] * t.y + r[2] * t.z + r[3], r[4] * t.x + r[5] * t.y + r[6] * t.z + r[7]));
		}
		st->add_vertex(points[k]);
	}
}

bool passes_players(const Dictionary &p_face) {
	return String(Dictionary(p_face.get("attrs", Dictionary())).get("collision", "")) == "none";
}

bool Builder::add_brush(const Dictionary &p_brush, Surfaces *p_surfaces, Vector<Shape> *p_hulls, bool p_world, bool p_occluder, bool p_solid) {
	const bool trimesh = p_world && trimesh_world;
	Array faces = p_brush.get("faces", Array());
	bool displaced = false;
	for (int i = 0; i < faces.size(); i++) {
		const Dictionary face = faces[i];
		displaced = displaced || face.has("disp_vertices");
		// One clip face hides the whole brush, as in the editor.
		if (equal_ignore_ascii_case(String(face.get("material", "")), "tools/clip")) {
			p_surfaces = nullptr;
		}
	}
	AABB bounds;
	bool first = true;
	for (int i = 0; i < faces.size(); i++) {
		Array polygon = Dictionary(faces[i]).get("polygon", Array());
		for (int j = 0; j < polygon.size(); j++) {
			Vector3 p = read_vec3(polygon[j]);
			if (first) {
				bounds = AABB(p, Vector3());
				first = false;
			} else {
				bounds.expand_to(p);
			}
		}
	}
	if (first || outside_cordons(bounds)) {
		return false;
	}
	set_chunk(bounds.get_center());
	// SourceGD's occluders: large closed world brushes that are opaque on every side.
	bool occludes = p_occluder && !displaced && p_surfaces != nullptr && faces.size() >= 4;
	Vector<PackedVector3Array> occluder_faces;

	PackedVector3Array hull;
	PackedVector3Array triangles;
	bool collides = false;
	const uint64_t node_id = uint64_t(int64_t(p_brush.get("id", -1)));
	const Ref<ShaderMaterial> shaded = p_surfaces != nullptr ? embedded_shader(p_brush, Shader::MODE_SPATIAL) : Ref<ShaderMaterial>();
	for (int i = 0; i < faces.size(); i++) {
		Dictionary face = faces[i];
		Array polygon = face.get("polygon", Array());
		Array grid = face.get("disp_vertices", Array());
		const bool passes = p_solid && passes_players(face);
		// A displaced brush is only its displaced faces, as Source compiles it.
		if (displaced) {
			PackedVector3Array unused;
			add_displacement(face, grid, p_surfaces, passes ? unused : triangles, node_id, i);
			continue;
		}
		if (polygon.size() < 3) {
			continue;
		}
		Vector<Vector3> map_points;
		PackedVector3Array points;
		for (int j = 0; j < polygon.size(); j++) {
			Vector3 p = read_vec3(polygon[j]);
			map_points.push_back(p);
			points.push_back(to_godot(p));
		}
		hull.append_array(points);
		collides = collides || !passes;
		occluder_faces.push_back(points);
		// The editor marks faces hidden between touching brushes; they would only add seams.
		if (bool(face.get("covered", false))) {
			continue;
		}
		for (int k = 1; trimesh && !passes && k + 1 < points.size(); k++) {
			triangles.push_back(points[0]);
			triangles.push_back(points[k + 1]);
			triangles.push_back(points[k]);
		}
		String name = face.get("material", "");
		// Hammer's tools/ materials (nodraw, skip, clip, trigger) collide but are never drawn.
		if (p_surfaces == nullptr || name.to_lower().begins_with("tools/")) {
			occludes = false;
			continue;
		}

		const AntiTile mode = anti_tile_of(face);
		Vector2 size;
		Ref<Material> face_material = variant(name, String(), mode, size);
		const StandardMaterial3D *standard = Object::cast_to<StandardMaterial3D>(face_material.ptr());
		const bool opaque = face_material.is_null() || (standard != nullptr && standard->get_transparency() == BaseMaterial3D::TRANSPARENCY_DISABLED);
		occludes = occludes && shaded.is_null() && opaque;
		const Lighting::Face *baked = lit ? lighting.faces.getptr(Lighting::key(node_id, uint32_t(i))) : nullptr;
		// Faces on each lightmap slice get surfaces of their own, which make_mesh gives meshes of their own.
		const String slice = baked != nullptr ? "#lm" + itos(baked->slice) : String();
		Ref<SurfaceTool> st = shaded.is_valid()
				? surface_for(*p_surfaces, "shader:" + itos(shaded->get_instance_id()) + slice, shaded)
				: surface_for(*p_surfaces, surface_key(name, String(), mode) + slice, face_material);
		Dictionary u = face.get("u", Dictionary());
		Dictionary v = face.get("v", Dictionary());
		Vector3 u_axis = read_vec3(u.get("axis", Array()));
		Vector3 v_axis = read_vec3(v.get("axis", Array()));
		double u_scale = u.get("scale", 1.0), v_scale = v.get("scale", 1.0);
		double u_offset = u.get("offset", 0.0), v_offset = v.get("offset", 0.0);
		if (u_scale == 0.0) {
			u_scale = 1.0;
		}
		if (v_scale == 0.0) {
			v_scale = 1.0;
		}
		Vector3 normal = newell_normal(points);
		auto vertex = [&](int k) {
			const Vector3 &m = map_points[k];
			st->set_normal(phong != nullptr ? phong->normal(m, normal) : normal);
			st->set_uv(Vector2((m.dot(u_axis) / u_scale + u_offset) / size.x, (m.dot(v_axis) / v_scale + v_offset) / size.y));
			if (baked != nullptr) {
				const float *r = baked->uv;
				st->set_uv2(Vector2(r[0] * m.x + r[1] * m.y + r[2] * m.z + r[3], r[4] * m.x + r[5] * m.y + r[6] * m.z + r[7]));
			}
			st->add_vertex(points[k]);
		};
		// Polygons are counter-clockwise seen from outside; Godot treats clockwise as front.
		for (int k = 1; k + 1 < points.size(); k++) {
			vertex(0);
			vertex(k + 1);
			vertex(k);
		}
	}
	const Vector3 extent = bounds.size;
	const double second = MAX(MIN(extent.x, extent.y), MIN(MAX(extent.x, extent.y), extent.z));
	if (occludes && occluder_faces.size() == faces.size() && second * scale >= 2.0) {
		for (const PackedVector3Array &polygon : occluder_faces) {
			const int base = occluder_points.size();
			occluder_points.append_array(polygon);
			for (int k = 1; k + 1 < polygon.size(); k++) {
				occluder_indices.append_array(PackedInt32Array({ base, base + k + 1, base + k }));
			}
		}
	}
	if (trimesh) {
		world_triangles.append_array(triangles);
		return true;
	}
	if (p_hulls != nullptr && (collides || !p_world) && hull.size() >= 4 && !twins.has(node_id)) {
		p_hulls->push_back(Shape{ hull, false, false, !collides });
	}
	// Displaced world faces share one mesh, whose inner edges cannot catch a player crossing from one to the next.
	if (p_world) {
		world_triangles.append_array(triangles);
	} else if (p_hulls != nullptr && triangles.size() >= 3) {
		p_hulls->push_back(Shape{ triangles, true });
	}
	return true;
}

void Builder::gather_solids(const Dictionary &p_node, Vector<Solid> &r_solids, int p_depth) const {
	const String type = p_node.get("type", "");
	if (p_depth > MAX_DEPTH || type == "entity" || type == "prefab") {
		return;
	}
	const Array children = p_node.get("children", Array());
	for (int i = 0; i < children.size(); i++) {
		gather_solids(children[i], r_solids, p_depth + 1);
	}
	if (type != "brush") {
		return;
	}
	Solid solid;
	solid.id = uint64_t(int64_t(p_node.get("id", -1)));
	bool collides = false;
	const Array faces = p_node.get("faces", Array());
	for (int i = 0; i < faces.size(); i++) {
		const Dictionary face = faces[i];
		if (face.has("disp_vertices")) {
			return;
		}
		const Array polygon = face.get("polygon", Array());
		PackedVector3Array points;
		for (int j = 0; j < polygon.size(); j++) {
			points.push_back(read_vec3(polygon[j]));
		}
		if (points.size() < 3) {
			continue;
		}
		collides = collides || !passes_players(face);
		solid.planes.push_back(Plane(newell_normal(points), points[0]));
		solid.points.append_array(points);
	}
	if (!collides || solid.points.size() < 4) {
		return;
	}
	solid.lo = solid.hi = solid.points[0];
	Vector3 center;
	for (const Vector3 &p : solid.points) {
		solid.lo = solid.lo.min(p);
		solid.hi = solid.hi.max(p);
		center += p / double(solid.points.size());
	}
	for (Plane &plane : solid.planes) {
		if (plane.distance_to(center) > 0.0) {
			plane = -plane;
		}
	}
	r_solids.push_back(solid);
}

// One corner of each world brush, which is near enough to count chunks by.
void Builder::gather_brush_corners(const Dictionary &p_node, PackedVector3Array &r_corners, int p_depth) const {
	const String type = p_node.get("type", "");
	if (p_depth > MAX_DEPTH || type == "entity" || type == "prefab") {
		return;
	}
	const Array children = p_node.get("children", Array());
	for (int i = 0; i < children.size(); i++) {
		gather_brush_corners(children[i], r_corners, p_depth + 1);
	}
	const Array faces = type == "brush" ? Array(p_node.get("faces", Array())) : Array();
	const Array polygon = faces.is_empty() ? Array() : Array(Dictionary(faces[0]).get("polygon", Array()));
	if (!polygon.is_empty()) {
		r_corners.push_back(read_vec3(polygon[0]));
	}
}

void Builder::size_chunks(const Dictionary &p_world) {
	PackedVector3Array corners;
	gather_brush_corners(p_world, corners, 0);
	for (chunk_size = CHUNK_SIZE; chunk_size < CHUNK_SIZE * 64.0; chunk_size *= 2.0) {
		HashSet<int64_t> chunks;
		for (const Vector3 &corner : corners) {
			const Vector3i c = Vector3i((corner / chunk_size).floor());
			chunks.insert((int64_t(c.x) & 0x1fffff) << 42 | (int64_t(c.y) & 0x1fffff) << 21 | (int64_t(c.z) & 0x1fffff));
		}
		if (chunks.size() <= MAX_CHUNKS) {
			break;
		}
	}
}

void Builder::find_twins(const Dictionary &p_world) {
	// Map units: how far apart two brushes' bounds, and a corner past a plane, still count as the same.
	const double bounds_slack = 0.04, plane_slack = 0.2;
	Vector<Solid> solids;
	gather_solids(p_world, solids, 0);
	const auto cell = [](const Vector3 &p_at, int p_x, int p_y, int p_z) {
		const Vector3i c = Vector3i(p_at.floor()) + Vector3i(p_x, p_y, p_z);
		return (int64_t(c.x) & 0x1fffff) << 42 | (int64_t(c.y) & 0x1fffff) << 21 | (int64_t(c.z) & 0x1fffff);
	};
	HashMap<int64_t, Vector<int>> cells;
	for (int i = 0; i < solids.size(); i++) {
		cells[cell(solids[i].lo, 0, 0, 0)].push_back(i);
	}
	const auto encloses = [&](const Solid &p_outer, const Solid &p_inner) {
		for (const Plane &plane : p_outer.planes) {
			for (const Vector3 &p : p_inner.points) {
				if (plane.distance_to(p) > plane_slack) {
					return false;
				}
			}
		}
		return true;
	};
	for (int i = 0; i < solids.size(); i++) {
		const Solid &a = solids[i];
		for (int n = 0; n < 27 && !twins.has(a.id); n++) {
			const Vector<int> *near = cells.getptr(cell(a.lo, n % 3 - 1, n / 3 % 3 - 1, n / 9 - 1));
			for (int k = 0; near != nullptr && k < near->size(); k++) {
				const int j = (*near)[k];
				const Solid &b = solids[j];
				if (j == i || b.lo.distance_squared_to(a.lo) >= bounds_slack || b.hi.distance_squared_to(a.hi) >= bounds_slack || !encloses(b, a)) {
					continue;
				}
				// Of two alike, the first stays.
				if (j < i || !encloses(a, b)) {
					twins.insert(a.id);
					break;
				}
			}
		}
	}
}

MeshInstance3D *Builder::make_mesh(Surfaces &p_surfaces, const Vector3 &p_offset) {
	// Godot gives a mesh instance one lightmap slice, so surfaces split off by chunk and slice; -1 is unlit.
	RBMap<String, std::pair<int, Ref<ArrayMesh>>> meshes;
	for (KeyValue<String, Ref<SurfaceTool>> &kv : p_surfaces) {
		const int cut = kv.key.rfind("@");
		const String base = cut >= 0 ? kv.key.left(cut) : kv.key;
		const int at = base.rfind("#lm");
		const int slice = at >= 0 ? base.substr(at + 3).to_int() : -1;
		const String group = (cut >= 0 ? kv.key.substr(cut) : String()) + "#" + itos(slice);
		if (!meshes.has(group)) {
			Ref<ArrayMesh> mesh;
			mesh.instantiate();
			meshes.insert(group, { slice, mesh });
		}
		Ref<ArrayMesh> mesh = meshes[group].second;
		kv.value->generate_tangents();
		kv.value->commit(mesh);
		int surface = mesh->get_surface_count() - 1;
		mesh->surface_set_name(surface, base);
		const Ref<Material> *mat = surface_materials.getptr(kv.key);
		if (mat != nullptr && mat->is_valid()) {
			mesh->surface_set_material(surface, prelit_gain > 0.0 && slice >= 0 ? prelit_material(*mat, slice) : *mat);
		}
	}
	MeshInstance3D *first = nullptr;
	int count = 0;
	for (const KeyValue<String, std::pair<int, Ref<ArrayMesh>>> &kv : meshes) {
		MeshInstance3D *mi = memnew(MeshInstance3D);
		mi->set_mesh(kv.value.second);
		if (first == nullptr) {
			first = mi;
			mi->set_name("Mesh");
			mi->set_position(-p_offset);
		} else {
			mi->set_name("Chunk" + itos(++count));
			first->add_child(mi);
		}
		if (kv.value.first >= 0 && prelit_gain <= 0.0) {
			lightmap_users.push_back({ mi, kv.value.first });
		}
	}
	if (first == nullptr) {
		first = memnew(MeshInstance3D);
		first->set_name("Mesh");
	}
	return first;
}

void Builder::load_lighting() {
	PackedByteArray bytes;
	String from = pack_path;
	if (!pack.lighting(bytes)) {
		// A plain .mcmap finds the .mclight the editor bakes beside it.
		from = options.source_path.get_basename() + ".mclight";
		if (options.source_path.is_empty() || options.source_path.get_extension().to_lower() == "mcpck" || !FileAccess::file_exists(from)) {
			return;
		}
		bytes = FileAccess::get_file_as_bytes(from);
		lighting_file = from;
	}
	String error;
	if (lighting.parse(bytes, error) != OK) {
		UtilityFunctions::push_error("MapCraft: the baked lighting in ", from, " ", error, ", so the map uses realtime lighting");
		lighting = Lighting();
		return;
	}
	lit = true;
}

void Builder::load_sky() {
	PackedByteArray bytes;
	if (!pack.sky(bytes)) {
		return;
	}
	String error;
	if (sky.parse(bytes, error) != OK) {
		UtilityFunctions::push_error("MapCraft: the sky in ", pack_path, " ", error, ", so the map's sky faces are not drawn");
		sky = SkyData();
	}
}

// The tree and every cluster's PVS as textures, so the sky window finds the cluster of what lies behind it.
void Builder::add_sky_pvs(MapCraftSkyView *p_view, const PackedFloat32Array &p_planes) {
	const int64_t nodes = sky.children.size() / 2;
	const int64_t leaves = sky.clusters.size();
	const int64_t columns = MAX_SKY_TREE_COLUMNS;
	if (sky.pvs_clusters <= 0 || nodes <= 0 || leaves <= 0 || p_planes.size() < nodes * 4 || nodes > columns * MAX_SKY_VIS_SIDE / 2 || leaves > columns * MAX_SKY_VIS_SIDE) {
		return;
	}
	const int64_t node_rows = (nodes + columns - 1) / columns;
	PackedFloat32Array tree;
	tree.resize(columns * node_rows * 2 * 4);
	tree.fill(0.0f);
	for (int64_t i = 0; i < nodes; i++) {
		const int64_t plane_at = ((i / columns) * 2 * columns + i % columns) * 4;
		const int64_t child_at = plane_at + columns * 4;
		for (int k = 0; k < 4; k++) {
			tree.set(plane_at + k, p_planes[i * 4 + k]);
		}
		tree.set(child_at, float(sky.children[i * 2]));
		tree.set(child_at + 1, float(sky.children[i * 2 + 1]));
	}
	const int64_t leaf_rows = (leaves + columns - 1) / columns;
	PackedFloat32Array leaf_clusters;
	leaf_clusters.resize(columns * leaf_rows);
	leaf_clusters.fill(-1.0f);
	for (int64_t i = 0; i < leaves; i++) {
		leaf_clusters.set(i, float(sky.clusters[i]));
	}
	const Ref<ImageTexture> tree_texture = ImageTexture::create_from_image(Image::create_from_data(int(columns), int(node_rows * 2), false, Image::FORMAT_RGBAF, tree.to_byte_array()));
	const Ref<ImageTexture> leaf_texture = ImageTexture::create_from_image(Image::create_from_data(int(columns), int(leaf_rows), false, Image::FORMAT_RF, leaf_clusters.to_byte_array()));
	const Ref<ImageTexture> pvs_texture = ImageTexture::create_from_image(Image::create_from_data((sky.pvs_clusters + 7) / 8, sky.pvs_clusters, false, Image::FORMAT_R8, sky.pvs));
	for (const Ref<ShaderMaterial> &material : { p_view->get_sky_window_material(), p_view->get_sky_2d_material() }) {
		if (material.is_null()) {
			continue;
		}
		material->set_shader_parameter("vis_tree", tree_texture);
		material->set_shader_parameter("vis_leaves", leaf_texture);
		material->set_shader_parameter("sky_pvs", pvs_texture);
		material->set_shader_parameter("vis_headnode", sky.headnode);
		material->set_shader_parameter("has_sky_pvs", true);
	}
}

void Builder::add_sky() {
	if (sky.faces.is_empty()) {
		return;
	}
	const Ref<Shader> shader = ResourceLoader::get_singleton()->load(String(SHADER_DIR) + "mapcraft_sky_window.gdshader");
	if (shader.is_null()) {
		UtilityFunctions::push_warning("MapCraft: ", SHADER_DIR, " has no sky window shader, so the map's sky faces are not drawn");
		return;
	}
	Ref<Texture2D> pictures[6];
	bool has_pictures = sky_shader.is_valid();
	for (int i = 0; i < 6 && has_pictures; i++) {
		pictures[i] = sky_shader->get_shader_parameter(SKY_FACES[i]);
		has_pictures = pictures[i].is_valid();
	}
	Ref<ImageTexture> vis;
	if (sky.vis_width > 0 && sky.vis_rows > 0) {
		vis = ImageTexture::create_from_image(Image::create_from_data(sky.vis_width, sky.vis_rows, false, Image::FORMAT_RG8, sky.vis));
	}
	const auto window_material = [&]() {
		Ref<ShaderMaterial> material;
		material.instantiate();
		material->set_shader(shader);
		// First among transparents, or it paints over glass in front of it.
		material->set_render_priority(Material::RENDER_PRIORITY_MIN);
		for (int i = 0; i < 6 && has_pictures; i++) {
			material->set_shader_parameter(SKY_FACES[i], pictures[i]);
		}
		material->set_shader_parameter("has_sky_faces", has_pictures);
		material->set_shader_parameter("sky_vis", vis);
		material->set_shader_parameter("has_sky_vis", vis.is_valid());
		return material;
	};
	MapCraftSkyView *view = memnew(MapCraftSkyView);
	view->set_name("SkyView");
	add(root, view, false);
	view->set_units_per_meter(1.0 / scale);
	view->set_sky_window_material(window_material());
	// toolsskybox2d never shows the 3D skybox, so its faces get a material of their own.
	for (const bool flat_sky : { false, true }) {
		PackedVector3Array positions;
		PackedVector3Array normals;
		PackedVector2Array hidden;
		PackedFloat32Array reaches;
		PackedInt32Array indices;
		for (const SkyData::Face &face : sky.faces) {
			if (face.flat_sky != flat_sky) {
				continue;
			}
			const int base = positions.size();
			for (int k = 0; k < face.points.size(); k++) {
				positions.push_back(to_godot(face.points[k]));
				normals.push_back(TO_GODOT.xform(face.normals[k]).normalized());
				hidden.push_back(Vector2(face.depth < 0.0f ? -1.0f : face.depth * scale, face.row));
				reaches.push_back(face.reach * scale);
			}
			for (int k = 1; k + 1 < face.points.size(); k++) {
				indices.push_back(base);
				indices.push_back(base + k);
				indices.push_back(base + k + 1);
			}
		}
		if (indices.is_empty()) {
			continue;
		}
		AABB bounds(positions[0], Vector3());
		for (const Vector3 &p : positions) {
			bounds.expand_to(p);
		}
		const Vector3 center = bounds.get_center();
		for (Vector3 &p : positions) {
			p -= center;
		}
		Array arrays;
		arrays.resize(Mesh::ARRAY_MAX);
		arrays[Mesh::ARRAY_VERTEX] = positions;
		arrays[Mesh::ARRAY_NORMAL] = normals;
		// The depth a face may hide and its vis row go in UV2, its displacement's reach in CUSTOM0.
		arrays[Mesh::ARRAY_TEX_UV2] = hidden;
		arrays[Mesh::ARRAY_CUSTOM0] = reaches;
		arrays[Mesh::ARRAY_INDEX] = indices;
		Ref<ArrayMesh> mesh;
		mesh.instantiate();
		mesh->add_surface_from_arrays(Mesh::PRIMITIVE_TRIANGLES, arrays, Array(), Dictionary(), BitField<Mesh::ArrayFormat>(uint64_t(Mesh::ARRAY_CUSTOM_R_FLOAT) << Mesh::ARRAY_FORMAT_CUSTOM0_SHIFT));
		if (flat_sky) {
			view->set_sky_2d_material(window_material());
		}
		mesh->surface_set_material(0, flat_sky ? view->get_sky_2d_material() : view->get_sky_window_material());
		MeshInstance3D *window = memnew(MeshInstance3D);
		window->set_name(flat_sky ? "SkyWindow2D" : "SkyWindow");
		window->set_mesh(mesh);
		window->set_position(center);
		// The sun has to shine through the sky ceiling.
		window->set_cast_shadows_setting(GeometryInstance3D::SHADOW_CASTING_SETTING_OFF);
		window->set_gi_mode(GeometryInstance3D::GI_MODE_DISABLED);
		add(view, window, false);
	}
	if (vis.is_valid()) {
		PackedFloat32Array planes = sky.planes;
		for (int64_t i = 0; i + 3 < planes.size(); i += 4) {
			const Vector3 normal = TO_GODOT.xform(Vector3(planes[i], planes[i + 1], planes[i + 2]));
			planes[i] = normal.x;
			planes[i + 1] = normal.y;
			planes[i + 2] = normal.z;
			planes[i + 3] = float(planes[i + 3] * scale);
		}
		view->set_vis_headnode(sky.headnode);
		view->set_vis_planes(planes);
		view->set_vis_children(sky.children);
		view->set_vis_clusters(sky.clusters);
		add_sky_pvs(view, planes);
	}
	if (skybox == nullptr) {
		return;
	}
	Vector3 origin;
	parse_vec3(sky_camera.get("origin", ""), origin);
	double size = String(sky_camera.get("scale", "16")).to_float();
	if (!Math::is_finite(size) || size <= 0.0) {
		size = 16.0;
	}
	// Source's skybox camera bakes out to (point - origin) * scale.
	skybox->set_transform(Transform3D(Basis().scaled(Vector3(size, size, size)), -to_godot(origin) * size));
	quiet_skybox(skybox);
	view->set_skybox(view->get_path_to(skybox));
	view->set_sky_fog(sky_camera);
	const Ref<Shader> behind = ResourceLoader::get_singleton()->load(String(SHADER_DIR) + "mapcraft_sky_view.gdshader");
	if (has_pictures && world_sky.is_valid() && behind.is_valid()) {
		// Source draws the 3D skybox behind the whole view, so the world's sky samples the view's renders too.
		Ref<ShaderMaterial> material;
		material.instantiate();
		material->set_shader(behind);
		for (int i = 0; i < 6; i++) {
			material->set_shader_parameter(SKY_FACES[i], pictures[i]);
		}
		world_sky->set_material(material);
		// The material reads POSITION and gets view uniforms every frame, so realtime radiance would redraw each frame.
		world_sky->set_process_mode(Sky::PROCESS_MODE_INCREMENTAL);
		world_sky->set_radiance_size(Sky::RADIANCE_SIZE_128);
	}
}

void Builder::add_lightmap() {
	LightmapGI *gi = memnew(LightmapGI);
	gi->set_name("BakedLighting");
	gi->set_directional(true);
	add(root, gi, false);
	Ref<LightmapGIData> data;
	data.instantiate();
	data->set_uses_spherical_harmonics(true);
	// The L1 bands are stored divided by L0 the way Godot 4.4's baker packs them; this internal flag says so.
	data->set("_uses_packed_directional", true);
	Ref<TextureLayered> texture = lighting.texture;
	if (options.imported_lighting && !lighting_file.is_empty()) {
		Ref<TextureLayered> imported = ResourceLoader::get_singleton()->load(lighting_file, "TextureLayered");
		if (imported.is_valid()) {
			texture = imported;
		} else {
			UtilityFunctions::push_warning("MapCraft: ", lighting_file, " is not imported, so its lighting keeps texels only when imported with a GPU");
		}
	}
	TypedArray<TextureLayered> textures;
	textures.push_back(texture);
	data->set_lightmap_textures(textures);
	AABB bounds;
	bool first = true;
	for (const std::pair<MeshInstance3D *, int> &user : lightmap_users) {
		data->add_user(gi->get_path_to(user.first), Rect2(0, 0, 1, 1), user.second, -1);
		Transform3D to_root;
		for (Node *n = user.first; n != nullptr && n != root; n = n->get_parent()) {
			if (Node3D *n3 = Object::cast_to<Node3D>(n)) {
				to_root = n3->get_transform() * to_root;
			}
		}
		const AABB box = to_root.xform(user.first->get_aabb());
		bounds = first ? box : bounds.merge(box);
		first = false;
	}
	// Godot culls a lightmap by its probe bounds, and drops empty probe data's bounds, so one tetrahedron spans the map.
	bounds = bounds.grow(1.0);
	const Vector3 lo = bounds.position;
	const Vector3 hi = bounds.get_end();
	Dictionary probes;
	probes["bounds"] = bounds;
	probes["points"] = PackedVector3Array({ lo, Vector3(hi.x * 3.0 - lo.x * 2.0, lo.y, lo.z), Vector3(lo.x, hi.y * 3.0 - lo.y * 2.0, lo.z), Vector3(lo.x, lo.y, hi.z * 3.0 - lo.z * 2.0) });
	PackedColorArray sh;
	sh.resize(36);
	sh.fill(Color(0, 0, 0, 0));
	probes["sh"] = sh;
	probes["tetrahedra"] = PackedInt32Array({ 0, 1, 2, 3 });
	// One BSP node whose both sides lead to tetrahedron 0, encoded as -1.
	probes["bsp"] = PackedInt32Array({ 0, 0, 0, 0, -1, -1 });
	probes["interior"] = false;
	probes["baked_exposure"] = 1.0;
	data->set("probe_data", probes);
	gi->set_light_data(data);
}

void Builder::add_shapes(Node *p_parent, const Vector<Shape> &p_hulls, const Vector3 &p_offset) {
	for (const Shape &hull : p_hulls) {
		if (hull.passes) {
			continue;
		}
		PackedVector3Array points;
		for (const Vector3 &p : hull.points) {
			points.push_back(p - p_offset);
		}
		CollisionShape3D *cs = memnew(CollisionShape3D);
		cs->set_name("Brush" + itos(++brush_count));
		if (hull.triangles) {
			Ref<ConcavePolygonShape3D> shape;
			shape.instantiate();
			shape->set_faces(points);
			// Brush faces are one-sided like Source's; inside faces catch a hull crossing a ridge.
			shape->set_backface_collision_enabled(hull.two_sided);
			cs->set_shape(shape);
		} else {
			Ref<ConvexPolygonShape3D> shape;
			shape.instantiate();
			shape->set_points(points);
			cs->set_shape(shape);
		}
		add(p_parent, cs, false);
	}
}

void Builder::walk(const Dictionary &p_node, int p_depth) {
	if (p_depth > MAX_DEPTH) {
		return;
	}
	nodes_done++;
	report();
	String type = p_node.get("type", "");
	if (type == "brush") {
		add_brush(p_node, &world_surfaces, &world_hulls, true, true);
		return;
	}
	if (type == "entity") {
		add_entity(p_node);
		return;
	}
	if (type == "prefab") {
		add_prefab(p_node);
		return;
	}
	if (type == "layer" && bool(p_node.get("omit_from_export", false))) {
		return;
	}
	if (type == "layer" || type == "group") {
		add_container(p_node, p_depth);
		return;
	}
	Array children = p_node.get("children", Array());
	for (int i = 0; i < children.size(); i++) {
		walk(children[i], p_depth + 1);
	}
}

bool Builder::read_phong(const Dictionary &p_node, Phong &r_phong) const {
	Array pairs = p_node.get("properties", Array());
	bool on = false;
	double angle = 89.0;
	for (int i = 0; i < pairs.size(); i++) {
		Array pair = pairs[i];
		if (pair.size() != 2) {
			continue;
		}
		if (String(pair[0]) == "_phong") {
			on = String(pair[1]).strip_edges() == "1";
		} else if (String(pair[0]) == "_phong_angle" && String(pair[1]).strip_edges().is_valid_float()) {
			angle = String(pair[1]).strip_edges().to_float();
		}
	}
	if (!on) {
		return false;
	}
	r_phong.cos = Math::cos(Math::deg_to_rad(CLAMP(angle, 0.0, 180.0))) - 1e-6;
	Array children = p_node.get("children", Array());
	for (int i = 0; i < children.size(); i++) {
		gather_phong(children[i], r_phong, 1);
	}
	return true;
}

void Builder::gather_phong(const Dictionary &p_node, Phong &r_phong, int p_depth) const {
	String type = p_node.get("type", "");
	if (p_depth > MAX_DEPTH || type == "entity" || type == "prefab") {
		return;
	}
	Array children = p_node.get("children", Array());
	for (int i = 0; i < children.size(); i++) {
		gather_phong(children[i], r_phong, p_depth + 1);
	}
	Array faces = p_node.get("faces", Array());
	for (int i = 0; type == "brush" && i < faces.size(); i++) {
		Array polygon = Dictionary(faces[i]).get("polygon", Array());
		PackedVector3Array points;
		for (int j = 0; j < polygon.size(); j++) {
			points.push_back(to_godot(read_vec3(polygon[j])));
		}
		if (points.size() < 3) {
			continue;
		}
		const Vector3 normal = newell_normal(points);
		for (int j = 0; j < polygon.size(); j++) {
			Vector<Vector3> &seen = r_phong.at[Phong::key(read_vec3(polygon[j]))];
			bool known = false;
			for (const Vector3 &n : seen) {
				known = known || n.dot(normal) > 0.999999;
			}
			if (!known) {
				seen.push_back(normal);
			}
		}
	}
}

void Builder::add_container(const Dictionary &p_node, int p_depth) {
	Node3D *node = memnew(Node3D);
	String name = String(p_node.get("name", "")).validate_node_name();
	node->set_name(name.is_empty() ? String(p_node.get("type", "")).capitalize() : name);
	Node3D *outer = parent;
	Node3D *outer_group = group;
	Surfaces surfaces = world_surfaces;
	Surfaces decals = decal_surfaces;
	Vector<Shape> hulls = world_hulls;
	world_surfaces.clear();
	decal_surfaces.clear();
	world_hulls.clear();
	parent = node;
	group = String(p_node.get("type", "")) == "group" ? node : nullptr;
	Array children = p_node.get("children", Array());
	for (int i = 0; i < children.size(); i++) {
		walk(children[i], p_depth + 1);
	}
	finish_brushes(node, "Mesh", "Collision", false);
	parent = outer;
	group = outer_group;
	world_surfaces = surfaces;
	decal_surfaces = decals;
	world_hulls = hulls;
	if (node->get_child_count() == 0) {
		if (skybox == node) {
			skybox = nullptr;
		}
		memdelete(node);
		return;
	}
	add(parent, node, true);
}

void Builder::finish_brushes(Node3D *p_into, const String &p_mesh, const String &p_collision, bool p_root) {
	if (!world_surfaces.is_empty()) {
		MeshInstance3D *mesh = make_mesh(world_surfaces, Vector3());
		mesh->set_name(p_mesh);
		add(p_into, mesh, false);
	}
	if (!decal_surfaces.is_empty()) {
		MeshInstance3D *decals = make_mesh(decal_surfaces, Vector3());
		decals->set_name("Decals");
		decals->set_cast_shadows_setting(GeometryInstance3D::SHADOW_CASTING_SETTING_OFF);
		for (int i = 0; i < decals->get_child_count(); i++) {
			if (GeometryInstance3D *chunk_mesh = Object::cast_to<GeometryInstance3D>(decals->get_child(i))) {
				chunk_mesh->set_cast_shadows_setting(GeometryInstance3D::SHADOW_CASTING_SETTING_OFF);
			}
		}
		add(p_into, decals, false);
	}
	if (p_root && !world_triangles.is_empty()) {
		world_hulls.push_back(Shape{ world_triangles, true, !trimesh_world });
	}
	if (p_root && !occluder_indices.is_empty()) {
		Ref<ArrayOccluder3D> occluder;
		occluder.instantiate();
		occluder->set_arrays(occluder_points, occluder_indices);
		OccluderInstance3D *occluders = memnew(OccluderInstance3D);
		occluders->set_name("Occluders");
		occluders->set_occluder(occluder);
		add(p_into, occluders, false);
	}
	if (options.collision && !world_hulls.is_empty()) {
		StaticBody3D *body = memnew(StaticBody3D);
		body->set_name(p_collision);
		add(p_into, body, false);
		add_shapes(body, world_hulls, Vector3());
	}
}

void Builder::add_decal(const Dictionary &p_entity, const Dictionary &p_properties) {
	const String name = String(p_properties.get("material", "")).strip_edges();
	Vector2 size;
	const Ref<Material> base = material(name, size);
	if (base.is_null()) {
		return;
	}
	const int order = CLAMP(String(p_properties.get("order", "0")).to_int(), 0, MAX_DECAL_ORDER);
	const String key = surface_key(name, String(), AntiTile::OFF) + "~" + itos(order);
	if (!decal_materials.has(key)) {
		// SourceGD's overlay rule: the surface's own material, drawn after it in the decal's order.
		Ref<Material> drawn = base->duplicate();
		drawn->set_render_priority(1 + order);
		decal_materials[key] = drawn;
	}
	const Array polygons = p_entity.get("decal_polygons", Array());
	for (int i = 0; i < polygons.size(); i++) {
		if (polygons[i].get_type() != Variant::DICTIONARY) {
			continue;
		}
		const Dictionary piece = polygons[i];
		const Array corners = piece.get("points", Array());
		const Array uvs = piece.get("uvs", Array());
		if (corners.size() < 3 || uvs.size() != corners.size()) {
			continue;
		}
		const Vector3 normal = read_vec3(piece.get("normal", Array())).normalized();
		Vector<Vector3> map_points;
		AABB bounds;
		for (int k = 0; k < corners.size(); k++) {
			const Vector3 p = read_vec3(corners[k]);
			if (k == 0) {
				bounds = AABB(p, Vector3());
			} else {
				bounds.expand_to(p);
			}
			map_points.push_back(p);
		}
		if (outside_cordons(bounds)) {
			continue;
		}
		set_chunk(bounds.get_center());
		const Lighting::Face *baked = nullptr;
		if (lit && piece.has("brush")) {
			baked = lighting.faces.getptr(Lighting::key(uint64_t(int64_t(piece["brush"])), uint32_t(int64_t(piece.get("face", 0)))));
		}
		const String slice = baked != nullptr ? "#lm" + itos(baked->slice) : String();
		Ref<SurfaceTool> st = surface_for(decal_surfaces, key + slice, decal_materials[key]);
		auto vertex = [&](int k) {
			const Vector3 &m = map_points[k];
			const Array uv = uvs[k].get_type() == Variant::ARRAY ? Array(uvs[k]) : Array();
			st->set_normal(TO_GODOT.xform(normal));
			st->set_uv(uv.size() == 2 ? Vector2(double(uv[0]), double(uv[1])) : Vector2());
			if (baked != nullptr) {
				const float *r = baked->uv;
				st->set_uv2(Vector2(r[0] * m.x + r[1] * m.y + r[2] * m.z + r[3], r[4] * m.x + r[5] * m.y + r[6] * m.z + r[7]));
			}
			st->add_vertex(to_godot(m + normal * DECAL_LIFT));
		};
		for (int k = 1; k + 1 < map_points.size(); k++) {
			vertex(0);
			vertex(k + 1);
			vertex(k);
		}
	}
}

void Builder::add_entity(const Dictionary &p_entity) {
	String classname = p_entity.get("classname", "");
	Array pairs = p_entity.get("properties", Array());
	Dictionary properties;
	for (int i = 0; i < pairs.size(); i++) {
		Array pair = pairs[i];
		if (pair.size() == 2) {
			properties[String(pair[0])] = String(pair[1]);
		}
	}
	Array brushes = p_entity.get("children", Array());
	bool solid = !brushes.is_empty();
	struct Restore {
		const Phong *&slot;
		const Phong *outer;
		~Restore() { slot = outer; }
	} restore{ phong, phong };
	Phong own_phong;
	phong = read_phong(p_entity, own_phong) ? &own_phong : nullptr;
	if (classname == "sky_camera" && skybox == nullptr && group != nullptr && options.prefabs_above.is_empty()) {
		skybox = group;
		sky_camera = properties;
	}
	Dictionary config;
	if (options.entity_map.is_valid()) {
		config = options.entity_map->entity_config(classname, solid);
	} else {
		config["node"] = solid ? "area" : "marker";
	}
	String kind = config.get("node", "");
	if (kind == "skip") {
		return;
	}
	if (!solid && p_entity.has("decal_polygons")) {
		add_decal(p_entity, properties);
		return;
	}
	if (kind == "world") {
		for (int i = 0; i < brushes.size(); i++) {
			add_brush(brushes[i], &world_surfaces, &world_hulls, true);
		}
		return;
	}
	if (kind == "environment") {
		add_environment(properties);
		return;
	}

	Node3D *node = nullptr;
	if (kind == "scene" || kind == "model") {
		String path = config.get("scene", "");
		bool loadable = !path.is_empty();
		bool packed = false;
		if (kind == "model") {
			const String model = String(properties.get(config.get("key", "model"), "")).strip_edges().replace("\\", "/");
			const String relative = model.begins_with("res://") ? model.substr(6) : model.trim_prefix("/");
			path = "res://" + relative;
			loadable = inside_folder(relative);
			packed = loadable && pack_model(relative, node);
		}
		Ref<PackedScene> scene;
		if (loadable && !packed) {
			scene = ResourceLoader::get_singleton()->load(path);
		}
		if (scene.is_valid()) {
			node = Object::cast_to<Node3D>(scene->instantiate());
		}
		HashMap<Node *, String> mesh_modes;
		if (node != nullptr && kind == "model" && has_mesh_keys(properties)) {
			Node3D *edited = edited_model(path, packed, properties, mesh_modes);
			if (edited != nullptr) {
				memdelete(node);
				node = edited;
			}
		}
		if (node == nullptr) {
			UtilityFunctions::push_warning("MapCraft: ", classname, " has no usable scene ", path, "; using a Node3D");
		}
		const String animation = String(properties.get("animation", "")).strip_edges();
		if (node != nullptr && kind == "model" && !animation.is_empty()) {
			autoplay(node, animation, String(properties.get("animation_loop", "")).strip_edges().to_lower());
		}
		if (node != nullptr && kind == "model") {
			add_model_collision(node, String(properties.get("collision", "convex")).strip_edges().to_lower(), config, mesh_modes, model_shapes);
			apply_vertex_light(node, properties);
			apply_fade(node, properties, scale);
		}
	}
	const bool passable = solid && String(properties.get("collision", "")).strip_edges().to_lower() == "none";
	if (node == nullptr) {
		if (kind == "area") {
			node = memnew(Area3D);
		} else if (kind == "static" && !passable) {
			node = memnew(StaticBody3D);
		} else if (kind == "node" || kind == "static" || kind == "scene" || kind == "model") {
			node = memnew(Node3D);
		} else {
			node = memnew(Marker3D);
		}
	}

	if (CollisionObject3D *body = Object::cast_to<CollisionObject3D>(node)) {
		if (config.has("collision_layer")) {
			body->set_collision_layer(int64_t(config["collision_layer"]));
		}
		if (config.has("collision_mask")) {
			body->set_collision_mask(int64_t(config["collision_mask"]));
		}
	}

	String name = config.get("name", "");
	if (name.is_empty()) {
		name = properties.get("targetname", "");
	}
	if (name.is_empty()) {
		name = classname;
	}
	node->set_name(name.validate_node_name());

	if (solid) {
		Surfaces surfaces;
		Vector<Shape> hulls;
		const bool visible = (kind == "static" || bool(config.get("visible", false))) && String(properties.get("visible", "")).strip_edges() != "0";
		for (int i = 0; i < brushes.size(); i++) {
			add_brush(brushes[i], visible ? &surfaces : nullptr, &hulls, false, false, kind != "area");
		}
		if (hulls.is_empty()) {
			memdelete(node);
			return;
		}
		AABB box(hulls[0].points[0], Vector3());
		for (const Shape &h : hulls) {
			for (const Vector3 &p : h.points) {
				box.expand_to(p);
			}
		}
		Vector3 center = box.get_center();
		node->set_position(center);
		if (!surfaces.is_empty()) {
			MeshInstance3D *mesh = make_mesh(surfaces, center);
			apply_render_color(mesh, properties);
			node->add_child(mesh);
		}
		if (Object::cast_to<CollisionObject3D>(node) != nullptr) {
			add_shapes(node, hulls, center);
		}
	} else {
		Vector3 origin;
		parse_vec3(properties.get("origin", ""), origin);
		if (outside_cordons(AABB(origin, Vector3()))) {
			memdelete(node);
			return;
		}
		Vector3 angles;
		if (!parse_vec3(properties.get("angles", ""), angles) && properties.has("angle")) {
			angles.y = String(properties["angle"]).to_float();
		}
		Basis basis = godot_basis(map_angles(angles));
		if (kind == "model") {
			double size = String(properties.get("scale", properties.get("modelscale", "1"))).to_float();
			basis.scale(Vector3(1, 1, 1) * (size > 0.0 ? size : 1.0));
		} else {
			// Godot nodes look down -Z; the entity's forward is +X in map space.
			basis = basis * Basis(Vector3(0, 1, 0), -Math_PI / 2.0);
		}
		node->set_transform(Transform3D(basis, to_godot(origin)));
	}

	if (bool(config.get("properties", true))) {
		Array strings = config.get("strings", Array());
		Array keys = properties.keys();
		for (int i = 0; i < keys.size(); i++) {
			String key = keys[i];
			if (key == "origin" || key == "angles" || key == "angle" || key == "classname") {
				continue;
			}
			Variant value = strings.has(key) ? Variant(properties[key]) : typed_value(key, properties[key]);
			node->set_meta(meta_name(key), value);
		}
	}
	Dictionary meta = config.get("meta", Dictionary());
	Array meta_keys = meta.keys();
	for (int i = 0; i < meta_keys.size(); i++) {
		node->set_meta(meta_name(meta_keys[i]), meta[meta_keys[i]]);
	}

	add(bool(config.get("root", false)) ? root : parent, node, true);
	if (options.on_entity) {
		options.on_entity(node, classname, properties);
	}
}

void Builder::add_prefab(const Dictionary &p_prefab) {
	Vector3 origin = read_vec3(p_prefab.get("origin", Array()));
	if (outside_cordons(AABB(origin, Vector3()))) {
		return;
	}
	String path = p_prefab.get("path", "");
	if (!path.is_absolute_path()) {
		path = options.source_path.get_base_dir().path_join(path);
	}
	path = path.simplify_path();
	// Built from the file's bytes: ResourceLoader would follow a .remap or .import file beside the path, or one a mounted pack added, to any scene, scripts and all.
	const String here = options.source_path.simplify_path();
	String refusal;
	if (path.get_extension().to_lower() != "mcmap") {
		refusal = "is not a map";
	} else if (path == here || options.prefabs_above.has(path)) {
		refusal = "contains itself";
	} else if (options.prefabs_above.size() >= MAX_PREFAB_DEPTH) {
		refusal = "is nested over " + itos(MAX_PREFAB_DEPTH) + " deep";
	} else if (*prefab_budget <= 0) {
		refusal = "is past the map's " + itos(MAX_PREFABS) + " prefab copies";
	}
	const Basis turn = map_angles(read_vec3(p_prefab.get("angles", Array())));
	Node3D *instance = nullptr;
	if (refusal.is_empty()) {
		--*prefab_budget;
		MapCraftBuildOptions nested = options;
		nested.source_path = path;
		nested.prefabs_above.push_back(here);
		nested.prefab_budget = prefab_budget;
		nested.own_nodes = false;
		nested.on_entity = nullptr;
		nested.on_progress = nullptr;
		nested.prefab_frame = options.prefab_frame * Transform3D(turn, origin);
		instance = memnew(Node3D);
		instance->set_name(path.get_file().get_basename().validate_node_name());
		Dictionary doc;
		Error err = mapcraft_read_map(path, doc, refusal);
		if (err == OK) {
			apply_overrides(doc, p_prefab.get("overrides", Array()), nested.prefab_frame);
			err = mapcraft_build(doc, instance, nested, refusal);
		}
		if (err != OK) {
			memdelete(instance);
			instance = nullptr;
		}
	}
	if (instance == nullptr) {
		UtilityFunctions::push_warning("MapCraft: prefab ", path, " ", refusal, "; left out");
		return;
	}
	instance->set_transform(Transform3D(godot_basis(turn), to_godot(origin)));
	add(parent, instance, true);
}

void Builder::add_environment(const Dictionary &p_properties) {
	has_environment = true;
	const auto bounded = [&](const String &key, double fallback, double minimum, double maximum) {
		if (!p_properties.has(key)) { return fallback; }
		const String raw = String(p_properties[key]).strip_edges();
		const double value = raw.is_valid_float() ? raw.to_float() : NAN;
		if (!Math::is_finite(value)) {
			UtilityFunctions::push_warning("MapCraft: light_environment ", key, " must be finite and between ", minimum, " and ", maximum, "; using ", fallback);
			return fallback;
		}
		if (value < minimum || value > maximum) {
			UtilityFunctions::push_warning("MapCraft: light_environment ", key, " ", value, " is outside ", minimum, " to ", maximum, "; using ", CLAMP(value, minimum, maximum));
			return CLAMP(value, minimum, maximum);
		}
		return value;
	};
	const auto enabled = [&](const String &key, bool fallback) {
		if (!p_properties.has(key)) { return fallback; }
		const String value = String(p_properties[key]).strip_edges().to_lower();
		if (value == "-1" || value == "auto") { return fallback; }
		if (value.is_valid_float()) { const double number = value.to_float(); return Math::is_finite(number) ? number != 0.0 : fallback; }
		return value != "0" && value != "false" && value != "off" && !value.is_empty();
	};
	const auto environment_color = [&](const String &key, const Color &fallback) {
		if (!p_properties.has(key)) { return fallback; }
		Vector3 rgb;
		if (!parse_vec3(p_properties[key], rgb) || !rgb.is_finite() || rgb.x < 0 || rgb.y < 0 || rgb.z < 0 || rgb.x > 255 || rgb.y > 255 || rgb.z > 255) {
			UtilityFunctions::push_warning("MapCraft: light_environment ", key, " must have finite color components from 0 to 255; using defaults");
			return fallback;
		}
		return Color(rgb.x / 255.0, rgb.y / 255.0, rgb.z / 255.0);
	};
	// Source writes its sun and sky light as "r g b brightness", 255 being full.
	const auto source_light = [&](const String &key, Color &r_color, double &r_energy) {
		const PackedFloat64Array v = String(p_properties.get(key, "")).split_floats(" ", false);
		if (v.size() < 4 || !Math::is_finite(v[0] + v[1] + v[2] + v[3])) { return false; }
		r_color = Color(CLAMP(v[0], 0.0, 255.0) / 255.0, CLAMP(v[1], 0.0, 255.0) / 255.0, CLAMP(v[2], 0.0, 255.0) / 255.0);
		r_energy = CLAMP(v[3], 0.0, 255.0 * 64.0) / 255.0;
		return true;
	};
	Color horizon = environment_color("sky_horizon_color", Color(0.72, 0.8, 0.88));
	Ref<ProceduralSkyMaterial> sky_material;
	sky_material.instantiate();
	sky_material->set_sky_top_color(environment_color("sky_top_color", Color(0.3, 0.48, 0.75)));
	sky_material->set_sky_horizon_color(horizon);
	sky_material->set_ground_horizon_color(horizon);
	sky_material->set_ground_bottom_color(environment_color("ground_color", Color(0.2, 0.21, 0.23)));
	sky_material->set_sky_curve(bounded("sky_curve", 0.15, 0.001, 1.0));
	sky_material->set_ground_curve(bounded("ground_curve", 0.02, 0.001, 1.0));
	sky_material->set_sky_energy_multiplier(bounded("sky_energy_multiplier", 1.0, 0.0, 64.0));
	sky_material->set_ground_energy_multiplier(bounded("ground_energy_multiplier", 1.0, 0.0, 64.0));
	Ref<Sky> sky;
	sky.instantiate();
	if (sky_shader.is_valid()) {
		sky->set_material(sky_shader);
		world_sky = sky;
	} else {
		sky->set_material(sky_material);
	}

	Ref<Environment> environment;
	environment.instantiate();
	environment->set_background(Environment::BG_SKY);
	environment->set_sky(sky);
	environment->set_ambient_source(Environment::AMBIENT_SOURCE_SKY);
	environment->set_ambient_light_energy(bounded("ambient_energy", 1.0, 0.0, 64.0));
	Color source_color;
	double source_energy = 0.0;
	if (p_properties.has("ambient_color")) {
		environment->set_ambient_source(Environment::AMBIENT_SOURCE_COLOR);
		environment->set_ambient_light_color(environment_color("ambient_color", Color(1, 1, 1)));
	} else if (source_light("_ambient", source_color, source_energy)) {
		environment->set_ambient_source(Environment::AMBIENT_SOURCE_COLOR);
		environment->set_ambient_light_color(source_color);
		environment->set_ambient_light_energy(source_energy);
	}
	environment->set_reflection_source(Environment::REFLECTION_SOURCE_SKY);

	String tone = String(p_properties.get("tonemap_mode", "2")).strip_edges().to_lower();
	Environment::ToneMapper mapper = Environment::TONE_MAPPER_FILMIC;
	if (tone == "0" || tone == "linear") { mapper = Environment::TONE_MAPPER_LINEAR; }
	else if (tone == "1" || tone == "reinhardt") { mapper = Environment::TONE_MAPPER_REINHARDT; }
	else if (tone == "3" || tone == "aces") { mapper = Environment::TONE_MAPPER_ACES; }
	else if (tone == "4" || tone == "agx") { mapper = Environment::TONE_MAPPER_AGX; }
	else if (tone != "2" && tone != "filmic") { UtilityFunctions::push_warning("MapCraft: unsupported tonemap_mode ", tone, "; using filmic"); }
	environment->set_tonemapper(mapper);
	environment->set_tonemap_exposure(bounded("tonemap_exposure", 1.0, 0.0, 64.0));
	environment->set_tonemap_white(bounded("tonemap_white", 1.0, 0.001, 64.0));
	environment->set_adjustment_enabled(enabled("adjustment_enabled", false));
	environment->set_adjustment_brightness(bounded("adjustment_brightness", 1.0, 0.0, 8.0));
	environment->set_adjustment_contrast(bounded("adjustment_contrast", 1.0, 0.0, 8.0));
	environment->set_adjustment_saturation(bounded("adjustment_saturation", 1.0, 0.0, 8.0));
	environment->set_glow_enabled(enabled("glow_enabled", false));
	environment->set_glow_intensity(bounded("glow_intensity", 0.3, 0.0, 8.0));
	environment->set_glow_strength(bounded("glow_strength", 1.0, 0.0, 2.0));
	environment->set_glow_bloom(bounded("glow_bloom", 0.0, 0.0, 1.0));
	environment->set_glow_hdr_bleed_threshold(bounded("glow_hdr_threshold", 1.0, 0.0, 64.0));
	environment->set_glow_hdr_bleed_scale(bounded("glow_hdr_scale", 2.0, 0.0, 4.0));
	environment->set_glow_hdr_luminance_cap(bounded("glow_hdr_luminance_cap", 12.0, 0.0, 256.0));
	environment->set_glow_mix(bounded("glow_mix", 0.05, 0.0, 1.0));
	const String blend = String(p_properties.get("glow_blend_mode", "1")).strip_edges().to_lower();
	Environment::GlowBlendMode glow_blend = Environment::GLOW_BLEND_MODE_SCREEN;
	if (blend == "0" || blend == "additive") { glow_blend = Environment::GLOW_BLEND_MODE_ADDITIVE; }
	else if (blend == "2" || blend == "softlight") { glow_blend = Environment::GLOW_BLEND_MODE_SOFTLIGHT; }
	else if (blend == "3" || blend == "replace") { glow_blend = Environment::GLOW_BLEND_MODE_REPLACE; }
	else if (blend == "4" || blend == "mix") { glow_blend = Environment::GLOW_BLEND_MODE_MIX; }
	else if (blend != "1" && blend != "screen") { UtilityFunctions::push_warning("MapCraft: unsupported glow_blend_mode ", blend, "; using screen"); }
	environment->set_glow_blend_mode(glow_blend);
	const double fog = bounded("fog_density", 0.0, 0.0, 1.0);
	const double height_density = bounded("fog_height_density", 0.0, -16.0, 16.0);
	environment->set_fog_enabled(enabled("fog_enabled", fog > 0.0 || height_density != 0.0));
	const String fog_mode = String(p_properties.get("fog_mode", "0")).strip_edges().to_lower();
	const bool depth = fog_mode == "depth" || (fog_mode.is_valid_float() && fog_mode.to_float() == 1.0);
	if (!depth && fog_mode != "exponential" && !(fog_mode.is_valid_float() && fog_mode.to_float() == 0.0)) {
		UtilityFunctions::push_warning("MapCraft: unsupported fog_mode ", fog_mode, "; using exponential");
	}
	// Godot's set_fog_mode resets the density, so the density goes in after it.
	environment->set_fog_mode(depth ? Environment::FOG_MODE_DEPTH : Environment::FOG_MODE_EXPONENTIAL);
	environment->set_fog_density(fog);
	environment->set_fog_depth_curve(bounded("fog_depth_curve", 1.0, 0.00001, 16.0));
	environment->set_fog_depth_begin(bounded("fog_depth_begin", 10.0, 0.0, 4000.0));
	environment->set_fog_depth_end(bounded("fog_depth_end", 100.0, 0.0, 4000.0));
	environment->set_fog_height(bounded("fog_height", 0.0, -1024.0, 1024.0));
	environment->set_fog_height_density(height_density);
	environment->set_fog_aerial_perspective(bounded("fog_aerial_perspective", 0.0, 0.0, 1.0));
	environment->set_fog_light_color(environment_color("fog_color", horizon));
	environment->set_fog_light_energy(bounded("fog_light_energy", 1.0, 0.0, 64.0));
	environment->set_fog_sun_scatter(bounded("fog_sun_scatter", 0.0, 0.0, 1.0));
	environment->set_fog_sky_affect(bounded("fog_sky_affect", 1.0, 0.0, 1.0));
	WorldEnvironment *world = memnew(WorldEnvironment);
	world->set_name("WorldEnvironment");
	world->set_environment(environment);
	if (enabled("auto_exposure", false)) {
		// Brightens a dark view by up to auto_exposure_max times and never darkens one, like Source's eye adaptation.
		const double luminance = bounded("auto_exposure_luminance", 0.055, 0.001, 64.0);
		Ref<CameraAttributesPractical> attributes;
		attributes.instantiate();
		attributes->set_auto_exposure_enabled(true);
		attributes->set_auto_exposure_scale(luminance);
		attributes->set_auto_exposure_speed(bounded("auto_exposure_speed", 1.0, 0.01, 64.0));
		const double per_luminance = attributes->get_exposure_sensitivity() / 0.125;
		attributes->set_auto_exposure_min_sensitivity(luminance / bounded("auto_exposure_max", 2.0, 1.0, 64.0) * per_luminance);
		attributes->set_auto_exposure_max_sensitivity(luminance * per_luminance);
		world->set_camera_attributes(attributes);
	}
	add(root, world, false);

	DirectionalLight3D *sun = memnew(DirectionalLight3D);
	sun->set_name("Sun");
	Vector3 angles(50.0, 135.0, 0.0);
	Vector3 parsed_angles;
	if (p_properties.has("angles")) {
		if (parse_vec3(p_properties["angles"], parsed_angles) && parsed_angles.is_finite() && Math::abs(parsed_angles.x) <= 360000 && Math::abs(parsed_angles.y) <= 360000) { angles = parsed_angles; }
		else { UtilityFunctions::push_warning("MapCraft: light_environment invalid sun angles; using 50 135 0"); }
	}
	// Source's pitch key counts downward as negative, the opposite of angles.
	if (String(p_properties.get("pitch", "")).strip_edges().is_valid_float()) { angles.x = -number_key(p_properties, "pitch", 0.0); }
	// The sun shines down its -Z, which points along the entity's facing like a marker's.
	sun->set_transform(Transform3D(godot_basis(map_angles(angles)) * Basis(Vector3(0, 1, 0), -Math_PI / 2.0), Vector3()));
	Color sun_color;
	double sun_energy = 0.0;
	if (!source_light("_light", sun_color, sun_energy)) {
		sun_color = Color(1.0, 0.96, 0.9);
		sun_energy = 1.0;
	}
	sun->set_color(environment_color("sun_color", sun_color));
	sun->set_param(Light3D::PARAM_ENERGY, bounded("sun_energy", sun_energy, 0.0, 64.0));
	sun->set_shadow(number_key(p_properties, "shadows", 1.0) != 0.0);
	sun->set_param(Light3D::PARAM_SHADOW_MAX_DISTANCE, bounded("shadow_distance", 1000.0, 1.0, 8192.0));
	// Baked lighting already holds the sun, so it lights only what moves, such as players.
	if (lit) {
		sun->set_bake_mode(Light3D::BAKE_STATIC);
	}
	add(root, sun, false);
}

Error Builder::build(const Dictionary &p_doc, String &r_error) {
	if (String(p_doc.get("format", "")) != "mapcraft.map") {
		r_error = "not a MapCraft map";
		return ERR_FILE_UNRECOGNIZED;
	}
	if (!options.source_path.is_empty()) {
		pack_path = options.source_path.get_basename() + ".mcpck";
		if (options.source_path.get_extension().to_lower() == "mcpck") {
			pack_path = options.source_path;
		} else if (!FileAccess::file_exists(pack_path) && FileAccess::file_exists(options.source_path.get_basename() + ".mcpack")) {
			pack_path = options.source_path.get_basename() + ".mcpack";
		}
		String error;
		if (FileAccess::file_exists(pack_path) && pack.open(pack_path, error) != OK) {
			UtilityFunctions::push_error("MapCraft: ", pack_path, " ", error, ", so the map uses stock materials and models");
		}
		if (options.prefabs_above.is_empty()) {
			begin_step("Reading baked lighting");
			load_lighting();
			load_sky();
		}
	}
	Dictionary map = p_doc.get("map", Dictionary());
	Array cordon_list = map.get("cordons", Array());
	for (int i = 0; i < cordon_list.size(); i++) {
		Dictionary c = cordon_list[i];
		if (bool(c.get("active", false))) {
			Dictionary b = c.get("bounds", Dictionary());
			Vector3 lo = read_vec3(b.get("min", Array()));
			cordons.push_back(AABB(lo, read_vec3(b.get("max", Array())) - lo));
		}
	}
	const Dictionary world_node = map.get("root", Dictionary());
	if (options.prefabs_above.is_empty()) {
		sky_shader = embedded_shader(world_node, Shader::MODE_SKY);
	}
	parent = root;
	if (read_phong(world_node, world_phong)) {
		phong = &world_phong;
	}
	trimesh_world = options.trimesh_collision || (options.entity_map.is_valid() && options.entity_map->get_trimesh_collision());
	Dictionary world_keys;
	const Array world_pairs = world_node.get("properties", Array());
	for (int i = 0; i < world_pairs.size(); i++) {
		const Array pair = world_pairs[i];
		if (pair.size() == 2) {
			world_keys[String(pair[0])] = String(pair[1]).strip_edges().to_lower();
		}
	}
	const String collision = world_keys.get("collision", "");
	if (collision == "convex" || collision == "trimesh") {
		trimesh_world = collision == "trimesh";
	}
	if (lit && String(world_keys.get("lightmap_mode", "")) == "unshaded") {
		const double gain = number_key(world_keys, "lightmap_gain", 1.0);
		prelit_gain = Math::is_finite(gain) ? CLAMP(gain, 0.01, 64.0) : 1.0;
	}
	linear_blend = String(world_keys.get("texture_blend", "")) == "linear";
	if (!trimesh_world && options.collision) {
		find_twins(world_node);
	}
	size_chunks(world_node);
	nodes_total = count_nodes(world_node, 0);
	begin_step("Building world");
	walk(world_node, 0);
	if (!has_environment && options.prefabs_above.is_empty() && options.entity_map.is_valid() && options.entity_map->get_default_environment()) {
		add_environment(Dictionary());
	}
	if (!has_environment && sky_shader.is_valid()) {
		world_sky.instantiate();
		world_sky->set_material(sky_shader);
		Ref<Environment> environment;
		environment.instantiate();
		environment->set_background(Environment::BG_SKY);
		environment->set_sky(world_sky);
		environment->set_ambient_source(Environment::AMBIENT_SOURCE_SKY);
		environment->set_reflection_source(Environment::REFLECTION_SOURCE_SKY);
		WorldEnvironment *world = memnew(WorldEnvironment);
		world->set_name("WorldEnvironment");
		world->set_environment(environment);
		add(root, world, false);
		has_environment = true;
	}
	begin_step("Building meshes and collision");
	add_sky();

	finish_brushes(root, "WorldMesh", "WorldCollision", true);
	if (lit && !lightmap_users.is_empty()) {
		add_lightmap();
	}
	if (options.own_nodes) {
		for (int i = 0; i < root->get_child_count(); i++) {
			own(root->get_child(i), root);
		}
	}
	return OK;
}

} // namespace

Error mapcraft_build(const Dictionary &p_doc, Node3D *p_root, const MapCraftBuildOptions &p_options, String &r_error) {
	ERR_FAIL_NULL_V(p_root, ERR_INVALID_PARAMETER);
	Builder builder(p_root, p_options);
	return builder.build(p_doc, r_error);
}

Error mapcraft_save_lighting(const String &p_source, const String &p_path, String &r_error) {
	Lighting lighting;
	Error err = lighting.parse(FileAccess::get_file_as_bytes(p_source), r_error);
	if (err != OK) {
		return err;
	}
	Ref<FileAccess> f = FileAccess::open(p_path, FileAccess::WRITE);
	if (f.is_null()) {
		r_error = "cannot be written to " + p_path;
		return ERR_FILE_CANT_WRITE;
	}
	// Godot's layered texture header: version, layers, 2D array, then unused fields.
	f->store_buffer(String("GSTL").to_ascii_buffer());
	const uint32_t header[] = { 1, uint32_t(lighting.layers.size()), 0, 0, 0, 0, 0, 0 };
	for (uint32_t value : header) {
		f->store_32(value);
	}
	for (int64_t i = 0; i < lighting.layers.size(); i++) {
		const Ref<Image> image = lighting.layers[i];
		f->store_32(0); // Raw image data, no mipmaps.
		f->store_16(uint16_t(image->get_width()));
		f->store_16(uint16_t(image->get_height()));
		f->store_32(0);
		f->store_32(uint32_t(image->get_format()));
		f->store_buffer(image->get_data());
	}
	return OK;
}

Error mapcraft_pack(const Dictionary &p_doc, const String &p_name, const MapCraftBuildOptions &p_options, Ref<PackedScene> &r_scene, String &r_error) {
	MapCraftBuildOptions options = p_options;
	if (options.entity_map.is_null()) {
		// Maps name their SDK; an addon entity map with that name is used when none is set.
		String sdk = p_doc.get("sdk", "");
		String candidate = String("res://addons/mapcraft/sdks").path_join(sdk + ".tres");
		if (inside_folder(sdk) && !sdk.contains("/") && ResourceLoader::get_singleton()->exists(candidate)) {
			options.entity_map = ResourceLoader::get_singleton()->load(candidate);
		}
	}
	Node3D *root = memnew(Node3D);
	root->set_name(p_name.validate_node_name());
	Error err = mapcraft_build(p_doc, root, options, r_error);
	if (err == OK) {
		if (options.on_progress) {
			options.on_progress("Packing scene", String(), 0, 0);
		}
		r_scene.instantiate();
		err = r_scene->pack(root);
	}
	memdelete(root);
	return err;
}

Error mapcraft_read_map(const String &p_path, Dictionary &r_doc, String &r_error) {
	if (!FileAccess::file_exists(p_path)) {
		r_error = String("cannot open ") + p_path;
		return ERR_FILE_NOT_FOUND;
	}
	String text;
	if (p_path.get_extension().to_lower() == "mcpck") {
		MapCraftPack pack;
		String error;
		if (pack.open(p_path, error) != OK) {
			r_error = p_path + String(" ") + error;
			return ERR_FILE_CORRUPT;
		}
		PackedByteArray bytes;
		if (!pack.map(bytes)) {
			r_error = p_path + String(" holds no map");
			return ERR_FILE_UNRECOGNIZED;
		}
		text = bytes.get_string_from_utf8();
	} else {
		text = FileAccess::get_file_as_string(p_path);
	}
	Variant parsed = JSON::parse_string(text);
	if (parsed.get_type() != Variant::DICTIONARY) {
		r_error = p_path + String(" is not valid JSON");
		return ERR_PARSE_ERROR;
	}
	r_doc = parsed;
	return OK;
}

Error mapcraft_build_file(const String &p_path, Node3D *p_root, const MapCraftBuildOptions &p_options, String &r_error) {
	Dictionary parsed;
	Error read = mapcraft_read_map(p_path, parsed, r_error);
	if (read != OK) {
		return read;
	}
	MapCraftBuildOptions options = p_options;
	if (options.source_path.is_empty()) {
		options.source_path = p_path;
	}
	return mapcraft_build(parsed, p_root, options, r_error);
}

} // namespace godot
