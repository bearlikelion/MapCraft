shader_type spatial;
render_mode unshaded, cull_back, depth_draw_always;

// Source Water's DrawWater; a march through the depth buffer stands in for the _rt_WaterReflection render target.

const int MIRROR_STEPS = 24;
const float MIRROR_DISTANCE = 500.0;
const float MIRROR_THICKNESS = 0.5;
// MapCraft's 3D views have no depth texture, so there the water is this share of its fog range deep everywhere.
const float PREVIEW_FOG_DEPTH = 0.5;

uniform sampler2D screen_texture : hint_screen_texture, filter_linear, repeat_disable;
uniform sampler2D depth_texture : hint_depth_texture, filter_nearest, repeat_disable;
uniform sampler2D normal_map : filter_linear_mipmap, repeat_enable;
uniform vec3 base_transform_u = vec3(1.0, 0.0, 0.0);
uniform vec3 base_transform_v = vec3(0.0, 1.0, 0.0);
uniform bool use_scroll = false;
uniform vec2 scroll_rate = vec2(0.0);
uniform float scroll_scale = 1.0;
uniform int frame_count = 1;
uniform int frame_columns = 1;
uniform float frame_rate = 15.0;
// Water_vs20's MULTITEXTURE taps: the coords turned 45 degrees at a tenth the scale, and swapped at 0.45.
uniform bool use_multitexture = false;
uniform vec2 scroll1 = vec2(0.0);
uniform vec2 scroll2 = vec2(0.0);

uniform vec3 refract_tint = vec3(1.0);
uniform float refract_amount = 0.0;
uniform vec3 reflect_tint = vec3(1.0);
uniform float reflect_amount = 0.8;
// Off for cheap water, which reflects the envmap instead.
uniform bool reflect_scene = true;
uniform sampler2D envmap_panorama : filter_linear_mipmap, repeat_enable;
uniform bool use_envmap = false;
uniform bool envmap_srgb = false;
uniform vec3 water_fog_color = vec3(0.0);
// 1 / ($fogend - $fogstart) in Godot units; CalcWaterFogAlpha ignores the start.
uniform float fog_inv_range = 0.0;
uniform bool above_water = true;


vec3 srgb_to_linear(vec3 color) {
	return mix(color / 12.92, pow((color + 0.055) / 1.055, vec3(2.4)), step(0.04045, color));
}


// Bilinear taps wrapped inside one atlas frame, so filtering never reads the neighboring frames.
vec4 fetch_frame(vec2 uv, ivec2 cell, ivec2 grid, int lod) {
	ivec2 size = textureSize(normal_map, lod) / grid;
	vec2 p = fract(uv) * vec2(size) - 0.5;
	vec2 f = fract(p);
	vec2 i = floor(p);
	ivec2 origin = cell * size;
	vec4 a = texelFetch(normal_map, origin + ivec2(mod(i, vec2(size))), lod);
	vec4 b = texelFetch(normal_map, origin + ivec2(mod(i + vec2(1.0, 0.0), vec2(size))), lod);
	vec4 c = texelFetch(normal_map, origin + ivec2(mod(i + vec2(0.0, 1.0), vec2(size))), lod);
	vec4 d = texelFetch(normal_map, origin + ivec2(mod(i + 1.0, vec2(size))), lod);
	return mix(mix(a, b, f.x), mix(c, d, f.x), f.y);
}


vec4 sample_frame(vec2 base_uv, float time) {
	if (frame_count <= 1) {
		return texture(normal_map, base_uv);
	}
	ivec2 grid = ivec2(frame_columns, (frame_count + frame_columns - 1) / frame_columns);
	int frame = int(mod(floor(time * frame_rate), float(frame_count)));
	ivec2 cell = ivec2(frame % grid.x, frame / grid.x);
	ivec2 cell_size = textureSize(normal_map, 0) / grid;
	vec2 texels = base_uv * vec2(cell_size);
	float max_lod = log2(float(min(cell_size.x, cell_size.y)));
	vec2 dx = dFdx(texels);
	vec2 dy = dFdy(texels);
	float lod = clamp(0.5 * log2(max(dot(dx, dx), dot(dy, dy))), 0.0, max_lod);
	int low = int(lod);
	return mix(fetch_frame(base_uv, cell, grid, low),
		fetch_frame(base_uv, cell, grid, min(low + 1, int(max_lod))), fract(lod));
}


vec4 sample_normal(vec2 uv, float time) {
	vec2 base_uv = use_scroll ? uv * scroll_scale + fract(time * scroll_rate)
		: vec2(dot(base_transform_u, vec3(uv, 1.0)), dot(base_transform_v, vec3(uv, 1.0)));
	vec4 normal = sample_frame(base_uv, time);
	if (use_multitexture) {
		normal += sample_frame(vec2(uv.x + uv.y, uv.y - uv.x) * 0.1 + fract(time * scroll1), time);
		normal += sample_frame(uv.yx * 0.45 + fract(time * scroll2), time);
		normal *= 0.33;
	}
	return normal;
}


// CalcWaterFogAlpha: how far uv's own ray runs under this surface's plane, over the fog range.
float water_fog(vec2 uv, vec3 vertex, vec3 normal, mat4 inv_projection) {
	vec4 behind = inv_projection * vec4(uv * 2.0 - 1.0, texture(depth_texture, uv).r, 1.0);
	vec3 point = behind.xyz / behind.w;
	float surface = dot(normal, vertex) / min(dot(normal, normalize(point)), -1e-4);
	return clamp((length(point) - surface) * fog_inv_range, 0.0, 1.0);
}


// The flat surface's mirror ray stepped across the screen; a miss reads the edge row it heads for.
vec3 mirror_color(vec3 vertex, vec3 plane, mat4 projection, vec2 ripple) {
	vec3 dir = reflect(normalize(vertex), plane);
	float len = dir.z > 0.0 ? min(MIRROR_DISTANCE, (-0.05 - vertex.z) / dir.z) : MIRROR_DISTANCE;
	vec4 c0 = projection * vec4(vertex, 1.0);
	vec4 c1 = projection * vec4(vertex + dir * len, 1.0);
	vec3 s0 = c0.xyz / c0.w;
	vec3 s1 = c1.xyz / c1.w;
	vec2 delta = s1.xy - s0.xy;
	vec2 exits = (1.0 - s0.xy * sign(delta)) / max(abs(delta), vec2(1e-6));
	float t_end = min(1.0, min(exits.x, exits.y));
	vec2 miss = clamp(mix(s0, s1, min(1.0, exits.y)).xy, -1.0, 1.0) * 0.5 + 0.5;
	vec3 color = textureLod(screen_texture, miss + ripple, 0.0).rgb;
	float prev = 0.0;
	for (int i = 1; i <= MIRROR_STEPS; i++) {
		float t = t_end * float(i) / float(MIRROR_STEPS);
		vec3 s = mix(s0, s1, t);
		float scene = textureLod(depth_texture, s.xy * 0.5 + 0.5, 0.0).r;
		float ray_w = 1.0 / mix(1.0 / c0.w, 1.0 / c1.w, t);
		float scene_w = projection[3][2] / (scene + projection[2][2]);
		if (s.z < scene && ray_w - scene_w < ray_w * MIRROR_THICKNESS) {
			for (int j = 0; j < 4; j++) {
				float mid = 0.5 * (prev + t);
				vec3 m = mix(s0, s1, mid);
				if (m.z < textureLod(depth_texture, m.xy * 0.5 + 0.5, 0.0).r) {
					t = mid;
				} else {
					prev = mid;
				}
			}
			vec2 hit = mix(s0, s1, t).xy;
			// Hits fade out toward the sides, where neighboring rays leave the screen and miss.
			float side = smoothstep(1.0, 0.8, abs(hit.x));
			return mix(color, textureLod(screen_texture, hit * 0.5 + 0.5 + ripple, 0.0).rgb, side);
		}
		prev = t;
	}
	return color;
}


void fragment() {
	vec4 normal = sample_normal(UV, TIME);
	normal.xyz = normal.xyz * 2.0 - 1.0;

	vec3 plane = normalize(NORMAL);
	bool depth_known = true;
#ifdef MAPCRAFT_PREVIEW
	depth_known = false;
#endif
	float fog_depth = 1.0;
	if (above_water) {
		fog_depth = depth_known ? water_fog(SCREEN_UV, VERTEX, plane, INV_PROJECTION_MATRIX) : PREVIEW_FOG_DEPTH;
	}
	vec2 ripple = normal.xy * normal.a * fog_depth;
	vec2 refract_uv = SCREEN_UV + ripple * refract_amount;
	if (above_water && depth_known) {
		// Source's warpedAlpha test keeps whatever is in front of the water from warping into it.
		float warped_fog = water_fog(refract_uv, VERTEX, plane, INV_PROJECTION_MATRIX);
		if (warped_fog < 0.05) {
			refract_uv = SCREEN_UV;
		} else {
			fog_depth = warped_fog;
		}
	}
	vec3 refraction = texture(screen_texture, refract_uv).rgb * refract_tint;
	refraction = mix(refraction, water_fog_color, clamp(fog_depth - 0.05, 0.0, 1.0));

	vec3 world_normal = normalize((INV_VIEW_MATRIX * vec4(TANGENT * normal.x + BINORMAL * normal.y
		+ NORMAL * normal.z, 0.0)).xyz);
	vec3 eye = normalize((INV_VIEW_MATRIX * vec4(VIEW, 0.0)).xyz);
	vec3 reflection = water_fog_color;
	if (above_water && reflect_scene && depth_known) {
		// The reflection target is upside down, so its ripple pushes v the other way.
		reflection = mirror_color(VERTEX, plane, PROJECTION_MATRIX, vec2(ripple.x, -ripple.y) * reflect_amount);
	} else if (use_envmap) {
		vec3 r = reflect(-eye, world_normal);
		vec2 st = vec2(atan(r.x, -r.z), acos(clamp(r.y, -1.0, 1.0)));
		if (st.x < 0.0) {
			st.x += TAU;
		}
		reflection = texture(envmap_panorama, st / vec2(TAU, PI)).rgb;
		if (envmap_srgb) {
			reflection = srgb_to_linear(reflection);
		}
	}
	reflection *= reflect_tint;

	float fresnel = pow(1.0 - clamp(dot(eye, world_normal), 0.0, 1.0), 5.0);
	fresnel *= clamp((fog_depth - 0.05) * 20.0, 0.0, 1.0);
	ALBEDO = mix(refraction, reflection, fresnel);
	// Writing alpha moves the surface into the transparent pass, after the screen copy.
	ALPHA = 1.0;
}
