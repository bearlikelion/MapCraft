shader_type spatial;
render_mode unshaded, shadows_disabled;

const vec2 HEX_STEP = vec2(1.0, 1.7320508);

group_uniforms color;
uniform vec3 field_color : source_color = vec3(0.15, 0.75, 1.0);
uniform float glow : hint_range(0.0, 8.0, 0.1) = 1.5;
uniform float fill : hint_range(0.0, 1.0, 0.01) = 0.12;

group_uniforms hexes;
// Meters across one hexagon.
uniform float hex_size : hint_range(0.05, 5.0, 0.05) = 0.5;
uniform float line_width : hint_range(0.0, 0.3, 0.005) = 0.03;
uniform float flicker : hint_range(0.0, 1.0, 0.01) = 0.3;

group_uniforms pulse;
uniform float pulse_strength : hint_range(0.0, 1.0, 0.01) = 0.6;
// Meters between pulses, and meters a second.
uniform float pulse_spacing : hint_range(0.5, 20.0, 0.1) = 4.0;
uniform float pulse_speed : hint_range(-8.0, 8.0, 0.1) = 1.5;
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


// The offset from the nearest hexagon's center, then that hexagon's id.
vec4 hex_cell(vec2 uv) {
	vec2 even = round(uv / HEX_STEP);
	vec2 odd = round(uv / HEX_STEP - 0.5) + 0.5;
	vec2 to_even = uv - even * HEX_STEP;
	vec2 to_odd = uv - odd * HEX_STEP;
	return dot(to_even, to_even) < dot(to_odd, to_odd) ? vec4(to_even, even) : vec4(to_odd, odd);
}


void fragment() {
	vec3 world = CAMERA_POSITION_WORLD + mat3(INV_VIEW_MATRIX) * VERTEX;
	vec3 u;
	vec3 v;
	face_axes(normalize(mat3(INV_VIEW_MATRIX) * NORMAL), u, v);
	vec2 p = vec2(dot(world, u), dot(world, v));
	vec4 hex = hex_cell(p / hex_size);
	vec2 a = abs(hex.xy);
	float edge = 0.5 - max(dot(a, vec2(0.5, 0.8660254)), a.x);
	float soft = fwidth(p.x / hex_size) + fwidth(p.y / hex_size);
	float line = 1.0 - smoothstep(line_width, line_width + soft + 0.001, edge);
	float wave = fract((p.y - TIME * pulse_speed) / pulse_spacing);
	float pulse = smoothstep(0.7, 0.98, wave) * (1.0 - smoothstep(0.98, 1.0, wave)) * pulse_strength;
	float blink = step(0.93, lattice(2.0 * hex.zw + floor(TIME * 3.0) * vec2(7.0, 13.0))) * flicker;
	float grazing = 1.0 - clamp(abs(dot(NORMAL, VIEW)), 0.0, 1.0);
	float amount = max(line * 0.7, fill) + pulse * (0.35 + line) + 0.5 * blink + 0.4 * grazing * grazing;
	ALBEDO = field_color * glow;
	ALPHA = clamp(amount, 0.0, 1.0);
}
