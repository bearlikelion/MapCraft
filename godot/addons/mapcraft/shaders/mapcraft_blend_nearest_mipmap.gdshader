shader_type spatial;
render_mode blend_mix, depth_draw_opaque, cull_back, diffuse_burley, specular_schlick_ggx;

#define MAPCRAFT_FILTER filter_nearest_mipmap_anisotropic
#define MAPCRAFT_BLEND
#include "res://addons/mapcraft/shaders/mapcraft_surface.gdshaderinc"


void vertex() {
	mapcraft_pos = VERTEX;
}


void fragment() {
	MapcraftLayer s = mapcraft_surface(UV, COLOR.a, mapcraft_pos);
	// Baked light takes the place of the scene's, so the surface only glows by it.
	bool prelit = prelit_gain > 0.0;
	ALBEDO = prelit ? vec3(0.0) : s.albedo;
	EMISSION = prelit ? s.albedo * texture(prelit_lightmap, UV2).rgb * prelit_gain : vec3(0.0);
	ROUGHNESS = s.roughness;
	METALLIC = s.metallic;
	SPECULAR = prelit ? 0.0 : s.specular;
	NORMAL_MAP = s.normal_map;
	NORMAL_MAP_DEPTH = s.normal_depth;
	AO = s.ao;
	AO_LIGHT_AFFECT = s.ao_light_affect;
}
