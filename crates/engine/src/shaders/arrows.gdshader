shader_type spatial;

group_uniforms color;
uniform vec3 base_color : source_color = vec3(0.03, 0.04, 0.06);
uniform vec3 arrow_color : source_color = vec3(0.35, 0.9, 1.0);
uniform float glow : hint_range(0.0, 8.0, 0.1) = 2.0;
uniform float halo : hint_range(0.0, 1.0, 0.01) = 0.25;

group_uniforms arrows;
// Arrows along and across one tile of the face's texture; rotate the texture to aim them.
uniform vec2 count = vec2(1.0, 1.0);
uniform float thickness : hint_range(0.02, 0.4, 0.01) = 0.12;
uniform float speed : hint_range(-8.0, 8.0, 0.05) = 1.0;
group_uniforms;


float sd_segment(vec2 p, vec2 a, vec2 b) {
	vec2 pa = p - a;
	vec2 ba = b - a;
	return length(pa - ba * clamp(dot(pa, ba) / dot(ba, ba), 0.0, 1.0));
}


void fragment() {
	vec2 uv = UV * count + vec2(0.0, TIME * speed);
	vec2 p = vec2(abs(fract(uv.x) * 2.0 - 1.0), 1.0 - fract(uv.y) * 2.0);
	float d = sd_segment(p, vec2(0.7, -0.35), vec2(0.0, 0.35)) - thickness;
	float soft = 2.0 * (fwidth(uv.x) + fwidth(uv.y)) + 0.001;
	float mask = 1.0 - smoothstep(-0.5 * soft, 0.5 * soft, d);
	float light = max(mask, exp(-8.0 * max(d, 0.0)) * halo);
	ALBEDO = mix(base_color, arrow_color, mask);
	EMISSION = arrow_color * light * glow;
	ROUGHNESS = 0.4;
}
