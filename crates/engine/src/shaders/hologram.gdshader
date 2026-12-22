shader_type spatial;

group_uniforms color;
uniform vec3 base_color : source_color = vec3(0.02, 0.05, 0.1);
uniform vec3 line_color : source_color = vec3(0.0, 0.8, 1.0);
uniform float glow : hint_range(0.0, 8.0, 0.1) = 1.5;

group_uniforms contours;
// Meters across one hill of the pattern.
uniform float pattern_size : hint_range(0.1, 10.0, 0.1) = 1.5;
uniform float line_count : hint_range(1.0, 20.0, 0.5) = 6.0;
uniform float line_width : hint_range(0.01, 0.5, 0.01) = 0.08;
uniform float drift_speed : hint_range(0.0, 2.0, 0.01) = 0.2;
group_uniforms;


uint mix32(uint h) {
	h ^= h >> 16u;
	h *= 0x7feb352du;
	h ^= h >> 15u;
	h *= 0x846ca68bu;
	return h ^ (h >> 16u);
}


// A value in 0 to 1 for a whole-number cell.
float lattice(vec3 cell) {
	uvec3 c = uvec3(ivec3(cell) + 1048576);
	return float(mix32(c.x ^ mix32(c.y ^ mix32(c.z))) >> 8u) / 16777216.0;
}


float noise(vec3 p) {
	vec3 i = floor(p);
	vec3 f = fract(p);
	f = f * f * (3.0 - 2.0 * f);
	vec2 e = vec2(0.0, 1.0);
	float a = mix(mix(lattice(i), lattice(i + e.yxx), f.x), mix(lattice(i + e.xyx), lattice(i + e.yyx), f.x), f.y);
	float b = mix(mix(lattice(i + e.xxy), lattice(i + e.yxy), f.x), mix(lattice(i + e.xyy), lattice(i + e.yyy), f.x), f.y);
	return mix(a, b, f.z);
}


void fragment() {
	vec3 world = CAMERA_POSITION_WORLD + mat3(INV_VIEW_MATRIX) * VERTEX;
	float level = noise(world / pattern_size + vec3(0.0, 1.0, 0.5) * TIME * drift_speed) * line_count;
	float dist = 0.5 - abs(fract(level) - 0.5);
	float line = 1.0 - smoothstep(line_width, line_width + fwidth(level) + 0.001, dist);
	float grazing = 1.0 - clamp(abs(dot(NORMAL, VIEW)), 0.0, 1.0);
	ALBEDO = mix(base_color, line_color, line);
	EMISSION = line_color * (line + 0.15 * grazing * grazing) * glow;
	METALLIC = 0.6;
	ROUGHNESS = mix(0.3, 0.1, line);
}
