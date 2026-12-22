shader_type spatial;
render_mode fog_disabled;

group_uniforms glass;
uniform vec3 tint : source_color = vec3(0.8, 0.93, 0.95);
// How much of the glass is its own color rather than what is behind it.
uniform float milkiness : hint_range(0.0, 1.0, 0.01) = 0.12;
uniform float roughness : hint_range(0.0, 1.0, 0.01) = 0.2;

group_uniforms frost;
uniform float blur : hint_range(0.0, 6.0, 0.1) = 2.5;
uniform float grain_size : hint_range(0.01, 1.0, 0.01) = 0.06;
uniform float distortion : hint_range(0.0, 0.1, 0.001) = 0.012;

group_uniforms rim;
uniform vec3 rim_color : source_color = vec3(1.0);
uniform float rim_strength : hint_range(0.0, 1.0, 0.01) = 0.35;
group_uniforms;

uniform sampler2D screen_texture : hint_screen_texture, filter_linear_mipmap, repeat_disable;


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


void fragment() {
	vec3 world = CAMERA_POSITION_WORLD + mat3(INV_VIEW_MATRIX) * VERTEX;
	vec3 u;
	vec3 v;
	face_axes(normalize(mat3(INV_VIEW_MATRIX) * NORMAL), u, v);
	vec2 p = vec2(dot(world, u), dot(world, v)) / grain_size;
	vec2 grain = vec2(noise(p), noise(p + 37.2)) - 0.5;
	vec3 behind = textureLod(screen_texture, SCREEN_UV + grain * distortion * 2.0, blur).rgb;
	float grazing = 1.0 - clamp(abs(dot(NORMAL, VIEW)), 0.0, 1.0);
	float rim = grazing * grazing * grazing * rim_strength;
	ALBEDO = mix(tint, rim_color, rim) * max(milkiness, rim);
	EMISSION = behind * tint * (1.0 - milkiness) * (1.0 - rim);
	ROUGHNESS = roughness;
}
