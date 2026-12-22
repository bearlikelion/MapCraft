shader_type spatial;

group_uniforms color;
uniform vec3 shallow_color : source_color = vec3(0.1, 0.45, 0.48);
uniform vec3 deep_color : source_color = vec3(0.01, 0.1, 0.17);
// Meters of water that hide the bottom.
uniform float clear_depth : hint_range(0.1, 20.0, 0.1) = 3.0;

group_uniforms ripples;
uniform float ripple_size : hint_range(0.1, 8.0, 0.1) = 1.2;
uniform float ripple_strength : hint_range(0.0, 1.0, 0.01) = 0.3;
uniform float ripple_speed : hint_range(0.0, 3.0, 0.01) = 0.5;
uniform float refraction : hint_range(0.0, 0.2, 0.001) = 0.03;
uniform float roughness : hint_range(0.0, 1.0, 0.01) = 0.08;

group_uniforms foam;
uniform vec3 foam_color : source_color = vec3(0.85, 0.93, 0.93);
uniform float foam_width : hint_range(0.0, 2.0, 0.01) = 0.15;
group_uniforms;

uniform sampler2D screen_texture : hint_screen_texture, filter_linear, repeat_disable;
uniform sampler2D depth_texture : hint_depth_texture, filter_nearest, repeat_disable;


// The two world axes a face lies along, so a pattern runs on across brushes.
void face_axes(vec3 n, out vec3 u, out vec3 v) {
	vec3 a = abs(n);
	u = a.x > max(a.y, a.z) ? vec3(0.0, 0.0, 1.0) : vec3(1.0, 0.0, 0.0);
	v = a.y >= max(a.x, a.z) ? vec3(0.0, 0.0, 1.0) : vec3(0.0, 1.0, 0.0);
}


uint mix32(uint h) {
	h ^= h >> 16u;
	h *= 0x7feb352du;
	h ^= h >> 15u;
	h *= 0x846ca68bu;
	return h ^ (h >> 16u);
}


// A value in 0 to 1 for a whole-number cell.
float lattice(vec2 cell) {
	uvec2 c = uvec2(ivec2(cell) + 1048576);
	return float(mix32(c.x ^ mix32(c.y)) >> 8u) / 16777216.0;
}


float noise(vec2 p) {
	vec2 i = floor(p);
	vec2 f = fract(p);
	f = f * f * (3.0 - 2.0 * f);
	float low = mix(lattice(i), lattice(i + vec2(1.0, 0.0)), f.x);
	float high = mix(lattice(i + vec2(0.0, 1.0)), lattice(i + vec2(1.0, 1.0)), f.x);
	return mix(low, high, f.y);
}


float waves(vec2 p, float time) {
	return 0.6 * noise(p + vec2(time, 0.4 * time)) + 0.4 * noise(p * 2.3 - vec2(0.7 * time, 1.3 * time));
}


float scene_depth(vec2 uv, mat4 inv_projection) {
	vec3 ndc = vec3(uv * 2.0 - 1.0, texture(depth_texture, uv).r);
#ifndef MAPCRAFT_PREVIEW
#if CURRENT_RENDERER == RENDERER_COMPATIBILITY
	ndc.z = ndc.z * 2.0 - 1.0;
#endif
#endif
	vec4 view = inv_projection * vec4(ndc, 1.0);
	return -view.z / view.w;
}


void fragment() {
	vec3 world = CAMERA_POSITION_WORLD + mat3(INV_VIEW_MATRIX) * VERTEX;
	vec3 normal = normalize(mat3(INV_VIEW_MATRIX) * NORMAL);
	vec3 u;
	vec3 v;
	face_axes(normal, u, v);
	vec2 p = vec2(dot(world, u), dot(world, v)) / ripple_size;
	float time = TIME * ripple_speed;
	float height = waves(p, time);
	vec2 slope = vec2(waves(p + vec2(0.05, 0.0), time), waves(p + vec2(0.0, 0.05), time)) - height;
	slope *= 20.0 * ripple_strength;

	vec2 behind_uv = SCREEN_UV + slope * refraction;
	float thickness = clear_depth * 0.8;
	float foam = 0.0;
#ifndef MAPCRAFT_PREVIEW
	if (scene_depth(behind_uv, INV_PROJECTION_MATRIX) < -VERTEX.z) {
		behind_uv = SCREEN_UV;
	}
	thickness = max(scene_depth(behind_uv, INV_PROJECTION_MATRIX) + VERTEX.z, 0.0);
	float shore = max(scene_depth(SCREEN_UV, INV_PROJECTION_MATRIX) + VERTEX.z, 0.0);
	foam = 1.0 - smoothstep(0.5, 1.0, shore / max(foam_width * (0.5 + height), 0.001));
#endif
	float deep = clamp(thickness / clear_depth, 0.0, 1.0);
	float cover = mix(0.25, 1.0, deep);
	vec3 water = mix(shallow_color, deep_color, clamp(deep + (0.5 - height) * ripple_strength, 0.0, 1.0));
	ALBEDO = mix(water * cover, foam_color, foam);
	EMISSION = texture(screen_texture, behind_uv).rgb * (1.0 - cover) * (1.0 - foam);
	ROUGHNESS = mix(roughness, 0.9, foam);
	NORMAL = normalize(mat3(VIEW_MATRIX) * (normal - u * slope.x - v * slope.y));
}
