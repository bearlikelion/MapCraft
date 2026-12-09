shader_type spatial;
render_mode unshaded, cull_disabled, shadows_disabled, fog_disabled, depth_draw_always;

#include "res://addons/mapcraft/shaders/mapcraft_sky_faces.gdshaderinc"

uniform bool has_sky_faces = false;
// MapCraftSkyView's renders of the 3D skybox are linear HDR, so no source_color.
uniform sampler2D skybox_view : filter_linear;
uniform sampler2D skybox_view_2 : filter_linear;
uniform sampler2D skybox_view_3 : filter_linear;
uniform bool has_skybox_view = false;
// Row UV2.y has a red bit per view cluster that sees past the face, green for its deepest displacement.
uniform sampler2D sky_vis : filter_nearest, repeat_disable;
uniform bool has_sky_vis = false;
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


void vertex() {
	disp_reach = CUSTOM0.x;
}


// Source never draws sky faces; UV2.x is the solid behind this one, the only depth it may hide besides a seen displacement.
void fragment() {
	int view = nearest_view(CAMERA_POSITION_WORLD, CAMERA_DIRECTION_WORLD);
	float facing = dot(normalize(NORMAL), VERTEX);
	bool hides = FRONT_FACING && UV2.x >= 0.0 && facing < 0.0;
	float depth = UV2.x;
	if (hides && UV2.y > -0.5) {
		bvec2 seen = sees_past(int(UV2.y + 0.5), view);
		hides = !seen.x;
		depth = seen.y ? max(depth, disp_reach) : depth;
	}
	if (hides) {
		vec4 clip = PROJECTION_MATRIX * vec4(VERTEX * (1.0 - depth / facing), 1.0);
		DEPTH = clip.z / clip.w;
	} else {
		DEPTH = 1e-6;
	}
	// Opaque would depth-equal the prepass, and drivers may compute this DEPTH an ulp apart there.
	ALPHA = 1.0;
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
