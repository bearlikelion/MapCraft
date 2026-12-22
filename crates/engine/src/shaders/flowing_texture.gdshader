shader_type spatial;

uniform sampler2D albedo_texture : source_color, hint_default_white, filter_linear_mipmap, repeat_enable;
uniform vec4 tint : source_color = vec4(1.0);
uniform float glow : hint_range(0.0, 8.0, 0.1) = 0.0;
uniform float roughness : hint_range(0.0, 1.0, 0.01) = 0.8;

group_uniforms motion;
// Tiles a second along the face's texture axes.
uniform vec2 scroll = vec2(0.0, 0.1);
uniform float warp : hint_range(0.0, 0.5, 0.005) = 0.06;
uniform float warp_waves : hint_range(1.0, 4.0, 1.0) = 1.0;
uniform float warp_speed : hint_range(0.0, 8.0, 0.1) = 1.0;
group_uniforms;


void fragment() {
	// Whole waves to a tile, so the warped texture still tiles.
	vec2 uv = UV + warp * sin(UV.yx * TAU * warp_waves + TIME * warp_speed);
	vec3 color = texture(albedo_texture, uv + TIME * scroll).rgb * tint.rgb;
	ALBEDO = color;
	EMISSION = color * glow;
	ROUGHNESS = roughness;
}
