struct Globals {
    view_proj: mat4x4<f32>,
};

struct Plan {
    // xyz points toward the viewer; w is the highest depth of ground under the open sky.
    toward: vec4<f32>,
    // The depths of the lowest and the highest color, of the least headroom and of one pixel.
    range: vec4<f32>,
    // The target's size and a dot's radius in pixels, and the depth of the least step that gets an outline.
    screen: vec4<f32>,
};

@group(0) @binding(0) var<uniform> globals: Globals;
@group(1) @binding(0) var<uniform> plan: Plan;
@group(1) @binding(1) var ceilings: texture_2d<f32>;
@group(1) @binding(2) var floors: texture_2d<f32>;

// A quarter unit in depth, more than the depth texture rounds by and less than the thinnest panel.
const TOUCH: f32 = 0.00000024;
const EDGE_ON: f32 = 0.01;

// The fill reads the topmost surfaces here.
fn shown(p: vec2<i32>) -> f32 {
    let floor = at(floors, p);
    if floor > 0.0 {
        return floor;
    }
    let top = at(ceilings, p);
    return select(0.0, top, top <= plan.toward.w);
}

fn at(t: texture_2d<f32>, p: vec2<i32>) -> f32 {
    return textureLoad(t, clamp(p, vec2<i32>(0), vec2<i32>(plan.screen.xy) - 1), 0).r;
}

struct Surface {
    @builtin(position) clip: vec4<f32>,
    @location(0) facing: f32,
};

@vertex
fn vs_surface(@location(0) pos: vec3<f32>, @location(1) normal: vec3<f32>) -> Surface {
    var o: Surface;
    o.clip = globals.view_proj * vec4<f32>(pos, 1.0);
    o.facing = dot(normal, plan.toward.xyz);
    return o;
}

@fragment
fn fs_ceiling(i: Surface) {
    if i.facing > -EDGE_ON || i.clip.z >= at(floors, vec2<i32>(i.clip.xy)) - TOUCH {
        discard;
    }
}

@fragment
fn fs_floor(i: Surface) {
    if i.facing < EDGE_ON || i.clip.z > at(ceilings, vec2<i32>(i.clip.xy)) + TOUCH {
        discard;
    }
}

@vertex
fn vs_screen(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    return vec4<f32>(f32(i & 1u) * 4.0 - 1.0, f32(i >> 1u) * 4.0 - 1.0, 0.5, 1.0);
}

@fragment
fn fs_keep(@builtin(position) p: vec4<f32>) -> @builtin(frag_depth) f32 {
    let floor = at(floors, vec2<i32>(p.xy));
    if floor <= 0.0 || at(ceilings, vec2<i32>(p.xy)) - floor < plan.range.z {
        discard;
    }
    return floor;
}

const RAMP: array<vec3<f32>, 11> = array<vec3<f32>, 11>(
    vec3<f32>(0.0176, 0.0296, 0.1946),
    vec3<f32>(0.0194, 0.1022, 0.2789),
    vec3<f32>(0.0232, 0.2232, 0.3050),
    vec3<f32>(0.0497, 0.3231, 0.1812),
    vec3<f32>(0.1329, 0.4020, 0.1119),
    vec3<f32>(0.4342, 0.4564, 0.0844),
    vec3<f32>(0.7605, 0.4452, 0.0762),
    vec3<f32>(0.7605, 0.2542, 0.0578),
    vec3<f32>(0.7157, 0.1144, 0.0452),
    vec3<f32>(0.8388, 0.4072, 0.3231),
    vec3<f32>(0.9560, 0.8550, 0.7913),
);

fn ramp(depth: f32) -> vec3<f32> {
    var colors = RAMP;
    let x = clamp((depth - plan.range.x) / (plan.range.y - plan.range.x), 0.0, 1.0) * 10.0;
    let i = min(u32(x), 9u);
    return mix(colors[i], colors[i + 1u], x - f32(i));
}

// Brushes with no floor to show, such as walls; the void around them is black.
const SOLID: vec3<f32> = vec3<f32>(0.07, 0.075, 0.085);

// How much of its color a pixel keeps, less on an outline.
fn unlined(c: vec2<i32>, solid: bool) -> f32 {
    let here = select(shown(c), at(ceilings, c), solid);
    // A slope keeps the same rise on both sides of a pixel; only a step or the end of a surface changes it.
    var step = 0.0;
    for (var a = 0; a < 2; a++) {
        let d = select(vec2<i32>(0, 1), vec2<i32>(1, 0), a == 0);
        let before = select(shown(c - d), at(ceilings, c - d), solid);
        let after = select(shown(c + d), at(ceilings, c + d), solid);
        if before > 0.0 && after > 0.0 {
            step = max(step, abs(before + after - 2.0 * here));
        }
    }
    let limit = max(plan.screen.w, plan.range.w * 3.0);
    return mix(1.0, 0.16, smoothstep(limit * 0.6, limit * 1.4, step));
}

@fragment
fn fs_fill(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {
    let c = vec2<i32>(p.xy);
    let here = shown(c);
    var rim = 0.0;
    var near = 0.0;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let h = shown(c + vec2<i32>(x, y));
            rim += select(0.0, select(0.7, 1.0, x == 0 || y == 0), h > 0.0);
            near = max(near, h);
        }
    }
    if here > 0.0 {
        return vec4<f32>(ramp(here) * unlined(c, false), 1.0);
    }
    let outline = vec4<f32>(ramp(near) * 0.16, min(rim / 3.0, 1.0));
    if at(ceilings, c) > 0.0 {
        return vec4<f32>(mix(SOLID * unlined(c, true), outline.rgb, outline.a), 1.0);
    }
    if near <= 0.0 {
        discard;
    }
    return outline;
}

struct Dot {
    @builtin(position) clip: vec4<f32>,
    @location(0) color: vec4<f32>,
    @location(1) at: vec2<f32>,
};

@vertex
fn vs_dot(@builtin(vertex_index) i: u32, @location(0) pos: vec3<f32>, @location(1) color: vec4<f32>) -> Dot {
    var o: Dot;
    o.at = vec2<f32>(f32(i & 1u), f32(i >> 1u)) * 2.0 - 1.0;
    o.clip = globals.view_proj * vec4<f32>(pos, 1.0);
    o.clip = vec4<f32>(o.clip.xy + o.at * (plan.screen.z + 2.0) * 2.0 / plan.screen.xy, o.clip.zw);
    o.color = color;
    return o;
}

@fragment
fn fs_dot(i: Dot) -> @location(0) vec4<f32> {
    let r = length(i.at) * (plan.screen.z + 2.0);
    let rim = plan.screen.z + min(plan.screen.z, 1.0);
    let cover = 1.0 - smoothstep(rim - 0.5, rim + 0.5, r);
    let inside = 1.0 - smoothstep(plan.screen.z - 0.5, plan.screen.z + 0.5, r);
    return vec4<f32>(i.color.rgb * inside, cover);
}
