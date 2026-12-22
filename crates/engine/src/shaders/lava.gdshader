shader_type spatial;

group_uniforms color;
uniform vec3 crust_color : source_color = vec3(0.12, 0.04, 0.03);
uniform vec3 lava_color : source_color = vec3(0.95, 0.2, 0.02);
uniform vec3 hot_color : source_color = vec3(1.0, 0.8, 0.25);
uniform float glow : hint_range(0.0, 8.0, 0.1) = 2.0;

group_uniforms crust;
// Meters across one plate of crust.
uniform float plate_size : hint_range(0.2, 10.0, 0.1) = 1.8;
uniform float crack_width : hint_range(0.05, 1.0, 0.01) = 0.35;
uniform float flow_speed : hint_range(0.0, 2.0, 0.01) = 0.3;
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


// Voronoi over drifting points: the nearest and second nearest distances, then the cell id.
vec3 cells(vec2 p, float time) {
	vec2 base = floor(p);
	vec2 local = fract(p);
	vec3 best = vec3(8.0, 8.0, 0.0);
	for (int y = -1; y <= 1; y++) {
		for (int x = -1; x <= 1; x++) {
			vec2 offset = vec2(float(x), float(y));
			vec2 h = vec2(lattice(base + offset), lattice(base + offset + 71.0));
			float dist = length(offset + 0.5 + 0.4 * sin(time + TAU * h) - local);
			if (dist < best.x) {
				best = vec3(dist, best.x, h.x);
			} else if (dist < best.y) {
				best.y = dist;
			}
		}
	}
	return best;
}


void fragment() {
	vec3 world = CAMERA_POSITION_WORLD + mat3(INV_VIEW_MATRIX) * VERTEX;
	vec3 u;
	vec3 v;
	face_axes(normalize(mat3(INV_VIEW_MATRIX) * NORMAL), u, v);
	vec2 p = vec2(dot(world, u), dot(world, v)) / plate_size;
	float time = TIME * flow_speed;
	float rough = noise(p * 6.0);
	p += 0.25 * vec2(sin(p.y * 1.3 + time * 2.0), cos(p.x * 1.1 + time * 1.5)) + 0.12 * rough;
	vec3 c = cells(p, time);
	float pulse = 0.85 + 0.15 * sin(TIME * 1.5 + c.z * 40.0);
	float heat = (1.0 - smoothstep(0.0, crack_width, c.y - c.x)) * pulse;
	vec3 molten = mix(lava_color, hot_color, smoothstep(0.55, 1.0, heat));
	float open = smoothstep(0.1, 0.5, heat);
	ALBEDO = mix(crust_color * (0.6 + 0.8 * rough), molten, open);
	EMISSION = molten * heat * heat * glow;
	ROUGHNESS = mix(0.95, 0.4, open);
}
