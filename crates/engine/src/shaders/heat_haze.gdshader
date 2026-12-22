shader_type spatial;
render_mode unshaded, fog_disabled, shadows_disabled;

uniform float distortion : hint_range(0.0, 0.1, 0.001) = 0.006;
// Meters across one wobble.
uniform float wobble_size : hint_range(0.05, 4.0, 0.05) = 0.35;
uniform float rise_speed : hint_range(0.0, 4.0, 0.05) = 0.8;
uniform vec3 tint : source_color = vec3(1.0);

uniform sampler2D screen_texture : hint_screen_texture, filter_linear, repeat_disable;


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
	vec2 p = (vec2(dot(world, u), dot(world, v)) - vec2(0.0, TIME * rise_speed)) / wobble_size;
	vec2 wobble = vec2(noise(p), noise(p + 37.2)) - 0.5;
	// Meters away shrink the wobble, so distant haze does not smear.
	vec2 uv = SCREEN_UV + wobble * distortion * 2.0 / max(1.0, 0.1 * length(VERTEX));
	ALBEDO = texture(screen_texture, uv).rgb * tint;
}
