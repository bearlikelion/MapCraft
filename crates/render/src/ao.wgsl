struct Ao {
    // Half the view's width and height one unit away; one over the distance is a depth times z plus w.
    lens: vec4<f32>,
    // The radius in units and in pixels one unit away, and the most pixels it may span.
    reach: vec4<f32>,
};

@group(0) @binding(0) var<uniform> ao: Ao;
@group(0) @binding(1) var depth: texture_depth_multisampled_2d;
@group(0) @binding(2) var occluded: texture_2d<f32>;

const SAMPLES: u32 = 12u;
const STRENGTH: f32 = 2.6;
// How far above a surface, as a sine, something must rise to shade it, so gentle curves stay clean.
const BIAS: f32 = 0.08;

// Where the other samples of a pixel lie from its first.
const OTHERS: array<vec2<f32>, 3> = array<vec2<f32>, 3>(vec2<f32>(0.5, 0.25), vec2<f32>(-0.25, 0.5), vec2<f32>(0.25, 0.75));

fn near(p: vec2<i32>) -> f32 {
    return sampled(p, 0);
}

// One over the distance, which unlike the distance changes evenly across a flat face on screen; 0 in the void.
fn sampled(p: vec2<i32>, i: i32) -> f32 {
    let d = textureLoad(depth, clamp(p, vec2<i32>(0), vec2<i32>(textureDimensions(depth)) - 1), i);
    return select(0.0, d * ao.lens.z + ao.lens.w, d > 0.0);
}

// How `near` changes a pixel along `axis`, from the side of `p` that lies on the same face.
fn slope(p: vec2<i32>, here: f32, axis: vec2<i32>) -> f32 {
    let before = near(p - axis);
    let after = near(p + axis);
    let bend_before = abs(here - 2.0 * before + near(p - 2 * axis));
    let bend_after = abs(here - 2.0 * after + near(p + 2 * axis));
    return select(after - here, here - before, bend_before < bend_after);
}

fn slopes(p: vec2<i32>, here: f32) -> vec2<f32> {
    return vec2<f32>(slope(p, here, vec2<i32>(1, 0)), slope(p, here, vec2<i32>(0, 1)));
}

// Where a pixel lies on the plane one unit ahead of the camera.
fn ahead(p: vec2<i32>) -> vec2<f32> {
    let ndc = (vec2<f32>(p) + 0.5) / vec2<f32>(textureDimensions(depth)) * 2.0 - 1.0;
    return ndc * vec2<f32>(1.0, -1.0) * ao.lens.xy;
}

@vertex
fn vs_screen(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    return vec4<f32>(f32(i & 1u) * 4.0 - 1.0, f32(i >> 1u) * 4.0 - 1.0, 0.5, 1.0);
}

// Ambient obscurance: what rises above a pixel's face within the radius, and how near and steep it is.
@fragment
fn fs_occlude(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    let p = vec2<i32>(at.xy);
    let here = near(p);
    if here <= 0.0 {
        return vec4<f32>(1.0);
    }
    let size = vec2<i32>(textureDimensions(depth));
    let eye = ahead(p);
    let tilt = slopes(p, here) * vec2<f32>(size) / (vec2<f32>(2.0, -2.0) * ao.lens.xy);
    let normal = normalize(vec3<f32>(-tilt, here - dot(tilt, eye)));
    let origin = vec3<f32>(eye, -1.0) / here;
    let wide = ao.reach.y * here;
    let pixels = min(wide, ao.reach.z);
    let radius = ao.reach.x * pixels / wide;
    // Sixteen turns of the sample spiral, which the 4 by 4 blur averages away.
    let k = u32((p.x & 3) * 4 + (p.y & 3) * 5) % 16u;
    var sum = 0.0;
    for (var i = 0u; i < SAMPLES; i++) {
        let angle = f32(i) * 2.3999632 + f32(k) * 0.3926991;
        let r = pixels * (f32(i) + (f32(k * 7u % 16u) + 0.5) / 16.0) / f32(SAMPLES);
        let q = clamp(p + vec2<i32>(round(vec2<f32>(cos(angle), sin(angle)) * r)), vec2<i32>(0), size - 1);
        let there = near(q);
        if there <= 0.0 {
            continue;
        }
        let v = vec3<f32>(ahead(q), -1.0) / there - origin;
        let far = dot(v, v);
        sum += max(dot(v, normal) * inverseSqrt(far + 0.0001) - BIAS, 0.0) * max(1.0 - far / (radius * radius), 0.0);
    }
    let shade = STRENGTH * sum / f32(SAMPLES) * smoothstep(1.5, 5.0, pixels);
    return vec4<f32>(max(1.0 - shade, 0.0));
}

// Averages the 16 turns over the pixels on the same surface, and multiplies the view by the result.
@fragment
fn fs_darken(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    let p = vec2<i32>(at.xy);
    let here = near(p);
    if here <= 0.0 {
        discard;
    }
    let tilt = slopes(p, here);
    let last = vec2<i32>(textureDimensions(depth)) - 1;
    let gap = here * here * ao.reach.x * 0.01;
    // A pixel where two faces meet takes the shade of both, or the brighter one would shine through as dots.
    var others = OTHERS;
    var meets = false;
    for (var i = 0; i < 3; i++) {
        meets = meets || abs(sampled(p, i + 1) - here - dot(tilt, others[i])) > here * 0.0001;
    }
    var sum = 0.0;
    var count = 0.0;
    for (var y = -2; y < 2; y++) {
        for (var x = -2; x < 2; x++) {
            let o = vec2<i32>(x, y);
            let same = select(0.0, 1.0, meets || abs(near(p + o) - here - dot(tilt, vec2<f32>(o))) < gap);
            sum += same * textureLoad(occluded, clamp(p + o, vec2<i32>(0), last), 0).r;
            count += same;
        }
    }
    let shade = sum / max(count, 1.0);
    return vec4<f32>(vec3<f32>(shade * shade), 1.0);
}
