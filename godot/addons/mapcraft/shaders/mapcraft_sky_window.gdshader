shader_type spatial;
render_mode unshaded, cull_disabled, shadows_disabled, fog_disabled, depth_draw_always;

#include "res://addons/mapcraft/shaders/mapcraft_sky_faces.gdshaderinc"

const int TREE_COLUMNS = 4096;
const int MAX_TREE_DEPTH = 512;
// Meters a surface point moves toward the camera to land in the open leaf in front of it.
const float LEAF_NUDGE = 0.05;

uniform bool has_sky_faces = false;
// MapCraftSkyView's renders of the 3D skybox are linear HDR, so no source_color.
uniform sampler2D skybox_view : filter_linear;
uniform sampler2D skybox_view_2 : filter_linear;
uniform sampler2D skybox_view_3 : filter_linear;
uniform bool has_skybox_view = false;
// Row UV2.y has a red bit per view cluster that sees past the face, green for its deepest displacement.
uniform sampler2D sky_vis : filter_nearest, repeat_disable;
uniform bool has_sky_vis = false;
// Each band of TREE_COLUMNS nodes is a row of planes in Godot space over a row of their two children.
uniform sampler2D vis_tree : filter_nearest, repeat_disable;
uniform sampler2D vis_leaves : filter_nearest, repeat_disable;
// Bit c of row v is set when cluster v sees cluster c.
uniform sampler2D sky_pvs : filter_nearest, repeat_disable;
uniform bool has_sky_pvs = false;
uniform int vis_headnode = 0;
uniform mat4 vis_space = mat4(1.0);
uniform sampler2D depth_texture : hint_depth_texture, filter_nearest;
// One per camera drawing this material; the nearest match picks that camera's skybox render.
uniform vec3 view_origins[3];
uniform vec3 view_forwards[3];
uniform int view_clusters[3];
uniform int view_count = 0;

varying flat float disp_reach;


int nearest_view(vec3 origin, vec3 forward) {
	int view = 0;
	float best = 1e20;
	for (int i = 0; i < view_count; i++) {
		float score = distance(origin, view_origins[i]) + distance(forward, view_forwards[i]);
		if (score < best) {
			best = score;
			view = i;
		}
	}
	return view;
}


// An unknown view cluster sees everything.
bvec2 sees_past(int row, int view) {
	int cluster = view_count > 0 ? view_clusters[view] : -1;
	if (!has_sky_vis) {
		return bvec2(false);
	}
	if (cluster < 0) {
		return bvec2(true);
	}
	ivec2 bits = ivec2(texelFetch(sky_vis, ivec2(cluster >> 3, row), 0).rg * 255.0 + 0.5);
	return notEqual((bits >> ivec2(cluster & 7)) & ivec2(1), ivec2(0));
}


// The cluster of a point in the vis tree's space, or -1 in solid or past the tree's end.
int cluster_at(vec3 point) {
	ivec2 tree_size = textureSize(vis_tree, 0);
	ivec2 leaf_size = textureSize(vis_leaves, 0);
	int node = vis_headnode;
	for (int i = 0; i < MAX_TREE_DEPTH && node >= 0; i++) {
		ivec2 at = ivec2(node % TREE_COLUMNS, (node / TREE_COLUMNS) * 2);
		if (at.y + 1 >= tree_size.y) {
			return -1;
		}
		vec4 plane = texelFetch(vis_tree, at, 0);
		vec2 children = texelFetch(vis_tree, at + ivec2(0, 1), 0).xy;
		node = int(dot(plane.xyz, point) - plane.w >= 0.0 ? children.x : children.y);
	}
	int leaf = -node - 1;
	if (node >= 0 || leaf / TREE_COLUMNS >= leaf_size.y) {
		return -1;
	}
	return int(texelFetch(vis_leaves, ivec2(leaf % TREE_COLUMNS, leaf / TREE_COLUMNS), 0).r);
}


bool pvs_sees(int viewer, int cluster) {
	ivec2 size = textureSize(sky_pvs, 0);
	if (viewer >= size.y || (cluster >> 3) >= size.x) {
		return true;
	}
	int bits = int(texelFetch(sky_pvs, ivec2(cluster >> 3, viewer), 0).r * 255.0 + 0.5);
	return ((bits >> (cluster & 7)) & 1) != 0;
}


void vertex() {
	disp_reach = CUSTOM0.x;
}


// Source never draws sky faces, and draws behind one only what lies in a cluster the view sees; UV2.x is the solid behind the face, the depth older skies hide past.
void fragment() {
	int view = nearest_view(CAMERA_POSITION_WORLD, CAMERA_DIRECTION_WORLD);
	float raw = texelFetch(depth_texture, ivec2(FRAGCOORD.xy), 0).r;
	vec4 found = INV_PROJECTION_MATRIX * vec4(SCREEN_UV * 2.0 - 1.0, raw, 1.0);
	vec3 scene = found.xyz / found.w;
	// Reverse Z: an empty pixel reads 0.
	bool empty = raw <= 0.0;
	if (!empty && -scene.z < -VERTEX.z * (1.0 - 1e-4)) {
		discard;
	}
	vec3 normal = normalize(NORMAL);
	float facing = dot(normal, VERTEX);
	bool front = FRONT_FACING && facing < 0.0;
	float behind = dot(normal, VERTEX - scene);
	bool hides = front && UV2.x >= 0.0;
	float depth = UV2.x;
	bvec2 seen = bvec2(false);
	if (front && UV2.y > -0.5) {
		seen = sees_past(int(UV2.y + 0.5), view);
	}
	if (hides && UV2.y > -0.5) {
		hides = !seen.x;
		depth = seen.y ? max(depth, disp_reach) : depth;
	}
	hides = hides && (empty || behind > depth);
	vec4 back = PROJECTION_MATRIX * vec4(VERTEX * (hides ? 1.0 - depth / facing : 1.0), 1.0);
	// See-through surfaces draw later and are not in the depth texture, so only the depth left here hides them.
	float shut = hides || (front && has_sky_pvs) ? back.z / back.w : 0.0;
	int viewer = view_count > 0 ? view_clusters[view] : -1;
	if (has_sky_pvs && front && !empty) {
		vec3 point = (vis_space * INV_VIEW_MATRIX * vec4(scene * (1.0 - LEAF_NUDGE / max(length(scene), LEAF_NUDGE)), 1.0)).xyz;
		int cluster = viewer >= 0 ? cluster_at(point) : -1;
		if (viewer < 0) {
			hides = false;
		} else if (cluster >= 0) {
			hides = !pvs_sees(viewer, cluster) && !(seen.y && behind <= disp_reach);
		}
	}
	if (!empty && !hides) {
		discard;
	}
	// Kept in the transparent pass, after the opaque scene it reads the depth of.
	ALPHA = 1.0;
	DEPTH = shut;
	if (has_skybox_view) {
		if (view == 1) {
			ALBEDO = texture(skybox_view_2, SCREEN_UV).rgb;
		} else if (view == 2) {
			ALBEDO = texture(skybox_view_3, SCREEN_UV).rgb;
		} else {
			ALBEDO = texture(skybox_view, SCREEN_UV).rgb;
		}
	} else if (has_sky_faces) {
		ALBEDO = sky_faces(normalize(mat3(INV_VIEW_MATRIX) * VERTEX));
	} else {
		discard;
	}
}
