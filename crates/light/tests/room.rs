//! Bakes small sealed rooms and checks the light that lands on their faces.

use std::collections::BTreeSet;

use mapcraft_geom::{Aabb, DVec3};
use mapcraft_light::{Lightmap, Progress, Settings, Surface, bake, rgbe, shade};
use mapcraft_map::{Brush, Entity, Map, NodeId, NodeKind, ROOT, TexDefaults};

fn tex() -> TexDefaults {
    TexDefaults { material: "dev/grid".into(), scale: 1.0 }
}

/// A hollow box with 16 unit walls around the inside `min..max`.
fn room(map: &mut Map, min: DVec3, max: DVec3) -> Vec<NodeId> {
    let t = 16.0;
    let (lo, hi) = (min - t, max + t);
    let slabs = [
        Aabb::new(lo, DVec3::new(hi.x, hi.y, min.z)),
        Aabb::new(DVec3::new(lo.x, lo.y, max.z), hi),
        Aabb::new(DVec3::new(lo.x, lo.y, min.z), DVec3::new(min.x, hi.y, max.z)),
        Aabb::new(DVec3::new(max.x, lo.y, min.z), DVec3::new(hi.x, hi.y, max.z)),
        Aabb::new(DVec3::new(min.x, lo.y, min.z), DVec3::new(max.x, min.y, max.z)),
        Aabb::new(DVec3::new(min.x, max.y, min.z), DVec3::new(max.x, hi.y, max.z)),
    ];
    slabs.into_iter().map(|b| add(map, NodeKind::Brush(Brush::cuboid(b, &tex())))).collect()
}

fn add(map: &mut Map, kind: NodeKind) -> NodeId {
    let mut e = map.edit();
    let id = e.insert(ROOT, kind).unwrap();
    let changes = e.finish();
    map.apply(changes);
    id
}

fn light(map: &mut Map, at: DVec3, keys: &[(&str, &str)]) {
    let mut e = Entity::new("light");
    e.set("origin", format!("{} {} {}", at.x, at.y, at.z));
    for (k, v) in keys {
        e.set(*k, *v);
    }
    add(map, NodeKind::Entity(e));
}

fn run(map: &Map, settings: &Settings) -> Lightmap {
    run_with(map, settings, &|_| Surface::default())
}

fn run_with(map: &Map, settings: &Settings, surface: &(dyn Fn(&str) -> Surface + Sync)) -> Lightmap {
    let (lm, warnings) = bake(map, surface, &BTreeSet::new(), settings, None, &Progress::default()).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    lm
}

fn world(map: &mut Map, keys: &[(&str, &str)]) {
    let mut world = Entity::new("worldspawn");
    for (k, v) in keys {
        world.set(*k, *v);
    }
    let mut e = map.edit();
    e.set_kind(ROOT, NodeKind::World(world)).unwrap();
    let changes = e.finish();
    map.apply(changes);
}

/// What Godot shows at world point `p` on the face of `node` facing `normal`.
fn seen(lm: &Lightmap, map: &Map, node: NodeId, normal: DVec3, p: DVec3) -> f64 {
    color(lm, map, node, normal, p).x
}

fn color(lm: &Lightmap, map: &Map, node: NodeId, normal: DVec3, p: DVec3) -> DVec3 {
    let b = map.get(node).unwrap().kind.brush().unwrap();
    let face = b.faces.iter().position(|f| f.plane().unwrap().normal.abs_diff_eq(normal, 1e-6)).unwrap();
    let f = lm.face(node, face).unwrap_or_else(|| panic!("no lightmap for face {face} of {node:?}"));
    let uv = f.uv_at(p.to_array());
    let s = f64::from(lm.size);
    let (x, y) = ((f64::from(uv[0]) * s) as usize, (f64::from(uv[1]) * s) as usize);
    let slice = &lm.slices[f.slice as usize];
    let at = y * lm.size as usize + x;
    let texels = std::array::from_fn(|k| rgbe::decode(slice.layers[k][at]));
    shade(&texels, normal)
}

fn direct_only() -> Settings {
    Settings { luxel: 8.0, slice: 512, bounces: 0, rays: 8, sun_samples: 1, threads: 2, ..Settings::default() }
}

#[test]
fn a_light_falls_off_with_distance_squared() {
    let mut map = Map::new();
    let walls = room(&mut map, DVec3::new(-512.0, -512.0, 0.0), DVec3::new(512.0, 512.0, 512.0));
    light(&mut map, DVec3::new(0.0, 0.0, 100.0), &[("_light", "255 255 255 255")]);
    let lm = run(&map, &direct_only());
    let floor = walls[0];
    let below = seen(&lm, &map, floor, DVec3::Z, DVec3::new(4.0, 4.0, 0.0));
    assert!((below - 1.0).abs() < 0.08, "under the light: {below}");
    // 100 units out the light is sqrt(2) times farther and strikes at 45 degrees: 0.5 * 0.707.
    let aside = seen(&lm, &map, floor, DVec3::Z, DVec3::new(100.0, 0.0, 0.0));
    assert!((aside - 0.354).abs() < 0.05, "off to the side: {aside}");
}

#[test]
fn a_pillar_casts_a_shadow() {
    let mut map = Map::new();
    let walls = room(&mut map, DVec3::new(-512.0, -512.0, 0.0), DVec3::new(512.0, 512.0, 512.0));
    add(&mut map, NodeKind::Brush(Brush::cuboid(Aabb::new(DVec3::new(-32.0, -32.0, 0.0), DVec3::new(32.0, 32.0, 256.0)), &tex())));
    light(&mut map, DVec3::new(-256.0, 0.0, 128.0), &[("_light", "255 255 255 255")]);
    let lm = run(&map, &direct_only());
    let lit = seen(&lm, &map, walls[0], DVec3::Z, DVec3::new(-256.0, 200.0, 0.0));
    let shaded = seen(&lm, &map, walls[0], DVec3::Z, DVec3::new(128.0, 0.0, 0.0));
    assert!(lit > 0.05, "lit side {lit}");
    assert!(shaded < lit * 0.05, "behind the pillar {shaded} vs {lit}");
}

#[test]
fn bounce_lights_the_ceiling_a_downward_spot_misses() {
    let mut map = Map::new();
    let walls = room(&mut map, DVec3::new(-256.0, -256.0, 0.0), DVec3::new(256.0, 256.0, 256.0));
    let mut e = Entity::new("light_spot");
    e.set("origin", "0 0 200");
    e.set("_light", "255 255 255 2000");
    e.set("angles", "-90 0 0");
    add(&mut map, NodeKind::Entity(e));
    let ceiling = |s: &Settings| seen(&run(&map, s), &map, walls[1], -DVec3::Z, DVec3::new(100.0, 100.0, 256.0));
    let dark = ceiling(&direct_only());
    let bounced = ceiling(&Settings { bounces: 2, rays: 64, ..direct_only() });
    assert!(dark < 1e-3, "no direct light reaches the ceiling: {dark}");
    assert!(bounced > 0.02, "bounce should light it: {bounced}");
}

#[test]
fn unlit_outer_faces_collapse_to_one_luxel() {
    let mut map = Map::new();
    let walls = room(&mut map, DVec3::new(-512.0, -512.0, 0.0), DVec3::new(512.0, 512.0, 512.0));
    light(&mut map, DVec3::new(0.0, 0.0, 100.0), &[("_light", "255 255 255 255")]);
    let lm = run(&map, &direct_only());
    let b = map.get(walls[0]).unwrap().kind.brush().unwrap();
    let under = b.faces.iter().position(|f| f.plane().unwrap().normal.z < -0.5).unwrap();
    let f = lm.face(walls[0], under).unwrap();
    assert_eq!(&f.uv[0][..3], &[0.0, 0.0, 0.0], "the outside of the floor is one dark luxel");
}

#[test]
fn an_untextured_zone_on_the_floor_casts_no_shadow() {
    let mut map = Map::new();
    let walls = room(&mut map, DVec3::new(-512.0, -512.0, 0.0), DVec3::new(512.0, 512.0, 512.0));
    let zone = Brush::cuboid(Aabb::new(DVec3::new(-496.0, -496.0, 0.0), DVec3::new(496.0, 496.0, 256.0)), &TexDefaults { material: String::new(), scale: 1.0 });
    let mut e = Entity::new("kill_box");
    e.set("origin", "0 0 0");
    let kill = add(&mut map, NodeKind::Entity(e));
    let mut edit = map.edit();
    edit.insert(kill, NodeKind::Brush(zone)).unwrap();
    let changes = edit.finish();
    map.apply(changes);
    light(&mut map, DVec3::new(0.0, 0.0, 100.0), &[("_light", "255 255 255 255")]);
    let lm = run(&map, &direct_only());
    let below = seen(&lm, &map, walls[0], DVec3::Z, DVec3::new(4.0, 4.0, 0.0));
    assert!((below - 1.0).abs() < 0.08, "under the light through the zone: {below}");
}

#[test]
fn a_displaced_ridge_is_lightmapped_and_casts_a_shadow() {
    let mut map = Map::new();
    room(&mut map, DVec3::new(-512.0, -512.0, 0.0), DVec3::new(512.0, 512.0, 512.0));
    let mut b = Brush::cuboid(Aabb::new(DVec3::new(-256.0, -256.0, 0.0), DVec3::new(256.0, 256.0, 16.0)), &tex());
    let solid = b.solid().unwrap();
    let top = b.faces.iter().position(|f| f.plane().unwrap().normal.z > 0.9).unwrap();
    let corners = &solid.faces[top].as_ref().unwrap().0;
    let mut d = mapcraft_map::Displacement::new(4, corners[0]);
    d.heights = d.base(corners).unwrap().iter().map(|p| 128.0 * (1.0 - p.x.abs() / 32.0).max(0.0)).collect();
    b.faces[top].disp = Some(d);
    let floor = add(&mut map, NodeKind::Brush(b));
    light(&mut map, DVec3::new(-256.0, 0.0, 64.0), &[("_light", "255 255 255 255")]);
    let lm = run(&map, &direct_only());
    let lit = seen(&lm, &map, floor, DVec3::Z, DVec3::new(-128.0, 0.0, 16.0));
    let shaded = seen(&lm, &map, floor, DVec3::Z, DVec3::new(160.0, 0.0, 16.0));
    assert!(lit > 0.05, "the side facing the light {lit}");
    assert!(shaded < lit * 0.05, "behind the ridge {shaded} vs {lit}");
}

#[test]
fn a_box_on_the_floor_leaves_no_dark_fringe() {
    let mut map = Map::new();
    let floor = add(&mut map, NodeKind::Brush(Brush::cuboid(Aabb::new(DVec3::new(-256.0, -256.0, -16.0), DVec3::new(256.0, 256.0, 0.0)), &tex())));
    add(&mut map, NodeKind::Brush(Brush::cuboid(Aabb::new(DVec3::new(-30.0, -30.0, 0.0), DVec3::new(30.0, 30.0, 64.0)), &tex())));
    let mut sun = Entity::new("light_environment");
    sun.set("angles", "90 0 0");
    add(&mut map, NodeKind::Entity(sun));
    let lm = run(&map, &Settings { luxel: 16.0, ..direct_only() });
    let open = seen(&lm, &map, floor, DVec3::Z, DVec3::new(-100.0, 0.0, 0.0));
    // This luxel's center lies under the box, yet it also covers the open floor beside it.
    let beside = seen(&lm, &map, floor, DVec3::Z, DVec3::new(-31.0, 0.0, 0.0));
    assert!(open > 0.9, "open floor under a noon sun: {open}");
    assert!((beside - open).abs() < 0.05, "beside the box {beside} vs {open}");
}

#[test]
fn worldspawn_sets_the_ray_bias() {
    let mut map = Map::new();
    let mut world = Entity::new("worldspawn");
    world.set("_lightmap_bias", "2");
    let mut e = map.edit();
    e.set_kind(ROOT, NodeKind::World(world)).unwrap();
    let changes = e.finish();
    map.apply(changes);
    assert_eq!(Settings::default().for_map(&map).bias, 2.0);
    assert_eq!(Settings::default().for_map(&Map::new()).bias, 0.5);
}

#[test]
fn dirt_darkens_a_corner_and_leaves_the_open_floor() {
    let mut map = Map::new();
    let walls = room(&mut map, DVec3::new(-256.0, -256.0, 0.0), DVec3::new(256.0, 256.0, 256.0));
    light(&mut map, DVec3::new(0.0, 0.0, 128.0), &[("_light", "255 255 255 255")]);
    let settings = Settings { rays: 32, ..direct_only() };
    let clean = run(&map, &settings);
    world(&mut map, &[("_dirt", "1")]);
    let dirty = run(&map, &settings.for_map(&map));
    let (corner, middle) = (DVec3::new(-244.0, -244.0, 0.0), DVec3::new(4.0, 4.0, 0.0));
    let at = |lm: &Lightmap, p: DVec3| seen(lm, &map, walls[0], DVec3::Z, p);
    assert!(at(&clean, corner) > 0.01, "the corner is lit: {}", at(&clean, corner));
    assert!(at(&dirty, corner) < at(&clean, corner) * 0.8, "dirt in the corner: {} vs {}", at(&dirty, corner), at(&clean, corner));
    assert!((at(&dirty, middle) - at(&clean, middle)).abs() < 0.01, "none in the open: {} vs {}", at(&dirty, middle), at(&clean, middle));
}

/// A floor under a noon sun with a slab floating over it, whose shadow ends at x = 4.
fn shadow_edge() -> (Map, NodeId) {
    let mut map = Map::new();
    let floor = add(&mut map, NodeKind::Brush(Brush::cuboid(Aabb::new(DVec3::new(-256.0, -256.0, -16.0), DVec3::new(256.0, 256.0, 0.0)), &tex())));
    add(&mut map, NodeKind::Brush(Brush::cuboid(Aabb::new(DVec3::new(-64.0, -128.0, 64.0), DVec3::new(4.0, 128.0, 80.0)), &tex())));
    let mut sun = Entity::new("light_environment");
    sun.set("angles", "90 0 0");
    sun.set("ambient_energy", "0");
    add(&mut map, NodeKind::Entity(sun));
    (map, floor)
}

#[test]
fn extra_samples_shade_a_luxel_the_shadow_edge_crosses() {
    let (map, floor) = shadow_edge();
    let edge = |extra: u32| {
        let lm = run(&map, &Settings { luxel: 16.0, extra, ..direct_only() });
        let at = |x: f64| seen(&lm, &map, floor, DVec3::Z, DVec3::new(x, 8.0, 0.0));
        (at(100.0), at(8.0))
    };
    let (open, one) = edge(1);
    assert!((one - open).abs() < 0.05, "one sample at the luxel's center is in the sun: {one} vs {open}");
    let (open, sixteen) = edge(4);
    assert!(sixteen > open * 0.6 && sixteen < open * 0.9, "a quarter of the luxel is in shadow: {sixteen} vs {open}");
}

#[test]
fn soft_blends_a_shadow_edge_into_its_neighbors() {
    let (map, floor) = shadow_edge();
    let edge = |soft: u32| {
        let lm = run(&map, &Settings { luxel: 16.0, soft, ..direct_only() });
        let at = |x: f64| seen(&lm, &map, floor, DVec3::Z, DVec3::new(x, 8.0, 0.0));
        (at(100.0), at(-8.0))
    };
    let (open, hard) = edge(0);
    assert!(hard < open * 0.05, "the luxel inside the shadow: {hard} vs {open}");
    let (open, soft) = edge(1);
    assert!(soft > open * 0.2 && soft < open * 0.45, "a third of its neighbors are lit: {soft} vs {open}");
}

#[test]
fn bounce_color_scale_takes_the_floor_s_color_out_of_the_bounce() {
    let mut map = Map::new();
    let walls = room(&mut map, DVec3::new(-256.0, -256.0, 0.0), DVec3::new(256.0, 256.0, 256.0));
    let mut e = Entity::new("light_spot");
    e.set("origin", "0 0 200");
    e.set("_light", "255 255 255 2000");
    e.set("angles", "-90 0 0");
    add(&mut map, NodeKind::Entity(e));
    let ceiling = |bounce_color: f64| {
        let settings = Settings { bounces: 1, rays: 64, bounce_color, ..direct_only() };
        let lm = run_with(&map, &settings, &|_| Surface { albedo: [0.8, 0.1, 0.1], emission: [0.0; 3] });
        color(&lm, &map, walls[1], -DVec3::Z, DVec3::new(100.0, 100.0, 256.0))
    };
    let red = ceiling(1.0);
    assert!(red.x > red.y * 4.0, "a red floor bounces red: {red}");
    let gray = ceiling(0.0);
    assert!(gray.x > 0.005 && (gray.x - gray.y).abs() < gray.x * 0.1, "and gray with no color kept: {gray}");
}

/// The mean light on the floor of a sealed room whose surfaces reflect `albedo` of it and all glow at 1.
fn glowing_room(albedo: f32, settings: &Settings) -> f64 {
    let mut map = Map::new();
    let walls = room(&mut map, DVec3::splat(-128.0), DVec3::splat(128.0));
    let lm = run_with(&map, settings, &|_| Surface { albedo: [albedo; 3], emission: [1.0; 3] });
    let at = |i: i32| f64::from(i) * 32.0 - 112.0;
    (0..64).map(|i| seen(&lm, &map, walls[0], DVec3::Z, DVec3::new(at(i % 8), at(i / 8), -128.0))).sum::<f64>() / 64.0
}

#[test]
fn each_bounce_adds_the_share_the_room_reflects() {
    for albedo in [0.1f32, 0.5] {
        let lit = |bounces: u32| glowing_room(albedo, &Settings { bounces, rays: 32, ..direct_only() });
        let direct = lit(0);
        for bounces in [1u32, 2, 4, 8, 16] {
            let series: f64 = (0..=bounces).map(|k| f64::from(albedo).powi(k as i32)).sum();
            let gain = lit(bounces) / direct;
            assert!((gain / series - 1.0).abs() < 0.01, "{bounces} bounces at {albedo}: {gain} vs {series}");
        }
    }
}

#[test]
fn bounce_scale_brightens_bounces_and_stays_bounded() {
    let lit = |albedo: f32, bounce_scale: f64| glowing_room(albedo, &Settings { bounces: 16, rays: 16, bounce_scale, ..direct_only() });
    assert_eq!(lit(0.1, 0.0), glowing_room(0.1, &Settings { rays: 16, ..direct_only() }), "none leaves the direct light");
    assert!((lit(0.1, 5.0) / lit(0.5, 1.0) - 1.0).abs() < 0.01, "a dark room bounces like a lighter one");
    let most = lit(0.1, 100.0);
    assert!((most / lit(0.95, 1.0) - 1.0).abs() < 0.01 && most < 20.0, "no surface bounces all of its light: {most}");
    assert_eq!(lit(0.95, 100.0), lit(0.95, 1.0));
    let print = |bounce_scale: f64| mapcraft_light::bake_fingerprint(&Map::new(), &Settings { bounce_scale, ..direct_only() }, &|_| Surface::default(), None);
    assert_ne!(print(1.0), print(2.0), "a bake at another scale is out of date");
}

#[test]
fn a_thin_glowing_strip_lights_the_room_evenly() {
    let mut map = Map::new();
    let walls = room(&mut map, DVec3::new(-256.0, -256.0, 0.0), DVec3::new(256.0, 256.0, 256.0));
    let strip = TexDefaults { material: "strip".into(), scale: 1.0 };
    add(&mut map, NodeKind::Brush(Brush::cuboid(Aabb::new(DVec3::new(-256.0, -200.0, 128.0), DVec3::new(-252.0, 200.0, 132.0)), &strip)));
    let glow = |m: &str| Surface { emission: [if m == "strip" { 10.0 } else { 0.0 }; 3], ..Surface::default() };
    let lm = run_with(&map, &Settings { rays: 32, ..direct_only() }, &glow);
    let row: Vec<f64> = (0..16).map(|i| seen(&lm, &map, walls[0], DVec3::Z, DVec3::new(0.0, f64::from(i) * 8.0 - 60.0, 0.0))).collect();
    let (low, high) = row.iter().fold((f64::MAX, 0.0f64), |(l, h), v| (l.min(*v), h.max(*v)));
    assert!(low > 0.0 && high < low * 1.2, "speckled: {low} to {high}");
}

#[test]
fn minlight_skips_excluded_materials() {
    let mut map = Map::new();
    let walls = room(&mut map, DVec3::new(-128.0, -128.0, 0.0), DVec3::new(128.0, 128.0, 128.0));
    let dark = TexDefaults { material: "dev/Dark".into(), scale: 1.0 };
    let block = add(&mut map, NodeKind::Brush(Brush::cuboid(Aabb::new(DVec3::new(-16.0, -16.0, 32.0), DVec3::new(16.0, 16.0, 64.0)), &dark)));
    world(&mut map, &[("_minlight", "128"), ("_minlight_exclude", "sky, dev/dark")]);
    let lm = run(&map, &direct_only());
    let floor = seen(&lm, &map, walls[0], DVec3::Z, DVec3::new(100.0, 100.0, 0.0));
    assert!((floor - 128.0 / 255.0).abs() < 0.02, "minlight on the floor: {floor}");
    let top = seen(&lm, &map, block, DVec3::Z, DVec3::new(0.0, 0.0, 64.0));
    assert!(top < 1e-3, "none on the excluded material: {top}");
}

#[test]
fn a_glowing_material_lights_the_room_and_is_part_of_the_bake() {
    let mut map = Map::new();
    let walls = room(&mut map, DVec3::new(-128.0, -128.0, 0.0), DVec3::new(128.0, 128.0, 128.0));
    let glow = |energy: f32| move |_: &str| Surface { emission: [energy; 3], ..Surface::default() };
    let floor = |energy: f32| seen(&run_with(&map, &direct_only(), &glow(energy)), &map, walls[0], DVec3::Z, DVec3::new(4.0, 4.0, 0.0));
    assert!(floor(1.0) > 0.1, "glowing walls light the floor: {}", floor(1.0));
    assert!(floor(0.0) < 1e-3, "and not at no energy: {}", floor(0.0));
    let print = |energy: f32| mapcraft_light::bake_fingerprint(&map, &direct_only(), &glow(energy), None);
    assert_eq!(print(1.0), print(1.0));
    assert_ne!(print(1.0), print(0.0), "a bake at another energy is out of date");
    let vrad = |rgbe: [u8; 4]| mapcraft_light::vrad::Vrad::read(&vrad_face([0.0, 0.0, 1.0], 0.0, &[[0.0; 3]; 3], rgbe)).unwrap();
    let with = |rgbe: [u8; 4]| mapcraft_light::bake_fingerprint(&map, &direct_only(), &glow(1.0), Some(&vrad(rgbe)));
    assert_ne!(with([64, 0, 64, 0]), with([64, 64, 0, 0]), "a bake from other VRAD light is out of date");
}

#[test]
fn a_map_title_is_not_part_of_the_bake() {
    let print = |keys: &[(&str, &str)]| {
        let mut map = Map::new();
        world(&mut map, keys);
        mapcraft_light::fingerprint(&map, &|_| Surface::default())
    };
    assert_eq!(print(&[("message", "a")]), print(&[("message", "ab")]), "typing a title must not restart the bake");
    assert_ne!(print(&[("_minlight", "1")]), print(&[("_minlight", "2")]), "a key the bake reads does");
}

#[test]
fn worldspawn_sets_the_bake_options() {
    let mut map = Map::new();
    world(
        &mut map,
        &[
            ("_lightmap_extra", "4"),
            ("_lightmap_soft", "2"),
            ("_bouncecolorscale", "0.25"),
            ("_bouncescale", "4"),
            ("_dirt", "1"),
            ("_dirtdepth", "64"),
            ("_dirtangle", "200"),
        ],
    );
    let s = Settings::default().for_map(&map);
    assert_eq!((s.extra, s.soft, s.bounce_color, s.bounce_scale), (4, 2, 0.25, 4.0));
    assert_eq!(s.dirt, Some(mapcraft_light::Dirt { depth: 64.0, scale: 1.0, gain: 1.0, angle: 90.0 }));
    let plain = Settings::default().for_map(&Map::new());
    assert_eq!((plain.extra, plain.soft, plain.bounce_color, plain.bounce_scale, plain.dirt), (1, 0, 1.0, 1.0, None));
}

/// VRAD's layout for one face: its plane, luxels 64 units apart from the corner, outline and one luxel color.
fn vrad_face(normal: [f32; 3], dist: f32, outline: &[[f32; 3]], rgbe: [u8; 4]) -> Vec<u8> {
    let mut b = b"MCVR".to_vec();
    for v in [1u32, 1] {
        b.extend(v.to_le_bytes());
    }
    for v in normal.into_iter().chain([dist]).chain([0.0; 8]) {
        b.extend(v.to_le_bytes());
    }
    for v in [1u32, 1, outline.len() as u32] {
        b.extend(v.to_le_bytes());
    }
    outline.iter().flatten().for_each(|v| b.extend(v.to_le_bytes()));
    b.extend(rgbe);
    b
}

#[test]
fn a_face_where_vrad_lit_one_keeps_its_light_and_the_rest_bake() {
    let mut map = Map::new();
    let walls = room(&mut map, DVec3::ZERO, DVec3::splat(256.0));
    light(&mut map, DVec3::splat(128.0), &[("light", "255 255 255 300")]);
    // A floor that VRAD lit a quarter as bright as white.
    let floor = [[0.0, 0.0, 0.0], [256.0, 0.0, 0.0], [256.0, 256.0, 0.0], [0.0, 256.0, 0.0]];
    let vrad = mapcraft_light::vrad::Vrad::read(&vrad_face([0.0, 0.0, 1.0], 0.0, &floor, [64, 64, 64, 0])).unwrap();
    let settings = Settings::default();
    let (lm, warnings) = bake(&map, &|_| Surface::default(), &BTreeSet::new(), &settings, Some(&vrad), &Progress::default()).unwrap();
    assert_eq!(warnings, ["1 of 36 faces keep the light their map was compiled with; the rest are baked"]);
    let kept = seen(&lm, &map, walls[0], DVec3::Z, DVec3::new(128.0, 128.0, 0.0));
    assert!((kept - 64.0 / 255.0).abs() < 0.01, "the floor shows VRAD's light: {kept}");
    let baked = seen(&lm, &map, walls[1], -DVec3::Z, DVec3::new(128.0, 128.0, 256.0));
    assert!(baked > 0.05, "the ceiling is baked from the light: {baked}");
}

/// The lightmap byte ericw-tools 0.18.1's `light` leaves at `level`, as a port draws it at twice its light.
fn quake_byte(shown: f64) -> f64 {
    (shown * 2.0).powf(1.0 / 2.2) * 127.5
}

#[test]
fn quake_lights_fill_a_floor_as_ericw_tools_does() {
    fn lamp(keys: &[(&'static str, &'static str)]) -> Vec<(&'static str, &'static str)> {
        [&[("light", "300")], keys].concat()
    }
    // Bytes the real tool wrote for these keys under a light 128 units up, at 0, 128 and 256 units from below it.
    let cases: [(Vec<(&str, &str)>, &[(&str, &str)], [f64; 3]); 9] = [
        (lamp(&[]), &[], [86.0, 50.0, 5.0]),
        (lamp(&[("wait", "0.5")]), &[], [118.0, 89.0, 56.0]),
        (lamp(&[("delay", "1")]), &[], [151.0, 90.0, 48.0]),
        (lamp(&[("delay", "2")]), &[], [152.0, 64.0, 21.0]),
        (vec![("light", "100"), ("delay", "3")], &[], [50.0, 42.0, 36.0]),
        (lamp(&[("delay", "5")]), &[], [37.0, 22.0, 10.0]),
        (lamp(&[("_anglescale", "1")]), &[], [86.0, 42.0, 3.0]),
        (lamp(&[("mangle", "0 -90 0"), ("angle", "60")]), &[], [86.0, 0.0, 0.0]),
        (lamp(&[]), &[("_range", "1")], [173.0, 101.0, 10.0]),
    ];
    for (keys, world_keys, bytes) in cases {
        let mut map = Map::new();
        world(&mut map, &[&[("lightmap_mode", "unshaded"), ("lightmap_gain", "2")], world_keys].concat());
        let floor = add(&mut map, NodeKind::Brush(Brush::cuboid(Aabb::new(DVec3::new(-512.0, -512.0, -16.0), DVec3::new(512.0, 512.0, 0.0)), &tex())));
        light(&mut map, DVec3::new(0.0, 0.0, 128.0), &keys);
        // Players and models see this sun; Quake's faces never did.
        add(&mut map, NodeKind::Entity(Entity::new("light_environment")));
        let lm = run(&map, &Settings { luxel: 8.0, bounces: 0, ..Settings::default() });
        for (x, byte) in [0.0, 128.0, 256.0].into_iter().zip(bytes) {
            let got = quake_byte(seen(&lm, &map, floor, DVec3::Z, DVec3::new(x, 0.0, 0.0)));
            assert!((got - byte).abs() < 3.5, "{keys:?} {world_keys:?} at {x}: {got:.1}, ericw-tools {byte}");
        }
    }
}

#[test]
fn quake_lights_add_up_in_screen_space_with_the_sun_and_sky_dome() {
    let cases: [(&[&str], &[(&str, &str)], f64); 5] = [
        (&["300", "200"], &[], 123.0),
        (&[], &[("_sunlight", "200")], 100.0),
        (&[], &[("_sunlight", "200"), ("_sun_mangle", "0 -45 0")], 85.0),
        (&[], &[("_sunlight2", "200")], 77.0),
        (&["-100"], &[("_sunlight", "200")], 100.0),
    ];
    for (lamps, world_keys, byte) in cases {
        let mut map = Map::new();
        world(&mut map, &[&[("lightmap_mode", "unshaded")], world_keys].concat());
        let floor = add(&mut map, NodeKind::Brush(Brush::cuboid(Aabb::new(DVec3::new(-512.0, -512.0, -16.0), DVec3::new(512.0, 512.0, 0.0)), &tex())));
        lamps.iter().for_each(|v| light(&mut map, DVec3::new(0.0, 0.0, 128.0), &[("light", v)]));
        let got = quake_byte(seen(&run(&map, &Settings { luxel: 8.0, bounces: 0, ..Settings::default() }), &map, floor, DVec3::Z, DVec3::ZERO));
        assert!((got - byte).abs() < 3.5, "{lamps:?} {world_keys:?}: {got:.1}, ericw-tools {byte}");
    }
}

#[test]
fn quakes_sun_shines_from_the_sky_whatever_is_behind_it() {
    for (material, byte) in [("tools/toolsskybox", 100.0), ("dev/ceiling", 0.0)] {
        let mut map = Map::new();
        world(&mut map, &[("lightmap_mode", "unshaded"), ("_sunlight", "200")]);
        let parts = room(&mut map, DVec3::splat(-256.0), DVec3::splat(256.0));
        // Another area right above, as compiled maps pack them.
        room(&mut map, DVec3::new(-256.0, -256.0, 288.0), DVec3::new(256.0, 256.0, 512.0));
        let mut brush = map.get(parts[1]).unwrap().kind.brush().unwrap().clone();
        brush.faces.iter_mut().for_each(|f| f.material = "tools/toolsnodraw".into());
        brush.faces.iter_mut().filter(|f| f.plane().unwrap().normal.z < -0.9).for_each(|f| f.material = material.into());
        let mut e = map.edit();
        e.set_kind(parts[1], NodeKind::Brush(brush)).unwrap();
        let changes = e.finish();
        map.apply(changes);
        let lm = run(&map, &Settings { bounces: 0, ..Settings::default() });
        let got = quake_byte(seen(&lm, &map, parts[0], DVec3::Z, DVec3::new(0.0, 0.0, -256.0)));
        assert!((got - byte).abs() < 3.5, "{material}: {got:.1}, not {byte}");
    }
}
