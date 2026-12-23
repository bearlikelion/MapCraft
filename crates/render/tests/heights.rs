//! What 2D views filled by height show, drawn offscreen; skipped without a GPU.

use std::collections::BTreeSet;

use mapcraft_geom::{Aabb, DVec2, DVec3};
use mapcraft_map::{Brush, Entity, Map, NodeKind, ROOT, TexDefaults};
use mapcraft_render::{Camera, NoStyle, RenderMode, Renderer, View, build_scene, headless_renderer};

/// A map of blocks of `material`, with a light at each of `lights`.
fn map_of(blocks: &[([f64; 3], [f64; 3], &str)], lights: &[[f64; 3]]) -> Map {
    let mut map = Map::new();
    let mut e = map.edit();
    for (min, max, material) in blocks {
        let tex = TexDefaults { material: (*material).into(), scale: 1.0 };
        let owner = if *material == "tools/toolstrigger" { e.insert(ROOT, NodeKind::Entity(Entity::new("trigger_once"))).unwrap() } else { ROOT };
        e.insert(owner, NodeKind::Brush(Brush::cuboid(Aabb::new((*min).into(), (*max).into()), &tex))).unwrap();
    }
    for [x, y, z] in lights {
        let mut light = Entity::new("light");
        light.set("origin", format!("{x} {y} {z}"));
        e.insert(ROOT, NodeKind::Entity(light)).unwrap();
    }
    map.apply(e.finish());
    map
}

/// The color a view from one side of the map shows at each world point.
fn colors(renderer: &mut Renderer, map: &Map, view: View, points: &[[f64; 3]]) -> Vec<[u8; 3]> {
    renderer.set_scene(&build_scene(map, &BTreeSet::new(), &BTreeSet::new(), &|_| None, &NoStyle, true, None));
    let mut camera = Camera::new(view);
    camera.zoom = 0.25;
    let target = renderer.target([400, 400]);
    renderer.render(&target, &camera, RenderMode::Textured, None, &[]);
    let rgba = renderer.read_rgba(&target).unwrap();
    let at = |p: &[f64; 3]| {
        let s = camera.project(DVec3::from(*p), DVec2::splat(400.0)).unwrap();
        let o = (s.y as usize * 400 + s.x as usize) * 4;
        [rgba[o], rgba[o + 1], rgba[o + 2]]
    };
    points.iter().map(at).collect()
}

const BLACK: [u8; 3] = [0, 0, 0];

fn blue([r, _, b]: [u8; 3]) -> bool {
    b > r && b > 60
}

fn gray([r, g, b]: [u8; 3]) -> bool {
    r > 40 && b < 120 && b.abs_diff(r) < 20 && g.abs_diff(r) < 20
}

fn pale(c: [u8; 3]) -> bool {
    c.iter().all(|c| *c > 200)
}

/// A low room at the left and a high one at the right, with a wall between them, all under one roof.
const ROOMS: [([f64; 3], [f64; 3], &str); 7] = [
    ([-512.0, -256.0, -16.0], [512.0, 256.0, 0.0], "wall"),
    ([64.0, -240.0, 0.0], [512.0, 240.0, 256.0], "wall"),
    ([-64.0, -240.0, 0.0], [64.0, 240.0, 512.0], "wall"),
    ([-512.0, 240.0, 0.0], [512.0, 256.0, 512.0], "wall"),
    ([-512.0, -256.0, 0.0], [512.0, -240.0, 512.0], "wall"),
    ([-512.0, -256.0, 512.0], [512.0, 256.0, 528.0], "wall"),
    // Covers the low room without hiding it.
    ([-512.0, -240.0, 100.0], [-64.0, 240.0, 200.0], "tools/toolstrigger"),
];

#[test]
fn a_roofed_map_shows_its_floors_and_tells_walls_from_the_void() {
    let Some(mut renderer) = headless_renderer() else { return };
    let map = map_of(&ROOMS, &[[-300.0, 100.0, 64.0], [300.0, 100.0, 320.0]]);
    let points = [[-300.0, 0.0, 0.0], [300.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 600.0, 0.0]];
    renderer.heights = true;
    let shown = colors(&mut renderer, &map, View::Top, &points);
    assert!(blue(shown[0]) && pale(shown[1]), "the low floor is blue and the high one pale: {shown:?}");
    assert!(gray(shown[2]), "the wall is gray: {shown:?}");
    assert_eq!(shown[3], BLACK, "the void stays black");

    renderer.heights = false;
    assert_eq!(colors(&mut renderer, &map, View::Top, &points), [BLACK; 4], "a wireframe fills nothing");
}

#[test]
fn a_roof_of_many_slices_hides_no_floor() {
    let Some(mut renderer) = headless_renderer() else { return };
    renderer.heights = true;
    let mut blocks = ROOMS.to_vec();
    blocks.extend((0..14).map(|i| ([-512.0, -256.0, 528.0 + 16.0 * f64::from(i)], [512.0, 256.0, 544.0 + 16.0 * f64::from(i)], "wall")));
    let map = map_of(&blocks, &[[-300.0, 100.0, 64.0], [300.0, 100.0, 320.0]]);
    let shown = colors(&mut renderer, &map, View::Top, &[[-300.0, 0.0, 0.0], [300.0, 0.0, 0.0], [0.0, 0.0, 0.0]]);
    assert!(blue(shown[0]) && pale(shown[1]) && gray(shown[2]), "both floors show under the slices: {shown:?}");
}

#[test]
fn an_open_map_shows_its_tops() {
    let Some(mut renderer) = headless_renderer() else { return };
    renderer.heights = true;
    let map = map_of(&ROOMS[..3], &[[-300.0, 100.0, 64.0], [300.0, 100.0, 320.0]]);
    let shown = colors(&mut renderer, &map, View::Top, &[[-300.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 600.0, 0.0]]);
    assert!(blue(shown[0]) && pale(shown[1]), "the wall's top is the highest surface: {shown:?}");
    assert_eq!(shown[2], BLACK);
}

#[test]
fn a_courtyard_beside_roofed_rooms_shows_its_ground() {
    let Some(mut renderer) = headless_renderer() else { return };
    renderer.heights = true;
    let mut blocks = ROOMS.to_vec();
    blocks.extend([([-512.0, 256.0, -16.0], [512.0, 700.0, 0.0], "wall"), ([-512.0, 700.0, -16.0], [512.0, 780.0, 512.0], "wall")]);
    let lights = [
        [-300.0, 100.0, 64.0],
        [-300.0, 0.0, 64.0],
        [-300.0, -100.0, 64.0],
        [300.0, 0.0, 320.0],
        [300.0, 100.0, 320.0],
        [0.0, 400.0, 64.0],
        [100.0, 400.0, 64.0],
    ];
    let shown = colors(&mut renderer, &map_of(&blocks, &lights), View::Top, &[[0.0, 500.0, 0.0], [-400.0, 50.0, 0.0], [0.0, 0.0, 0.0], [0.0, 740.0, 0.0]]);
    assert!(blue(shown[0]) && shown[0] == shown[1], "the courtyard shows like the room at its height: {shown:?}");
    assert!(gray(shown[2]) && gray(shown[3]), "walls are gray, in the open too: {shown:?}");
}

#[test]
fn a_view_from_the_side_looks_into_the_rooms() {
    let Some(mut renderer) = headless_renderer() else { return };
    renderer.heights = true;
    let map = map_of(&ROOMS, &[[-300.0, 100.0, 64.0], [300.0, 100.0, 320.0]]);
    let shown = colors(&mut renderer, &map, View::Side, &[[-300.0, 0.0, 300.0], [300.0, 0.0, 400.0], [300.0, 0.0, 100.0], [0.0, 0.0, 300.0]]);
    assert!(shown[0] != BLACK && shown[1] != BLACK, "both rooms show their far wall: {shown:?}");
    assert!(gray(shown[2]) && gray(shown[3]), "the solid under the high floor and the wall between are gray: {shown:?}");
}
