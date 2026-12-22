shader_type spatial;
render_mode unshaded, shadows_disabled;

group_uniforms color;
uniform vec3 outer_color : source_color = vec3(0.05, 0.25, 0.9);
uniform vec3 accent_color : source_color = vec3(0.55, 0.12, 0.95);
uniform vec3 inner_color : source_color = vec3(0.8, 0.96, 1.0);
uniform float glow : hint_range(0.0, 8.0, 0.1) = 1.3;

group_uniforms swirl;
// Meters across one swirl.
uniform float swirl_size : hint_range(0.2, 10.0, 0.1) = 1.5;
uniform float swirl_speed : hint_range(0.0, 4.0, 0.05) = 0.5;
uniform float ribbon_sharpness : hint_range(1.0, 8.0, 0.1) = 3.0;
group_uniforms;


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


float fbm(vec2 p) {
	float sum = 0.0;
	float weight = 0.5;
	for (int i = 0; i < 4; i++) {
		sum += weight * noise(p);
		p = p * 2.05 + vec2(1.7, 9.2);
		weight *= 0.5;
	}
	return sum;
}


void fragment() {
	vec3 world = CAMERA_POSITION_WORLD + mat3(INV_VIEW_MATRIX) * VERTEX;
	vec3 u;
	vec3 v;
	face_axes(normalize(mat3(INV_VIEW_MATRIX) * NORMAL), u, v);
	vec2 p = vec2(dot(world, u), dot(world, v)) / swirl_size;
	float time = TIME * swirl_speed;
	vec2 bend = vec2(fbm(p + vec2(0.0, time)), fbm(p + vec2(5.2, -0.8 * time)));
	float f = fbm(p + 2.4 * bend + vec2(0.6, -0.4) * time);
	float ribbon = pow(1.0 - abs(sin(f * TAU - 2.2 * time)), ribbon_sharpness);
	vec3 color = mix(outer_color, accent_color, smoothstep(0.25, 0.75, bend.x));
	color = mix(color, inner_color, clamp(0.85 * ribbon + 0.65 * smoothstep(0.6, 0.9, f), 0.0, 1.0));
	ALBEDO = color * glow;
}
