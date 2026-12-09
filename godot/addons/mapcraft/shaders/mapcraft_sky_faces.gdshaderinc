#ifndef MAPCRAFT_SKY_FACES_INC
#define MAPCRAFT_SKY_FACES_INC

uniform sampler2D rt : source_color, repeat_disable, filter_linear;
uniform sampler2D bk : source_color, repeat_disable, filter_linear;
uniform sampler2D lf : source_color, repeat_disable, filter_linear;
uniform sampler2D ft : source_color, repeat_disable, filter_linear;
uniform sampler2D up : source_color, repeat_disable, filter_linear;
uniform sampler2D dn : source_color, repeat_disable, filter_linear;


vec2 sky_face_uv(float s, float t) {
	return vec2(s + 1.0, 1.0 - t) * 0.5;
}


// The same faces as the sky shader MapCraft gives a ported map, for a Godot direction.
vec3 sky_faces(vec3 direction) {
	vec3 d = vec3(direction.x, -direction.z, direction.y);
	vec3 a = abs(d);
	if (a.x >= a.y && a.x >= a.z) {
		if (d.x > 0.0) {
			return textureLod(rt, sky_face_uv(-d.y / a.x, d.z / a.x), 0.0).rgb;
		}
		return textureLod(lf, sky_face_uv(d.y / a.x, d.z / a.x), 0.0).rgb;
	}
	if (a.y >= a.z) {
		if (d.y > 0.0) {
			return textureLod(bk, sky_face_uv(d.x / a.y, d.z / a.y), 0.0).rgb;
		}
		return textureLod(ft, sky_face_uv(-d.x / a.y, d.z / a.y), 0.0).rgb;
	}
	if (d.z > 0.0) {
		return textureLod(up, sky_face_uv(-d.y / a.z, -d.x / a.z), 0.0).rgb;
	}
	return textureLod(dn, sky_face_uv(-d.y / a.z, d.x / a.z), 0.0).rgb;
}

#endif
