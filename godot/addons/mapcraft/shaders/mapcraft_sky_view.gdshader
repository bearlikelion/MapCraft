shader_type sky;

#include "res://addons/mapcraft/shaders/mapcraft_sky_faces.gdshaderinc"

// MapCraftSkyView's linear HDR renders: Source draws the 3D skybox behind the whole view.
uniform sampler2D skybox_view : filter_linear;
uniform sampler2D skybox_view_2 : filter_linear;
uniform sampler2D skybox_view_3 : filter_linear;
uniform bool has_skybox_view = false;
uniform vec3 view_origins[3];
uniform int view_count = 0;


void sky() {
	if (has_skybox_view && !AT_CUBEMAP_PASS) {
		int view = 0;
		float best = 1e20;
		for (int i = 0; i < view_count; i++) {
			float score = distance(POSITION, view_origins[i]);
			if (score < best) {
				best = score;
				view = i;
			}
		}
		if (view == 1) {
			COLOR = texture(skybox_view_2, SCREEN_UV).rgb;
		} else if (view == 2) {
			COLOR = texture(skybox_view_3, SCREEN_UV).rgb;
		} else {
			COLOR = texture(skybox_view, SCREEN_UV).rgb;
		}
	} else {
		COLOR = sky_faces(EYEDIR);
	}
}
