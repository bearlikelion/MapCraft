shader_type spatial;

const float UNITS_PER_METER = 39.37;

group_uniforms color;
uniform vec3 base_color : source_color = vec3(0.04, 0.03, 0.08);
uniform vec3 line_color : source_color = vec3(0.1, 0.9, 1.0);
uniform vec3 major_color : source_color = vec3(1.0, 0.2, 0.75);
uniform float glow : hint_range(0.0, 8.0, 0.1) = 1.5;
uniform float roughness : hint_range(0.0, 1.0, 0.01) = 0.4;

group_uniforms lines;
// Map units between lines, and units wide.
uniform float spacing : hint_range(1.0, 1024.0, 1.0) = 64.0;
uniform float line_width : hint_range(0.1, 32.0, 0.1) = 1.5;
uniform int major_every : hint_range(1, 32) = 8;
group_uniforms;


// The two world axes a face lies along, so a pattern runs on across brushes.
void face_axes(vec3 n, out vec3 u, out vec3 v) {
	vec3 a = abs(n);
	u = a.x > max(a.y, a.z) ? vec3(0.0, 0.0, 1.0) : vec3(1.0, 0.0, 0.0);
	v = a.y >= max(a.x, a.z) ? vec3(0.0, 0.0, 1.0) : vec3(0.0, 1.0, 0.0);
}


float grid(vec2 p, float cell, float width) {
	vec2 dist = abs(fract(p / cell + 0.5) - 0.5) * cell;
	vec2 soft = fwidth(p);
	// Lines thinner than a pixel fade instead of shimmering.
	vec2 line = (1.0 - smoothstep(vec2(0.5 * width), 0.5 * width + soft, dist)) * clamp(width / soft, 0.0, 1.0);
	return max(line.x, line.y);
}


void fragment() {
	vec3 world = CAMERA_POSITION_WORLD + mat3(INV_VIEW_MATRIX) * VERTEX;
	vec3 u;
	vec3 v;
	face_axes(normalize(mat3(INV_VIEW_MATRIX) * NORMAL), u, v);
	vec2 p = vec2(dot(world, u), dot(world, v)) * UNITS_PER_METER;
	float minor = grid(p, spacing, line_width);
	float major = grid(p, spacing * float(major_every), line_width * 2.0);
	vec3 color = mix(line_color * minor, major_color, major);
	ALBEDO = mix(base_color, color, max(minor, major));
	EMISSION = color * glow;
	ROUGHNESS = roughness;
}
