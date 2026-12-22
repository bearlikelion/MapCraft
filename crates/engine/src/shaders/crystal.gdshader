shader_type spatial;

group_uniforms color;
uniform vec3 core_color : source_color = vec3(0.05, 0.5, 0.62);
uniform vec3 rim_color : source_color = vec3(0.5, 1.0, 0.95);
uniform float glow : hint_range(0.0, 4.0, 0.05) = 0.6;

group_uniforms facets;
// Meters across one facet.
uniform float facet_size : hint_range(0.1, 5.0, 0.05) = 0.8;
uniform float facet_contrast : hint_range(0.0, 1.0, 0.01) = 0.6;
uniform float edge_width : hint_range(0.0, 0.3, 0.005) = 0.05;
uniform float shimmer_speed : hint_range(0.0, 4.0, 0.05) = 0.8;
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
	vec3 c = cells(vec2(dot(world, u), dot(world, v)) / facet_size, 0.0);
	float shade = mix(1.0, 0.3 + 1.4 * c.z, facet_contrast);
	float edge = 1.0 - smoothstep(0.0, max(edge_width, 0.001), c.y - c.x);
	float shimmer = 0.5 + 0.5 * sin(TIME * shimmer_speed * (0.5 + c.z) + c.z * 40.0);
	float grazing = 1.0 - clamp(abs(dot(NORMAL, VIEW)), 0.0, 1.0);
	ALBEDO = mix(core_color * shade, rim_color, 0.5 * edge);
	EMISSION = (core_color * shade * (0.3 + 0.7 * shimmer) + rim_color * (0.6 * edge + grazing * grazing)) * glow;
	ROUGHNESS = 0.12;
	METALLIC = 0.2;
}
