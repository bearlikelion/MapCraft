#include "mapcraft_sky_view.h"

#include <godot_cpp/classes/directional_light3d.hpp>
#include <godot_cpp/classes/engine.hpp>
#include <godot_cpp/classes/material.hpp>
#include <godot_cpp/classes/rendering_server.hpp>
#include <godot_cpp/classes/scene_tree.hpp>
#include <godot_cpp/classes/sky.hpp>
#include <godot_cpp/classes/viewport_texture.hpp>
#include <godot_cpp/classes/world3d.hpp>
#include <godot_cpp/classes/world_environment.hpp>

namespace godot {

namespace {

const int VIEWS = 3;
const char *VIEW_TEXTURES[VIEWS] = { "skybox_view", "skybox_view_2", "skybox_view_3" };

} // namespace

const char *MapCraftSkyView::VIEWER_GROUP = "skybox_viewers";

void MapCraftSkyView::_bind_methods() {
	ClassDB::bind_method(D_METHOD("set_skybox", "path"), &MapCraftSkyView::set_skybox);
	ClassDB::bind_method(D_METHOD("get_skybox"), &MapCraftSkyView::get_skybox);
	ClassDB::bind_method(D_METHOD("set_sky_window_material", "material"), &MapCraftSkyView::set_sky_window_material);
	ClassDB::bind_method(D_METHOD("get_sky_window_material"), &MapCraftSkyView::get_sky_window_material);
	ClassDB::bind_method(D_METHOD("set_sky_2d_material", "material"), &MapCraftSkyView::set_sky_2d_material);
	ClassDB::bind_method(D_METHOD("get_sky_2d_material"), &MapCraftSkyView::get_sky_2d_material);
	ClassDB::bind_method(D_METHOD("set_sky_fog", "keys"), &MapCraftSkyView::set_sky_fog);
	ClassDB::bind_method(D_METHOD("get_sky_fog"), &MapCraftSkyView::get_sky_fog);
	ClassDB::bind_method(D_METHOD("set_units_per_meter", "units"), &MapCraftSkyView::set_units_per_meter);
	ClassDB::bind_method(D_METHOD("get_units_per_meter"), &MapCraftSkyView::get_units_per_meter);
	ClassDB::bind_method(D_METHOD("set_vis_headnode", "node"), &MapCraftSkyView::set_vis_headnode);
	ClassDB::bind_method(D_METHOD("get_vis_headnode"), &MapCraftSkyView::get_vis_headnode);
	ClassDB::bind_method(D_METHOD("set_vis_planes", "planes"), &MapCraftSkyView::set_vis_planes);
	ClassDB::bind_method(D_METHOD("get_vis_planes"), &MapCraftSkyView::get_vis_planes);
	ClassDB::bind_method(D_METHOD("set_vis_children", "children"), &MapCraftSkyView::set_vis_children);
	ClassDB::bind_method(D_METHOD("get_vis_children"), &MapCraftSkyView::get_vis_children);
	ClassDB::bind_method(D_METHOD("set_vis_clusters", "clusters"), &MapCraftSkyView::set_vis_clusters);
	ClassDB::bind_method(D_METHOD("get_vis_clusters"), &MapCraftSkyView::get_vis_clusters);
	ClassDB::bind_method(D_METHOD("view_cluster", "point"), &MapCraftSkyView::view_cluster);

	ADD_PROPERTY(PropertyInfo(Variant::NODE_PATH, "skybox"), "set_skybox", "get_skybox");
	ADD_PROPERTY(PropertyInfo(Variant::OBJECT, "sky_window_material", PROPERTY_HINT_RESOURCE_TYPE, "ShaderMaterial"), "set_sky_window_material", "get_sky_window_material");
	ADD_PROPERTY(PropertyInfo(Variant::OBJECT, "sky_2d_material", PROPERTY_HINT_RESOURCE_TYPE, "ShaderMaterial"), "set_sky_2d_material", "get_sky_2d_material");
	ADD_PROPERTY(PropertyInfo(Variant::DICTIONARY, "sky_fog"), "set_sky_fog", "get_sky_fog");
	ADD_PROPERTY(PropertyInfo(Variant::FLOAT, "units_per_meter"), "set_units_per_meter", "get_units_per_meter");
	ADD_GROUP("Vis", "vis_");
	ADD_PROPERTY(PropertyInfo(Variant::INT, "vis_headnode"), "set_vis_headnode", "get_vis_headnode");
	ADD_PROPERTY(PropertyInfo(Variant::PACKED_FLOAT32_ARRAY, "vis_planes"), "set_vis_planes", "get_vis_planes");
	ADD_PROPERTY(PropertyInfo(Variant::PACKED_INT32_ARRAY, "vis_children"), "set_vis_children", "get_vis_children");
	ADD_PROPERTY(PropertyInfo(Variant::PACKED_INT32_ARRAY, "vis_clusters"), "set_vis_clusters", "get_vis_clusters");
}

void MapCraftSkyView::set_skybox(const NodePath &p_path) {
	skybox = p_path;
}

NodePath MapCraftSkyView::get_skybox() const {
	return skybox;
}

void MapCraftSkyView::set_sky_window_material(const Ref<ShaderMaterial> &p_material) {
	sky_window_material = p_material;
}

Ref<ShaderMaterial> MapCraftSkyView::get_sky_window_material() const {
	return sky_window_material;
}

void MapCraftSkyView::set_sky_2d_material(const Ref<ShaderMaterial> &p_material) {
	sky_2d_material = p_material;
}

Ref<ShaderMaterial> MapCraftSkyView::get_sky_2d_material() const {
	return sky_2d_material;
}

void MapCraftSkyView::set_sky_fog(const Dictionary &p_keys) {
	sky_fog = p_keys;
}

Dictionary MapCraftSkyView::get_sky_fog() const {
	return sky_fog;
}

void MapCraftSkyView::set_units_per_meter(double p_units) {
	units_per_meter = p_units;
}

double MapCraftSkyView::get_units_per_meter() const {
	return units_per_meter;
}

void MapCraftSkyView::set_vis_headnode(int p_node) {
	vis_headnode = p_node;
}

int MapCraftSkyView::get_vis_headnode() const {
	return vis_headnode;
}

void MapCraftSkyView::set_vis_planes(const PackedFloat32Array &p_planes) {
	vis_planes = p_planes;
}

PackedFloat32Array MapCraftSkyView::get_vis_planes() const {
	return vis_planes;
}

void MapCraftSkyView::set_vis_children(const PackedInt32Array &p_children) {
	vis_children = p_children;
}

PackedInt32Array MapCraftSkyView::get_vis_children() const {
	return vis_children;
}

void MapCraftSkyView::set_vis_clusters(const PackedInt32Array &p_clusters) {
	vis_clusters = p_clusters;
}

PackedInt32Array MapCraftSkyView::get_vis_clusters() const {
	return vis_clusters;
}

void MapCraftSkyView::_ready() {
	if (Engine::get_singleton()->is_editor_hint() || sky_window_material.is_null()) {
		return;
	}
	// Deferred: the skybox's parent may still be propagating ready and refuse the reparent.
	callable_mp(this, &MapCraftSkyView::build).call_deferred();
}

void MapCraftSkyView::build() {
	if (!is_inside_tree()) {
		return;
	}
	skybox_node = skybox.is_empty() ? nullptr : Object::cast_to<Node3D>(get_node_or_null(skybox));
	if (skybox_node != nullptr) {
		add_view();
		const Transform3D placed = skybox_node->get_global_transform();
		skybox_node->reparent(viewports[0], false);
		skybox_node->set_transform(placed);
		copy_environment();
		sky_window_material->set_shader_parameter("has_skybox_view", true);
		if (view_sky.is_valid()) {
			view_sky->set_shader_parameter(VIEW_TEXTURES[0], viewports[0]->get_texture());
			view_sky->set_shader_parameter("has_skybox_view", true);
		}
	}
	// Pre-draw runs after the frame-end interpolation pass, so viewer transforms are final.
	RenderingServer::get_singleton()->connect("frame_pre_draw", callable_mp(this, &MapCraftSkyView::sync_views));
}

void MapCraftSkyView::add_view() {
	SubViewport *viewport = memnew(SubViewport);
	viewport->set_name("SkyboxViewport");
	viewport->set_use_hdr_2d(true);
	viewport->set_update_mode(SubViewport::UPDATE_ALWAYS);
	if (viewports.is_empty()) {
		viewport->set_use_own_world_3d(true);
	} else {
		viewport->set_world_3d(viewports[0]->find_world_3d());
	}
	add_child(viewport);

	Camera3D *camera = memnew(Camera3D);
	camera->set_name("SkyboxCamera");
	camera->set_current(true);
	// Driven at render time; interpolating it would blend toward a stale view.
	camera->set_physics_interpolation_mode(Node::PHYSICS_INTERPOLATION_MODE_OFF);
	camera->set_environment(sky_environment);
	viewport->add_child(camera);
	for (const Ref<ShaderMaterial> &material : { sky_window_material, view_sky }) {
		if (material.is_valid()) {
			material->set_shader_parameter(VIEW_TEXTURES[viewports.size()], viewport->get_texture());
		}
	}
	viewports.push_back(viewport);
	cameras.push_back(camera);
}

// Linear and effect-free: the main pass tonemaps the sky faces once.
void MapCraftSkyView::copy_environment() {
	Node *holder = get_parent();
	if (holder == nullptr) {
		return;
	}
	for (int i = 0; i < holder->get_child_count(); i++) {
		Node *child = holder->get_child(i);
		WorldEnvironment *world = Object::cast_to<WorldEnvironment>(child);
		if (world != nullptr && world->get_environment().is_valid()) {
			Ref<Environment> environment = world->get_environment()->duplicate();
			if (environment->get_sky().is_valid()) {
				// The view's own sky samples these renders, so the skybox keeps a plain copy that shares its pictures.
				view_sky = environment->get_sky()->get_material();
				Ref<Sky> sky = environment->get_sky()->duplicate();
				if (sky->get_material().is_valid()) {
					Ref<Material> plain = sky->get_material()->duplicate();
					Ref<ShaderMaterial> shaded = plain;
					if (shaded.is_valid()) {
						// A scene instantiated before left the shared material sampling its old view.
						shaded->set_shader_parameter("has_skybox_view", false);
					}
					sky->set_material(plain);
				}
				environment->set_sky(sky);
			}
			environment->set_tonemapper(Environment::TONE_MAPPER_LINEAR);
			environment->set_tonemap_exposure(1.0);
			environment->set_glow_enabled(false);
			apply_fog(environment);
			environment->set_volumetric_fog_enabled(false);
			environment->set_ssao_enabled(false);
			environment->set_ssil_enabled(false);
			environment->set_ssr_enabled(false);
			environment->set_sdfgi_enabled(false);
			environment->set_adjustment_enabled(false);
			sky_environment = environment;
			cameras[0]->set_environment(environment);
			continue;
		}
		DirectionalLight3D *sun = Object::cast_to<DirectionalLight3D>(child);
		if (sun == nullptr) {
			continue;
		}
		DirectionalLight3D *sky_sun = Object::cast_to<DirectionalLight3D>(sun->duplicate());
		if (sky_sun != nullptr) {
			sky_sun->set_shadow(false);
			viewports[0]->add_child(sky_sun);
			sky_sun->set_transform(sun->get_global_transform());
		}
	}
}

// Without fogenable the fog is off, as Source's sky_camera has it.
void MapCraftSkyView::apply_fog(const Ref<Environment> &p_environment) const {
	const String enabled = sky_fog.get("fogenable", "0");
	p_environment->set_fog_enabled(enabled != "0" && !enabled.is_empty());
	if (!p_environment->is_fog_enabled()) {
		return;
	}
	const double scale = units_per_meter > 0.0 ? units_per_meter : 39.37;
	// Source fog is a linear range, and exponential mode ignores depth_begin and depth_end.
	p_environment->set_fog_mode(Environment::FOG_MODE_DEPTH);
	const PackedFloat64Array rgb = String(sky_fog.get("fogcolor", "128 128 128")).replace("{", "").replace("}", "").split_floats(" ", false);
	p_environment->set_fog_light_color(rgb.size() < 3 ? Color(1, 1, 1) : Color(rgb[0] / 255.0, rgb[1] / 255.0, rgb[2] / 255.0));
	const double fog_start = String(sky_fog.get("fogstart", "2000")).to_float() / scale;
	const double fog_end = String(sky_fog.get("fogend", "8000")).to_float() / scale;
	p_environment->set_fog_depth_begin(MAX(fog_start, 0.0));
	p_environment->set_fog_depth_end(MAX(fog_end, fog_start + 1.0));
	// Depth mode multiplies the smoothstep by the density, so fogmaxdensity maps across.
	p_environment->set_fog_density(CLAMP(String(sky_fog.get("fogmaxdensity", "1.0")).to_float(), 0.0, 1.0));
}

void MapCraftSkyView::sync_views() {
	if (!is_inside_tree()) {
		return;
	}
	Array candidates = get_tree()->get_nodes_in_group(VIEWER_GROUP);
	candidates.push_front(get_viewport()->get_camera_3d());
	Vector<Camera3D *> viewers;
	for (int i = 0; i < candidates.size(); i++) {
		Camera3D *viewer = Object::cast_to<Camera3D>(candidates[i].operator Object *());
		if (viewer == nullptr || viewer->get_cull_mask() == 0 || viewers.size() >= VIEWS) {
			continue;
		}
		SubViewport *pane = Object::cast_to<SubViewport>(viewer->get_viewport());
		if (pane == nullptr || pane->get_update_mode() != SubViewport::UPDATE_DISABLED) {
			viewers.push_back(viewer);
		}
	}

	PackedVector3Array origins;
	PackedVector3Array forwards;
	PackedInt32Array clusters;
	for (int index = 0; index < VIEWS; index++) {
		if (index >= viewers.size()) {
			if (index < viewports.size()) {
				viewports[index]->set_update_mode(SubViewport::UPDATE_DISABLED);
			}
			origins.push_back(Vector3());
			forwards.push_back(Vector3());
			clusters.push_back(0);
			continue;
		}
		Camera3D *viewer = viewers[index];
		const Transform3D view = viewer->get_global_transform_interpolated();
		origins.push_back(view.origin);
		forwards.push_back(-view.basis.get_column(2));
		clusters.push_back(view_cluster(view.origin));
		if (skybox_node == nullptr) {
			continue;
		}
		if (index >= viewports.size()) {
			add_view();
		}
		SubViewport *viewport = viewports[index];
		viewport->set_update_mode(SubViewport::UPDATE_ALWAYS);
		Viewport *pane = viewer->get_viewport();
		// The visible rect is the content-scaled 2D size; the stretch scale restores the 3D size.
		const Vector2i view_size = Vector2i((pane->get_visible_rect().size * pane->get_final_transform().get_scale()).round());
		if (viewport->get_size() != view_size && view_size.x >= 2 && view_size.y >= 2) {
			viewport->set_size(view_size);
		}
		Camera3D *camera = cameras[index];
		camera->set_global_transform(view);
		// No transform flush happens between pre-draw and the render.
		camera->force_update_transform();
		camera->set_keep_aspect_mode(viewer->get_keep_aspect_mode());
		camera->set_fov(viewer->get_fov());
		camera->set_near(viewer->get_near());
		camera->set_far(viewer->get_far());
	}
	for (const Ref<ShaderMaterial> &material : { sky_window_material, sky_2d_material }) {
		if (material.is_null()) {
			continue;
		}
		material->set_shader_parameter("view_origins", origins);
		material->set_shader_parameter("view_forwards", forwards);
		material->set_shader_parameter("view_clusters", clusters);
		material->set_shader_parameter("view_count", int(viewers.size()));
		material->set_shader_parameter("vis_space", get_global_transform().affine_inverse());
	}
	// Any parameter set on a sky material marks its radiance dirty, so it only gets the two it reads.
	if (view_sky.is_valid()) {
		view_sky->set_shader_parameter("view_origins", origins);
		view_sky->set_shader_parameter("view_count", int(viewers.size()));
	}
}

int MapCraftSkyView::view_cluster(const Vector3 &p_point) const {
	if (vis_clusters.is_empty()) {
		return -1;
	}
	const Vector3 local = is_inside_tree() ? to_local(p_point) : p_point;
	int64_t node = vis_headnode;
	// A tree that loops back on itself ends the walk.
	for (int64_t steps = vis_children.size(); steps >= 0 && node >= 0 && node * 4 + 3 < vis_planes.size() && node * 2 + 1 < vis_children.size(); steps--) {
		const double side = double(vis_planes[node * 4]) * local.x + double(vis_planes[node * 4 + 1]) * local.y + double(vis_planes[node * 4 + 2]) * local.z - vis_planes[node * 4 + 3];
		node = vis_children[node * 2 + (side >= 0.0 ? 0 : 1)];
	}
	const int64_t leaf = -node - 1;
	return node < 0 && leaf < vis_clusters.size() ? vis_clusters[leaf] : -1;
}

} // namespace godot
