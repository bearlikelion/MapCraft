#pragma once

#include <godot_cpp/classes/camera3d.hpp>
#include <godot_cpp/classes/environment.hpp>
#include <godot_cpp/classes/node3d.hpp>
#include <godot_cpp/classes/shader_material.hpp>
#include <godot_cpp/classes/sub_viewport.hpp>
#include <godot_cpp/templates/vector.hpp>

namespace godot {

// Renders a ported map's 3D skybox in its own world for the sky faces, and tells them each view's vis cluster.
class MapCraftSkyView : public Node3D {
	GDCLASS(MapCraftSkyView, Node3D)

	NodePath skybox;
	Ref<ShaderMaterial> sky_window_material;
	Ref<ShaderMaterial> sky_2d_material;
	// The sky_camera's keys; Source divides its fog range by the scale, the same distances as this render.
	Dictionary sky_fog;
	double units_per_meter = 39.37;
	int vis_headnode = 0;
	// Four plane floats and two children per node, a cluster per leaf.
	PackedFloat32Array vis_planes;
	PackedInt32Array vis_children;
	PackedInt32Array vis_clusters;

	Node3D *skybox_node = nullptr;
	Vector<SubViewport *> viewports;
	Vector<Camera3D *> cameras;
	Ref<Environment> sky_environment;
	Ref<ShaderMaterial> view_sky;

	void build();
	void add_view();
	void copy_environment();
	void apply_fog(const Ref<Environment> &p_environment) const;
	void sync_views();

protected:
	static void _bind_methods();

public:
	// Cameras in this group get a skybox render of their own, as a split screen's panes do.
	static const char *VIEWER_GROUP;

	void _ready() override;

	void set_skybox(const NodePath &p_path);
	NodePath get_skybox() const;
	void set_sky_window_material(const Ref<ShaderMaterial> &p_material);
	Ref<ShaderMaterial> get_sky_window_material() const;
	void set_sky_2d_material(const Ref<ShaderMaterial> &p_material);
	Ref<ShaderMaterial> get_sky_2d_material() const;
	void set_sky_fog(const Dictionary &p_keys);
	Dictionary get_sky_fog() const;
	void set_units_per_meter(double p_units);
	double get_units_per_meter() const;
	void set_vis_headnode(int p_node);
	int get_vis_headnode() const;
	void set_vis_planes(const PackedFloat32Array &p_planes);
	PackedFloat32Array get_vis_planes() const;
	void set_vis_children(const PackedInt32Array &p_children);
	PackedInt32Array get_vis_children() const;
	void set_vis_clusters(const PackedInt32Array &p_clusters);
	PackedInt32Array get_vis_clusters() const;

	// The vis cluster holding a world-space point, or -1 in solid or without vis.
	int view_cluster(const Vector3 &p_point) const;
};

} // namespace godot
