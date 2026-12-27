//! Drives the whole editor offscreen: create a brush with the block tool, undo it, place an entity.

use egui::{Event, Modifiers, PointerButton, Pos2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use mapcraft_ui::{MapCraftApp, Options};
use serde_json::{Value, json};

fn drag(h: &mut Harness<MapCraftApp>, a: Pos2, b: Pos2) {
    h.hover_at(a);
    h.run_steps(1);
    h.event(Event::PointerButton { pos: a, button: PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE });
    h.run_steps(1);
    for i in 1..=6 {
        h.hover_at(a + (b - a) * (i as f32 / 6.0));
        h.run_steps(1);
    }
    h.event(Event::PointerButton { pos: b, button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE });
    h.run_steps(2);
}

#[test]
fn block_tool_undo_and_entities() {
    let settings = tempfile::tempdir().unwrap();
    let options = Options { settings_dir: Some(settings.path().to_path_buf()), ..Options::default() };
    let mut h = Harness::builder().with_size(egui::Vec2::new(1600.0, 1000.0)).wgpu().build_eframe(|cc| MapCraftApp::new(cc, options));
    h.run_steps(3);
    assert_eq!(h.state().node_count_for_test(), 1);

    h.get_by_label("Block").click();
    h.run_steps(2);
    drag(&mut h, Pos2::new(960.0, 180.0), Pos2::new(1120.0, 260.0));
    assert_eq!(h.state().node_count_for_test(), 2, "dragging in the Top view makes a brush");

    h.state_mut().run_command_for_test("edit.undo");
    h.run_steps(2);
    assert_eq!(h.state().node_count_for_test(), 1);
    h.state_mut().run_command_for_test("edit.redo");
    h.run_steps(2);
    assert_eq!(h.state().node_count_for_test(), 2);

    h.get_by_label("Entity").click();
    h.run_steps(2);
    let p = Pos2::new(1200.0, 400.0);
    h.hover_at(p);
    h.run_steps(1);
    h.event(Event::PointerButton { pos: p, button: PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE });
    h.event(Event::PointerButton { pos: p, button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE });
    h.run_steps(3);
    assert_eq!(h.state().node_count_for_test(), 3, "clicking with the entity tool places an entity");
}

#[test]
fn select_drag_off_the_selection_in_3d_draws_a_block() {
    use mapcraft_geom::DVec3;
    let (mut h, _settings) = editor();
    let a = h.state().screen_for_test(0, DVec3::new(0.0, 0.0, 0.0));
    let b = h.state().screen_for_test(0, DVec3::new(128.0, 128.0, 0.0));
    drag(&mut h, a, b);
    assert_eq!(h.state().node_count_for_test(), 2, "dragging on the ground with Select draws a brush");
    drag(&mut h, b, a);
    assert_eq!(h.state().node_count_for_test(), 2, "dragging the new, selected brush moves it");
}

#[test]
fn a_sphere_becomes_a_tube_whose_path_points_drag() {
    use mapcraft_engine::Shape;
    use mapcraft_geom::{Aabb, DVec3};
    use mapcraft_map::{CurveOp, NodeId, NodeKind, Path, Tube};
    let (mut h, _settings) = editor();
    let s = h.state_mut().session_for_test();
    s.create_shape(Shape::Sphere(8), Aabb::new(DVec3::splat(-32.0), DVec3::splat(32.0))).unwrap();
    h.run_steps(2);
    h.state_mut().run_command_for_test("tools.tube");
    h.run_steps(2);
    h.state_mut().run_command_for_test("view.frame_all");
    h.run_steps(3);
    let group = *h.state_mut().session_for_test().selection.first().unwrap();
    let tube = |h: &mut Harness<MapCraftApp>| -> Tube {
        let NodeKind::Group(g) = h.state_mut().session_for_test().map.get(group).unwrap().kind.clone() else { panic!() };
        let Some(CurveOp::Tube(t)) = g.curve.as_deref().cloned() else { panic!() };
        t
    };
    let path = |h: &mut Harness<MapCraftApp>, id: NodeId| -> Path {
        let NodeKind::Path(p) = h.state_mut().session_for_test().map.get(id).unwrap().kind.clone() else { panic!() };
        p
    };
    let t = tube(&mut h);
    let (from, pieces) = (path(&mut h, t.path).points[2].pos, h.state().node_count_for_test());
    h.get_by_label("Floor slope");

    let a = h.state().screen_for_test(1, from);
    drag(&mut h, a, a + egui::vec2(0.0, 40.0));
    let to = path(&mut h, t.path).points[2].pos;
    assert!(to.distance(from) > 16.0 && to.z == from.z, "a point of the selected tube's path drags in the Top view: {from} {to}");
    assert_eq!(h.state_mut().session_for_test().selection.first(), Some(&group), "and the tube stays selected");
    let s = h.state_mut().session_for_test();
    let near = |s: &mapcraft_engine::Session| s.map.nodes().filter_map(|(_, n)| n.kind.brush()?.bounds().ok()).any(|b| b.center().distance(to) < 64.0);
    assert!(near(s), "the tube went with it");
    s.undo();
    s.grid = 512.0;
    assert_eq!(path(&mut h, t.path).points[2].pos, from);
    assert_eq!(h.state().node_count_for_test(), pieces);

    h.run_steps(2);
    drag(&mut h, a, a + egui::vec2(0.0, 40.0));
    let to = path(&mut h, t.path).points[2].pos;
    assert!(to.x % 512.0 == 0.0 && to.y % 512.0 == 0.0, "it lands on the grid, not on a corner of its own tube: {to}");
}

#[test]
fn blocks_in_2d_take_the_depth_of_the_last_selected_brushes() {
    use mapcraft_geom::{Aabb, DVec3};
    let (mut h, _settings) = editor();
    let s = h.state_mut().session_for_test();
    let tall = s.create_brush(Aabb::new(DVec3::new(0.0, 0.0, 16.0), DVec3::new(64.0, 64.0, 200.0))).unwrap();
    let low = s.create_brush(Aabb::new(DVec3::new(0.0, 0.0, -40.0), DVec3::new(64.0, 64.0, 0.0))).unwrap();
    s.selection = [tall, low].into();
    h.run_steps(2);
    h.state_mut().session_for_test().selection.clear();
    h.run_steps(2);
    h.get_by_label("Block").click();
    h.run_steps(2);
    let top = 1;
    let a = h.state().screen_for_test(top, DVec3::new(256.0, 256.0, 0.0));
    let b = h.state().screen_for_test(top, DVec3::new(384.0, 384.0, 0.0));
    drag(&mut h, a, b);
    let s = h.state_mut().session_for_test();
    let made = s.selected_brushes();
    assert_eq!(made.len(), 1, "the drag makes a brush");
    let bb = s.map.get(made[0]).and_then(|n| n.kind.brush()).unwrap().bounds().unwrap();
    assert_eq!((bb.min.z, bb.max.z), (-40.0, 200.0), "depth spans both brushes selected before");
}

fn editor() -> (Harness<'static, MapCraftApp>, tempfile::TempDir) {
    let settings = tempfile::tempdir().unwrap();
    let options = Options { settings_dir: Some(settings.path().to_path_buf()), ..Options::default() };
    let mut h = Harness::builder().with_size(egui::Vec2::new(1600.0, 1000.0)).wgpu().build_eframe(|cc| MapCraftApp::new(cc, options));
    h.run_steps(3);
    (h, settings)
}

#[test]
fn the_measure_tool_reads_between_corners_edges_and_faces() {
    use mapcraft_geom::{Aabb, DVec3};
    let (mut h, _settings) = editor();
    let s = h.state_mut().session_for_test();
    s.create_brush(Aabb::new(DVec3::ZERO, DVec3::new(64.0, 64.0, 64.0))).unwrap();
    s.create_brush(Aabb::new(DVec3::new(160.0, 0.0, 0.0), DVec3::new(224.0, 64.0, 32.0))).unwrap();
    s.select_all();
    h.state_mut().run_command_for_test("view.frame_selection");
    h.state_mut().run_command_for_test("tool.measure");
    h.run_steps(3);
    let before = h.state_mut().session_for_test().map.clone();
    let at = |h: &Harness<MapCraftApp>, view: usize, x: f64, y: f64, z: f64| h.state().screen_for_test(view, DVec3::new(x, y, z));

    // Edges facing each other in the Top view, both on the ground or both on top of their blocks.
    let (a, b) = (at(&h, 1, 64.0, 20.0, 0.0), at(&h, 1, 160.0, 40.0, 0.0));
    click(&mut h, a);
    h.hover_at(b);
    h.run_steps(2);
    assert_eq!(h.state().measured_for_test().as_deref(), Some("Distance: 101.19\nX 96  Z 32\nParallel"), "it reads before the second click");
    click(&mut h, b);
    let (corner, far) = (at(&h, 1, 0.0, 64.0, 0.0), at(&h, 1, 224.0, 64.0, 0.0));
    h.hover_at(far);
    h.run_steps(2);
    assert!(h.state().measured_for_test().is_some_and(|t| t.contains("X 96")), "a kept measurement stays while the pointer moves on");
    click(&mut h, corner);
    h.hover_at(far);
    h.run_steps(2);
    assert_eq!(h.state().measured_for_test().as_deref(), Some("Distance: 226.27\nX 224  Z 32\nSlope: 8.13°"), "a third click starts over");

    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    assert_eq!(h.state().measured_for_test(), None);
    assert_eq!(h.state().tool_for_test(), "Measure", "the first Escape only clears the measurement");
    let (top, lower) = (at(&h, 0, 32.0, 32.0, 64.0), at(&h, 0, 192.0, 32.0, 32.0));
    click(&mut h, top);
    h.hover_at(lower);
    h.run_steps(2);
    assert_eq!(h.state().measured_for_test().as_deref(), Some("Distance: 101.19\nX 96  Z 32\nParallel"), "two faces in the 3D view");
    assert_eq!(h.state_mut().session_for_test().map, before, "measuring changes nothing");
}

#[test]
fn an_array_runs_in_a_picked_direction_with_a_gap() {
    use mapcraft_geom::{Aabb, DVec3};
    let (mut h, _settings) = editor();
    let s = h.state_mut().session_for_test();
    s.create_brush(Aabb::new(DVec3::ZERO, DVec3::new(256.0, 32.0, 512.0))).unwrap();
    h.state_mut().run_command_for_test("tools.array");
    h.run_steps(2);
    h.get_by_label("-Y").click();
    h.run_steps(2);
    let field = Pos2::new(h.get_by_label("Direction").rect().right() + 24.0, h.get_by_label("Gap").rect().center().y);
    click(&mut h, field);
    h.run_steps(2);
    h.event(egui::Event::Text("96".into()));
    h.key_press(egui::Key::Enter);
    h.run_steps(2);
    h.get_by_label("Make copies").click();
    h.run_steps(2);
    let map = &h.state_mut().session_for_test().map;
    let mut at: Vec<DVec3> = map.nodes().filter_map(|(_, n)| Some(n.kind.brush()?.bounds().ok()?.min)).collect();
    at.sort_by(|a, b| b.y.total_cmp(&a.y));
    assert_eq!(at, [0.0, -128.0, -256.0, -384.0, -512.0].map(|y| DVec3::new(0.0, y, 0.0)), "32 deep and 96 apart");
    assert!(h.query_by_label("Make copies").is_none(), "the window closes, or it would offer copies of the copies");
}

#[test]
fn dragging_the_selection_rebuilds_only_its_share_of_the_scene() {
    use mapcraft_geom::{Aabb, DVec3};
    let (mut h, _settings) = editor();
    let s = h.state_mut().session_for_test();
    let id = s.create_brush(Aabb::new(DVec3::ZERO, DVec3::splat(64.0))).unwrap();
    let other = s.create_brush(Aabb::new(DVec3::new(128.0, 0.0, 0.0), DVec3::new(192.0, 64.0, 64.0))).unwrap();
    s.selection = std::collections::BTreeSet::from([id]);
    h.run_steps(2);
    let top = 1;
    let (a, b) = (h.state().screen_for_test(top, DVec3::new(32.0, 32.0, 0.0)), h.state().screen_for_test(top, DVec3::new(32.0, 96.0, 0.0)));
    h.hover_at(a);
    h.run_steps(1);
    h.event(Event::PointerButton { pos: a, button: PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE });
    h.run_steps(1);
    h.hover_at(b);
    h.run_steps(1);
    assert_eq!(h.state().scene_pending_for_test(), (false, true), "a drag step leaves the rest of the scene as it was built");
    h.event(Event::PointerButton { pos: b, button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE });
    h.run_steps(2);
    let moved = h.render().unwrap();
    assert_eq!(bounds(&mut h, id).min, DVec3::new(0.0, 64.0, 0.0));
    h.run_steps(2);
    assert!(moved == h.render().unwrap(), "and draws what rebuilding the whole scene draws");

    h.state_mut().run_command_for_test("edit.undo");
    assert_eq!(h.state().scene_pending_for_test(), (false, true), "undoing the move is the selection's own too");
    h.run_steps(2);
    h.state_mut().session_for_test().selection = std::collections::BTreeSet::from([other]);
    h.run_steps(2);
    h.state_mut().run_command_for_test("edit.redo");
    h.run_steps(2);
    let redone = h.render().unwrap();
    assert_eq!(bounds(&mut h, id).min, DVec3::new(0.0, 64.0, 0.0));
    h.run_steps(2);
    assert!(redone == h.render().unwrap(), "redo brings back a selection the scene was not built with, so it is rebuilt whole");
}

#[test]
fn snapping_prefers_corners_then_grid() {
    use mapcraft_geom::{Aabb, DVec3};
    let (mut h, _settings) = editor();
    h.state_mut().session_for_test().create_brush(Aabb::new(DVec3::new(3.0, 5.0, 0.0), DVec3::new(67.0, 69.0, 64.0))).unwrap();
    h.run_steps(2);
    let top = 1;
    let (p, caught) = h.state_mut().snap_for_test(top, DVec3::new(66.6, 68.7, 0.0));
    assert!(caught, "a point beside the off-grid corner snaps to it");
    assert_eq!((p.x, p.y), (67.0, 69.0));
    let (p, caught) = h.state_mut().snap_for_test(top, DVec3::new(200.3, 205.2, 0.0));
    assert!(!caught);
    assert_eq!((p.x, p.y), (208.0, 208.0));
    let (p, caught) = h.state_mut().snap_for_test(top, DVec3::new(64.5, 64.5, 0.0));
    assert!(!caught, "a grid point nearer than the corner wins");
    assert_eq!((p.x, p.y), (64.0, 64.0));
    h.state_mut().run_command_for_test("view.snap_vertices");
    let (p, caught) = h.state_mut().snap_for_test(top, DVec3::new(66.6, 68.7, 0.0));
    assert!(!caught, "corner snapping can be turned off");
    assert_eq!((p.x, p.y), (64.0, 64.0));
    h.hover_at(h.state().screen_for_test(top, DVec3::ZERO));
    h.run_steps(1);
    for _ in 0..4 {
        h.event(Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, -120.0),
            modifiers: Modifiers::NONE,
            phase: egui::TouchPhase::Move,
        });
        h.run_steps(1);
    }
    let zoom = h.state().zooms_for_test()[top];
    let step = mapcraft_render::grid_step(16.0, zoom);
    assert!(step > 16.0, "zoomed out to {zoom}, the grid draws coarser");
    let (p, _) = h.state_mut().snap_for_test(top, DVec3::new(37.0, 21.0, 0.0));
    assert_eq!((p.x, p.y), (32.0, 16.0), "a zoomed out view still snaps to the grid size");
    let grid = h.state_mut().session_for_test().grid;
    h.key_press(egui::Key::Minus);
    h.run_steps(1);
    assert_eq!(h.state_mut().session_for_test().grid, grid / 2.0, "minus halves the grid in every keymap");
    h.key_press(egui::Key::Equals);
    h.run_steps(1);
    assert_eq!(h.state_mut().session_for_test().grid, grid, "equals, the unshifted plus, doubles it");
}

#[test]
fn space_maximizes_the_hovered_view() {
    let (mut h, _settings) = editor();
    h.hover_at(Pos2::new(1000.0, 200.0));
    h.run_steps(2);
    h.key_press(egui::Key::Space);
    h.run_steps(2);
    assert_eq!(h.state().maximized_for_test(), Some(1), "Space over the Top view maximizes it");
    h.key_press(egui::Key::Space);
    h.run_steps(2);
    assert_eq!(h.state().maximized_for_test(), None, "Space again brings back four views");
}

#[test]
fn space_turns_the_two_view_layouts_2d_side() {
    let (mut h, _settings) = editor();
    h.state_mut().run_command_for_test("view.two");
    h.hover_at(Pos2::new(1000.0, 400.0));
    h.run_steps(2);
    for view in ["Front", "Side", "Top"] {
        h.key_press(egui::Key::Space);
        h.run_steps(2);
        assert!(h.state().status_for_test().starts_with(&format!("Showing {view}")), "{}", h.state().status_for_test());
        assert_eq!(h.state().maximized_for_test(), None, "both views stay");
    }
    h.key_press_modifiers(egui::Modifiers::SHIFT, egui::Key::Space);
    h.run_steps(2);
    assert!(h.state().maximized_for_test().is_some(), "Shift+Space shows one view");
    h.key_press_modifiers(egui::Modifiers::SHIFT, egui::Key::Space);
    h.run_steps(2);
    h.key_press(egui::Key::Space);
    h.run_steps(2);
    assert!(h.state().status_for_test().starts_with("Showing Front"), "Shift+Space again returns to two views");
}

#[test]
fn losing_focus_lets_go_of_held_buttons() {
    let (mut h, _settings) = editor();
    let at = Pos2::new(500.0, 300.0);
    h.hover_at(at);
    h.run_steps(1);
    h.event(Event::PointerButton { pos: at, button: PointerButton::Secondary, pressed: true, modifiers: Modifiers::NONE });
    h.run_steps(1);
    assert!(h.ctx.input(|i| i.pointer.secondary_down()));
    let mut raw = egui::RawInput { events: vec![Event::WindowFocused(false)], ..Default::default() };
    let ctx = h.ctx.clone();
    eframe::App::raw_input_hook(h.state_mut(), &ctx, &mut raw);
    assert!(
        raw.events.iter().any(|e| matches!(e, Event::PointerButton { button: PointerButton::Secondary, pressed: false, .. })),
        "Alt+Tab mid fly lets go of the button"
    );
    for e in raw.events {
        h.event(e);
    }
    h.run_steps(2);
    assert!(!h.ctx.input(|i| i.pointer.any_down()));
}

#[test]
fn flying_takes_the_keyboard_from_a_text_field() {
    let (mut h, _settings) = editor();
    h.key_press_modifiers(Modifiers::COMMAND | Modifiers::SHIFT, egui::Key::F);
    h.run_steps(2);
    assert!(h.ctx.text_edit_focused(), "the scene search takes the keyboard");
    let at = Pos2::new(500.0, 300.0);
    h.hover_at(at);
    h.run_steps(1);
    h.event(Event::PointerButton { pos: at, button: PointerButton::Secondary, pressed: true, modifiers: Modifiers::NONE });
    h.run_steps(2);
    assert!(!h.ctx.text_edit_focused(), "holding the right button in a view stops typing");
}

#[test]
fn zoom_is_linked_across_2d_views() {
    let (mut h, _settings) = editor();
    let top = Pos2::new(1000.0, 300.0);
    h.hover_at(top);
    h.run_steps(1);
    h.event(Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: egui::vec2(0.0, 120.0), modifiers: Modifiers::NONE, phase: egui::TouchPhase::Move });
    h.run_steps(4);
    let z = h.state().zooms_for_test();
    assert!(z[1] != 1.0 && z[1] == z[2] && z[1] == z[3], "every 2D view follows the zoomed one: {z:?}");
    h.state_mut().run_command_for_test("view.link_zoom");
    h.event(Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: egui::vec2(0.0, 120.0), modifiers: Modifiers::NONE, phase: egui::TouchPhase::Move });
    h.run_steps(4);
    let unlinked = h.state().zooms_for_test();
    assert!(unlinked[1] != unlinked[2], "unlinked views zoom on their own: {unlinked:?}");
}

#[test]
fn missing_sdk_paths_open_the_settings() {
    let settings = tempfile::tempdir().unwrap();
    let sdk = settings.path().join("data/sdks/needs");
    std::fs::create_dir_all(&sdk).unwrap();
    let manifest = "id = \"needs\"\nname = \"Needs\"\n[textures]\nroots = [\"${project}/textures\"]\n[paths.project]\nprompt = \"Project\"\n";
    std::fs::write(sdk.join("sdk.toml"), manifest).unwrap();
    let sample = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../sdks/surfsup/samples/surf_mapcraft.mcmap")).unwrap();
    let map = settings.path().join("needs.mcmap");
    std::fs::write(&map, sample.replacen("\"sdk\": \"surfsup\"", "\"sdk\": \"needs\"", 1)).unwrap();
    let options = Options { settings_dir: Some(settings.path().to_path_buf()), open: Some(map), fresh_install: true, ..Options::default() };
    let mut h = Harness::builder().with_size(egui::Vec2::new(1600.0, 1000.0)).wgpu().build_eframe(|cc| MapCraftApp::new(cc, options));
    h.run_steps(3);
    assert!(h.state().sdk_settings_open_for_test(), "a map whose SDK has no folder for its textures asks for it");
}

fn drag_with(h: &mut Harness<MapCraftApp>, a: Pos2, b: Pos2, modifiers: Modifiers) {
    h.event(Event::ModifiersChanged(modifiers));
    h.hover_at(a);
    h.run_steps(1);
    h.event(Event::PointerButton { pos: a, button: PointerButton::Primary, pressed: true, modifiers });
    h.run_steps(1);
    for i in 1..=8 {
        h.hover_at(a + (b - a) * (i as f32 / 8.0));
        h.run_steps(1);
    }
    h.event(Event::PointerButton { pos: b, button: PointerButton::Primary, pressed: false, modifiers });
    h.run_steps(2);
    h.event(Event::ModifiersChanged(Modifiers::NONE));
}

#[test]
fn escape_leaves_the_tool_then_deselects() {
    use mapcraft_geom::{Aabb, DVec3};
    let (mut h, _settings) = editor();
    h.state_mut().session_for_test().create_brush(Aabb::new(DVec3::ZERO, DVec3::splat(64.0))).unwrap();
    h.state_mut().run_command_for_test("tool.vertex");
    h.run_steps(2);
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    assert_eq!(h.state_mut().session_for_test().selection.len(), 1, "the first Esc only leaves the Vertex tool");
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    assert!(h.state_mut().session_for_test().selection.is_empty(), "the next Esc deselects");
}

#[test]
fn ctrl_enter_cycles_the_clip_side_and_enter_cuts() {
    use mapcraft_engine::ClipKeep;
    use mapcraft_geom::{Aabb, DVec3};
    let (mut h, _settings) = editor();
    h.state_mut().session_for_test().create_brush(Aabb::new(DVec3::ZERO, DVec3::new(128.0, 64.0, 64.0))).unwrap();
    h.state_mut().run_command_for_test("tool.clip");
    h.run_steps(2);
    let (a, b) = (h.state().screen_for_test(1, DVec3::new(32.0, -32.0, 0.0)), h.state().screen_for_test(1, DVec3::new(32.0, 96.0, 0.0)));
    click(&mut h, a);
    click(&mut h, b);
    let mut seen = Vec::new();
    for _ in 0..3 {
        h.key_press_modifiers(Modifiers::COMMAND, egui::Key::Enter);
        h.run_steps(2);
        seen.push(h.state().clip_keep_for_test());
    }
    assert_eq!(h.state().clip_points_for_test(), 2, "Ctrl+Enter changes the side without cutting");
    assert!([ClipKeep::Front, ClipKeep::Back, ClipKeep::Both].iter().all(|k| seen.contains(k)), "three presses visit every side: {seen:?}");
    while h.state().clip_keep_for_test() != ClipKeep::Both {
        h.key_press_modifiers(Modifiers::COMMAND, egui::Key::Enter);
        h.run_steps(2);
    }
    h.key_press(egui::Key::Enter);
    h.run_steps(2);
    assert_eq!(h.state_mut().session_for_test().selected_brushes().len(), 2, "Enter cuts and Both keeps the two halves");
    h.state_mut().run_command_for_test("tool.select");
    h.state_mut().run_command_for_test("tool.clip");
    h.run_steps(2);
    let (a, b) = (h.state().screen_for_test(1, DVec3::new(16.0, -32.0, 0.0)), h.state().screen_for_test(1, DVec3::new(16.0, 96.0, 0.0)));
    click(&mut h, a);
    click(&mut h, b);
    assert_eq!(h.state().clip_keep_for_test(), ClipKeep::Both, "the next clip keeps the side picked last instead of the bigger part");
}

fn bounds(h: &mut Harness<MapCraftApp>, id: mapcraft_map::NodeId) -> mapcraft_geom::Aabb {
    h.state_mut().session_for_test().map.get(id).unwrap().kind.brush().unwrap().bounds().unwrap()
}

#[test]
fn extrude_split_and_rotate_by_dragging() {
    use mapcraft_geom::{Aabb, DVec3};
    let (mut h, _settings) = editor();
    let id = h.state_mut().session_for_test().create_brush(Aabb::new(DVec3::ZERO, DVec3::new(64.0, 32.0, 64.0))).unwrap();
    h.run_steps(2);
    let top = 1;
    h.state_mut().run_command_for_test("tool.extrude");
    let from = h.state().screen_for_test(top, DVec3::new(64.0, 16.0, 0.0));
    let to = h.state().screen_for_test(top, DVec3::new(126.0, 16.0, 0.0));
    drag_with(&mut h, from, to, Modifiers::NONE);
    assert_eq!(bounds(&mut h, id).max.x, 128.0, "dragging the +X face extrudes it to the grid");

    let from = h.state().screen_for_test(top, DVec3::new(128.0, 16.0, 0.0));
    let to = h.state().screen_for_test(top, DVec3::new(160.0, 16.0, 0.0));
    drag_with(&mut h, from, to, Modifiers::COMMAND);
    assert_eq!(bounds(&mut h, id).max.x, 128.0, "a Ctrl drag leaves the brush as it was");
    assert_eq!(h.state().node_count_for_test(), 3, "and splits off a new brush");
    h.state_mut().run_command_for_test("edit.undo");
    h.run_steps(2);
    assert_eq!(h.state().node_count_for_test(), 2);

    h.state_mut().session_for_test().selection = std::collections::BTreeSet::from([id]);
    h.state_mut().run_command_for_test("tool.rotate");
    h.run_steps(2);
    let c = bounds(&mut h, id).center();
    let from = h.state().screen_for_test(top, c + DVec3::new(96.0, 0.0, 0.0));
    let to = h.state().screen_for_test(top, c + DVec3::new(0.0, 96.0, 0.0));
    drag_with(&mut h, from, to, Modifiers::NONE);
    let size = bounds(&mut h, id).size();
    assert!((size.x - 32.0).abs() < 1e-6 && (size.y - 128.0).abs() < 1e-6, "a quarter turn swaps the footprint: {size:?}");
}

#[test]
fn escape_cancels_a_face_drag() {
    use mapcraft_geom::{Aabb, DVec3};
    let (mut h, _settings) = editor();
    let id = h.state_mut().session_for_test().create_brush(Aabb::new(DVec3::ZERO, DVec3::new(64.0, 32.0, 64.0))).unwrap();
    h.run_steps(2);
    h.state_mut().run_command_for_test("tool.extrude");
    let from = h.state().screen_for_test(1, DVec3::new(64.0, 16.0, 0.0));
    let to = h.state().screen_for_test(1, DVec3::new(126.0, 16.0, 0.0));
    h.hover_at(from);
    h.run_steps(1);
    h.event(Event::PointerButton { pos: from, button: PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE });
    h.run_steps(1);
    for i in 1..=8 {
        h.hover_at(from + (to - from) * (i as f32 / 8.0));
        h.run_steps(1);
    }
    assert_eq!(bounds(&mut h, id).max.x, 128.0, "the face follows the pointer");
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    assert_eq!(bounds(&mut h, id).max.x, 64.0, "Escape puts it back");
    h.event(Event::PointerButton { pos: to, button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE });
    h.run_steps(2);
    assert_eq!(bounds(&mut h, id).max.x, 64.0);
    assert_eq!(h.state_mut().session_for_test().undo_label(), Some("Create brush"), "a cancelled drag leaves nothing to undo");

    drag_with(&mut h, from, from + (to - from) * 0.5, Modifiers::NONE);
    assert_eq!(h.state_mut().session_for_test().undo_label(), Some("Extrude"), "the Extrude tool stays on after Escape");
    h.state_mut().run_command_for_test("edit.undo");
    let back = [from + (to - from) * 0.5, from];
    h.hover_at(from);
    h.run_steps(1);
    h.event(Event::PointerButton { pos: from, button: PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE });
    h.run_steps(1);
    for p in back {
        h.hover_at(p);
        h.run_steps(1);
    }
    h.event(Event::PointerButton { pos: from, button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE });
    h.run_steps(2);
    assert_eq!(h.state_mut().session_for_test().undo_label(), Some("Create brush"), "a drag that ends where it began leaves no step");
    assert_eq!(bounds(&mut h, id).max.x, 64.0);

    h.hover_at(from);
    h.run_steps(1);
    h.event(Event::PointerButton { pos: from, button: PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE });
    h.run_steps(1);
    h.hover_at(to);
    h.run_steps(1);
    assert_eq!(bounds(&mut h, id).max.x, 128.0);
    h.event(Event::WindowFocused(false));
    h.run_steps(2);
    assert_eq!(bounds(&mut h, id).max.x, 64.0, "leaving the window cancels the drag");
    h.event(Event::PointerButton { pos: to, button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE });
    h.run_steps(2);
}

#[test]
fn extrude_grabs_outline_edges_and_seams_in_3d() {
    use mapcraft_geom::{Aabb, DVec3};
    let (mut h, _settings) = editor();
    let a = h.state_mut().session_for_test().create_brush(Aabb::new(DVec3::ZERO, DVec3::splat(64.0))).unwrap();
    h.run_steps(2);
    h.state_mut().run_command_for_test("tool.extrude");
    let off = egui::Vec2::new(15.0, 0.0);
    let from = h.state().screen_for_test(0, DVec3::new(64.0, 0.0, 32.0)) + off;
    let to = h.state().screen_for_test(0, DVec3::new(128.0, 0.0, 32.0)) + off;
    drag_with(&mut h, from, to, Modifiers::NONE);
    assert!(bounds(&mut h, a).max.x > 64.0, "beside the brush the hidden +X face is grabbed by its outline edge");
    h.state_mut().run_command_for_test("edit.undo");

    let b = h.state_mut().session_for_test().create_brush(Aabb::new(DVec3::new(64.0, 0.0, 0.0), DVec3::new(128.0, 64.0, 64.0))).unwrap();
    h.state_mut().session_for_test().selection = std::collections::BTreeSet::from([a, b]);
    h.run_steps(2);
    let from = h.state().screen_for_test(0, DVec3::new(64.0, 0.0, 32.0));
    let to = h.state().screen_for_test(0, DVec3::new(96.0, 0.0, 32.0));
    drag_with(&mut h, from, to, Modifiers::NONE);
    assert_eq!(bounds(&mut h, a).max.x, 96.0, "the seam between two selected brushes wins over the face under the pointer");
    assert_eq!(bounds(&mut h, b).min.x, 96.0, "and both sides move with it");
    h.state_mut().run_command_for_test("edit.undo");

    let (from, to) = (h.state().screen_for_test(0, DVec3::new(66.0, 0.0, 32.0)), h.state().screen_for_test(0, DVec3::new(66.0, -64.0, 32.0)));
    drag_with(&mut h, from, to, Modifiers::COMMAND | Modifiers::ALT);
    assert_eq!(h.state().node_count_for_test(), 5, "beside a seam a stamp still takes the visible sides, one per brush");
    let made: Vec<_> = h.state_mut().session_for_test().selection.iter().copied().collect();
    assert!(made.iter().all(|id| bounds(&mut h, *id).max.y == 0.0), "and goes out from them");
}

#[test]
fn extrude_modifiers_slide_and_split() {
    use mapcraft_geom::{Aabb, DVec3};
    let (mut h, _settings) = editor();
    let id = h.state_mut().session_for_test().create_brush(Aabb::new(DVec3::ZERO, DVec3::new(64.0, 32.0, 64.0))).unwrap();
    h.run_steps(2);
    h.state_mut().run_command_for_test("tool.extrude");
    let at = |h: &Harness<MapCraftApp>, x: f64, y: f64| h.state().screen_for_test(1, DVec3::new(x, y, 0.0));
    let (from, to) = (at(&h, 64.0, 16.0), at(&h, 96.0, 48.0));
    drag_with(&mut h, from, to, Modifiers::ALT);
    assert_eq!(h.state_mut().session_for_test().undo_label(), Some("Slide"));
    let corners = h.state_mut().session_for_test().map.get(id).unwrap().kind.brush().unwrap().vertices().unwrap();
    let moved: Vec<f64> = corners.iter().filter(|v| (v.x - 96.0).abs() < 1e-6).map(|v| v.y).collect();
    assert!(moved.len() == 4 && moved.iter().all(|y| *y == 32.0 || *y == 64.0), "Alt slides the face in the view plane: {moved:?}");
    h.state_mut().run_command_for_test("edit.undo");

    let (from, to) = (at(&h, 64.0, 16.0), at(&h, 32.0, 16.0));
    drag_with(&mut h, from, to, Modifiers::COMMAND);
    assert_eq!(h.state_mut().session_for_test().selection.len(), 2, "an inward split keeps both parts selected");
    assert_eq!(h.state().node_count_for_test(), 3);
    h.state_mut().run_command_for_test("edit.undo");

    let (from, to) = (at(&h, 64.0, 16.0), at(&h, -40.0, 16.0));
    drag_with(&mut h, from, to, Modifiers::COMMAND);
    assert_eq!(h.state().node_count_for_test(), 2);
    assert_eq!(bounds(&mut h, id).max.x, 64.0);
    assert_eq!(h.state_mut().session_for_test().undo_label(), Some("Create brush"), "a split past the whole brush leaves no step");
}

#[test]
fn blocks_are_drawn_in_the_3d_view() {
    use mapcraft_geom::DVec3;
    let (mut h, _settings) = editor();
    h.hover_at(Pos2::new(400.0, 300.0));
    h.run_steps(1);
    h.key_press(egui::Key::B);
    h.run_steps(2);
    let from = h.state().screen_for_test(0, DVec3::ZERO);
    let to = h.state().screen_for_test(0, DVec3::new(128.0, 96.0, 0.0));
    drag_with(&mut h, from, to, Modifiers::NONE);
    assert_eq!(h.state().node_count_for_test(), 2, "B picks the block tool and a drag on the ground makes a brush");
    let id = *h.state_mut().session_for_test().selection.iter().next().unwrap();
    let b = bounds(&mut h, id);
    assert_eq!((b.min, b.max), (DVec3::ZERO, DVec3::new(128.0, 96.0, 64.0)));

    let from = h.state().screen_for_test(0, DVec3::new(16.0, 16.0, 64.0));
    let to = h.state().screen_for_test(0, DVec3::new(48.0, 48.0, 64.0));
    drag_with(&mut h, from, to, Modifiers::NONE);
    let id = *h.state_mut().session_for_test().selection.iter().next().unwrap();
    let b = bounds(&mut h, id);
    assert_eq!((b.min, b.max), (DVec3::new(16.0, 16.0, 64.0), DVec3::new(48.0, 48.0, 128.0)), "drawing on a brush stacks on its face");
}

#[test]
fn scene_tree_rows_drag_to_reorder() {
    use mapcraft_geom::{Aabb, DVec3};
    let (mut h, _settings) = editor();
    let ids: Vec<_> = (0..3)
        .map(|i| h.state_mut().session_for_test().create_brush(Aabb::new(DVec3::splat(f64::from(i) * 64.0), DVec3::splat(f64::from(i) * 64.0 + 32.0))).unwrap())
        .collect();
    h.state_mut().session_for_test().selection.clear();
    h.run_steps(3);
    let rows: Vec<egui::Rect> = h.get_all_by_label("Brush").map(|n| n.rect()).collect();
    assert_eq!(rows.len(), 3);
    drag_with(&mut h, rows[0].center(), egui::pos2(rows[2].center().x, rows[2].bottom() - 2.0), Modifiers::NONE);
    let world = h.state_mut().session_for_test().map.get(mapcraft_map::ROOT).unwrap().children.clone();
    let order: Vec<_> = world.iter().filter(|c| ids.contains(c)).copied().collect();
    assert_eq!(order, [ids[1], ids[2], ids[0]], "dropping on the lower edge of the last row puts the brush after it");
}

#[test]
fn scene_tree_scrolls_with_the_wheel_while_dragging_and_escape_cancels() {
    use mapcraft_geom::{Aabb, DVec3};
    let (mut h, _settings) = editor();
    let s = h.state_mut().session_for_test();
    let ids: Vec<_> =
        (0..200).map(|i| s.create_brush(Aabb::new(DVec3::splat(f64::from(i) * 64.0), DVec3::splat(f64::from(i) * 64.0 + 32.0))).unwrap()).collect();
    s.selection.clear();
    h.run_steps(3);
    let rows = |h: &Harness<MapCraftApp>| -> Vec<egui::Rect> { h.get_all_by_label("Brush").map(|n| n.rect()).filter(|r| r.right() < 320.0).collect() };
    let order = |h: &mut Harness<MapCraftApp>| -> Vec<_> {
        let world = h.state_mut().session_for_test().map.get(mapcraft_map::ROOT).unwrap().children.clone();
        world.into_iter().filter(|c| ids.contains(c)).collect()
    };
    let visible = rows(&h).len();
    let (first, middle) = (rows(&h)[0].center(), rows(&h)[visible / 2].center());
    let press = |h: &mut Harness<MapCraftApp>, pressed: bool, at: Pos2| {
        h.event(Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE });
        h.run_steps(1);
    };

    h.hover_at(first);
    h.run_steps(1);
    press(&mut h, true, first);
    h.hover_at(middle);
    h.run_steps(2);
    h.key_press(egui::Key::Escape);
    h.run_steps(1);
    press(&mut h, false, middle);
    assert_eq!(order(&mut h), ids, "Escape cancels the drag");

    h.hover_at(first);
    h.run_steps(1);
    press(&mut h, true, first);
    h.hover_at(middle);
    h.run_steps(2);
    h.event(Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, -2000.0),
        modifiers: Modifiers::NONE,
        phase: egui::TouchPhase::Move,
    });
    h.run_steps(30);
    let target = rows(&h).into_iter().min_by(|a, b| (a.center().y - middle.y).abs().total_cmp(&(b.center().y - middle.y).abs())).unwrap();
    let at = egui::pos2(target.center().x, target.bottom() - 2.0);
    h.hover_at(at);
    h.run_steps(1);
    press(&mut h, false, at);
    h.run_steps(1);
    let moved = order(&mut h).iter().position(|id| *id == ids[0]).unwrap();
    assert!(moved > visible, "the wheel scrolled the tree mid drag, so the brush lands far below the first screen ({moved} of {visible})");
}

#[test]
fn shift_click_on_a_tree_arrow_opens_and_closes_everything_below() {
    use mapcraft_geom::{Aabb, DVec3};
    let (mut h, _settings) = editor();
    let s = h.state_mut().session_for_test();
    s.create_brush(Aabb::new(DVec3::ZERO, DVec3::splat(64.0))).unwrap();
    s.group_selection().unwrap();
    s.group_selection().unwrap();
    h.run_steps(3);
    let rows = |h: &Harness<MapCraftApp>, label: &str| -> Vec<egui::Rect> {
        h.query_all_by_label(label).map(|n| n.rect()).filter(|r| r.right() < 320.0 && r.width() > 200.0).collect()
    };
    let arrow = |h: &Harness<MapCraftApp>| {
        let outer = rows(h, "Group")[0];
        egui::pos2(outer.left() + 2.0 + 14.0 + 8.0, outer.center().y)
    };
    let click_with = |h: &mut Harness<MapCraftApp>, at: Pos2, modifiers: Modifiers| {
        h.event(Event::ModifiersChanged(modifiers));
        h.hover_at(at);
        h.run_steps(1);
        h.event(Event::PointerButton { pos: at, button: PointerButton::Primary, pressed: true, modifiers });
        h.event(Event::PointerButton { pos: at, button: PointerButton::Primary, pressed: false, modifiers });
        h.run_steps(2);
        h.event(Event::ModifiersChanged(Modifiers::NONE));
        h.run_steps(1);
    };
    assert_eq!(rows(&h, "Group").len(), 1, "the outer group starts closed");
    let at = arrow(&h);
    click_with(&mut h, at, Modifiers::SHIFT);
    assert_eq!((rows(&h, "Group").len(), rows(&h, "Brush").len()), (2, 1), "Shift opens every group below");
    click_with(&mut h, at, Modifiers::SHIFT);
    assert_eq!((rows(&h, "Group").len(), rows(&h, "Brush").len()), (1, 0), "Shift closes them all");
    click_with(&mut h, at, Modifiers::NONE);
    assert_eq!((rows(&h, "Group").len(), rows(&h, "Brush").len()), (2, 0), "a plain click opens only that group");
}

#[test]
fn shift_click_selects_a_range_of_tree_rows() {
    use mapcraft_geom::{Aabb, DVec3};
    let (mut h, _settings) = editor();
    let ids: Vec<_> = (0..5)
        .map(|i| h.state_mut().session_for_test().create_brush(Aabb::new(DVec3::splat(f64::from(i) * 64.0), DVec3::splat(f64::from(i) * 64.0 + 32.0))).unwrap())
        .collect();
    h.state_mut().session_for_test().selection.clear();
    h.run_steps(3);
    let rows: Vec<Pos2> = h.get_all_by_label("Brush").map(|n| n.rect()).filter(|r| r.right() < 320.0).map(|r| r.center()).collect();
    assert_eq!(rows.len(), 5);
    let click_with = |h: &mut Harness<MapCraftApp>, at: Pos2, modifiers: Modifiers| {
        h.event(Event::ModifiersChanged(modifiers));
        h.hover_at(at);
        h.run_steps(1);
        h.event(Event::PointerButton { pos: at, button: PointerButton::Primary, pressed: true, modifiers });
        h.event(Event::PointerButton { pos: at, button: PointerButton::Primary, pressed: false, modifiers });
        h.run_steps(2);
        h.event(Event::ModifiersChanged(Modifiers::NONE));
        h.run_steps(1);
    };
    let selected = |h: &mut Harness<MapCraftApp>| -> Vec<_> { h.state_mut().session_for_test().selection.iter().copied().collect() };
    click_with(&mut h, rows[1], Modifiers::NONE);
    click_with(&mut h, rows[3], Modifiers::SHIFT);
    assert_eq!(selected(&mut h), ids[1..=3], "Shift selects from the last clicked row to this one");
    click_with(&mut h, rows[0], Modifiers::SHIFT);
    assert_eq!(selected(&mut h), ids[0..=1], "the range keeps its first row and works upward");
    click_with(&mut h, rows[4], Modifiers::COMMAND);
    click_with(&mut h, rows[3], Modifiers::COMMAND | Modifiers::SHIFT);
    assert_eq!(selected(&mut h), [ids[0], ids[1], ids[3], ids[4]], "Ctrl+Shift adds the range to the selection");
}

#[test]
fn scene_tree_scrolls_to_the_selection() {
    use mapcraft_geom::{Aabb, DVec3};
    let (mut h, _settings) = editor();
    let s = h.state_mut().session_for_test();
    let last =
        (0..400).map(|i| s.create_brush(Aabb::new(DVec3::splat(f64::from(i) * 64.0), DVec3::splat(f64::from(i) * 64.0 + 32.0))).unwrap()).last().unwrap();
    s.selection = std::collections::BTreeSet::from([last]);
    s.group_selection().unwrap();
    h.run_steps(3);
    let row = h.get_all_by_label("Group").map(|n| n.rect()).find(|r| r.right() < 320.0 && r.width() > 200.0);
    assert!(row.is_some_and(|r| r.bottom() < 1000.0), "the selected group's row is scrolled into view");
}

#[test]
fn scene_tree_filter_lists_kinds_and_classes() {
    use egui_kittest::kittest::NodeT;
    use mapcraft_geom::{Aabb, DVec3};
    fn rows(h: &Harness<MapCraftApp>) -> Vec<(String, Pos2)> {
        let nodes = h.query_all_by(|n| n.label().is_some()).filter(|n| n.rect().right() < 320.0 && n.rect().width() > 200.0);
        nodes.filter_map(|n| Some((n.accesskit_node().label()?, n.rect().center()))).collect()
    }
    let (mut h, _settings) = editor();
    let s = h.state_mut().session_for_test();
    let brush = s.create_brush(Aabb::new(DVec3::ZERO, DVec3::splat(32.0))).unwrap();
    s.selection = [brush].into();
    s.group_selection().unwrap();
    let lamps = [64.0, 128.0].map(|x| s.create_point_entity("light_spot", DVec3::splat(x), Vec::new()).unwrap());
    let prop = s.create_point_entity("prop_static", DVec3::splat(200.0), Vec::new()).unwrap();
    s.create_point_entity("info_target", DVec3::splat(260.0), Vec::new()).unwrap();
    s.selection.clear();
    h.run_steps(3);
    let names = |h: &Harness<MapCraftApp>| rows(h).into_iter().map(|r| r.0).collect::<Vec<_>>();
    let all = names(&h);

    let pick = |h: &mut Harness<MapCraftApp>, item: &str| {
        h.get_by_label(item).click();
        h.run_steps(2);
    };
    pick(&mut h, "Filter");
    pick(&mut h, "Props");
    assert_eq!(names(&h).iter().filter(|n| n.contains("light_spot") || n.contains("info_target") || *n == "Brush").count(), 0, "{:?}", names(&h));
    assert!(names(&h).iter().any(|n| n.contains("prop_static")));
    pick(&mut h, "Props");
    pick(&mut h, "Brushes");
    assert!(names(&h).iter().any(|n| n == "Brush") && names(&h).iter().any(|n| n.contains("Group")), "a match keeps the group it is in");
    pick(&mut h, "Brushes");
    pick(&mut h, "Lights");
    pick(&mut h, "Props");
    assert_eq!(names(&h).iter().filter(|n| n.contains("light_spot") || n.contains("prop_static")).count(), 3, "picks add up");
    let props = |h: &Harness<MapCraftApp>| names(h).iter().filter(|n| n.contains("prop_static")).count();
    h.state_mut().session_for_test().selection = [prop].into();
    for (command, left) in [("edit.delete", 0), ("edit.undo", 1)] {
        h.state_mut().run_command_for_test(command);
        h.run_steps(2);
        assert_eq!(props(&h), left, "{command} shows in the filtered list");
    }
    pick(&mut h, "Show Everything");
    assert_eq!(names(&h), all);

    for item in ["Brushes", "Lights", "Props"] {
        pick(&mut h, item);
    }
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    let ends = rows(&h);
    let last = ends.iter().rfind(|r| r.0.contains("prop_static")).unwrap().1;
    let first = ends.iter().find(|r| r.0 == "Brush").unwrap().1;
    for (at, modifiers) in [(first, Modifiers::NONE), (last, Modifiers::SHIFT)] {
        h.event(Event::ModifiersChanged(modifiers));
        h.hover_at(at);
        h.run_steps(1);
        h.event(Event::PointerButton { pos: at, button: PointerButton::Primary, pressed: true, modifiers });
        h.event(Event::PointerButton { pos: at, button: PointerButton::Primary, pressed: false, modifiers });
        h.run_steps(2);
    }
    h.event(Event::ModifiersChanged(Modifiers::NONE));
    let selected = h.state_mut().session_for_test().selection.clone();
    assert!(selected.contains(&brush) && selected.contains(&prop) && lamps.iter().all(|l| selected.contains(l)));
    assert_eq!(selected.len(), 4, "a range leaves out the group that only leads to a match");
}

#[test]
fn scene_tree_search_filters_and_steps_through_matches() {
    use mapcraft_geom::{Aabb, DVec3};
    use std::collections::BTreeSet;
    fn rows(h: &Harness<MapCraftApp>, label: &str) -> usize {
        h.query_all_by_label(label).filter(|n| n.rect().right() < 320.0 && n.rect().width() > 200.0).count()
    }
    let (mut h, _settings) = editor();
    let s = h.state_mut().session_for_test();
    s.create_brush(Aabb::new(DVec3::ZERO, DVec3::splat(32.0))).unwrap();
    s.tex.material = "tools/toolstrigger".into();
    let a = s.create_brush(Aabb::new(DVec3::splat(64.0), DVec3::splat(96.0))).unwrap();
    let b = s.create_brush(Aabb::new(DVec3::splat(128.0), DVec3::splat(160.0))).unwrap();
    s.create_point_entity("info_teleport_destination", DVec3::splat(200.0), vec![("targetname".into(), "stage2".into())]).unwrap();
    s.selection.clear();
    h.run_steps(3);
    assert_eq!(rows(&h, "Brush"), 3);

    h.key_press_modifiers(Modifiers::COMMAND | Modifiers::SHIFT, egui::Key::F);
    h.run_steps(2);
    h.event(Event::Text("TRIGGER".into()));
    h.run_steps(2);
    assert_eq!(rows(&h, "Brush"), 0, "the brush without the material is filtered out");
    assert_eq!(rows(&h, "Brush (tools/toolstrigger)"), 2, "brushes match by material, ignoring case");
    assert_eq!(rows(&h, "stage2 (info_teleport_destination)"), 0);

    let selected = |h: &mut Harness<MapCraftApp>| h.state_mut().session_for_test().selection.clone();
    let before = h.state().screen_for_test(0, DVec3::splat(80.0));
    for (i, want) in [a, b, a].into_iter().enumerate() {
        h.key_press(egui::Key::Enter);
        h.run_steps(2);
        assert_eq!(selected(&mut h), BTreeSet::from([want]), "Enter steps through the matches in tree order");
        if i == 0 {
            assert_ne!(h.state().screen_for_test(0, DVec3::splat(80.0)), before, "Enter focuses the views on the match");
        }
    }

    h.key_press(egui::Key::ArrowDown);
    h.run_steps(2);
    h.event(Event::Text("x".into()));
    h.run_steps(2);
    assert_eq!(rows(&h, "Brush (tools/toolstrigger)"), 2, "Down leaves the box and keeps the filter");

    h.key_press_modifiers(Modifiers::COMMAND | Modifiers::SHIFT, egui::Key::F);
    h.run_steps(2);
    h.event(Event::Text("stage".into()));
    h.run_steps(2);
    assert_eq!(rows(&h, "stage2 (info_teleport_destination)"), 1, "the shortcut selects the old text, and entities match by targetname");
    assert_eq!(rows(&h, "World"), 1, "ancestors of matches stay in the tree");
    assert_eq!(rows(&h, "Brush (tools/toolstrigger)"), 0);
    h.event(Event::Text("zzz".into()));
    h.run_steps(2);
    assert_eq!(h.query_all_by_label("Nothing matches").count(), 1);

    h.state_mut().run_command_for_test("tool.face");
    h.run_steps(2);
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    assert_eq!(rows(&h, "Brush"), 3, "Escape clears the search");
    assert_eq!(h.state_mut().session_for_test().face_selection.len(), 6, "without the editor's Escape, which would drop the Face tool");
}

#[test]
fn the_eye_of_a_selected_row_hides_the_whole_selection() {
    use mapcraft_geom::{Aabb, DVec3};
    let (mut h, _settings) = editor();
    let ids: Vec<_> = (0..3)
        .map(|i| h.state_mut().session_for_test().create_brush(Aabb::new(DVec3::splat(f64::from(i) * 64.0), DVec3::splat(f64::from(i) * 64.0 + 32.0))).unwrap())
        .collect();
    h.state_mut().session_for_test().selection = ids[..2].iter().copied().collect();
    h.run_steps(3);
    let hidden = |h: &mut Harness<MapCraftApp>| -> Vec<bool> {
        let s = h.state_mut().session_for_test();
        ids.iter().map(|id| s.map.get(*id).unwrap().hidden).collect()
    };
    let eye_of = |h: &Harness<MapCraftApp>, row: usize, label: &str| -> Pos2 {
        let rows: Vec<egui::Rect> = h.get_all_by_label("Brush").map(|n| n.rect()).collect();
        let eye = h.get_all_by_label(label).map(|n| n.rect()).find(|r| r.y_range().contains(rows[row].center().y));
        eye.unwrap().center()
    };
    let at = eye_of(&h, 0, "Hide node");
    click(&mut h, at);
    assert_eq!(hidden(&mut h), [true, true, false], "the eye of one selected row hides every selected one");
    assert_eq!(h.state_mut().session_for_test().undo_label(), Some("Hide"), "in one step");

    let at = eye_of(&h, 2, "Hide node");
    click(&mut h, at);
    assert_eq!(hidden(&mut h), [true, true, true], "the eye of a row outside the selection acts on that row alone");
}

#[test]
fn tag_eye_hides_and_shows_what_it_tags() {
    use mapcraft_geom::{Aabb, DVec3};
    let (mut h, _settings) = editor();
    let b = h.state_mut().session_for_test().create_brush(Aabb::new(DVec3::ZERO, DVec3::splat(64.0))).unwrap();
    h.state_mut().run_command_for_test("panel.tags");
    h.run_steps(2);
    h.get_by_label("Tag selection").click();
    h.run_steps(2);
    h.get_by_label("Hide").click();
    h.run_steps(2);
    let s = h.state_mut().session_for_test();
    assert!(!s.map.visible_nodes().contains(&b), "hiding the tag hides the tagged brush");
    assert_eq!(s.undo_label(), Some("Hide tag"));
    h.get_by_label("Show").click();
    h.run_steps(2);
    let s = h.state_mut().session_for_test();
    assert!(s.map.visible_nodes().contains(&b), "showing the tag brings the brush back");
    assert_eq!(s.undo_label(), Some("Show tag"));
}

#[test]
fn face_tool_takes_over_the_selection() {
    use mapcraft_geom::{Aabb, DVec3};
    let (mut h, _settings) = editor();
    let b = h.state_mut().session_for_test().create_brush(Aabb::new(DVec3::ZERO, DVec3::splat(64.0))).unwrap();
    h.run_steps(2);
    h.state_mut().run_command_for_test("tool.face");
    let s = h.state_mut().session_for_test();
    assert!(s.selection.is_empty(), "the brush no longer tints its faces");
    assert_eq!(s.face_selection.len(), 6, "its faces are picked instead");
    let face = s.face_selection.iter().next().copied().unwrap();
    s.face_selection = std::collections::BTreeSet::from([face]);
    s.tex.material = "ramps/orange".into();
    h.state_mut().run_command_for_test("tools.apply_material");
    let b = h.state_mut().session_for_test().map.get(b).unwrap().kind.brush().unwrap().clone();
    assert_eq!(b.faces.iter().filter(|f| f.material == "ramps/orange").count(), 1, "applying a material paints the picked face only");
}

#[test]
fn clip_tool_cuts_the_selected_brush() {
    use mapcraft_geom::{Aabb, DVec3};
    let (mut h, _settings) = editor();
    let id = h.state_mut().session_for_test().create_brush(Aabb::new(DVec3::ZERO, DVec3::new(128.0, 64.0, 64.0))).unwrap();
    h.run_steps(2);
    h.state_mut().run_command_for_test("tool.clip");
    let top = 1;
    for p in [DVec3::new(96.0, -32.0, 0.0), DVec3::new(96.0, 96.0, 0.0)] {
        let at = h.state().screen_for_test(top, p);
        h.hover_at(at);
        h.run_steps(1);
        h.event(Event::PointerButton { pos: at, button: PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE });
        h.event(Event::PointerButton { pos: at, button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE });
        h.run_steps(2);
    }
    h.key_press(egui::Key::Enter);
    h.run_steps(2);
    assert!(h.state_mut().session_for_test().map.get(id).is_none(), "the clipped brush is replaced");
    assert_eq!(h.state().node_count_for_test(), 2, "by its bigger part");
    let kept = h.state_mut().session_for_test().selected_brushes()[0];
    assert_eq!(bounds(&mut h, kept).max.x, 96.0);
}

#[test]
fn clip_points_move_and_escape_clears_them() {
    use mapcraft_geom::{Aabb, DVec3};
    let (mut h, _settings) = editor();
    h.state_mut().session_for_test().create_brush(Aabb::new(DVec3::ZERO, DVec3::new(128.0, 64.0, 64.0))).unwrap();
    h.run_steps(2);
    h.state_mut().run_command_for_test("tool.clip");
    let top = 1;
    let at = |h: &Harness<MapCraftApp>, x: f64, y: f64| h.state().screen_for_test(top, DVec3::new(x, y, 0.0));
    let (a, b, moved, c) = (at(&h, 96.0, -32.0), at(&h, 96.0, 96.0), at(&h, 0.0, -32.0), at(&h, 64.0, -32.0));
    click(&mut h, a);
    click(&mut h, b);
    drag_with(&mut h, a, moved, Modifiers::NONE);
    assert_eq!(h.state().clip_points_for_test(), 2, "dragging a point moves it instead of starting a new line");
    h.key_press(egui::Key::Enter);
    h.run_steps(2);
    let kept = h.state_mut().session_for_test().selected_brushes()[0];
    assert!((bounds(&mut h, kept).min.x - 24.0).abs() < 1e-6, "the slanted cut keeps the bigger part");

    click(&mut h, c);
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    assert_eq!(h.state().clip_points_for_test(), 0, "Esc clears the points");
    click(&mut h, c);
    assert_eq!(h.state().clip_points_for_test(), 1, "and the Clip tool stays active");
}

#[test]
fn clip_lines_drag_in_2d_and_on_faces_in_3d() {
    use mapcraft_geom::{Aabb, DVec3};
    for (view, a, b) in [(1, DVec3::new(64.0, -32.0, 0.0), DVec3::new(64.0, 96.0, 0.0)), (0, DVec3::new(64.0, 16.0, 64.0), DVec3::new(64.0, 48.0, 64.0))] {
        let (mut h, _settings) = editor();
        h.state_mut().session_for_test().create_brush(Aabb::new(DVec3::ZERO, DVec3::new(128.0, 64.0, 64.0))).unwrap();
        h.run_steps(2);
        h.state_mut().run_command_for_test("tool.clip");
        let (from, to) = (h.state().screen_for_test(view, a), h.state().screen_for_test(view, b));
        drag_with(&mut h, from, to, Modifiers::NONE);
        h.get_by_label("Both").click();
        h.run_steps(2);
        h.key_press(egui::Key::Enter);
        h.run_steps(2);
        let s = h.state_mut().session_for_test();
        let mut xs: Vec<(f64, f64)> = s.map.nodes().filter_map(|(_, n)| n.kind.brush()?.bounds().ok()).map(|b| (b.min.x, b.max.x)).collect();
        xs.sort_by(|p, q| p.0.total_cmp(&q.0));
        assert_eq!(xs, [(0.0, 64.0), (64.0, 128.0)], "a line dragged in view {view} cuts the brush at x = 64");
    }
}

#[test]
fn displacements_sculpt_in_the_3d_view() {
    use mapcraft_geom::{Aabb, DVec3};
    let (mut h, _settings) = editor();
    let id = h.state_mut().session_for_test().create_brush(Aabb::new(DVec3::new(-256.0, -256.0, -16.0), DVec3::new(256.0, 256.0, 0.0))).unwrap();
    h.run_steps(2);
    h.state_mut().run_command_for_test("tool.face");
    let s = h.state_mut().session_for_test();
    let top = s.map.get(id).unwrap().kind.brush().unwrap().faces.iter().find(|f| f.plane().unwrap().normal.z > 0.9).unwrap().id;
    s.face_selection = std::collections::BTreeSet::from([(id, top)]);
    s.displace_faces(3).unwrap();
    h.run_steps(2);
    h.key_press(egui::Key::D);
    h.run_steps(2);
    let (from, to) = (h.state().screen_for_test(0, DVec3::new(-64.0, 0.0, 0.0)), h.state().screen_for_test(0, DVec3::new(64.0, 0.0, 0.0)));
    drag_with(&mut h, from, to, Modifiers::NONE);
    let s = h.state_mut().session_for_test();
    let b = s.map.get(id).unwrap().kind.brush().unwrap().clone();
    let peak = b.displaced(&b.solid().unwrap()).into_iter().flat_map(|(_, v)| v).map(|p| p.z).fold(f64::MIN, f64::max);
    assert!(peak > 1.0, "dragging with the Sculpt tool raises the surface: {peak}");
    s.undo();
    let b = s.map.get(id).unwrap().kind.brush().unwrap().clone();
    assert!(b.displaced(&b.solid().unwrap()).into_iter().flat_map(|(_, v)| v).all(|p| p.z.abs() < 1e-9), "one undo takes back the stroke");

    let top_view = 1;
    let (from, to) = (h.state().screen_for_test(top_view, DVec3::new(-64.0, 0.0, 0.0)), h.state().screen_for_test(top_view, DVec3::new(64.0, 0.0, 0.0)));
    drag_with(&mut h, from, to, Modifiers::NONE);
    let b = h.state_mut().session_for_test().map.get(id).unwrap().kind.brush().unwrap().clone();
    let peak = b.displaced(&b.solid().unwrap()).into_iter().flat_map(|(_, v)| v).map(|p| p.z).fold(f64::MIN, f64::max);
    assert!(peak > 1.0, "sculpting works in the 2D views too: {peak}");
}

#[test]
fn paint_mode_blends_the_current_material() {
    use mapcraft_geom::{Aabb, DVec3};
    let (mut h, _settings) = editor();
    let s = h.state_mut().session_for_test();
    s.tex.material = "nature/rock031".into();
    let id = s.create_brush(Aabb::new(DVec3::new(-256.0, -256.0, -16.0), DVec3::new(256.0, 256.0, 0.0))).unwrap();
    let top = s.map.get(id).unwrap().kind.brush().unwrap().faces.iter().find(|f| f.plane().unwrap().normal.z > 0.9).unwrap().id;
    s.face_selection = std::collections::BTreeSet::from([(id, top)]);
    s.displace_faces(3).unwrap();
    s.face_selection.clear();
    s.tex.material = "nature/grass01".into();
    h.run_steps(2);
    h.key_press(egui::Key::D);
    h.run_steps(1);
    h.key_press(egui::Key::Num6);
    h.run_steps(2);
    assert!(h.query_by_value("opacity 100%").is_some(), "Paint shows its opacity");
    h.get_by_label("nature/grass01").hover();
    h.run_steps(4);
    assert!(h.query_by_label_contains("Ctrl paints the face's own material back").is_some(), "the material chip explains painting");

    let face = |h: &mut Harness<MapCraftApp>| {
        let b = h.state_mut().session_for_test().map.get(id).unwrap().kind.brush().unwrap().clone();
        b.faces.into_iter().find(|f| f.id == top).unwrap().disp.unwrap()
    };
    let (from, to) = (h.state().screen_for_test(0, DVec3::new(-64.0, 0.0, 0.0)), h.state().screen_for_test(0, DVec3::new(64.0, 0.0, 0.0)));
    drag_with(&mut h, from, to, Modifiers::NONE);
    let d = face(&mut h);
    assert_eq!(d.blend_material.as_deref(), Some("nature/grass01"), "painting makes the current material the second layer");
    assert!(d.blend.iter().any(|w| *w > 0.5), "and raises its share under the stroke: {:?}", d.blend);
    assert!(d.heights.iter().all(|z| *z == 0.0), "painting never moves a vertex");

    h.hover_at(h.state().screen_for_test(0, DVec3::new(0.0, 0.0, 0.0)));
    h.run_steps(2);
    assert!(h.state().hint_for_test().starts_with("rock031 + grass01: "), "the status bar reads the blend under the pointer: {}", h.state().hint_for_test());
    h.state_mut().session_for_test().tex.material = "other".into();
    let at = h.state().screen_for_test(0, DVec3::ZERO);
    h.event(Event::ModifiersChanged(Modifiers::ALT));
    h.hover_at(at);
    h.run_steps(1);
    h.event(Event::PointerButton { pos: at, button: PointerButton::Primary, pressed: true, modifiers: Modifiers::ALT });
    h.event(Event::PointerButton { pos: at, button: PointerButton::Primary, pressed: false, modifiers: Modifiers::ALT });
    h.run_steps(2);
    h.event(Event::ModifiersChanged(Modifiers::NONE));
    assert_eq!(h.state_mut().session_for_test().tex.material, "nature/grass01", "Alt+click picks the layer that shows most");

    h.state_mut().session_for_test().undo();
    let d = face(&mut h);
    assert!(d.blend_material.is_none() && d.blend.is_empty(), "one undo takes back the stroke and the layer");

    h.event(Event::ModifiersChanged(Modifiers::SHIFT));
    h.event(Event::PointerButton { pos: at, button: PointerButton::Primary, pressed: true, modifiers: Modifiers::SHIFT });
    h.event(Event::PointerButton { pos: at, button: PointerButton::Primary, pressed: false, modifiers: Modifiers::SHIFT });
    h.run_steps(2);
    h.event(Event::ModifiersChanged(Modifiers::NONE));
    assert_eq!(face(&mut h).blend_material.as_deref(), Some("nature/grass01"), "Shift+click paints forward; only Ctrl paints back");
    h.state_mut().session_for_test().undo();

    h.state_mut().session_for_test().tex.material = "nature/rock031".into();
    drag_with(&mut h, from, to, Modifiers::NONE);
    assert!(h.state().status_for_test().contains("pick a second material"), "{}", h.state().status_for_test());
}

#[test]
fn inspector_rows_anti_tile_brushes_and_blend_displacements() {
    use egui::accesskit::Role;
    use mapcraft_geom::{Aabb, DVec3};
    let (mut h, _settings) = editor();
    let id = h.state_mut().session_for_test().create_brush(Aabb::new(DVec3::new(-256.0, -256.0, -16.0), DVec3::new(256.0, 256.0, 0.0))).unwrap();
    h.run_steps(2);
    let faces = |h: &mut Harness<MapCraftApp>| h.state_mut().session_for_test().map.get(id).unwrap().kind.brush().unwrap().faces.clone();
    h.get_by_role_and_label(Role::ComboBox, "Anti-tiling").click_accesskit();
    h.run_steps(2);
    h.get_by_label("Variation").click_accesskit();
    h.run_steps(2);
    assert!(faces(&mut h).iter().all(|f| f.anti_tile() == mapcraft_map::AntiTile::Macro), "the Brushes row writes every face");
    // An accesskit click leaves the list open.
    h.get_by_label("Hex tiling").click_accesskit();
    h.run_steps(2);
    assert!(faces(&mut h).iter().all(|f| f.anti_tile() == mapcraft_map::AntiTile::Hex), "and offers hex tiling");
    assert!(h.query_by_label_contains("Pixel textures").is_none(), "smooth textures keep hex tiling");

    h.state_mut().run_command_for_test("tool.face");
    let s = h.state_mut().session_for_test();
    let top = s.map.get(id).unwrap().kind.brush().unwrap().faces.iter().find(|f| f.plane().unwrap().normal.z > 0.9).unwrap().id;
    s.face_selection = std::collections::BTreeSet::from([(id, top)]);
    s.displace_faces(3).unwrap();
    s.tex.material = "nature/grass01".into();
    h.run_steps(3);
    let disp = |h: &mut Harness<MapCraftApp>| faces(h).into_iter().find(|f| f.id == top).unwrap().disp.unwrap();
    h.get_all_by_label("Apply current material").last().unwrap().click_accesskit();
    h.run_steps(2);
    assert_eq!(disp(&mut h).blend_material.as_deref(), Some("nature/grass01"), "the Blend material bucket blends the current material");
    h.get_by_label("Fill blend").click_accesskit();
    h.run_steps(2);
    assert!(disp(&mut h).blend.iter().all(|w| *w == 1.0), "Fill blend at 100 % covers the face");
    h.get_by_label("Remove Blend material").click_accesskit();
    h.run_steps(2);
    let d = disp(&mut h);
    assert!(d.blend_material.is_none() && !d.blend.is_empty(), "removing the second material keeps the shares");
}

fn click(h: &mut Harness<MapCraftApp>, at: Pos2) {
    h.hover_at(at);
    h.run_steps(1);
    h.event(Event::PointerButton { pos: at, button: PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE });
    h.event(Event::PointerButton { pos: at, button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE });
    h.run_steps(2);
}

#[test]
fn mirror_groups_show_and_pick_their_copies() {
    use mapcraft_geom::{Aabb, DVec3};
    let (mut h, _settings) = editor();
    let original = h.state_mut().session_for_test().create_brush(Aabb::new(DVec3::new(-128.0, 0.0, 0.0), DVec3::new(0.0, 64.0, 64.0))).unwrap();
    h.run_steps(2);
    h.state_mut().run_command_for_test("tools.mirror");
    h.run_steps(2);
    let group = *h.state_mut().session_for_test().selection.iter().next().unwrap();
    assert_ne!(group, original);

    let top = 1;
    h.state_mut().run_command_for_test("edit.select_none");
    let copy = h.state().screen_for_test(top, DVec3::new(64.0, 32.0, 0.0));
    click(&mut h, copy);
    assert_eq!(h.state_mut().session_for_test().selection, std::collections::BTreeSet::from([original]), "clicking the copy selects the brush it copies");
    h.state_mut().session_for_test().selection = std::collections::BTreeSet::from([group]);
    h.run_steps(2);
    h.get_by_label("Make real");
    let carry = |h: &mut Harness<MapCraftApp>| match &h.state_mut().session_for_test().map.get(group).unwrap().kind {
        mapcraft_map::NodeKind::Group(g) => g.mirror.unwrap().texture_lock,
        _ => panic!("not a group"),
    };
    let before = carry(&mut h);
    h.get_by_label("Carry textures").click();
    h.run_steps(2);
    assert_ne!(carry(&mut h), before, "the row's checkbox carries its label");

    h.state_mut().run_command_for_test("edit.select_solids");
    click(&mut h, copy);
    assert_eq!(h.state_mut().session_for_test().selection, std::collections::BTreeSet::from([original]), "with Solids it selects the brush it copies");

    h.state_mut().session_for_test().selection = std::collections::BTreeSet::from([group]);
    h.run_steps(2);
    h.get_by_label("Make real").click();
    h.run_steps(2);
    assert_eq!(h.state().node_count_for_test(), 4, "making it real adds the copy to the map");
    let s = h.state_mut().session_for_test();
    let xs: Vec<f64> = s.map.nodes().filter_map(|(_, n)| n.kind.brush()?.bounds().ok()).map(|b| b.min.x).collect();
    assert!(xs.contains(&0.0), "the copy lands across the plane at x = 0: {xs:?}");
}

#[test]
fn sdk_manager_checks_and_creates_sdks() {
    use mapcraft_sdk_manager::Level;
    let (mut h, settings) = editor();
    h.state_mut().run_command_for_test("file.sdk_manager");
    h.run_steps(2);
    assert!(h.state().sdk_ids_for_test().iter().any(|id| id == "surfsup"));
    // The top bar's map Check comes first; the SDK card's is drawn after it, scrolled out of reach of a pointer.
    h.get_all_by_label("Check").last().unwrap().click_accesskit();
    let mut items = None;
    for _ in 0..400 {
        h.run_steps(1);
        items = h.state().sdk_check_for_test("surfsup");
        if items.is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    let items = items.expect("the check finishes on its worker thread");
    assert_eq!((items[0].level, items[0].what.as_str()), (Level::Pass, "manifest"));
    assert!(items.iter().any(|i| i.what.starts_with("sample") && i.level != Level::Fail), "{items:#?}");
    h.run_steps(2);
    assert!(h.query_by_label_contains("passed,").is_some(), "the results show inline");

    h.get_by_label("Create").click();
    h.run_steps(2);
    for (field, text) in [("Id", "my-game"), ("Name", "My Game")] {
        h.get_by_label(field).focus();
        h.run_steps(1);
        h.get_by_label(field).type_text(text);
        h.run_steps(1);
    }
    h.get_by_label("Include Godot entities").click();
    h.run_steps(1);
    h.get_by_label("Create SDK").click();
    h.run_steps(3);
    assert!(settings.path().join("data/sdks/my-game/sdk.toml").is_file());
    assert!(settings.path().join("data/sdks/my-game/godot/my-game.tres").is_file(), "the Godot template brings its entity map");
    let ids = h.state().sdk_ids_for_test();
    if cfg!(debug_assertions) {
        assert!(ids.iter().any(|id| id == "my-game"), "{ids:?}");
    } else {
        assert_eq!(ids.first().map(String::as_str), Some("my-game"), "user SDKs list first");
    }
    assert!(h.query_by_label("Remove…").is_some(), "a user SDK can be removed");
}

#[test]
fn uv_editor_grabs_locks_and_cancels() {
    use mapcraft_geom::{Aabb, DVec3};
    let (mut h, _settings) = editor();
    let b = h.state_mut().session_for_test().create_brush(Aabb::new(DVec3::ZERO, DVec3::splat(64.0))).unwrap();
    h.run_steps(2);
    h.state_mut().run_command_for_test("tool.face");
    h.run_steps(2);
    h.get_by_label("Side").click();
    h.run_steps(2);
    h.get_by_label("UV Editor").click();
    h.run_steps(2);
    let offsets = |h: &mut Harness<MapCraftApp>| -> Vec<(f64, f64)> {
        h.state_mut().session_for_test().map.get(b).unwrap().kind.brush().unwrap().faces.iter().map(|f| (f.u.offset, f.v.offset)).collect()
    };
    let before = offsets(&mut h);
    let at = Pos2::new(1050.0, 750.0);
    h.hover_at(at);
    h.run_steps(2);
    h.key_press(egui::Key::G);
    h.run_steps(2);
    h.hover_at(at + egui::vec2(40.0, 0.0));
    h.run_steps(2);
    assert_ne!(offsets(&mut h), before, "the texture follows the pointer");
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    assert_eq!(offsets(&mut h), before, "Esc puts it back");
    assert_eq!(h.state_mut().session_for_test().face_selection.len(), 6, "Esc leaves the Face tool alone");

    h.key_press(egui::Key::G);
    h.run_steps(2);
    h.hover_at(at + egui::vec2(40.0, 30.0));
    h.run_steps(1);
    h.key_press(egui::Key::Y);
    h.run_steps(2);
    click(&mut h, at + egui::vec2(40.0, 30.0));
    let after = offsets(&mut h);
    assert!(after.iter().zip(&before).all(|(a, b)| a.0 == b.0 && a.1 != b.1), "Y locks the grab to V: {after:?}");
    assert_eq!(h.state_mut().session_for_test().face_selection.len(), 6, "the click that applies picks nothing");
    assert_eq!(h.state_mut().session_for_test().undo_label(), Some("Move UVs"));
    h.state_mut().run_command_for_test("edit.undo");
    assert_eq!(offsets(&mut h), before, "one undo step");
}

#[test]
fn uv_editor_drags_picked_faces() {
    use mapcraft_geom::{Aabb, DVec3};
    let (mut h, _settings) = editor();
    let b = h.state_mut().session_for_test().create_brush(Aabb::new(DVec3::ZERO, DVec3::splat(64.0))).unwrap();
    h.run_steps(2);
    h.state_mut().run_command_for_test("tool.face");
    h.run_steps(2);
    let s = h.state_mut().session_for_test();
    let first = *s.face_selection.first().unwrap();
    s.face_selection.retain(|p| *p == first);
    s.active_face = Some(first);
    h.run_steps(3);
    let offsets = |h: &mut Harness<MapCraftApp>| -> Vec<(f64, f64)> {
        h.state_mut().session_for_test().map.get(b).unwrap().kind.brush().unwrap().faces.iter().map(|f| (f.u.offset, f.v.offset)).collect()
    };
    let before = offsets(&mut h);
    let at = h.state().uv_panel_for_test().0.center();
    drag_with(&mut h, at, at + egui::vec2(30.0, 20.0), Modifiers::NONE);
    let after = offsets(&mut h);
    assert_eq!(after.iter().zip(&before).filter(|(a, b)| a != b).count(), 1, "dragging the picked face moves its texture alone: {after:?}");
    assert_eq!(h.state_mut().session_for_test().undo_label(), Some("Move UVs"));
    assert_eq!(h.state_mut().session_for_test().face_selection.len(), 1, "the drag picks nothing");
    h.state_mut().run_command_for_test("edit.undo");
    assert_eq!(offsets(&mut h), before, "one undo step puts it back");

    h.hover_at(at);
    h.run_steps(1);
    h.event(Event::PointerButton { pos: at, button: PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE });
    h.run_steps(1);
    h.hover_at(at + egui::vec2(30.0, 0.0));
    h.run_steps(2);
    assert!(h.state().hint_for_test().starts_with("Moved "), "{}", h.state().hint_for_test());
    h.hover_at(at);
    h.run_steps(2);
    h.event(Event::PointerButton { pos: at, button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE });
    h.run_steps(2);
    assert_eq!(offsets(&mut h), before);
    assert_eq!(h.state_mut().session_for_test().undo_label(), Some("Create brush"), "a drag that ends where it began leaves no step");
}

#[test]
fn face_inspector_has_a_uv_editor() {
    use mapcraft_geom::{Aabb, DVec3};
    let settings = tempfile::tempdir().unwrap();
    let options = Options { settings_dir: Some(settings.path().to_path_buf()), ..Options::default() };
    // Short enough that scrolling down would scroll the face panel.
    let mut h = Harness::builder().with_size(egui::Vec2::new(1600.0, 640.0)).wgpu().build_eframe(|cc| MapCraftApp::new(cc, options));
    h.run_steps(3);
    let b = h.state_mut().session_for_test().create_brush(Aabb::new(DVec3::ZERO, DVec3::splat(64.0))).unwrap();
    h.run_steps(2);
    h.state_mut().run_command_for_test("tool.face");
    h.run_steps(3);
    let (rect, fitted, center) = h.state().uv_panel_for_test();
    assert!(rect.is_positive() && rect.width() > 200.0, "the Face tool's inspector shows a UV view: {rect:?}");
    let at = rect.center();
    let wheel = |h: &mut Harness<MapCraftApp>| {
        h.hover_at(at);
        h.run_steps(1);
        h.event(Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, -120.0),
            modifiers: Modifiers::NONE,
            phase: egui::TouchPhase::Move,
        });
        h.run_steps(10);
    };
    wheel(&mut h);
    assert_ne!(h.state().uv_panel_for_test().1, fitted, "scrolling over it zooms it");
    assert_eq!(h.state().uv_panel_for_test().0, rect, "and leaves the inspector where it was");
    h.get_by_label("Fit UV View").click();
    h.run_steps(2);
    assert_eq!(h.state().uv_panel_for_test().1, fitted, "Fit frames the picked faces again");
    wheel(&mut h);
    h.key_press(egui::Key::F);
    h.run_steps(2);
    assert_eq!(h.state().uv_panel_for_test().1, fitted, "so does F over it");

    let offsets = |h: &mut Harness<MapCraftApp>| -> Vec<(f64, f64)> {
        h.state_mut().session_for_test().map.get(b).unwrap().kind.brush().unwrap().faces.iter().map(|f| (f.u.offset, f.v.offset)).collect()
    };
    let before = offsets(&mut h);
    h.hover_at(at);
    h.run_steps(2);
    h.key_press(egui::Key::G);
    h.run_steps(2);
    h.hover_at(at + egui::vec2(30.0, 0.0));
    h.run_steps(2);
    click(&mut h, at + egui::vec2(30.0, 0.0));
    assert_ne!(offsets(&mut h), before, "G over it grabs the picked faces' textures");
    assert_eq!(h.state_mut().session_for_test().undo_label(), Some("Move UVs"));
    assert_eq!(h.state_mut().session_for_test().face_selection.len(), 6, "the click that applies picks nothing");
    assert_eq!(h.state().uv_panel_for_test().2, center, "changing UVs leaves the view where it was");

    h.get_by_label("UV").click();
    h.run_steps(2);
    assert!(!h.state().uv_panel_for_test().0.is_positive(), "folding the section hides it");
    h.get_by_label("UV").click();
    h.run_steps(2);
    assert!(h.state().uv_panel_for_test().0.is_positive());

    h.state_mut().run_command_for_test("tool.select");
    h.state_mut().session_for_test().create_brush(Aabb::new(DVec3::new(2048.0, 0.0, 0.0), DVec3::new(2112.0, 64.0, 64.0))).unwrap();
    h.state_mut().run_command_for_test("tool.face");
    h.run_steps(3);
    assert_ne!(h.state().uv_panel_for_test().2, center, "coming back on another brush fits its faces");
}

#[test]
fn sky_toggles_from_the_3d_header() {
    let (mut h, _settings) = editor();
    assert_eq!(h.state().sky_for_test(), (true, Some(true)));
    h.get_by_label("Sky").click();
    h.run_steps(2);
    assert_eq!(h.state().sky_for_test(), (false, Some(false)), "the 3D view draws without the sky");
    h.state_mut().run_command_for_test("view.sky");
    h.run_steps(2);
    assert_eq!(h.state().sky_for_test(), (true, Some(true)), "View > Show > Sky brings it back");
}

#[test]
fn vertex_tool_bevels_edges_and_merges_corners() {
    use mapcraft_geom::{Aabb, DVec3};
    let (mut h, _settings) = editor();
    let id = h.state_mut().session_for_test().create_brush(Aabb::new(DVec3::ZERO, DVec3::splat(64.0))).unwrap();
    h.run_steps(2);
    let brush = |h: &mut Harness<MapCraftApp>| h.state_mut().session_for_test().map.get(id).unwrap().kind.brush().unwrap().clone();
    h.state_mut().run_command_for_test("tool.vertex");
    h.key_press(egui::Key::Num2);
    h.run_steps(2);
    let side = 3;
    let at = h.state().screen_for_test(side, DVec3::new(64.0, 32.0, 64.0));
    click(&mut h, at);
    h.state_mut().run_command_for_test("vertex.bevel");
    let at = h.state().screen_for_test(side, DVec3::new(48.0, 32.0, 48.0));
    click(&mut h, at);
    assert_eq!(brush(&mut h).faces.len(), 7, "the picked edge is chamfered 16 units, snapped to the grid");
    h.get_by_value("Segments 1").click();
    h.run_steps(2);
    h.event(Event::Text("3".into()));
    h.key_press(egui::Key::Enter);
    h.run_steps(3);
    assert_eq!(brush(&mut h).faces.len(), 9, "Adjust Last Bevel redoes it with three segments");
    h.state_mut().run_command_for_test("edit.undo");
    h.run_steps(2);
    assert_eq!(brush(&mut h).faces.len(), 6, "one undo step takes the adjusted bevel back");

    h.key_press(egui::Key::Num1);
    h.run_steps(2);
    let front = 2;
    let (a, b) = (h.state().screen_for_test(front, DVec3::new(0.0, -16.0, 80.0)), h.state().screen_for_test(front, DVec3::new(0.0, 80.0, 48.0)));
    drag(&mut h, a, b);
    h.key_press(egui::Key::M);
    h.run_steps(2);
    let merged = brush(&mut h).vertices().unwrap();
    assert_eq!(merged.len(), 5, "a box with its top merged is a pyramid");
    assert!(merged.iter().any(|v| v.distance(DVec3::new(32.0, 32.0, 64.0)) < 1e-6));
}

#[test]
fn the_edge_and_vertex_tools_each_give_their_own_handles() {
    use egui_kittest::kittest::NodeT;
    use mapcraft_geom::{Aabb, DVec3};
    let (mut h, _settings) = editor();
    let id = h.state_mut().session_for_test().create_brush(Aabb::new(DVec3::ZERO, DVec3::splat(64.0))).unwrap();
    h.run_steps(2);
    let lit = |h: &Harness<MapCraftApp>| {
        let on = |label| h.query_all_by_label(label).any(|n| n.rect().width() == 32.0 && n.accesskit_node().toggled() == Some(egui::accesskit::Toggled::True));
        ["Vertex", "Edge", "Face"].into_iter().filter(|l| on(l)).collect::<Vec<_>>()
    };
    let none = Modifiers::NONE;
    key_with(&mut h, egui::Key::E, Modifiers::SHIFT);
    assert_eq!((h.state().tool_for_test().as_str(), lit(&h)), ("Vertex", vec!["Edge"]), "Shift+E picks edges");
    assert!(h.state().hint_for_test().starts_with("Click or box select edges"), "{}", h.state().hint_for_test());
    for (key, want) in
        [(egui::Key::Num1, "Vertex"), (egui::Key::Num2, "Edge"), (egui::Key::Num3, "Vertex"), (egui::Key::Num2, "Edge"), (egui::Key::V, "Vertex")]
    {
        key_with(&mut h, key, none);
        assert_eq!(lit(&h), [want], "after {key:?}");
    }

    let side = 3;
    let top = |h: &Harness<MapCraftApp>, x| h.state().screen_for_test(side, DVec3::new(x, 32.0, 64.0));
    let (left, right) = (top(&h, 0.0), top(&h, 64.0));
    let bevel = |h: &mut Harness<MapCraftApp>, x| {
        let at = h.state().screen_for_test(side, DVec3::new(x, 32.0, 48.0));
        h.hover_at(at);
        h.run_steps(1);
        h.state_mut().run_command_for_test("vertex.bevel");
        click(h, at);
        let faces = h.state_mut().session_for_test().map.get(id).unwrap().kind.brush().unwrap().faces.len();
        h.state_mut().run_command_for_test("edit.undo");
        h.run_steps(2);
        faces
    };
    click(&mut h, left);
    h.state_mut().run_command_for_test("tool.edge");
    assert_eq!(bevel(&mut h, 0.0), 7, "the edge between two picked corners stays picked");

    click(&mut h, left);
    drag_with(&mut h, right, right, Modifiers::SHIFT);
    h.state_mut().run_command_for_test("tool.edge");
    assert_eq!(bevel(&mut h, 32.0), 8, "pressing Edge again leaves the two picked edges alone");
}

/// Flying fast holds Shift, which turns the wheel into a sideways scroll; it still sets the fly speed.
#[test]
fn shift_scroll_while_flying_changes_the_fly_speed() {
    let (mut h, _settings) = editor();
    let at = Pos2::new(560.0, 300.0);
    h.hover_at(at);
    h.run_steps(1);
    h.event(Event::PointerButton { pos: at, button: PointerButton::Secondary, pressed: true, modifiers: Modifiers::SHIFT });
    for k in 1..4 {
        h.hover_at(at + egui::vec2(k as f32 * 4.0, 0.0));
        h.run_steps(1);
    }
    let before = h.state().fly_speed_for_test();
    h.event(Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: egui::vec2(0.0, 120.0), modifiers: Modifiers::SHIFT, phase: egui::TouchPhase::Move });
    h.run_steps(8);
    h.event(Event::PointerButton { pos: at, button: PointerButton::Secondary, pressed: false, modifiers: Modifiers::SHIFT });
    h.run_steps(1);
    assert!(h.state().fly_speed_for_test() > before, "Shift and the wheel speed up the flight");
    assert!(h.state().fly_speed_shown_for_test(), "the 3D view shows the new speed");
}

#[test]
fn arrow_keys_nudge_picked_corners() {
    use mapcraft_geom::{Aabb, DVec3};
    let (mut h, _settings) = editor();
    let id = h.state_mut().session_for_test().create_brush(Aabb::new(DVec3::ZERO, DVec3::splat(64.0))).unwrap();
    h.run_steps(2);
    h.state_mut().run_command_for_test("tool.vertex");
    h.key_press(egui::Key::Num1);
    h.run_steps(2);
    let side = 3;
    let at = h.state().screen_for_test(side, DVec3::new(64.0, 32.0, 64.0));
    click(&mut h, at);
    h.key_press(egui::Key::ArrowRight);
    h.run_steps(2);
    let b = bounds(&mut h, id);
    assert_eq!((b.min.x, b.max.x), (0.0, 80.0), "the picked corners move one grid step and the rest of the brush stays");
    assert!(h.state_mut().session_for_test().map.get(id).unwrap().kind.brush().unwrap().vertices().unwrap().iter().any(|v| *v == DVec3::new(80.0, 0.0, 64.0)));
}

#[test]
fn clip_points_come_off_one_at_a_time_and_tilt_from_another_view() {
    use mapcraft_geom::{Aabb, DVec3};
    let (mut h, _settings) = editor();
    let id = h.state_mut().session_for_test().create_brush(Aabb::new(DVec3::ZERO, DVec3::new(128.0, 64.0, 64.0))).unwrap();
    h.run_steps(2);
    h.state_mut().run_command_for_test("tool.clip");
    let (top, side) = (1, 3);
    let (a, b) = (h.state().screen_for_test(top, DVec3::new(64.0, -32.0, 0.0)), h.state().screen_for_test(top, DVec3::new(64.0, 96.0, 0.0)));
    click(&mut h, a);
    click(&mut h, b);
    h.key_press(egui::Key::Delete);
    h.run_steps(2);
    assert!(h.state_mut().session_for_test().map.get(id).is_some(), "Delete in the Clip tool leaves the brush alone");
    assert_eq!(h.state().clip_points_for_test(), 1, "and takes back the last point");
    click(&mut h, b);
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    assert_eq!(h.state().clip_points_for_test(), 1, "Esc takes back one point too");
    click(&mut h, b);

    let tilt = h.state().screen_for_test(side, DVec3::new(96.0, 0.0, 64.0));
    click(&mut h, tilt);
    assert_eq!(h.state().clip_points_for_test(), 3, "a point in another 2D view is the third");
    h.get_by_label("Both").click();
    h.run_steps(2);
    h.key_press(egui::Key::Enter);
    h.run_steps(2);
    let s = h.state_mut().session_for_test();
    let mut xs: Vec<(f64, f64)> = s.map.nodes().filter_map(|(_, n)| n.kind.brush()?.bounds().ok()).map(|b| (b.min.x.round(), b.max.x.round())).collect();
    xs.sort_by(|p, q| p.0.total_cmp(&q.0));
    assert_eq!(xs, [(0.0, 96.0), (32.0, 128.0)], "the cut tilts through the selection's middle: x - z = 32");
}

#[test]
fn a_click_picks_a_part_and_a_double_click_its_whole_group() {
    use mapcraft_geom::{Aabb, DVec3};
    let settings = tempfile::tempdir().unwrap();
    let options = Options { settings_dir: Some(settings.path().to_path_buf()), ..Options::default() };
    let mut h = Harness::builder().with_size(egui::Vec2::new(1600.0, 1000.0)).with_step_dt(1.0 / 60.0).wgpu().build_eframe(|cc| MapCraftApp::new(cc, options));
    h.run_steps(3);
    let brush = h.state_mut().session_for_test().create_brush(Aabb::new(DVec3::new(-128.0, 0.0, 0.0), DVec3::new(0.0, 64.0, 64.0))).unwrap();
    h.state_mut().run_command_for_test("tools.mirror");
    h.run_steps(2);
    let group = *h.state_mut().session_for_test().selection.iter().next().unwrap();
    h.state_mut().run_command_for_test("edit.select_none");
    let at = h.state().screen_for_test(1, DVec3::new(-64.0, 32.0, 0.0));
    h.hover_at(at);
    h.run_steps(1);
    let mut selected = Vec::new();
    for _ in 0..2 {
        h.event(Event::PointerButton { pos: at, button: PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE });
        h.event(Event::PointerButton { pos: at, button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE });
        h.run_steps(1);
        selected.push(h.state_mut().session_for_test().selection.clone());
    }
    assert_eq!(selected, [std::collections::BTreeSet::from([brush]), std::collections::BTreeSet::from([group])]);
}

#[test]
fn double_clicking_a_face_clips_along_it() {
    use mapcraft_geom::{Aabb, DVec3};
    let settings = tempfile::tempdir().unwrap();
    let options = Options { settings_dir: Some(settings.path().to_path_buf()), ..Options::default() };
    // Frames a 60th of a second apart, so two clicks land within the double-click time.
    let mut h = Harness::builder().with_size(egui::Vec2::new(1600.0, 1000.0)).with_step_dt(1.0 / 60.0).wgpu().build_eframe(|cc| MapCraftApp::new(cc, options));
    h.run_steps(3);
    let s = h.state_mut().session_for_test();
    s.create_brush(Aabb::new(DVec3::new(-128.0, 0.0, 0.0), DVec3::new(-64.0, 64.0, 32.0))).unwrap();
    s.create_brush(Aabb::new(DVec3::ZERO, DVec3::new(128.0, 64.0, 64.0))).unwrap();
    h.run_steps(2);
    h.state_mut().run_command_for_test("tool.clip");
    let at = h.state().screen_for_test(0, DVec3::new(-96.0, 32.0, 32.0));
    h.hover_at(at);
    h.run_steps(1);
    for _ in 0..2 {
        h.event(Event::PointerButton { pos: at, button: PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE });
        h.event(Event::PointerButton { pos: at, button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE });
        h.run_steps(1);
    }
    h.run_steps(2);
    assert_eq!(h.state().clip_points_for_test(), 3, "the face's own plane points");
    h.get_by_label("Both").click();
    h.run_steps(2);
    h.key_press(egui::Key::Enter);
    h.run_steps(2);
    let s = h.state_mut().session_for_test();
    let mut zs: Vec<(f64, f64)> =
        s.map.nodes().filter_map(|(_, n)| n.kind.brush()?.bounds().ok()).filter(|b| b.min.x >= 0.0).map(|b| (b.min.z, b.max.z)).collect();
    zs.sort_by(|p, q| p.0.total_cmp(&q.0));
    assert_eq!(zs, [(0.0, 32.0), (32.0, 64.0)], "the selected brush is cut flush with the other brush's top");
}

#[test]
fn edge_and_face_drags_keep_to_the_grid_and_their_shape() {
    use mapcraft_geom::{Aabb, DVec3};
    let (mut h, _settings) = editor();
    let id = h.state_mut().session_for_test().create_brush(Aabb::new(DVec3::ZERO, DVec3::new(64.0, 64.0, 48.0))).unwrap();
    h.run_steps(2);
    let corners = |h: &mut Harness<MapCraftApp>| h.state_mut().session_for_test().map.get(id).unwrap().kind.brush().unwrap().vertices().unwrap();
    h.state_mut().run_command_for_test("tool.vertex");
    h.key_press(egui::Key::Num3);
    h.run_steps(2);
    let side = 3;
    let (from, to) = (h.state().screen_for_test(side, DVec3::new(64.0, 32.0, 24.0)), h.state().screen_for_test(side, DVec3::new(96.0, 32.0, 24.0)));
    drag(&mut h, from, to);
    let moved: Vec<f64> = corners(&mut h).into_iter().filter(|v| v.x == 96.0).map(|v| v.z).collect();
    assert!(moved.len() == 4 && moved.iter().all(|z| *z == 0.0 || *z == 48.0), "the face moves a whole grid step along X only: {moved:?}");
    h.state_mut().run_command_for_test("edit.undo");

    let pts: Vec<DVec3> = [0.0, 64.0]
        .into_iter()
        .flat_map(|y| [DVec3::new(0.0, y, 0.0), DVec3::new(64.0, y, 0.0), DVec3::new(0.0, y, 48.0), DVec3::new(48.0, y, 48.0), DVec3::new(64.0, y, 32.0)])
        .collect();
    let s = h.state_mut().session_for_test();
    let shape = mapcraft_map::Brush::from_vertices(&pts, &[], &s.tex).unwrap();
    s.set_kind(id, mapcraft_map::NodeKind::Brush(shape), "Shape", None).unwrap();
    let chamfered = s.map.get(id).unwrap().kind.brush().unwrap().clone();
    h.run_steps(2);
    let (from, to) = (h.state().screen_for_test(side, DVec3::new(24.0, 32.0, 48.0)), h.state().screen_for_test(side, DVec3::new(24.0, 32.0, 16.0)));
    drag(&mut h, from, to);
    assert_eq!(
        h.state_mut().session_for_test().map.get(id).unwrap().kind.brush().unwrap(),
        &chamfered,
        "dragging the top face into the chamfer's foot is refused"
    );
    assert!(h.state().status_for_test().starts_with("Cannot move there"), "{}", h.state().status_for_test());
}

#[test]
fn vertex_delete_and_alt_drags_up_in_3d() {
    use mapcraft_geom::{Aabb, DVec3};
    let (mut h, _settings) = editor();
    let id = h.state_mut().session_for_test().create_brush(Aabb::new(DVec3::ZERO, DVec3::splat(64.0))).unwrap();
    h.run_steps(2);
    h.state_mut().run_command_for_test("tool.vertex");
    h.key_press(egui::Key::Num1);
    h.run_steps(2);
    let side = 3;
    let corner = h.state().screen_for_test(side, DVec3::new(64.0, 32.0, 64.0));
    click(&mut h, corner);
    h.key_press(egui::Key::Delete);
    h.run_steps(2);
    let s = h.state_mut().session_for_test();
    let b = s.map.get(id).expect("Delete in the Vertex tool keeps the brush").kind.brush().unwrap();
    assert_eq!(b.vertices().unwrap().len(), 6, "and takes off the picked corners, leaving a wedge");
    s.undo();
    h.run_steps(2);

    click(&mut h, corner);
    let (from, to) = (h.state().screen_for_test(0, DVec3::splat(64.0)), h.state().screen_for_test(0, DVec3::new(64.0, 64.0, 96.0)));
    drag_with(&mut h, from, to, Modifiers::ALT);
    assert_eq!(bounds(&mut h, id).max.z, 96.0, "Alt drags the picked corners straight up in the 3D view");
}

#[test]
fn entities_rest_on_faces_and_brush_entity_origins_drag() {
    use mapcraft_geom::{Aabb, DVec3};
    let (mut h, _settings) = editor();
    let ground = h.state_mut().session_for_test().create_brush(Aabb::new(DVec3::new(-128.0, -128.0, -64.0), DVec3::new(128.0, 128.0, 0.0))).unwrap();
    h.run_steps(2);
    h.state_mut().run_command_for_test("tool.entity");
    let floor = h.state().screen_for_test(0, DVec3::ZERO);
    click(&mut h, floor);
    let s = h.state_mut().session_for_test();
    let placed = *s.selection.iter().next().unwrap();
    assert_eq!(s.map.get(placed).unwrap().kind.entity().unwrap().origin(), Some(DVec3::new(0.0, 0.0, 8.0)), "the 16 unit box sits on the floor");

    s.selection = std::collections::BTreeSet::from([ground]);
    s.duplicate_linked(DVec3::new(0.0, 0.0, 16.0)).unwrap();
    h.run_steps(2);
    let raised = h.state().screen_for_test(0, DVec3::new(0.0, 0.0, 16.0));
    click(&mut h, raised);
    let s = h.state_mut().session_for_test();
    let placed = *s.selection.iter().next().unwrap();
    assert_eq!(s.map.get(placed).unwrap().kind.entity().unwrap().origin(), Some(DVec3::new(0.0, 0.0, 24.0)), "and on a linked copy's top");

    s.create_brush(Aabb::new(DVec3::new(256.0, 0.0, 0.0), DVec3::new(320.0, 8.0, 128.0))).unwrap();
    let door = s.tie_to_entity("func_door_rotating").unwrap();
    s.set_origins(&[door], Some(DVec3::new(256.0, 0.0, 0.0)), None).unwrap();
    h.state_mut().run_command_for_test("tool.select");
    // The inspector settles to the door's keys, which moves the views.
    h.run_steps(6);
    let top = 1;
    let (from, to) = (h.state().screen_for_test(top, DVec3::new(256.0, 0.0, 0.0)), h.state().screen_for_test(top, DVec3::new(320.0, 0.0, 0.0)));
    drag(&mut h, from, to);
    let s = h.state_mut().session_for_test();
    assert_eq!(s.map.get(door).unwrap().kind.entity().unwrap().origin(), Some(DVec3::new(320.0, 0.0, 0.0)), "the origin handle drags the hinge");
    let leaf = *s.map.get(door).unwrap().children.first().unwrap();
    assert_eq!(s.map.get(leaf).unwrap().kind.brush().unwrap().bounds().unwrap().min.x, 256.0, "and leaves the door where it is");

    s.create_brush(Aabb::new(DVec3::new(512.0, 0.0, 0.0), DVec3::new(576.0, 8.0, 128.0))).unwrap();
    let other = s.tie_to_entity("func_door_rotating").unwrap();
    s.set_origins(&[other], Some(DVec3::new(512.0, 0.0, 0.0)), None).unwrap();
    s.selection = std::collections::BTreeSet::from([door, other]);
    h.state_mut().run_command_for_test("tool.vertex");
    h.run_steps(6);
    let corner = h.state().screen_for_test(top, DVec3::new(256.0, 8.0, 0.0));
    click(&mut h, corner);
    h.state_mut().run_command_for_test("vertex.origin_to_corners");
    let s = h.state_mut().session_for_test();
    let origin = |id| s.map.get(id).unwrap().kind.entity().unwrap().origin().unwrap();
    assert_eq!((origin(door).x, origin(door).z), (256.0, 64.0), "Set Origin to Selected Corners hangs the door on the picked edge");
    assert_eq!(origin(other), DVec3::new(512.0, 0.0, 0.0), "and leaves the other selected door alone");
}

fn key_with(h: &mut Harness<MapCraftApp>, key: egui::Key, modifiers: Modifiers) {
    h.event(Event::ModifiersChanged(modifiers));
    h.event(Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers });
    h.event(Event::Key { key, physical_key: None, pressed: false, repeat: false, modifiers });
    h.run_steps(2);
    h.event(Event::ModifiersChanged(Modifiers::NONE));
}

#[test]
fn ctrl_drag_and_ctrl_arrows_move_copies() {
    use mapcraft_geom::{Aabb, DVec3};
    let (mut h, _settings) = editor();
    let b = h.state_mut().session_for_test().create_brush(Aabb::new(DVec3::ZERO, DVec3::splat(64.0))).unwrap();
    h.run_steps(2);
    let top = 1;
    let (from, to) = (h.state().screen_for_test(top, DVec3::new(32.0, 32.0, 0.0)), h.state().screen_for_test(top, DVec3::new(160.0, 32.0, 0.0)));
    let back = h.state().screen_for_test(top, DVec3::new(96.0, 32.0, 0.0));
    h.event(Event::ModifiersChanged(Modifiers::COMMAND));
    h.hover_at(from);
    h.run_steps(1);
    h.event(Event::PointerButton { pos: from, button: PointerButton::Primary, pressed: true, modifiers: Modifiers::COMMAND });
    for p in [back, from, back, to] {
        h.hover_at(p);
        h.run_steps(1);
    }
    h.event(Event::PointerButton { pos: to, button: PointerButton::Primary, pressed: false, modifiers: Modifiers::COMMAND });
    h.run_steps(2);
    h.event(Event::ModifiersChanged(Modifiers::NONE));
    assert_eq!(h.state().node_count_for_test(), 3, "Ctrl+drag moves one copy, even through its start");
    assert_eq!(bounds(&mut h, b).min.x, 0.0, "and leaves the original where it was");
    let copy = *h.state_mut().session_for_test().selection.iter().next().unwrap();
    assert_eq!(bounds(&mut h, copy).min.x, 128.0);
    h.state_mut().run_command_for_test("edit.undo");
    h.run_steps(2);
    assert_eq!(h.state().node_count_for_test(), 2, "one undo takes back the copy and its move");

    h.state_mut().session_for_test().selection = std::collections::BTreeSet::from([b]);
    h.hover_at(from);
    h.run_steps(2);
    key_with(&mut h, egui::Key::ArrowRight, Modifiers::COMMAND);
    assert_eq!(h.state().node_count_for_test(), 3, "Ctrl+arrow nudges a copy");
    assert_eq!(bounds(&mut h, b).min.x, 0.0);
    key_with(&mut h, egui::Key::ArrowRight, Modifiers::SHIFT);
    let copy = *h.state_mut().session_for_test().selection.iter().next().unwrap();
    assert_eq!(bounds(&mut h, copy).min.x, 17.0, "Shift+arrow nudges one unit");
}

#[test]
fn a_2d_drag_moves_the_selection_under_a_nearer_brush() {
    use mapcraft_geom::{Aabb, DVec3};
    let (mut h, _settings) = editor();
    let s = h.state_mut().session_for_test();
    let wall = s.create_brush(Aabb::new(DVec3::new(-64.0, -64.0, 64.0), DVec3::new(128.0, 128.0, 128.0))).unwrap();
    let inner = s.create_brush(Aabb::new(DVec3::ZERO, DVec3::splat(64.0))).unwrap();
    s.selection = std::collections::BTreeSet::from([inner]);
    let group = s.group_selection().unwrap();
    s.selection = std::collections::BTreeSet::from([group]);
    h.run_steps(2);
    let top = 1;
    let (from, to) = (h.state().screen_for_test(top, DVec3::new(32.0, 32.0, 0.0)), h.state().screen_for_test(top, DVec3::new(160.0, 32.0, 0.0)));
    drag(&mut h, from, to);
    assert_eq!(h.state_mut().session_for_test().selection, std::collections::BTreeSet::from([group]), "the wall above it does not steal the drag");
    assert_eq!(bounds(&mut h, inner).min.x, 128.0, "the selected group moves");
    assert_eq!(bounds(&mut h, wall).min.x, -64.0, "the wall stays");
}

#[test]
fn the_3d_view_drags_the_selection_across_and_alt_drags_it_up() {
    use mapcraft_geom::{Aabb, DVec3};
    let (mut h, _settings) = editor();
    let id = h.state_mut().session_for_test().create_brush(Aabb::new(DVec3::ZERO, DVec3::splat(64.0))).unwrap();
    h.run_steps(2);
    let (from, to) = (h.state().screen_for_test(0, DVec3::new(32.0, 32.0, 64.0)), h.state().screen_for_test(0, DVec3::new(132.0, 32.0, 64.0)));
    drag_with(&mut h, from, to, Modifiers::NONE);
    assert_eq!(bounds(&mut h, id).min, DVec3::new(96.0, 0.0, 0.0), "a drag slides the brush across the level of its top, onto the grid");

    let (from, to) = (h.state().screen_for_test(0, DVec3::new(128.0, 32.0, 64.0)), h.state().screen_for_test(0, DVec3::new(128.0, 32.0, 114.0)));
    drag_with(&mut h, from, to, Modifiers::ALT);
    assert_eq!(bounds(&mut h, id).min, DVec3::new(96.0, 0.0, 48.0), "Alt drags it straight up, onto the grid");
    h.state_mut().run_command_for_test("edit.undo");
    h.run_steps(2);
    assert_eq!(bounds(&mut h, id).min, DVec3::new(96.0, 0.0, 0.0), "one undo takes back the whole drag");

    let (from, across) = (h.state().screen_for_test(0, DVec3::new(128.0, 32.0, 64.0)), h.state().screen_for_test(0, DVec3::new(176.0, 32.0, 64.0)));
    h.hover_at(from);
    h.run_steps(1);
    h.event(Event::PointerButton { pos: from, button: PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE });
    for k in 1..=4 {
        h.hover_at(from + (across - from) * (k as f32 / 4.0));
        h.run_steps(1);
    }
    h.event(Event::ModifiersChanged(Modifiers::ALT));
    h.hover_at(across);
    h.run_steps(1);
    assert_eq!(bounds(&mut h, id).min, DVec3::new(144.0, 0.0, 0.0), "pressing Alt partway through leaves the brush where it is");
    let up = h.state().screen_for_test(0, DVec3::new(176.0, 32.0, 114.0));
    for k in 1..=4 {
        h.hover_at(across + (up - across) * (k as f32 / 4.0));
        h.run_steps(1);
    }
    h.event(Event::PointerButton { pos: up, button: PointerButton::Primary, pressed: false, modifiers: Modifiers::ALT });
    h.run_steps(2);
    h.event(Event::ModifiersChanged(Modifiers::NONE));
    assert_eq!(bounds(&mut h, id).min, DVec3::new(144.0, 0.0, 48.0), "then lifts it");

    h.state_mut().session_for_test().selection = std::collections::BTreeSet::from([id]);
    let (from, to) = (h.state().screen_for_test(0, DVec3::new(176.0, 32.0, 112.0)), h.state().screen_for_test(0, DVec3::new(176.0, 132.0, 112.0)));
    drag_with(&mut h, from, to, Modifiers::COMMAND);
    assert_eq!(h.state().node_count_for_test(), 3, "Ctrl+drag on the selection moves a copy");
    assert_eq!(bounds(&mut h, id).min, DVec3::new(144.0, 0.0, 48.0), "leaving the original");
    let copy = *h.state_mut().session_for_test().selection.iter().next().unwrap();
    assert_eq!(bounds(&mut h, copy).min, DVec3::new(144.0, 96.0, 48.0));
}

#[test]
fn shift_click_picks_a_face_from_the_select_tool() {
    use mapcraft_geom::{Aabb, DVec3};
    let (mut h, _settings) = editor();
    let b = h.state_mut().session_for_test().create_brush(Aabb::new(DVec3::ZERO, DVec3::splat(64.0))).unwrap();
    h.run_steps(2);
    let at = h.state().screen_for_test(0, DVec3::new(32.0, 32.0, 64.0));
    let click = |h: &mut Harness<MapCraftApp>, modifiers: Modifiers| {
        h.event(Event::ModifiersChanged(modifiers));
        h.hover_at(at);
        h.run_steps(1);
        h.event(Event::PointerButton { pos: at, button: PointerButton::Primary, pressed: true, modifiers });
        h.event(Event::PointerButton { pos: at, button: PointerButton::Primary, pressed: false, modifiers });
        h.run_steps(2);
        h.event(Event::ModifiersChanged(Modifiers::NONE));
    };
    click(&mut h, Modifiers::SHIFT);
    let s = h.state_mut().session_for_test();
    assert!(s.selection.is_empty());
    let picked: Vec<_> = s.face_selection.iter().copied().collect();
    assert_eq!(picked.len(), 1, "Shift+click picks just the face under the pointer");
    let top = s.map.get(b).unwrap().kind.brush().unwrap().faces.iter().find(|f| f.plane().unwrap().normal.z > 0.9).unwrap().id;
    assert_eq!(picked[0], (b, top));
    click(&mut h, Modifiers::COMMAND | Modifiers::SHIFT);
    assert!(h.state_mut().session_for_test().face_selection.is_empty(), "now in the Face tool, Ctrl+Shift+click toggles faces");
}

/// Shift+click on the first and the last top of a curved ramp picks the row between them, and a stamp covers it without joining the ramp.
#[test]
fn a_row_of_ramp_faces_is_picked_and_covered() {
    use mapcraft_geom::DVec3;
    use mapcraft_map::{FaceId, NodeId, ROOT};
    let settings = tempfile::tempdir().unwrap();
    let sample = concat!(env!("CARGO_MANIFEST_DIR"), "/../../sdks/surfsup/samples/surf_mapcraft.mcmap");
    let options = Options { settings_dir: Some(settings.path().to_path_buf()), open: Some(sample.into()), ..Options::default() };
    let mut h = Harness::builder().with_size(egui::Vec2::new(1600.0, 1000.0)).wgpu().build_eframe(|cc| MapCraftApp::new(cc, options));
    h.run_steps(3);
    let app = h.state_mut();
    app.tool_call_for_test("new", &json!({"path": settings.path().join("ramp.mcmap")})).unwrap();
    let params = json!({"shape": "Down", "size": 5399, "angle": 74, "smoothness": 64, "style": "Wedge", "width": 480, "ridge": 256});
    app.tool_call_for_test("run_plugin", &json!({"plugin": "surfsup", "command": "surf_ramp", "params": params})).unwrap();
    let s = app.session_for_test();
    let ramp = *s.selection.first().unwrap();
    // Each piece's flat top: its middle and which way it faces.
    let tops: Vec<(NodeId, FaceId, DVec3, DVec3)> = s
        .selected_brushes()
        .into_iter()
        .enumerate()
        .map(|(i, id)| {
            let (b, a) = (s.map.get(id).unwrap().kind.brush().unwrap(), (74.0 * (i as f64 + 0.5) / 64.0).to_radians());
            let solid = b.solid().unwrap();
            let up = DVec3::new(-a.sin(), 0.0, a.cos());
            let (f, w) = b.faces.iter().zip(&solid.faces).find(|(f, _)| f.plane().unwrap().normal.dot(up) > 0.999).unwrap();
            (id, f.id, w.as_ref().unwrap().center(), up)
        })
        .collect();
    assert_eq!(tops.len(), 64);
    let row: std::collections::BTreeSet<_> = tops.iter().map(|t| (t.0, t.1)).collect();
    let before = s.map.clone();
    let middle = tops[32].2;
    h.state_mut().look_for_test(0, middle + DVec3::new(-0.7, 0.0, 0.75) * 9000.0, middle);
    h.run_steps(2);
    let click = |h: &mut Harness<MapCraftApp>, p: DVec3, modifiers: Modifiers| {
        let at = h.state().screen_for_test(0, p);
        h.event(Event::ModifiersChanged(modifiers));
        h.hover_at(at);
        h.run_steps(1);
        h.event(Event::PointerButton { pos: at, button: PointerButton::Primary, pressed: true, modifiers });
        h.event(Event::PointerButton { pos: at, button: PointerButton::Primary, pressed: false, modifiers });
        h.run_steps(2);
        h.event(Event::ModifiersChanged(Modifiers::NONE));
    };
    click(&mut h, tops[0].2, Modifiers::SHIFT);
    assert_eq!(h.state_mut().session_for_test().face_selection, [(tops[0].0, tops[0].1)].into());
    click(&mut h, tops[63].2, Modifiers::SHIFT);
    assert_eq!(h.state_mut().session_for_test().face_selection, row, "the last click brings those between");
    assert_eq!(h.state().status_for_test(), "Picked 64 faces in a row");
    click(&mut h, tops[40].2, Modifiers::COMMAND);
    assert_eq!(h.state_mut().session_for_test().face_selection.len(), 63, "Ctrl+click still takes one out");
    click(&mut h, tops[40].2, Modifiers::SHIFT);
    assert_eq!(h.state_mut().session_for_test().face_selection, row, "and Shift+click puts it back");

    let up = tops[32].3;
    h.state_mut().look_for_test(0, middle + up * 700.0 - DVec3::Y * 1500.0, middle);
    h.run_steps(2);
    let (from, to) = (h.state().screen_for_test(0, middle), h.state().screen_for_test(0, middle + up * 250.0));
    drag_with(&mut h, from, to, Modifiers::COMMAND | Modifiers::ALT | Modifiers::SHIFT);
    assert_eq!(h.state().tool_for_test(), "Select");
    let s = h.state_mut().session_for_test();
    assert_eq!((s.selection.len(), s.undo_label()), (64, Some("Stamp")), "the cover is selected and one step");
    assert!(s.selection.iter().all(|id| s.map.get(*id).unwrap().parent == Some(ROOT)), "beside the ramp, which would wipe it on its next edit");
    assert_eq!(s.map.get(ramp), before.get(ramp), "the ramp is as it was");
    let thick = s
        .selection
        .iter()
        .zip(&tops)
        .map(|(id, (.., p, n))| s.map.get(*id).unwrap().kind.brush().unwrap().vertices().unwrap().iter().map(|v| (*v - *p).dot(*n)).fold(0.0, f64::max));
    let thick: Vec<f64> = thick.collect();
    assert!(thick.iter().all(|t| (t - thick[0]).abs() < 1e-6 && (t / s.grid - (t / s.grid).round()).abs() < 1e-6), "all as thick, on the grid: {thick:?}");
    assert!(thick[0] > 200.0);
    h.state_mut().run_command_for_test("edit.undo");
    assert_eq!(h.state_mut().session_for_test().map.len(), before.len());

    click(&mut h, middle, Modifiers::SHIFT);
    h.state_mut().session_for_test().face_selection = row.clone();
    h.state_mut().run_command_for_test("tool.extrude");
    h.run_steps(2);
    assert_eq!(h.state_mut().session_for_test().face_selection, row, "the picks go along to the Extrude tool");
    drag_with(&mut h, from, to, Modifiers::NONE);
    let s = h.state_mut().session_for_test();
    assert_eq!((s.map.len(), s.undo_label(), s.face_selection.len()), (before.len(), Some("Extrude"), 64), "a plain drag makes the ramp itself taller");
    let changed = tops.iter().filter(|t| s.map.get(t.0) != before.get(t.0)).count();
    assert_eq!(changed, 64);
}

/// A ramp keeps the material it was placed with and what is painted on its faces, whatever its settings become.
#[test]
fn a_ramp_keeps_its_material_and_its_paint() {
    use mapcraft_map::{Face, FaceId, Group, NodeId, NodeKind};
    let settings = tempfile::tempdir().unwrap();
    let sample = concat!(env!("CARGO_MANIFEST_DIR"), "/../../sdks/surfsup/samples/surf_mapcraft.mcmap");
    let options = Options { settings_dir: Some(settings.path().to_path_buf()), open: Some(sample.into()), ..Options::default() };
    let mut h = Harness::builder().with_size(egui::Vec2::new(1600.0, 1000.0)).wgpu().build_eframe(|cc| MapCraftApp::new(cc, options));
    h.run_steps(3);
    let app = h.state_mut();
    let file = settings.path().join("ramp.mcmap");
    app.tool_call_for_test("new", &json!({"path": file})).unwrap();
    app.session_for_test().tex.material = "first".into();
    let params = json!({"shape": "Left", "size": 2048, "angle": 90, "smoothness": 16, "ridge": 64, "surf_material": "orange"});
    app.tool_call_for_test("run_plugin", &json!({"plugin": "surfsup", "command": "surf_ramp", "params": params})).unwrap();
    app.session_for_test().tex.material = "second".into();

    fn part(f: &Face) -> &str {
        f.extra.get("part").and_then(|p| p.as_str()).unwrap_or_default()
    }
    // The faces of the parts whose names start with `part`, in order along the ramp.
    let of = |app: &mut MapCraftApp, name: &str| -> Vec<(NodeId, FaceId, String)> {
        let s = app.session_for_test();
        let brushes = s.map.subtree(*s.selection.first().unwrap()).into_iter().filter_map(|id| Some((id, s.map.get(id)?.kind.brush()?)));
        let mut faces: Vec<_> =
            brushes.flat_map(|(id, b)| b.faces.iter().map(move |f| (id, f))).filter(|(_, f)| !part(f).is_empty() && part(f).starts_with(name)).collect();
        let from = |f: &Face| part(f).split(' ').nth(1).and_then(|n| n.parse::<f64>().ok()).unwrap();
        faces.sort_by(|a, b| from(a.1).total_cmp(&from(b.1)));
        faces.into_iter().map(|(id, f)| (id, f.id, f.material.clone())).collect()
    };
    let count = |app: &mut MapCraftApp, name: &str, material: &str| of(app, name).iter().filter(|f| f.2 == material).count();
    let ramp = *app.session_for_test().selection.first().unwrap();
    assert_eq!((count(app, "surf", "orange"), count(app, "back", "first")), (16, 16));

    app.set_params_for_test(ramp, &json!({"size": 2000}));
    assert_eq!((count(app, "back", "first"), count(app, "back", "second")), (16, 0), "an edit keeps the material picked when it was placed");

    let picks: Vec<_> = [of(app, "surf")[8].clone(), of(app, "back")[4].clone(), of(app, "start_end")[0].clone()].into();
    app.session_for_test().face_selection = picks.iter().map(|p| (p.0, p.1)).collect();
    app.run_command_for_test("tools.apply_material");
    let painted = |app: &mut MapCraftApp| ["surf", "back", "start_end", ""].map(|name| count(app, name, "second"));
    assert_eq!(painted(app), [1, 1, 1, 3]);
    let names = |app: &mut MapCraftApp| -> std::collections::BTreeSet<String> {
        let s = app.session_for_test();
        let faces = s.map.subtree(ramp).into_iter().filter_map(|id| s.map.get(id)?.kind.brush()).flat_map(|b| &b.faces);
        faces.filter(|f| f.material == "second").map(|f| part(f).split(' ').next().unwrap().to_string()).collect()
    };
    let parts = names(app);
    for (params, kept, why) in [
        (json!({"width": 512, "height": 600}), [1, 1, 1], "another cross-section"),
        (json!({"smoothness": 32}), [2, 2, 1], "twice the segments"),
        (json!({"smoothness": 16}), [1, 1, 1], "and back"),
        (json!({"bank": 10, "drop": 400}), [2, 2, 1], "a twist, which makes two faces of one"),
        (json!({"bank": 0, "drop": 0}), [1, 1, 1], "and none"),
        (json!({"clip": "Cut away", "clip_shape": "-300 200, -200 200, -200 300, -300 300"}), [3, 3, 4], "a clip, which cuts them up"),
        (json!({"clip": "None", "cap": "Round"}), [1, 1, 0], "a cap, which covers the end"),
    ] {
        app.session_for_test().end_coalesce();
        app.set_params_for_test(ramp, &params);
        assert_eq!(painted(app), [kept[0], kept[1], kept[2], kept.iter().sum()], "{why}");
        assert_eq!(app.status_for_test().contains("no place in the new shape"), kept[2] == 0, "{why}: {}", app.status_for_test());
        assert!(names(app).is_subset(&parts), "{why}: on the same parts");
    }
    app.set_params_for_test(ramp, &json!({"cap": "None"}));
    assert_eq!(painted(app), [1, 1, 1, 3], "the run goes on, so taking the cap off brings the end's paint back");
    app.set_params_for_test(ramp, &json!({"back_material": "third", "ridge": 64}));
    assert_eq!((count(app, "back", "second"), count(app, "back", "third")), (1, 15), "the settings still paint the rest");

    // The same ramp as an older MapCraft saved it: no texture, no part names, no marks.
    app.save_to_for_test(&file).unwrap();
    let mut old: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    fn strip(v: &mut serde_json::Value) {
        match v {
            serde_json::Value::Object(o) => {
                o.remove("extra");
                if o.contains_key("command") {
                    o.remove("texture");
                }
                o.values_mut().for_each(strip);
            }
            serde_json::Value::Array(a) => a.iter_mut().for_each(strip),
            _ => {}
        }
    }
    strip(&mut old);
    let older = settings.path().join("older.mcmap");
    std::fs::write(&older, old.to_string()).unwrap();
    app.tool_call_for_test("open", &json!({"path": older})).unwrap();
    let s = app.session_for_test();
    s.tex.material = "fourth".into();
    s.selection = [ramp].into();
    let unmarked = s.map.get(ramp).unwrap().kind.clone();
    assert!(matches!(&unmarked, NodeKind::Group(Group { generator: Some(g), .. }) if g.texture.is_none()));
    app.set_params_for_test(ramp, &json!({"smoothness": 32, "size": 1900}));
    assert_eq!(
        (count(app, "back", "second"), count(app, "back", "third"), count(app, "surf", "second")),
        (2, 30, 2),
        "its paint is told by what the settings would give"
    );
    assert_eq!((count(app, "bottom", "first"), count(app, "", "fourth")), (32, 0), "and its own material by the faces no setting names");

    app.run_command_for_test("tools.reset_painted_faces");
    assert_eq!((count(app, "", "second"), count(app, "back", "third"), count(app, "surf", "orange")), (0, 32, 32), "all of it goes back to the settings");
    app.run_command_for_test("edit.undo");
    assert_eq!(count(app, "", "second"), 5);
}

/// A material applied to a whole ramp goes on its surf faces and leaves what its other parts were given.
#[test]
fn a_material_on_a_ramp_keeps_its_other_parts() {
    use mapcraft_geom::{Aabb, DVec3};
    use mapcraft_map::{Brush, FaceId, Group, NodeId, NodeKind, TexDefaults};
    let settings = tempfile::tempdir().unwrap();
    let sample = concat!(env!("CARGO_MANIFEST_DIR"), "/../../sdks/surfsup/samples/surf_mapcraft.mcmap");
    let options = Options { settings_dir: Some(settings.path().to_path_buf()), open: Some(sample.into()), ..Options::default() };
    let mut h = Harness::builder().with_size(egui::Vec2::new(1600.0, 1000.0)).wgpu().build_eframe(|cc| MapCraftApp::new(cc, options));
    h.run_steps(3);
    let app = h.state_mut();

    // The sample's ramps are from an older plugin, which listed the faces in another order.
    let s = app.session_for_test();
    let older = s.map.nodes().find(|(_, n)| n.kind.label() == "Ramp 3").unwrap().0;
    let sides = |s: &mapcraft_engine::Session| {
        let faces = s.map.subtree(older).into_iter().filter_map(|id| s.map.get(id)?.kind.brush()).flat_map(|b| b.faces.clone());
        let up = |f: &mapcraft_map::Face| f.plane().unwrap().normal.z;
        faces.fold([0, 0], |[surf, bottom], f| {
            [surf + usize::from(up(&f) > 0.1 && f.material == "blue"), bottom + usize::from(up(&f) < -0.9 && f.material.ends_with("grate"))]
        })
    };
    s.selection = [older].into();
    s.tex.material = "blue".into();
    app.run_command_for_test("tools.apply_material");
    let s = app.session_for_test();
    assert_eq!((sides(s), mapcraft_engine::painted_faces(&s.map, older).len()), ([32, 16], 0));

    app.tool_call_for_test("new", &json!({"path": settings.path().join("ramp.mcmap"), "discard": true})).unwrap();
    app.session_for_test().tex.material = "first".into();
    let params = json!({"shape": "Left", "size": 2048, "angle": 90, "smoothness": 16, "back_material": "back", "trim_top": 16, "trim_material": "trim"});
    app.tool_call_for_test("run_plugin", &json!({"plugin": "surfsup", "command": "surf_ramp", "params": params})).unwrap();
    let ramp = *app.session_for_test().selection.first().unwrap();
    let of = |app: &mut MapCraftApp, name: &str| -> Vec<(NodeId, FaceId, String)> {
        let s = app.session_for_test();
        let brushes = s.map.subtree(ramp).into_iter().filter_map(|id| Some((id, s.map.get(id)?.kind.brush()?)));
        let named = brushes
            .flat_map(|(id, b)| b.faces.iter().map(move |f| (id, f)))
            .filter(|(_, f)| f.extra.get("part").is_some_and(|p| p.as_str().unwrap().starts_with(name)));
        named.map(|(id, f)| (id, f.id, f.material.clone())).collect()
    };
    let look = |app: &mut MapCraftApp| {
        ["surf", "back", "bottom", "trim"]
            .map(|part| of(app, part).into_iter().map(|f| f.2).collect::<std::collections::BTreeSet<_>>().into_iter().collect::<Vec<_>>().join(" "))
    };
    let apply = |app: &mut MapCraftApp, material: &str| {
        app.session_for_test().tex.material = material.into();
        app.run_command_for_test("tools.apply_material");
    };
    assert_eq!(look(app), ["first", "back", "first", "trim"]);

    apply(app, "orange");
    assert_eq!(look(app), ["orange", "back", "first", "trim"]);
    assert!(app.status_for_test().starts_with("Surf material of Surf Ramp changed"), "{}", app.status_for_test());
    let s = app.session_for_test();
    assert!(mapcraft_engine::painted_faces(&s.map, ramp).is_empty(), "nothing counts as painted by hand");
    assert!(matches!(&s.map.get(ramp).unwrap().kind, NodeKind::Group(Group { generator: Some(g), .. }) if g.params["surf_material"] == "orange"));
    app.set_params_for_test(ramp, &json!({"size": 2000}));
    assert_eq!(look(app), ["orange", "back", "first", "trim"], "an edit keeps it");
    let next = app.start_params_for_test("surfsup", "surf_ramp").unwrap();
    assert_eq!((&next["surf_material"], &next["size"]), (&json!(""), &json!(2000)), "and the next ramp takes the material picked for it");

    let picks = |app: &mut MapCraftApp, faces: &[(NodeId, FaceId, String)]| {
        app.session_for_test().face_selection = faces.iter().map(|f| (f.0, f.1)).collect();
        apply(app, "arrow");
        app.session_for_test().face_selection.clear();
    };
    let surf = of(app, "surf");
    let back = of(app, "back");
    picks(app, &[surf[3].clone(), back[5].clone()]);
    apply(app, "blue");
    assert_eq!(look(app), ["arrow blue", "arrow back", "first", "trim"], "faces painted by hand stay");
    picks(app, &surf);
    apply(app, "green");
    assert_eq!(look(app), ["green", "arrow back", "first", "trim"], "but a click always shows");

    let block = Brush::cuboid(Aabb::new(DVec3::splat(4000.0), DVec3::splat(4064.0)), &TexDefaults { material: "first".into(), scale: 1.0 });
    let s = app.session_for_test();
    let mut e = s.map.edit();
    let block = e.insert(mapcraft_map::ROOT, NodeKind::Brush(block)).unwrap();
    let c = e.finish();
    s.apply("Block", c);
    s.selection = [ramp, block].into();
    apply(app, "red");
    let all = |app: &mut MapCraftApp, m: &str| app.session_for_test().map.get(block).unwrap().kind.brush().unwrap().faces.iter().all(|f| f.material == m);
    assert_eq!((look(app)[0].as_str(), all(app, "red")), ("red", true), "a block beside it changes on every side");
    app.run_command_for_test("edit.undo");
    assert_eq!((look(app)[0].as_str(), all(app, "first")), ("green", true), "as one step");

    let piece = of(app, "surf")[8].0;
    app.session_for_test().selection = [piece].into();
    apply(app, "red");
    assert_eq!(look(app), ["green red", "arrow back", "first", "trim"], "one piece of it changes on its surf face");
    app.run_command_for_test("edit.undo");

    app.session_for_test().selection = [ramp].into();
    app.run_command_for_test("tools.clear_material");
    assert_eq!(look(app), ["first", "arrow back", "first", "trim"], "the eraser empties the one setting");
}

#[test]
fn alt_click_transfers_from_the_picked_face() {
    use mapcraft_geom::{Aabb, DVec3};
    use mapcraft_map::{Face, NodeId};
    fn faces(h: &mut Harness<MapCraftApp>, id: NodeId) -> Vec<Face> {
        h.state_mut().session_for_test().map.get(id).unwrap().kind.brush().unwrap().faces.clone()
    }
    fn top(h: &mut Harness<MapCraftApp>, id: NodeId) -> Face {
        faces(h, id).into_iter().find(|f| f.plane().unwrap().normal.z > 0.9).unwrap()
    }
    let settings = tempfile::tempdir().unwrap();
    let options = Options { settings_dir: Some(settings.path().to_path_buf()), ..Options::default() };
    let mut h = Harness::builder().with_size(egui::Vec2::new(1600.0, 1000.0)).with_step_dt(1.0 / 60.0).wgpu().build_eframe(|cc| MapCraftApp::new(cc, options));
    h.run_steps(3);
    let s = h.state_mut().session_for_test();
    let a = s.create_brush(Aabb::new(DVec3::ZERO, DVec3::splat(64.0))).unwrap();
    let b = s.create_brush(Aabb::new(DVec3::new(128.0, 0.0, 0.0), DVec3::new(192.0, 64.0, 64.0))).unwrap();
    s.selection.clear();
    h.run_steps(2);
    let source = top(&mut h, a).id;
    let s = h.state_mut().session_for_test();
    s.face_selection = std::collections::BTreeSet::from([(a, source)]);
    s.edit_faces("Look", None, |f| {
        f.material = "ramps/orange".into();
        f.rotate_texture(30.0);
    })
    .unwrap();
    s.face_selection.clear();
    h.run_steps(2);
    let click = |h: &mut Harness<MapCraftApp>, at: Pos2, modifiers: Modifiers, times: usize| {
        h.event(Event::ModifiersChanged(modifiers));
        h.hover_at(at);
        h.run_steps(1);
        for _ in 0..times {
            h.event(Event::PointerButton { pos: at, button: PointerButton::Primary, pressed: true, modifiers });
            h.event(Event::PointerButton { pos: at, button: PointerButton::Primary, pressed: false, modifiers });
            h.run_steps(1);
        }
        h.run_steps(2);
        h.event(Event::ModifiersChanged(Modifiers::NONE));
    };
    let (on_a, on_b) = (h.state().screen_for_test(0, DVec3::new(32.0, 32.0, 64.0)), h.state().screen_for_test(0, DVec3::new(160.0, 32.0, 64.0)));
    click(&mut h, on_a, Modifiers::SHIFT, 1);
    let side = |h: &mut Harness<MapCraftApp>| faces(h, b).into_iter().find(|f| f.plane().unwrap().normal.x > 0.9).unwrap();
    let before = side(&mut h);
    click(&mut h, on_b, Modifiers::ALT | Modifiers::COMMAND, 2);
    assert!(faces(&mut h, b).iter().all(|f| f.material == "ramps/orange"), "Ctrl+Alt+double-click gives every face of the brush the material");
    assert_eq!(side(&mut h).u, before.u, "and only the material");
    h.state_mut().run_command_for_test("edit.undo");
    h.run_steps(2);
    assert!(faces(&mut h, b).iter().all(|f| f.material != "ramps/orange"), "one undo takes back the whole double click");

    click(&mut h, on_b, Modifiers::ALT, 1);
    let (src, got) = (top(&mut h, a), top(&mut h, b));
    assert_eq!((got.material.as_str(), got.u, got.v), ("ramps/orange", src.u, src.v), "Alt+click gives the clicked face the picked face's look");
    assert_eq!(h.state().status_for_test(), "Transfer material and alignment (projected)");
    assert_eq!(h.state_mut().session_for_test().face_selection.len(), 1, "the source stays picked");

    h.state_mut().session_for_test().face_selection.clear();
    h.run_steps(2);
    click(&mut h, on_b, Modifiers::ALT, 1);
    assert!(h.state().status_for_test().starts_with("Picked"), "with no face picked, Alt+click picks the material");
}

#[test]
fn leak_trails_fly_the_camera_along_them() {
    use mapcraft_geom::DVec3;
    let (mut h, settings) = editor();
    let lin = settings.path().join("leak.lin");
    std::fs::write(&lin, "0 0 0\n100 0 0\n100 100 0\n").unwrap();
    h.state_mut().load_pointfile_for_test(&lin);
    h.state_mut().run_command_for_test("run.point_next");
    h.state_mut().run_command_for_test("run.point_next");
    let (position, yaw, pitch) = h.state().camera_for_test(0);
    assert_eq!(position, DVec3::new(100.0, 0.0, 0.0), "the second point");
    assert!((yaw - 90.0).abs() < 1e-9 && pitch.abs() < 1e-9, "looking along the trail");
    h.state_mut().run_command_for_test("run.point_prev");
    assert_eq!(h.state().camera_for_test(0).0, DVec3::ZERO);
    h.run_steps(2);
}

#[test]
fn alt_right_drag_orbits_the_point_under_the_pointer() {
    use mapcraft_geom::{Aabb, DVec3};
    let (mut h, _settings) = editor();
    h.state_mut().session_for_test().create_brush(Aabb::new(DVec3::splat(-64.0), DVec3::splat(64.0))).unwrap();
    h.run_steps(2);
    let at = h.state().screen_for_test(0, DVec3::ZERO);
    let (before, yaw, _) = h.state().camera_for_test(0);
    let toward = (DVec3::ZERO - before).normalize();
    let pivot = before + toward * Aabb::new(DVec3::splat(-64.0), DVec3::splat(64.0)).ray_hit(before, toward).unwrap();
    h.event(Event::ModifiersChanged(Modifiers::ALT));
    h.hover_at(at);
    h.run_steps(1);
    h.event(Event::PointerButton { pos: at, button: PointerButton::Secondary, pressed: true, modifiers: Modifiers::ALT });
    for k in 1..=8 {
        h.hover_at(at + egui::vec2(k as f32 * 10.0, 0.0));
        h.run_steps(1);
    }
    h.event(Event::PointerButton { pos: at + egui::vec2(80.0, 0.0), button: PointerButton::Secondary, pressed: false, modifiers: Modifiers::ALT });
    h.run_steps(1);
    h.event(Event::ModifiersChanged(Modifiers::NONE));
    let (after, turned, _) = h.state().camera_for_test(0);
    assert!((turned - yaw).abs() > 5.0, "the camera turns");
    assert!(after.distance(before) > 64.0, "and swings around the brush instead of turning in place");
    assert!((after.distance(pivot) - before.distance(pivot)).abs() < 1e-6, "keeping its distance");
    assert!(h.state().screen_for_test(0, pivot).distance(at) < 2.0, "with the pivot still under the pointer");
}

#[test]
fn middle_drag_turns_a_view_that_looks_down_an_axis_and_pans_any_other() {
    use mapcraft_geom::DVec3;
    let (mut h, _settings) = editor();
    let drag = |h: &mut Harness<MapCraftApp>| {
        let at = h.state().screen_for_test(0, DVec3::ZERO);
        h.hover_at(at);
        h.run_steps(1);
        h.event(Event::PointerButton { pos: at, button: PointerButton::Middle, pressed: true, modifiers: Modifiers::NONE });
        for k in 1..=8 {
            h.hover_at(at + egui::vec2(k as f32 * 10.0, k as f32 * -5.0));
            h.run_steps(1);
        }
        h.event(Event::PointerButton { pos: at + egui::vec2(80.0, -40.0), button: PointerButton::Middle, pressed: false, modifiers: Modifiers::NONE });
        h.run_steps(1);
    };
    for eye in [DVec3::new(512.0, 0.0, 0.0), DVec3::new(0.0, -512.0, 0.0), DVec3::new(0.0, -0.8, 512.0)] {
        h.state_mut().look_for_test(0, eye, DVec3::ZERO);
        h.run_steps(1);
        let (_, yaw, pitch) = h.state().camera_for_test(0);
        drag(&mut h);
        let (_, turned, tilted) = h.state().camera_for_test(0);
        assert!((turned - yaw).abs() > 5.0 && (tilted - pitch).abs() > 1.0, "from {eye} the whole drag turns the view");
        let before = h.state().camera_for_test(0);
        drag(&mut h);
        let after = h.state().camera_for_test(0);
        assert_eq!((before.1, before.2), (after.1, after.2), "the next drag pans again");
        assert!(before.0.distance(after.0) > 32.0);
    }
}

#[test]
fn looking_around_locks_the_mouse_and_goes_on_without_the_pointer() {
    use egui::{CursorGrab, ViewportCommand};
    use mapcraft_geom::DVec3;
    let (mut h, _settings) = editor();
    let grabs = |h: &Harness<MapCraftApp>| -> Vec<CursorGrab> {
        let commands = h.output().viewport_output.values().flat_map(|v| &v.commands);
        commands.filter_map(|c| if let ViewportCommand::CursorGrab(g) = c { Some(*g) } else { None }).collect()
    };
    // The harness gives each queued event a frame of its own, and a mouse move is two events in one.
    let frame = |h: &mut Harness<MapCraftApp>, events: &[Event]| {
        h.input_mut().events.extend_from_slice(events);
        h.step();
    };
    let button = |pos, pressed| Event::PointerButton { pos, button: PointerButton::Secondary, pressed, modifiers: Modifiers::NONE };
    let raw = |x| Event::MouseMoved(egui::vec2(x, 0.0));
    let at = h.state().screen_for_test(0, DVec3::ZERO);
    frame(&mut h, &[Event::PointerMoved(at)]);
    // This desktop moves the pointer 2 points for each unit of the mouse.
    for k in 1..=60 {
        frame(&mut h, &[Event::PointerMoved(at + egui::vec2((k % 2) as f32 * 4.0, 0.0)), raw(2.0)]);
        assert_eq!(grabs(&h), []);
    }
    frame(&mut h, &[button(at, true)]);
    frame(&mut h, &[Event::PointerMoved(at + egui::vec2(20.0, 0.0)), raw(10.0)]);
    assert_eq!(grabs(&h), [CursorGrab::Locked]);
    let yaw = |h: &Harness<MapCraftApp>| h.state().camera_for_test(0).1;
    let before = yaw(&h);
    for _ in 0..10 {
        frame(&mut h, &[raw(10.0)]);
        assert_eq!(grabs(&h), []);
        assert_eq!(h.output().platform_output.cursor_icon, egui::CursorIcon::None);
    }
    assert!((before - yaw(&h) - 50.0).abs() < 2.0, "it turns as far as the pointer would: {}", before - yaw(&h));
    frame(&mut h, &[button(at + egui::vec2(20.0, 0.0), false)]);
    assert_eq!(grabs(&h), [CursorGrab::None]);
    assert_ne!(h.output().platform_output.cursor_icon, egui::CursorIcon::None);
}

#[test]
fn f3_searches_and_runs_commands() {
    use mapcraft_geom::{Aabb, DVec3};
    let (mut h, _settings) = editor();
    h.state_mut().session_for_test().create_brush(Aabb::new(DVec3::ZERO, DVec3::splat(64.0))).unwrap();
    h.state_mut().session_for_test().selection.clear();
    h.run_steps(2);
    h.key_press(egui::Key::F3);
    h.run_steps(2);
    h.event(Event::Text("select all".into()));
    h.run_steps(2);
    h.key_press(egui::Key::Enter);
    h.run_steps(2);
    assert_eq!(h.state_mut().session_for_test().selection.len(), 1, "Enter runs the best match");
}

/// Connects to the editor's control channel the way `mapcraft-cli mcp` does, sending `token` or the real one.
fn connect(settings: &std::path::Path, token: Option<&str>) -> (std::io::BufReader<std::net::TcpStream>, std::net::TcpStream) {
    use std::io::Write;
    let file: Value = serde_json::from_slice(&std::fs::read(settings.join("data/control.json")).unwrap()).unwrap();
    let stream = std::net::TcpStream::connect(("127.0.0.1", file["port"].as_u64().unwrap() as u16)).unwrap();
    stream.set_read_timeout(Some(std::time::Duration::from_secs(20))).unwrap();
    let mut out = stream.try_clone().unwrap();
    writeln!(out, "{}", json!({"token": token.map_or(file["token"].clone(), |t| json!(t))})).unwrap();
    (std::io::BufReader::new(stream), out)
}

/// Runs `script` on a thread as an agent would while the editor runs frames, and returns what it returns.
fn drive<T: Send + 'static>(
    h: &mut Harness<MapCraftApp>,
    settings: &std::path::Path,
    script: impl FnOnce(&mut dyn FnMut(&str, Value) -> Value) -> T + Send + 'static,
) -> T {
    use std::io::{BufRead, Write};
    let (mut reader, mut out) = connect(settings, None);
    let client = std::thread::spawn(move || {
        let mut ask = |name: &str, args: Value| {
            writeln!(out, "{}", json!({"name": name, "arguments": args})).unwrap();
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            let reply: Value = serde_json::from_str(&line).unwrap();
            let text = reply["content"][0]["text"].as_str().map(|t| serde_json::from_str(t).unwrap_or(json!(t)));
            if reply["isError"] == true { json!({"error": text}) } else { text.unwrap_or(reply) }
        };
        script(&mut ask)
    });
    for _ in 0..2000 {
        if client.is_finished() {
            break;
        }
        h.run_steps(1);
    }
    client.join().unwrap()
}

#[test]
fn agents_drive_the_editor_over_the_control_channel() {
    use std::io::{BufRead, Write};

    use base64::Engine as _;

    let (mut h, settings) = editor();
    let (mut intruder, mut out) = connect(settings.path(), Some("guess"));
    let _ = writeln!(out, "{}", json!({"name": "info"}));
    assert_eq!(intruder.read_line(&mut String::new()).unwrap_or(0), 0, "a wrong token is hung up on");

    let (made, shot, missing) = drive(&mut h, settings.path(), |ask| {
        let made = ask(
            "batch",
            json!({"calls": [
                {"tool": "create_brush", "arguments": {"min": [-256, -256, 0], "max": [256, 256, 192]}},
                {"tool": "hollow", "arguments": {"thickness": 16}},
                {"tool": "create_entity", "arguments": {"classname": "info_player_start", "origin": [0, 0, 32]}},
            ]}),
        );
        (made, ask("screenshot", json!({"width": 640, "height": 480})), ask("select", json!({"ids": [999]})))
    });
    assert!(made.get("error").is_none(), "{made}");
    assert_eq!(h.state().node_count_for_test(), 9, "a hollowed room in its group and a player start");
    assert!(missing.get("error").is_some());

    let data = shot["content"][0]["data"].as_str().unwrap();
    let png = base64::engine::general_purpose::STANDARD.decode(data).unwrap();
    if let Some(p) = std::env::var_os("MAPCRAFT_SHOT") {
        std::fs::write(p, &png).unwrap();
    }
    let img = image::load_from_memory(&png).unwrap().to_rgba8();
    assert_eq!(img.dimensions(), (640, 480));
    let first = img.get_pixel(0, 0);
    assert!(img.pixels().any(|p| p != first), "the views show something");
}

#[test]
fn agents_build_with_the_maps_sdk() {
    let settings = tempfile::tempdir().unwrap();
    let sample = concat!(env!("CARGO_MANIFEST_DIR"), "/../../sdks/surfsup/samples/surf_mapcraft.mcmap");
    let options = Options { settings_dir: Some(settings.path().to_path_buf()), open: Some(sample.into()), ..Options::default() };
    let mut h = Harness::builder().with_size(egui::Vec2::new(1600.0, 1000.0)).wgpu().build_eframe(|cc| MapCraftApp::new(cc, options));
    h.run_steps(3);
    let new_map = settings.path().join("course.mcmap");
    let path = new_map.to_str().unwrap().to_string();

    let r = drive(&mut h, settings.path(), move |ask| {
        let mut r = serde_json::Map::new();
        r.insert("info".into(), ask("info", json!({})));
        r.insert("zones".into(), ask("entity_classes", json!({"filter": "zone_"})));
        r.insert("start".into(), ask("entity_class", json!({"name": "zone_start"})));
        r.insert("plugins".into(), ask("plugin_commands", json!({})));
        r.insert("new".into(), ask("new", json!({"path": path})));
        r.insert("ramp".into(), ask("run_plugin", json!({"plugin": "surfsup", "command": "surf_ramp", "origin": [0, 0, 0], "yaw": 90})));
        r.insert("bad_param".into(), ask("run_plugin", json!({"plugin": "surfsup", "command": "surf_ramp", "params": {"nope": 1}})));
        let along = json!({"plugin": "surfsup", "command": "surf_ramp_path", "params": {"width": 400, "cap": "Round"}});
        r.insert("no_path".into(), ask("run_plugin", along.clone()));
        r.insert("path".into(), ask("create_path", json!({"points": [[0, 4096, 0], [2048, 4096, -128], [4096, 6144, -256]]})));
        r.insert("along".into(), ask("run_plugin", along));
        r.insert(
            "zone".into(),
            ask(
                "batch",
                json!({"calls": [
                    {"tool": "create_brush", "arguments": {"min": [-128, -128, 0], "max": [128, 128, 128]}},
                    {"tool": "tie_to_entity", "arguments": {"classname": "zone_start"}},
                ]}),
            ),
        );
        r.insert("validate".into(), ask("validate", json!({})));
        r.insert("save".into(), ask("save", json!({})));
        Value::Object(r)
    });
    assert_eq!(r["info"]["sdk"], "surfsup", "{}", r["info"]);
    assert_eq!(r["info"]["sdk_loaded"], true);
    assert!(r["zones"].as_array().unwrap().iter().any(|c| c["name"] == "zone_start" && c["kind"] == "solid"), "{}", r["zones"]);
    assert!(r["start"]["keys"].is_array(), "{}", r["start"]);
    let surfsup = r["plugins"].as_array().unwrap().iter().find(|p| p["plugin"] == "surfsup").unwrap();
    assert!(surfsup["commands"].as_array().unwrap().iter().any(|c| c["command"] == "surf_ramp" && c["generator"] == true));
    assert_eq!(r["new"]["sdk"], "surfsup", "a new map keeps the open map's SDK");
    assert!(r["ramp"].get("error").is_none(), "{}", r["ramp"]);
    assert!(r["bad_param"]["error"].as_str().unwrap().contains("no parameter `nope`"));
    assert!(r["no_path"]["error"].as_str().unwrap().contains("select one path"), "{}", r["no_path"]);
    assert!(r["along"].get("error").is_none(), "{} {}", r["path"], r["along"]);
    assert!(r["zone"].get("error").is_none(), "{}", r["zone"]);
    assert!(r["validate"].is_array(), "{}", r["validate"]);
    let saved = mapcraft_format::load(&new_map).unwrap();
    let zone = saved.map.nodes().find(|(_, n)| n.kind.entity().is_some_and(|e| e.classname == "zone_start")).map(|(_, n)| n.children[0]).unwrap();
    assert!(saved.map.get(zone).unwrap().kind.brush().unwrap().faces.iter().all(|f| f.material.is_empty()), "SurfsUp zones are triggers");
    assert!(saved.map.nodes().any(|(_, n)| matches!(&n.kind, mapcraft_map::NodeKind::Group(g) if g.generator.is_some())));
    assert!(saved.map.nodes().any(|(id, _)| mapcraft_engine::generator_path(&saved.map, id).is_some()), "a ramp keeps its path in the file");
}

fn message(h: &mut Harness<MapCraftApp>, id: mapcraft_map::NodeId) -> Option<String> {
    h.state_mut().session_for_test().map.get(id).unwrap().kind.entity().unwrap().get("message").map(String::from)
}

#[test]
fn inspector_edits_several_entities() {
    use mapcraft_geom::DVec3;
    let (mut h, _settings) = editor();
    let s = h.state_mut().session_for_test();
    let a = s.create_point_entity("info_target", DVec3::ZERO, vec![("message".into(), "a".into())]).unwrap();
    let b = s.create_point_entity("info_target", DVec3::splat(64.0), vec![("message".into(), "b".into())]).unwrap();
    s.selection = std::collections::BTreeSet::from([a, b]);
    h.run_steps(2);
    h.get_by_label("message").focus();
    h.run_steps(1);
    h.get_by_label("message").type_text("c");
    h.run_steps(3);
    assert_eq!((message(&mut h, a).as_deref(), message(&mut h, b).as_deref()), (Some("c"), Some("c")), "typing into a mixed row sets every entity");
    h.state_mut().session_for_test().undo();
    assert_eq!((message(&mut h, a).as_deref(), message(&mut h, b).as_deref()), (Some("a"), Some("b")), "one undo takes the edit back");
}

#[test]
fn separate_inspector_edits_are_separate_undo_steps() {
    use mapcraft_geom::DVec3;
    let (mut h, _settings) = editor();
    let a = h.state_mut().session_for_test().create_point_entity("info_target", DVec3::ZERO, vec![("message".into(), "a".into())]).unwrap();
    h.run_steps(2);
    h.get_by_label("message").focus();
    h.run_steps(1);
    h.get_by_label("message").type_text("b");
    h.run_steps(2);
    let typed = message(&mut h, a);
    assert_ne!(typed.as_deref(), Some("a"));
    h.get_by_label("Remove message").click();
    h.run_steps(2);
    assert_eq!(message(&mut h, a), None);
    h.state_mut().session_for_test().undo();
    assert_eq!(message(&mut h, a), typed, "the first undo brings the key back");
    h.state_mut().session_for_test().undo();
    assert_eq!(message(&mut h, a).as_deref(), Some("a"), "the second undo takes back the typing");
}

#[test]
fn showing_the_inspector_writes_nothing() {
    use mapcraft_geom::{Aabb, DVec3};
    use mapcraft_map::{Connection, NodeKind};
    let (mut h, _settings) = editor();
    h.state_mut().run_command_for_test("file.switch_sdk");
    h.run_steps(2);
    h.get_by_label("Quake").click();
    h.run_steps(3);
    let s = h.state_mut().session_for_test();
    let light = s.create_point_entity("light", DVec3::ZERO, Vec::new()).unwrap();
    let mut e = s.map.get(light).unwrap().kind.entity().unwrap().clone();
    let wire = Connection { output: "OnUser1".into(), target: "x".into(), input: "Toggle".into(), param: String::new(), delay: -1.0, times_to_fire: -1 };
    e.connections.push(wire);
    s.set_kind(light, NodeKind::Entity(e), "Wire", None).unwrap();
    s.selection = std::collections::BTreeSet::from([light]);
    let (kind, label) = (s.map.get(light).unwrap().kind.clone(), s.undo_label().map(String::from));
    h.run_steps(3);
    let s = h.state_mut().session_for_test();
    assert_eq!(s.map.get(light).unwrap().kind, kind, "no spawnflags and the out of range delay stay as they are");
    assert_eq!(s.undo_label().map(String::from), label);

    let b = s.create_brush(Aabb::new(DVec3::ZERO, DVec3::splat(64.0))).unwrap();
    let mut brush = s.map.get(b).unwrap().kind.brush().unwrap().clone();
    for f in &mut brush.faces {
        (f.u.scale, f.v.scale) = (-1.0, -1.0);
    }
    s.set_kind(b, NodeKind::Brush(brush), "Flip", None).unwrap();
    s.selection = std::collections::BTreeSet::from([b]);
    let label = s.undo_label().map(String::from);
    h.run_steps(3);
    let s = h.state_mut().session_for_test();
    assert!(s.map.get(b).unwrap().kind.brush().unwrap().faces.iter().all(|f| f.u.scale == -1.0 && f.v.scale == -1.0));
    assert_eq!(s.undo_label().map(String::from), label);
}

#[test]
fn io_sections_show_only_for_classes_with_io() {
    use mapcraft_geom::DVec3;
    use mapcraft_map::NodeKind;
    let settings = tempfile::tempdir().unwrap();
    let sdk = settings.path().join("data/sdks/io-test");
    std::fs::create_dir_all(&sdk).unwrap();
    std::fs::write(sdk.join("sdk.toml"), "id = \"io-test\"\nname = \"IO Test\"\nfgd = [\"io.fgd\"]\n").unwrap();
    let fgd = "@BaseClass = Targetname [ targetname(target_source) : \"Name\" input Kill(void) : \"\" output OnUser1(void) : \"\" ]\n\
        @PointClass base(Targetname) = logic_relay : \"\" [ first(string) : \"First key\" second(string) : \"Second key\" ]\n\
        @PointClass = info_marker : \"\" []";
    std::fs::write(sdk.join("io.fgd"), fgd).unwrap();
    let options = Options { settings_dir: Some(settings.path().to_path_buf()), ..Options::default() };
    let mut h = Harness::builder().with_size(egui::Vec2::new(1600.0, 1000.0)).wgpu().build_eframe(|cc| MapCraftApp::new(cc, options));
    h.run_steps(3);
    h.state_mut().run_command_for_test("file.switch_sdk");
    h.run_steps(2);
    h.get_by_label("IO Test").click();
    h.run_steps(3);

    let s = h.state_mut().session_for_test();
    let marker = s.create_point_entity("info_marker", DVec3::ZERO, Vec::new()).unwrap();
    s.selection = std::collections::BTreeSet::from([marker]);
    h.run_steps(2);
    assert!(h.query_by_label("Outputs").is_none() && h.query_by_label("Inputs").is_none(), "a class without I/O has no I/O sections");

    let s = h.state_mut().session_for_test();
    let relay = s.create_point_entity("logic_relay", DVec3::splat(64.0), Vec::new()).unwrap();
    s.selection = std::collections::BTreeSet::from([relay]);
    h.run_steps(2);
    assert!(h.query_by_label("Outputs").is_some() && h.query_by_label("Inputs").is_some(), "inherited I/O shows both sections");

    assert!(h.query_by_label("Add output").is_none(), "an entity without outputs has the section folded");
    h.get_by_label("Go to Outputs").click();
    h.run_steps(3);
    assert!(h.query_by_label("Add output").is_some(), "a click on its name unfolds a section");
    h.get_by_label("Fold All").click();
    h.run_steps(3);
    assert!(h.query_by_label("Add output").is_none() && h.query_by_label("First key").is_none(), "every section folds");
    h.get_by_label("Unfold All").click();
    h.run_steps(3);
    assert!(h.query_by_label("Add output").is_some() && h.query_by_label("First key").is_some(), "and unfolds again");

    let s = h.state_mut().session_for_test();
    let mut e = s.map.get(relay).unwrap().kind.entity().unwrap().clone();
    e.set("second", "2");
    s.set_kind(relay, NodeKind::Entity(e), "Set", None).unwrap();
    h.get_by_label("Only Changed").click();
    h.run_steps(3);
    assert!(h.query_by_label("First key").is_none() && h.query_by_label("Second key").is_some(), "only what was changed shows");
    h.get_by_label("Revert Second key").click();
    h.run_steps(3);
    assert!(h.query_by_label("Second key").is_some(), "a row put back to its default stays until the selection changes");
}

fn type_keys(h: &mut Harness<MapCraftApp>, label: &str, keys: &[&str]) {
    h.get_by_label(label).focus();
    h.run_steps(1);
    for k in keys {
        h.get_by_label(label).type_text(k);
        h.run_steps(1);
    }
    h.key_press(egui::Key::Enter);
    h.run_steps(2);
}

#[test]
fn face_fields_apply_what_was_typed() {
    use mapcraft_geom::{Aabb, DVec3};
    let (mut h, _settings) = editor();
    let b = h.state_mut().session_for_test().create_brush(Aabb::new(DVec3::ZERO, DVec3::splat(64.0))).unwrap();
    h.run_steps(2);
    h.state_mut().run_command_for_test("tool.face");
    h.run_steps(2);
    type_keys(&mut h, "Texture scale", &["0", ".", "5"]);
    type_keys(&mut h, "Rotation", &["-", "4", "5"]);
    let faces = h.state_mut().session_for_test().map.get(b).unwrap().kind.brush().unwrap().faces.clone();
    assert!(faces.iter().all(|f| f.u.scale == 0.5 && f.v.scale == 1.0), "a scale below 1 survives its leading 0");
    assert!(faces.iter().all(|f| f.rotation == 315.0), "-45 lands on 315, not on what the first keystroke wrapped to");
}

#[test]
fn add_key_keeps_a_key_that_is_already_set() {
    use mapcraft_geom::DVec3;
    let (mut h, _settings) = editor();
    let a = h.state_mut().session_for_test().create_point_entity("info_target", DVec3::ZERO, vec![("message".into(), "a".into())]).unwrap();
    h.run_steps(2);
    let new_key = |n: &egui_kittest::kittest::AccessKitNode<'_>| n.placeholder() == Some("new key");
    h.get_by(new_key).focus();
    h.run_steps(1);
    h.get_by(new_key).type_text("message");
    h.run_steps(1);
    h.get_by_label("Add key").click();
    h.run_steps(2);
    assert_eq!(message(&mut h, a).as_deref(), Some("a"));
    assert_eq!(h.state().status_for_test(), "message is already set");
}

#[test]
fn brush_rows_show_world_and_keep_flipped_textures() {
    use egui_kittest::kittest::NodeT;
    use mapcraft_geom::{Aabb, DVec3};
    use mapcraft_map::NodeKind;
    let (mut h, _settings) = editor();
    let s = h.state_mut().session_for_test();
    let b = s.create_brush(Aabb::new(DVec3::ZERO, DVec3::splat(64.0))).unwrap();
    let mut brush = s.map.get(b).unwrap().kind.brush().unwrap().clone();
    for f in &mut brush.faces {
        (f.u.scale, f.v.scale) = (-1.0, -1.0);
    }
    s.set_kind(b, NodeKind::Brush(brush), "Flip", None).unwrap();
    s.selection = std::collections::BTreeSet::from([b]);
    h.run_steps(2);
    let world = h.query_all_by_label("World").filter_map(|n| n.accesskit_node().toggled()).collect::<Vec<_>>();
    assert!(world.contains(&egui::accesskit::Toggled::True), "a world brush lights the World segment: {world:?}");
    type_keys(&mut h, "Texture scale", &["2"]);
    let faces = h.state_mut().session_for_test().map.get(b).unwrap().kind.brush().unwrap().faces.clone();
    assert!(faces.iter().all(|f| f.u.scale == -2.0 && f.v.scale == -2.0), "flipped textures stay flipped");
}

#[test]
fn resizing_a_ramp_updates_its_settings() {
    use mapcraft_geom::{Aabb, DVec3};
    use mapcraft_map::{Group, NodeKind};
    let settings = tempfile::tempdir().unwrap();
    let sample = concat!(env!("CARGO_MANIFEST_DIR"), "/../../sdks/surfsup/samples/surf_mapcraft.mcmap");
    let options = Options {
        settings_dir: Some(settings.path().to_path_buf()),
        open: Some(sample.into()),
        sdk_vars: vec![("project".into(), settings.path().display().to_string())],
        ..Options::default()
    };
    let mut h = Harness::builder().with_size(egui::Vec2::new(1600.0, 1000.0)).wgpu().build_eframe(|cc| MapCraftApp::new(cc, options));
    h.run_steps(3);
    let ramp = |h: &mut Harness<MapCraftApp>, id| {
        let s = h.state_mut().session_for_test();
        let NodeKind::Group(Group { generator: Some(g), .. }) = s.map.get(id).unwrap().kind.clone() else { panic!() };
        let b: Aabb = s.map.subtree(id).iter().filter_map(|n| s.map.get(*n)?.kind.brush()?.bounds().ok()).reduce(|a, b| a.union(&b)).unwrap();
        (g, b)
    };
    let s = h.state_mut().session_for_test();
    let straight = |n: &mapcraft_map::Node| matches!(&n.kind, NodeKind::Group(Group { generator: Some(g), .. }) if g.params["shape"] == "Straight");
    let id = s.map.nodes().find(|(_, n)| straight(n)).unwrap().0;
    s.selection = std::collections::BTreeSet::from([id]);
    h.state_mut().run_command_for_test("view.frame_selection");
    h.run_steps(3);
    let (before, b) = ramp(&mut h, id);
    assert_eq!(before.params["size"].as_f64(), Some(b.size().x));

    let edge = DVec3::new(b.max.x, b.center().y, 0.0);
    let (from, to) = (h.state().screen_for_test(1, edge), h.state().screen_for_test(1, edge + DVec3::X * 640.0));
    drag_with(&mut h, from, to, Modifiers::NONE);
    h.run_steps(2);
    let (after, resized) = ramp(&mut h, id);
    assert!(resized.size().x > b.size().x + 256.0, "the drag lengthens the ramp: {resized:?}");
    assert_eq!(after.params["size"].as_f64(), Some(resized.size().x), "Length follows the resize");
    assert_eq!((&after.params["width"], after.stretch), (&before.params["width"], None));
    let next = h.state().start_params_for_test("surfsup", "surf_ramp").unwrap();
    assert_eq!(next["size"], after.params["size"], "the next new ramp starts at the size this one was given");

    h.state_mut().run_command_for_test("edit.undo");
    h.run_steps(2);
    let (undone, back) = ramp(&mut h, id);
    assert_eq!((&undone.params["size"], back), (&before.params["size"], b), "one undo takes back the resize and the new Length");
}

fn wait_for(h: &mut Harness<MapCraftApp>, done: impl Fn(&Harness<MapCraftApp>) -> bool) -> bool {
    for _ in 0..400 {
        h.run_steps(1);
        if done(h) {
            return true;
        }
        std::thread::sleep(std::time::Duration::from_millis(25));
    }
    false
}

#[test]
fn a_fresh_install_offers_sdks_and_opens_the_settings_of_the_one_installed() {
    use mapcraft_sdk_manager as manager;
    let dir = tempfile::tempdir().unwrap();
    let registry = dir.path().join("registry");
    let src = registry.join("demo");
    manager::create(&src, "demo", "Demo Game", false).unwrap();
    image::RgbaImage::from_pixel(46, 21, image::Rgba([40, 140, 220, 255])).save(src.join("logo.png")).unwrap();
    let (_, entry) = manager::package(&src, &registry, None).unwrap();
    assert_eq!(entry.logo, "demo/logo.png");
    let index = registry.join("index.json");
    let reg = manager::Registry { format: manager::FORMAT.into(), version: manager::VERSION, name: "Local".into(), sdks: vec![entry] };
    std::fs::write(&index, serde_json::to_string(&reg).unwrap()).unwrap();

    let settings = dir.path().join("settings");
    let options = Options { settings_dir: Some(settings.clone()), fresh_install: true, ..Options::default() };
    let mut h = Harness::builder().with_size(egui::Vec2::new(1600.0, 1000.0)).wgpu().build_eframe(|cc| MapCraftApp::new(cc, options));
    h.state_mut().set_registries_for_test(vec![index.to_string_lossy().into_owned()]);
    assert!(h.state().sdk_ids_for_test().is_empty(), "the source tree's SDKs are not found");
    assert!(wait_for(&mut h, |h| h.query_by_label("Install…").is_some()), "the window lists the registry's SDKs");
    assert!(h.query_by_label("Add an SDK").is_some() && h.query_by_label("Demo Game").is_some());
    // The window centers itself again once the list fills it.
    h.run_steps(3);

    h.get_by_label("Install…").click();
    h.run_steps(2);
    h.get_by_label("Install").click();
    assert!(wait_for(&mut h, |h| h.state().sdk_settings_open_for_test()), "SDK Settings opens once it is installed");
    assert!(settings.join("data/sdks/demo/sdk.toml").is_file());
    assert_eq!(h.state().sdk_ids_for_test(), ["demo"]);
    assert_eq!(h.state_mut().session_for_test().sdk.as_deref(), Some("demo"), "the untitled map starts on the new SDK");
    h.run_steps(2);
    assert!(h.query_by_label("Add an SDK").is_none(), "the window closes");
    assert!(h.query_by_label("Demo Game SDK Settings").is_some());
}

#[test]
fn layers_rename_in_the_scene_tree_with_f2_and_a_double_click() {
    use std::collections::BTreeSet;
    let settings = tempfile::tempdir().unwrap();
    let options = Options { settings_dir: Some(settings.path().to_path_buf()), ..Options::default() };
    // Frames a 60th of a second apart, so two clicks land within the double-click time.
    let mut h = Harness::builder().with_size(egui::Vec2::new(1600.0, 1000.0)).with_step_dt(1.0 / 60.0).wgpu().build_eframe(|cc| MapCraftApp::new(cc, options));
    h.run_steps(3);
    let layer = h.state_mut().session_for_test().create_layer("Layer 1").unwrap();
    h.state_mut().session_for_test().selection = BTreeSet::from([layer]);
    h.run_steps(3);
    let name = |h: &mut Harness<MapCraftApp>| h.state_mut().session_for_test().map.get(layer).unwrap().kind.label();

    h.key_press(egui::Key::F2);
    h.run_steps(2);
    h.event(Event::Text("Course".into()));
    h.run_steps(2);
    assert_eq!(name(&mut h), "Layer 1", "nothing is renamed while typing");
    h.key_press(egui::Key::Enter);
    h.run_steps(2);
    assert_eq!(name(&mut h), "Course", "F2 selects the old name, and Enter keeps the new one");

    let row = h.get_all_by_label("Course").map(|n| n.rect()).find(|r| r.right() < 320.0 && r.width() > 200.0).unwrap();
    h.hover_at(row.center());
    h.run_steps(1);
    for pressed in [true, false, true, false] {
        h.event(Event::PointerButton { pos: row.center(), button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE });
        h.run_steps(1);
    }
    h.run_steps(2);
    h.event(Event::Text("Hazards".into()));
    h.run_steps(2);
    h.key_press(egui::Key::Enter);
    h.run_steps(2);
    assert_eq!(name(&mut h), "Hazards", "a double click on the name renames too");

    h.key_press(egui::Key::F2);
    h.run_steps(2);
    h.event(Event::Text("Reference".into()));
    h.run_steps(2);
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    assert_eq!(name(&mut h), "Hazards", "Escape keeps the old name");
    assert_eq!(h.state_mut().session_for_test().selection, BTreeSet::from([layer]), "without the editor's Escape, which would deselect");
    h.event(Event::Text("x".into()));
    h.run_steps(2);
    assert_eq!(name(&mut h), "Hazards", "and the field is gone");
}

#[test]
fn paste_lands_under_the_pointer_when_that_option_is_on() {
    use mapcraft_geom::{Aabb, DVec3};
    use std::collections::BTreeSet;
    let (mut h, _settings) = editor();
    let brush = h.state_mut().session_for_test().create_brush(Aabb::new(DVec3::ZERO, DVec3::splat(64.0))).unwrap();
    h.state_mut().session_for_test().selection = BTreeSet::from([brush]);
    h.run_steps(2);
    let text = h.state_mut().session_for_test().copy_selection().unwrap();

    // Pane 1 is the Top view; pane 0 is the 3D view, which aims at the surface under the pointer.
    let spot = h.state().screen_for_test(1, DVec3::new(192.0, 192.0, 0.0));
    h.hover_at(spot);
    h.run_steps(2);
    assert_eq!(h.state().paste_spot_for_test(), Some((1, DVec3::new(192.0, 192.0, 0.0))), "the pointer's point in the Top view is the aim");
    h.event(Event::Paste(text));
    h.run_steps(3);
    let pasted: Vec<_> = h.state_mut().session_for_test().selection.iter().copied().collect();
    assert_eq!(pasted.len(), 1, "the paste is what stays selected");
    let b = h.state_mut().session_for_test().map.get(pasted[0]).unwrap().kind.brush().unwrap().bounds().unwrap();
    assert_eq!(b.center(), DVec3::new(192.0, 192.0, 32.0), "the copy lands where the pointer is, keeping its own depth");
    assert_eq!(b.size(), DVec3::splat(64.0), "and it lands on the grid rather than a fraction off it");
}

#[test]
fn a_click_on_the_world_row_shows_the_world_and_selects_no_brush() {
    use egui_kittest::kittest::NodeT;
    use mapcraft_geom::{Aabb, DVec3};
    use std::collections::BTreeSet;
    fn world_row(h: &Harness<MapCraftApp>) -> (Pos2, bool) {
        let row = h.query_all_by_label("World").find(|n| n.rect().right() < 320.0 && n.rect().width() > 200.0).unwrap();
        (row.rect().center(), row.accesskit_node().toggled() == Some(egui::accesskit::Toggled::True))
    }
    let (mut h, _settings) = editor();
    let brush = h.state_mut().session_for_test().create_brush(Aabb::new(DVec3::ZERO, DVec3::splat(64.0))).unwrap();
    h.state_mut().session_for_test().selection = BTreeSet::from([brush]);
    h.run_steps(2);
    let (at, lit) = world_row(&h);
    assert!(!lit, "with a brush selected the world row is not the one shown");
    click(&mut h, at);
    assert_eq!(h.state_mut().session_for_test().selection, BTreeSet::new(), "the world is shown with nothing selected");
    h.run_steps(2);
    assert!(world_row(&h).1, "and its row is lit, since the inspector shows the world");
}

#[test]
fn move_to_pointer_carries_a_preview_and_sets_the_selection_down_on_a_click() {
    use mapcraft_geom::{Aabb, DVec3};
    use std::collections::BTreeSet;
    fn middle(h: &mut Harness<MapCraftApp>) -> DVec3 {
        let session = h.state_mut().session_for_test();
        let brush = session.selection.iter().next().copied().unwrap();
        session.map.get(brush).unwrap().kind.brush().unwrap().bounds().unwrap().center()
    }
    let (mut h, _settings) = editor();
    let brush = h.state_mut().session_for_test().create_brush(Aabb::new(DVec3::ZERO, DVec3::splat(64.0))).unwrap();
    h.state_mut().session_for_test().selection = BTreeSet::from([brush]);
    h.run_steps(2);

    // Pane 1 is the Top view.
    let spot = h.state().screen_for_test(1, DVec3::new(192.0, 192.0, 0.0));
    h.hover_at(spot);
    h.run_steps(2);
    h.key_press_modifiers(Modifiers::SHIFT, egui::Key::G);
    h.run_steps(2);
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    assert_eq!(middle(&mut h), DVec3::splat(32.0), "the preview moves nothing, and Escape leaves the selection where it was");

    h.key_press_modifiers(Modifiers::SHIFT, egui::Key::G);
    h.run_steps(2);
    click(&mut h, spot);
    assert_eq!(middle(&mut h), DVec3::new(192.0, 192.0, 32.0), "a click sets it down under the pointer, keeping its depth");
    assert_eq!(h.state_mut().session_for_test().selection, BTreeSet::from([brush]), "and that click picks nothing");

    h.key_press_modifiers(Modifiers::SHIFT, egui::Key::G);
    h.run_steps(2);
    h.hover_at(h.state().screen_for_test(1, DVec3::new(-128.0, 64.0, 0.0)));
    h.run_steps(2);
    h.key_press_modifiers(Modifiers::SHIFT, egui::Key::G);
    h.run_steps(2);
    assert_eq!(middle(&mut h), DVec3::new(-128.0, 64.0, 32.0), "the shortcut again sets it down too");
    assert!(h.state_mut().session_for_test().undo() && middle(&mut h) == DVec3::new(192.0, 192.0, 32.0), "each move is one undo step");
}

#[test]
fn duplicating_in_place_keeps_the_grid_position() {
    use mapcraft_geom::{Aabb, DVec3};
    use std::collections::BTreeSet;
    let (mut h, _settings) = editor();
    let brush = h.state_mut().session_for_test().create_brush(Aabb::new(DVec3::new(8.0, 16.0, 24.0), DVec3::new(72.0, 96.0, 64.0))).unwrap();
    h.state_mut().session_for_test().selection = BTreeSet::from([brush]);
    h.run_steps(2);
    h.state_mut().run_command_for_test("edit.duplicate");
    h.run_steps(2);
    let copy = *h.state_mut().session_for_test().selection.iter().next().unwrap();
    let mut box_of = |id| h.state_mut().session_for_test().map.get(id).unwrap().kind.brush().unwrap().bounds().unwrap();
    assert_eq!(box_of(copy), box_of(brush), "Duplicate leaves the copy exactly where the original is");
}

#[test]
fn the_rotate_step_and_the_scale_amounts_work_from_the_tool_strip() {
    use mapcraft_geom::{Aabb, DVec3};
    use std::collections::BTreeSet;
    let (mut h, _settings) = editor();
    let brush = h.state_mut().session_for_test().create_brush(Aabb::new(DVec3::new(0.0, 0.0, 0.0), DVec3::new(128.0, 64.0, 32.0))).unwrap();
    h.state_mut().session_for_test().selection = BTreeSet::from([brush]);
    h.run_steps(2);
    assert_eq!(h.state().rotate_step_for_test(), 15.0, "the step starts at what MapCraft always snapped to");

    let tap = |h: &mut Harness<MapCraftApp>, label: &str| {
        let at = h.get_by_label(label).rect().center();
        click(h, at);
    };
    h.get_by_label("Rotate").click();
    h.run_steps(2);
    tap(&mut h, "5°");
    h.run_steps(2);
    assert_eq!(h.state().rotate_step_for_test(), 5.0, "a step button picks how far a drag turns at a time");
    assert!(h.state().hint_for_test().contains("5 degree steps"), "and the tool says so: {}", h.state().hint_for_test());
    tap(&mut h, "Free");
    h.run_steps(2);
    assert_eq!(h.state().rotate_step_for_test(), 0.0, "and Free leaves the pointer setting the angle");

    h.get_by_label("Scale").click();
    h.run_steps(2);
    h.state_mut().set_scale_factors_for_test(DVec3::new(2.0, 0.5, 1.0));
    h.run_steps(2);
    tap(&mut h, "Apply scale");
    h.run_steps(2);
    let b = h.state_mut().session_for_test().map.get(brush).unwrap().kind.brush().unwrap().bounds().unwrap();
    assert_eq!(b.size(), DVec3::new(256.0, 32.0, 32.0), "the factors stretch each axis by that much");
    assert_eq!(b.center(), DVec3::new(64.0, 32.0, 16.0), "and the middle stays where it was");
    assert_eq!(h.state().status_for_test(), "Scaled to 256 x 32 x 32");
    assert_eq!(h.state().scale_factors_for_test(), DVec3::ONE, "the fields go back to 1, so a second apply does not repeat the last one");
    h.state_mut().run_command_for_test("edit.undo");
    h.run_steps(2);
    let back = h.state_mut().session_for_test().map.get(brush).unwrap().kind.brush().unwrap().bounds().unwrap();
    assert_eq!(back.size(), DVec3::new(128.0, 64.0, 32.0), "one undo step takes the whole scale back");

    let size = |h: &mut Harness<MapCraftApp>| h.state_mut().session_for_test().map.get(brush).unwrap().kind.brush().unwrap().bounds().unwrap().size();
    for _ in 0..2 {
        h.state_mut().set_scale_factors_for_test(DVec3::new(2.0, 1.0, 1.0));
        h.run_steps(2);
        tap(&mut h, "Apply scale");
        h.run_steps(2);
    }
    assert_eq!(size(&mut h).x, 512.0);
    h.state_mut().run_command_for_test("edit.undo");
    h.run_steps(2);
    assert_eq!(size(&mut h).x, 256.0, "each typed scale undoes on its own");

    h.state_mut().set_scale_factors_for_test(DVec3::new(0.001, 1.0, 1.0));
    h.run_steps(2);
    tap(&mut h, "Apply scale");
    h.run_steps(2);
    assert_eq!(size(&mut h).x, 256.0, "a scale thinner than the grid is refused");
}

#[test]
fn a_right_click_on_a_vector_row_copies_its_value_and_pastes_it_on_another() {
    use mapcraft_geom::DVec3;
    use std::collections::BTreeSet;
    fn key(h: &mut Harness<MapCraftApp>, id: mapcraft_map::NodeId, key: &str) -> String {
        let e = h.state_mut().session_for_test().map.get(id).unwrap().kind.entity().unwrap().clone();
        e.properties.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone()).unwrap_or_default()
    }
    // Right clicks `row` on its name or on its first field, then picks `item`.
    fn menu(h: &mut Harness<MapCraftApp>, row: &str, on_label: bool, item: &str) {
        let field = h.get_by_label(row).rect();
        let at = if on_label { field.left_center() + egui::vec2(12.0, -field.height()) } else { field.center() };
        h.hover_at(at);
        h.run_steps(1);
        for pressed in [true, false] {
            h.event(Event::PointerButton { pos: at, button: PointerButton::Secondary, pressed, modifiers: Modifiers::NONE });
        }
        h.run_steps(2);
        h.get_by_label(item).click();
        h.run_steps(2);
    }
    let (mut h, _settings) = editor();
    let s = h.state_mut().session_for_test();
    let a = s.create_point_entity("mystery_thing", DVec3::new(64.0, -32.0, 16.0), vec![("angles".into(), "0 180 0".into())]).unwrap();
    let b = s.create_point_entity("mystery_thing", DVec3::ZERO, vec![("angles".into(), "0 0 0".into())]).unwrap();
    s.selection = BTreeSet::from([a]);
    h.run_steps(2);
    menu(&mut h, "Origin", true, "Copy Value");
    h.state_mut().session_for_test().selection = BTreeSet::from([b]);
    h.run_steps(2);
    menu(&mut h, "Origin", false, "Paste Value");
    assert_eq!(key(&mut h, b, "origin"), "64 -32 16", "the copied origin lands on the other entity");

    h.state_mut().session_for_test().selection = BTreeSet::from([a]);
    h.run_steps(2);
    menu(&mut h, "Angles", false, "Copy Value");
    h.state_mut().session_for_test().selection = BTreeSet::from([b]);
    h.run_steps(2);
    menu(&mut h, "Angles", true, "Paste Value");
    assert_eq!(key(&mut h, b, "angles"), "0 180 0", "an angles key no FGD declares is a vector row too");
    assert_eq!(key(&mut h, a, "origin"), "64 -32 16", "and the entity copied from is left alone");
    assert!(h.state_mut().session_for_test().undo());
    assert_eq!(key(&mut h, b, "angles"), "0 0 0", "undo takes the paste back");
}

#[test]
fn a_status_message_said_twice_shows_again() {
    let (mut h, _settings) = editor();
    let said = "This map has never been saved, so there is nothing to revert to";
    h.state_mut().run_command_for_test("file.revert");
    h.run_steps(2);
    assert_eq!(h.state().status_for_test(), said);
    let first = h.state().status_since_for_test();
    h.state_mut().run_command_for_test("file.revert");
    h.run_steps(2);
    assert_eq!(h.state().status_for_test(), said);
    assert!(h.state().status_since_for_test() > first, "the same message again restarts its time on screen");
}

/// The editor on the SurfsUp sample map, with the materials its SDK lists that the sample leaves unused, in the Materials panel's order.
fn textured_editor() -> (Harness<'static, MapCraftApp>, tempfile::TempDir, Vec<String>) {
    let settings = tempfile::tempdir().unwrap();
    let sample = concat!(env!("CARGO_MANIFEST_DIR"), "/../../sdks/surfsup/samples/surf_mapcraft.mcmap");
    let options = Options { settings_dir: Some(settings.path().to_path_buf()), open: Some(sample.into()), ..Options::default() };
    let mut h = Harness::builder().with_size(egui::Vec2::new(1600.0, 1000.0)).wgpu().build_eframe(|cc| MapCraftApp::new(cc, options));
    assert!(wait_for(&mut h, |h| !h.state().materials_for_test().1), "plugins never finished listing materials");
    let listed = h.state().materials_for_test().0;
    let map = &h.state_mut().session_for_test().map;
    let used: std::collections::BTreeSet<&str> = map.nodes().filter_map(|(_, n)| n.kind.brush()).flat_map(|b| &b.faces).map(|f| f.material.as_str()).collect();
    let free: Vec<String> = listed.iter().filter(|n| !used.contains(n.as_str())).cloned().collect();
    assert!(free.len() > 8, "the sample's SDK lists materials: {listed:?}");
    (h, settings, free)
}

/// The middle of material `name`'s picture tile in a browser in the window's left or right half.
fn tile(h: &Harness<MapCraftApp>, name: &str, right: bool) -> Option<Pos2> {
    h.query_all_by_label(name).map(|n| n.rect()).find(|r| r.width() > 48.0 && r.height() > 48.0 && (r.center().x > 800.0) == right).map(|r| r.center())
}

/// The inspector's material slot that reads `label`.
fn slot(h: &Harness<MapCraftApp>, label: &str) -> Option<egui::Rect> {
    h.query_all_by_role_and_label(egui::accesskit::Role::Button, label).map(|n| n.rect()).find(|r| r.left() > 1300.0)
}

/// A 64 unit cube at `min` with `material` on every face, whatever the SDK gives new brushes.
fn cube(h: &mut Harness<MapCraftApp>, min: f64, material: &str) -> mapcraft_map::NodeId {
    use mapcraft_geom::{Aabb, DVec3};
    let s = h.state_mut().session_for_test();
    let id = s.create_brush(Aabb::new(DVec3::splat(min), DVec3::splat(min + 64.0))).unwrap();
    let mut brush = s.map.get(id).unwrap().kind.brush().unwrap().clone();
    brush.faces.iter_mut().for_each(|f| f.material = material.to_string());
    s.set_kind(id, mapcraft_map::NodeKind::Brush(brush), "Paint", None).unwrap();
    id
}

fn materials_of(h: &mut Harness<MapCraftApp>, id: mapcraft_map::NodeId) -> Vec<String> {
    h.state_mut().session_for_test().map.get(id).unwrap().kind.brush().unwrap().faces.iter().map(|f| f.material.clone()).collect()
}

#[test]
fn the_replace_materials_window_picks_both_materials_from_its_browsers() {
    use egui::accesskit::Role;
    use egui_kittest::kittest::NodeT;
    let (mut h, _settings, names) = textured_editor();
    let (old, new) = (names[0].clone(), names[1].clone());
    let trim = format!("{old}_trim");
    let (near, far, trimmed) = (cube(&mut h, 0.0, &old), cube(&mut h, 128.0, &old), cube(&mut h, 256.0, &trim));
    let s = h.state_mut().session_for_test();
    s.selection.clear();
    s.tex.material.clear();
    h.run_steps(2);
    h.state_mut().run_command_for_test("tools.replace_materials");
    h.run_steps(3);
    let waiting = |h: &Harness<MapCraftApp>| h.get_by_role_and_label(Role::Button, "Replace").accesskit_node().is_disabled();
    let replace = |h: &mut Harness<MapCraftApp>| {
        h.get_by_role_and_label(Role::Button, "Replace").click();
        h.run_steps(2);
    };
    let all = |h: &mut Harness<MapCraftApp>, id, name: &str| materials_of(h, id).iter().all(|m| m == name);
    assert!(waiting(&h), "nothing is picked yet");
    // Left of 300 lies the Materials panel, which shows the same tiles.
    let find = |h: &Harness<MapCraftApp>, name: &str| {
        h.query_all_by_label(name).map(|n| n.rect()).find(|r| r.left() > 300.0 && r.right() < 800.0 && r.width() > 48.0 && r.height() > 48.0)
    };
    assert!(find(&h, &new).is_none(), "Find lists only what the map uses");

    let at = find(&h, &old).expect("Find shows the material the brushes use").center();
    click(&mut h, at);
    assert!(waiting(&h), "Replace waits for the material to put in its place");
    let at = tile(&h, &new, true).expect("Replace with shows every material");
    click(&mut h, at);
    replace(&mut h);
    assert!(h.state().status_for_test().starts_with("Replaced the material on "), "{}", h.state().status_for_test());
    assert!(all(&mut h, near, &new) && all(&mut h, far, &new), "the whole map takes the new material");
    assert!(all(&mut h, trimmed, &trim), "a longer name that holds the old one keeps it");
    h.state_mut().run_command_for_test("edit.undo");
    h.run_steps(2);
    assert!(all(&mut h, far, &old), "one undo takes the replacement back");

    h.state_mut().session_for_test().selection = std::collections::BTreeSet::from([near]);
    h.run_steps(2);
    h.get_by_role_and_label(Role::RadioButton, "Selection").click();
    h.run_steps(2);
    replace(&mut h);
    assert!(all(&mut h, near, &new), "the selection takes it");
    assert!(all(&mut h, far, &old), "and the rest of the map keeps its own");
    h.state_mut().run_command_for_test("edit.undo");

    h.get_by_role_and_label(Role::RadioButton, "Whole map").click();
    h.get_by_label("Replace text inside names").click();
    h.run_steps(2);
    replace(&mut h);
    assert!(all(&mut h, near, &new) && all(&mut h, trimmed, &format!("{new}_trim")), "text inside names is replaced too: {:?}", materials_of(&mut h, trimmed));
}

#[test]
fn a_dragged_material_drops_on_slots() {
    let (mut h, _settings, names) = textured_editor();
    let (old, new) = (names[0].clone(), names[1].clone());
    let id = cube(&mut h, 0.0, &old);
    let s = h.state_mut().session_for_test();
    s.tex.material = old.clone();
    s.selection = std::collections::BTreeSet::from([id]);
    h.state_mut().run_command_for_test("panel.materials");
    h.run_steps(3);
    let from = tile(&h, &new, false).expect("the Materials panel shows the material");
    let to = slot(&h, "Material").expect("the Brushes section has a material slot").center();
    drag(&mut h, from, to);
    assert!(materials_of(&mut h, id).iter().all(|m| *m == new), "the Brushes slot takes the material dropped on it");
    assert_eq!(h.state_mut().session_for_test().tex.material, old, "dragging a material does not pick it");
    h.state_mut().run_command_for_test("edit.undo");
    h.run_steps(2);
    assert!(materials_of(&mut h, id).iter().all(|m| *m == old), "and one undo takes it back");

    drag(&mut h, from, egui::pos2(to.x, 900.0));
    assert!(materials_of(&mut h, id).iter().all(|m| *m == old), "a material let go off every slot changes nothing");

    let chip = h.query_all_by_label(&old).map(|n| n.rect()).find(|r| r.top() < 60.0).expect("the top bar names the current material").center();
    drag(&mut h, from, chip);
    assert_eq!(h.state_mut().session_for_test().tex.material, new, "the top bar's slot takes it as the current material");

    h.state_mut().run_command_for_test("tool.face");
    let s = h.state_mut().session_for_test();
    let face = s.map.get(id).unwrap().kind.brush().unwrap().faces[0].id;
    s.face_selection = std::collections::BTreeSet::from([(id, face)]);
    h.run_steps(3);
    let to = slot(&h, "Material").expect("the Face tool has a material slot").center();
    drag(&mut h, from, to);
    let now = materials_of(&mut h, id);
    assert_eq!(now.iter().filter(|m| **m == new).count(), 1, "the Face tool's slot gives it to the picked face alone: {now:?}");
}

#[test]
fn a_slot_holding_several_materials_unfolds_into_a_slot_for_each() {
    use mapcraft_map::NodeKind;
    let (mut h, _settings, names) = textured_editor();
    let (first, second, new, last) = (names[0].clone(), names[1].clone(), names[2].clone(), names[names.len() - 1].clone());
    let id = cube(&mut h, 0.0, &first);
    let s = h.state_mut().session_for_test();
    let mut brush = s.map.get(id).unwrap().kind.brush().unwrap().clone();
    brush.faces[0].material = second.clone();
    brush.faces[1].material = last.clone();
    s.set_kind(id, NodeKind::Brush(brush), "Paint", None).unwrap();
    s.selection = std::collections::BTreeSet::from([id]);
    h.state_mut().run_command_for_test("panel.materials");
    h.run_steps(3);
    assert!(slot(&h, &second).is_none(), "the materials stay folded away at first");
    let row = slot(&h, "Material").expect("the Brushes section has a material slot").center();
    click(&mut h, row);
    assert!(h.query_by_label("4 faces").is_some() && h.query_all_by_label("1 face").count() == 2, "each material shows how many faces it is on");
    assert!([&first, &second, &last].into_iter().all(|m| slot(&h, m).is_some()), "and has a slot of its own");

    let from = tile(&h, &new, false).expect("the Materials panel shows the material");
    let to = slot(&h, &second).unwrap().center();
    drag(&mut h, from, to);
    let now = materials_of(&mut h, id);
    assert_eq!(now[0], new, "a material dropped on one of them replaces that one");
    assert!(now[1] == last && now[2..].iter().all(|m| *m == first), "and leaves the others: {now:?}");

    let to = slot(&h, &last).unwrap().center();
    click(&mut h, to);
    h.run_steps(2);
    assert_eq!(h.state_mut().session_for_test().tex.material, last, "a click on a slot makes its material the current one");
    assert!(tile(&h, &last, false).is_some_and(|at| at.y < 1000.0), "and the Materials panel scrolls to it");

    click(&mut h, row);
    assert!(slot(&h, &last).is_none(), "another click on the row folds them away");
}

#[test]
fn focus_selection_frames_the_view_under_the_pointer() {
    use mapcraft_geom::{Aabb, DVec3};
    let (mut h, _settings) = editor();
    h.state_mut().session_for_test().create_brush(Aabb::new(DVec3::splat(2048.0), DVec3::splat(2080.0))).unwrap();
    h.run_steps(2);
    let (eye, zooms) = (h.state().camera_for_test(0), h.state().zooms_for_test());
    h.hover_at(h.state().screen_for_test(2, DVec3::ZERO));
    h.run_steps(2);
    h.key_press(egui::Key::F);
    h.run_steps(2);
    let after = h.state().zooms_for_test();
    assert_eq!(h.state().camera_for_test(0), eye, "the 3D view stays where it was");
    assert_ne!(after[2], zooms[2], "the Front view under the pointer frames the brush");
    assert_eq!((after[1], after[3]), (zooms[1], zooms[3]), "the other 2D views stay put");

    h.hover_at(egui::pos2(100.0, 500.0));
    h.run_steps(2);
    h.key_press(egui::Key::F);
    h.run_steps(2);
    assert_ne!(h.state().camera_for_test(0), eye, "away from the views F frames them all");
}

/// Presses `key` with the pointer resting at `from`, then moves it to `to` without a button down.
fn grab(h: &mut Harness<MapCraftApp>, key: egui::Key, from: Pos2, to: Pos2) {
    h.hover_at(from);
    h.run_steps(2);
    h.key_press(key);
    h.run_steps(2);
    h.hover_at(to);
    h.run_steps(2);
}

#[test]
fn grab_moves_locks_types_and_cancels() {
    use mapcraft_geom::{Aabb, DVec3};
    let (mut h, _settings) = editor();
    let s = h.state_mut().session_for_test();
    let id = s.create_brush(Aabb::new(DVec3::ZERO, DVec3::splat(64.0))).unwrap();
    s.selection = [id].into();
    h.run_steps(2);
    let top = 1;
    let at = |h: &Harness<MapCraftApp>, x: f64, y: f64| h.state().screen_for_test(top, DVec3::new(x, y, 0.0));
    let (from, to) = (at(&h, 200.0, 200.0), at(&h, 264.0, 232.0));
    grab(&mut h, egui::Key::G, from, to);
    assert_eq!(bounds(&mut h, id).min, DVec3::new(64.0, 32.0, 0.0), "the selection follows the pointer from anywhere in the view");
    h.key_press(egui::Key::X);
    h.run_steps(2);
    assert_eq!(bounds(&mut h, id).min, DVec3::new(64.0, 0.0, 0.0), "X keeps it on the X axis");
    for t in ["2", "4", "-"] {
        h.event(Event::Text(t.into()));
    }
    h.run_steps(2);
    assert_eq!(bounds(&mut h, id).min, DVec3::new(-24.0, 0.0, 0.0), "typed numbers win over the pointer");
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    assert_eq!(bounds(&mut h, id).min, DVec3::ZERO, "Escape puts it back");
    assert!(!h.state_mut().session_for_test().undo_label().is_some_and(|l| l == "Move"), "and leaves no undo step");

    grab(&mut h, egui::Key::G, from, to);
    click(&mut h, to);
    assert_eq!(bounds(&mut h, id).min, DVec3::new(64.0, 32.0, 0.0));
    assert_eq!(h.state_mut().session_for_test().selection, [id].into(), "the click that applies it picks nothing");
    h.state_mut().run_command_for_test("edit.undo");
    h.run_steps(2);
    assert_eq!(bounds(&mut h, id).min, DVec3::ZERO, "one undo takes back the whole move");
}

#[test]
fn grab_carries_a_copy_as_one_undo_step() {
    use mapcraft_geom::{Aabb, DVec3};
    let (mut h, _settings) = editor();
    let s = h.state_mut().session_for_test();
    let id = s.create_brush(Aabb::new(DVec3::ZERO, DVec3::splat(64.0))).unwrap();
    s.selection = [id].into();
    let from = h.state().screen_for_test(1, DVec3::new(200.0, 200.0, 0.0));
    let to = h.state().screen_for_test(1, DVec3::new(328.0, 200.0, 0.0));
    for cancel in [true, false] {
        h.hover_at(from);
        h.run_steps(2);
        h.state_mut().run_command_for_test("transform.duplicate");
        h.run_steps(2);
        h.hover_at(to);
        h.run_steps(2);
        assert_eq!(h.state().node_count_for_test(), 3);
        h.key_press(if cancel { egui::Key::Escape } else { egui::Key::Enter });
        h.run_steps(2);
        if cancel {
            assert_eq!(h.state().node_count_for_test(), 2, "Escape takes the copy away");
            assert_eq!(h.state_mut().session_for_test().selection, [id].into());
        }
    }
    let copy = *h.state_mut().session_for_test().selection.first().unwrap();
    assert_ne!(copy, id);
    assert_eq!(bounds(&mut h, copy).min, DVec3::new(128.0, 0.0, 0.0));
    h.state_mut().run_command_for_test("edit.undo");
    h.run_steps(2);
    assert_eq!(h.state().node_count_for_test(), 2, "one undo takes back the copy and its move");
    h.state_mut().run_command_for_test("edit.redo");
    h.run_steps(2);
    assert_eq!(bounds(&mut h, copy).min, DVec3::new(128.0, 0.0, 0.0));
}

#[test]
fn turns_and_stretches_type_exact_amounts_about_a_placed_pivot() {
    use mapcraft_geom::{Aabb, DVec3};
    let (mut h, _settings) = editor();
    let s = h.state_mut().session_for_test();
    let id = s.create_brush(Aabb::new(DVec3::ZERO, DVec3::new(64.0, 32.0, 16.0))).unwrap();
    s.selection = [id].into();
    h.run_steps(2);
    h.hover_at(h.state().screen_for_test(1, DVec3::new(1.0, 1.0, 0.0)));
    h.run_steps(2);
    h.state_mut().run_command_for_test("tools.place_pivot");
    let typed = |h: &mut Harness<MapCraftApp>, action: &str, keys: &[egui::Key], text: &str| {
        h.state_mut().run_command_for_test(action);
        h.run_steps(2);
        for k in keys {
            h.key_press(*k);
            h.run_steps(1);
        }
        h.event(Event::Text(text.into()));
        h.run_steps(2);
        h.key_press(egui::Key::Enter);
        h.run_steps(2);
    };
    typed(&mut h, "transform.rotate", &[], "90");
    let b = bounds(&mut h, id);
    assert!(b.min.abs_diff_eq(DVec3::new(-32.0, 0.0, 0.0), 1e-6) && b.max.abs_diff_eq(DVec3::new(0.0, 64.0, 16.0), 1e-6), "turned about the corner: {b:?}");
    typed(&mut h, "transform.scale", &[egui::Key::Y], "2");
    let b = bounds(&mut h, id);
    assert!(b.min.abs_diff_eq(DVec3::new(-32.0, 0.0, 0.0), 1e-6) && b.max.abs_diff_eq(DVec3::new(0.0, 128.0, 16.0), 1e-6), "stretched away from it: {b:?}");

    h.state_mut().run_command_for_test("view.pivot_center");
    typed(&mut h, "transform.rotate", &[], "30");
    let before = bounds(&mut h, id).center();
    typed(&mut h, "transform.grab", &[egui::Key::X, egui::Key::X], "100");
    let d = bounds(&mut h, id).center() - before;
    let own = DVec3::new(30f64.to_radians().cos(), 30f64.to_radians().sin(), 0.0) * 100.0;
    assert!(d.abs_diff_eq(own, 1e-3), "X twice moves along the brush's own axis, not {d}");
}

#[test]
fn a_3d_drag_catches_corners_and_slides_over_surfaces() {
    use mapcraft_geom::{Aabb, DVec3};
    let (mut h, _settings) = editor();
    let s = h.state_mut().session_for_test();
    let post = s.create_brush(Aabb::new(DVec3::new(163.0, 3.0, 0.0), DVec3::new(227.0, 67.0, 64.0))).unwrap();
    let id = s.create_brush(Aabb::new(DVec3::ZERO, DVec3::splat(64.0))).unwrap();
    s.selection = [id].into();
    h.run_steps(2);
    // The drag moves the low corner, so aim it at the post's own near low corner from a grip on top.
    let grip = DVec3::new(32.0, 32.0, 64.0);
    let (from, to) = (h.state().screen_for_test(0, grip), h.state().screen_for_test(0, grip + DVec3::new(163.0, 3.0, 0.0)));
    drag(&mut h, from, to);
    assert_eq!(bounds(&mut h, id).min, DVec3::new(163.0, 3.0, 0.0), "the low corner lands on the post's corner, off the grid");
    h.state_mut().run_command_for_test("edit.undo");
    h.run_steps(2);

    h.state_mut().run_command_for_test("view.snap_surfaces");
    let on = h.state().screen_for_test(0, DVec3::new(192.0, 32.0, 64.0));
    drag(&mut h, from, on);
    let b = bounds(&mut h, id);
    assert_eq!((b.min.z, b.center().x, b.center().y), (64.0, 192.0, 32.0), "it stands on the post under the pointer");
    h.state_mut().run_command_for_test("edit.undo");
    h.run_steps(2);
    assert_eq!((bounds(&mut h, id).min, bounds(&mut h, post).min.z), (DVec3::ZERO, 0.0), "one undo takes the drag back");
}

#[test]
fn the_blender_preset_grabs_turns_and_toggles_the_vertex_tool() {
    use mapcraft_geom::{Aabb, DVec3};
    let (mut h, _settings) = editor();
    h.state_mut().use_preset_for_test("Blender");
    let s = h.state_mut().session_for_test();
    let id = s.create_brush(Aabb::new(DVec3::ZERO, DVec3::new(64.0, 32.0, 16.0))).unwrap();
    s.selection = [id].into();
    h.run_steps(2);
    h.hover_at(h.state().screen_for_test(1, DVec3::new(100.0, 100.0, 0.0)));
    h.run_steps(2);
    h.key_press(egui::Key::R);
    h.run_steps(2);
    h.event(Event::Text("90".into()));
    h.run_steps(2);
    h.key_press(egui::Key::Enter);
    h.run_steps(2);
    let size = bounds(&mut h, id).size();
    assert!(size.abs_diff_eq(DVec3::new(32.0, 64.0, 16.0), 1e-6), "R turns the selection: {size}");
    for want in ["Vertex", "Select"] {
        h.key_press(egui::Key::Tab);
        h.run_steps(3);
        assert_eq!(h.state().tool_for_test(), want, "Tab goes in and out of the Vertex tool without egui taking the focus");
    }
    h.state_mut().run_command_for_test("tool.edge");
    for _ in 0..2 {
        h.key_press(egui::Key::Tab);
        h.run_steps(3);
    }
    assert!(h.state().hint_for_test().starts_with("Click or box select edges"), "Tab comes back to edges: {}", h.state().hint_for_test());
    h.key_press(egui::Key::Tab);
    h.run_steps(3);
    h.key_press(egui::Key::X);
    h.run_steps(2);
    assert_eq!(h.state().node_count_for_test(), 1, "X deletes");
}

#[test]
fn the_logic_graph_connects_and_disconnects_entities() {
    use mapcraft_map::{Entity, NodeKind, ROOT};
    let (mut h, _settings) = editor();
    let s = h.state_mut().session_for_test();
    let mut e = s.map.edit();
    let relay = e.insert(ROOT, NodeKind::Entity(Entity::new("logic_relay"))).unwrap();
    let door = e.insert(ROOT, NodeKind::Entity(Entity::new("func_door"))).unwrap();
    let c = e.finish();
    s.apply("setup", c);
    s.selection = [relay, door].into();
    let outputs = |h: &mut Harness<MapCraftApp>| h.state_mut().session_for_test().map.get(relay).and_then(|n| n.kind.entity()).unwrap().connections.clone();
    h.run_steps(2);
    h.get_by_label("Logic Graph").click();
    h.run_steps(3);
    let (from, to) = (h.get_by_label("Logic node logic_relay").rect(), h.get_by_label("Logic node func_door").rect());
    drag(&mut h, Pos2::new(from.right(), from.top() + 14.0), to.center());
    let made = outputs(&mut h);
    assert_eq!((made.len(), made[0].target.as_str()), (1, "func_door_1"), "a wire dropped on a node connects them and names the target");
    h.key_press(egui::Key::Delete);
    h.run_steps(2);
    assert!(outputs(&mut h).is_empty(), "Delete removes the wire just made");
    assert!(h.query_by_label("Logic node func_door_1").is_some(), "and leaves what it led to in view");
    h.state_mut().run_command_for_test("edit.undo");
    h.state_mut().run_command_for_test("edit.undo");
    h.run_steps(2);
    let door = h.state_mut().session_for_test().map.get(door).and_then(|n| n.kind.entity()).cloned().unwrap();
    assert_eq!(door.get("targetname"), None, "undoing the connection takes the name back too");
    h.get_by_label("Viewport").click();
    h.run_steps(2);
    assert!(h.query_by_label("Logic node func_door").is_none());
}

#[test]
fn agents_run_the_editors_own_actions() {
    let (mut h, _settings) = editor();
    let app = h.state_mut();
    let listed = app.tool_call_for_test("list_commands", &json!({})).unwrap();
    let find = |id: &str| listed.as_array().unwrap().iter().find(|c| c["id"] == id).cloned();
    assert_eq!(find("view.heights_2d").unwrap()["on"], true, "2D views start filled by height");
    assert!(find("edit.undo").is_some() && find("file.open").is_none() && find("file.quit").is_none());

    let run = |app: &mut MapCraftApp, id: &str| app.tool_call_for_test("run_command", &json!({"id": id}));
    assert_eq!(run(app, "view.heights_2d").unwrap()["on"], false);
    assert_eq!(run(app, "tool.vertex").unwrap()["editor"], true);
    assert_eq!(app.tool_for_test(), "Vertex");
    assert!(run(app, "file.open").is_err(), "a file dialog would block the editor");
    assert!(run(app, "prefab.make_local").is_err(), "nothing is selected");
    assert!(run(app, "no.such.command").is_err());
}

#[test]
fn z_switches_the_look_of_the_2d_view_under_the_pointer() {
    let (mut h, _settings) = editor();
    let heights = |h: &mut Harness<MapCraftApp>| {
        let all = h.state_mut().tool_call_for_test("list_commands", &json!({})).unwrap();
        let on = |id: &str| all.as_array().unwrap().iter().find(|c| c["id"] == id).unwrap()["on"].as_bool().unwrap();
        (on("view.heights_2d"), on("view.render_textured"))
    };
    h.hover_at(Pos2::new(1050.0, 300.0));
    h.run_steps(2);
    h.key_press(egui::Key::Z);
    h.run_steps(2);
    assert_eq!(heights(&mut h), (false, true), "over a 2D view Z turns its look and leaves the 3D view's");
    h.hover_at(Pos2::new(550.0, 300.0));
    h.run_steps(2);
    h.key_press(egui::Key::Z);
    h.run_steps(2);
    assert_eq!(heights(&mut h), (false, false), "over the 3D view it steps the render mode");
}

#[test]
fn a_right_click_on_a_brush_makes_a_zone_over_it() {
    use mapcraft_geom::{Aabb, DVec3};
    use mapcraft_map::NodeId;
    fn menu(h: &mut Harness<MapCraftApp>, at: Pos2, item: &str) {
        h.hover_at(at);
        h.run_steps(1);
        for pressed in [true, false] {
            h.event(Event::PointerButton { pos: at, button: PointerButton::Secondary, pressed, modifiers: Modifiers::NONE });
        }
        h.run_steps(2);
        h.get_by_label("Generate Zone ⏵").click();
        h.run_steps(2);
        h.get_by_label(item).click();
        h.run_steps(2);
    }
    fn made(h: &mut Harness<MapCraftApp>) -> (NodeId, mapcraft_map::Entity, Vec<Aabb>) {
        let s = h.state_mut().session_for_test();
        let id = *s.selection.first().unwrap();
        let node = s.map.get(id).unwrap();
        let boxes = node.children.iter().map(|c| s.map.get(*c).unwrap().kind.brush().unwrap().bounds().unwrap()).collect();
        (id, node.kind.entity().unwrap().clone(), boxes)
    }
    let settings = tempfile::tempdir().unwrap();
    let sample = concat!(env!("CARGO_MANIFEST_DIR"), "/../../sdks/surfsup/samples/surf_mapcraft.mcmap");
    let options = Options { settings_dir: Some(settings.path().to_path_buf()), open: Some(sample.into()), ..Options::default() };
    let mut h = Harness::builder().with_size(egui::Vec2::new(1600.0, 1000.0)).wgpu().build_eframe(|cc| MapCraftApp::new(cc, options));
    h.run_steps(3);
    h.state_mut().run_command_for_test("edit.select_all");
    h.state_mut().run_command_for_test("edit.delete");
    let s = h.state_mut().session_for_test();
    let a = s.create_brush(Aabb::new(DVec3::ZERO, DVec3::new(128.0, 64.0, 16.0))).unwrap();
    let b = s.create_brush(Aabb::new(DVec3::new(256.0, 0.0, 0.0), DVec3::new(320.0, 64.0, 32.0))).unwrap();
    s.selection.clear();
    h.state_mut().look_for_test(0, DVec3::new(160.0, -400.0, 400.0), DVec3::new(160.0, 32.0, 0.0));
    h.run_steps(3);

    let at = h.state().screen_for_test(0, DVec3::new(64.0, 32.0, 16.0));
    menu(&mut h, at, "Start");
    let (_, entity, boxes) = made(&mut h);
    assert_eq!(entity.classname, "zone_start");
    assert!(entity.get("course_id").is_some(), "the class's settings start at their defaults");
    let over_a = Aabb::new(DVec3::new(0.0, 0.0, 16.0), DVec3::new(128.0, 64.0, 96.0));
    assert_eq!(boxes, [over_a], "over the brush under the pointer, nothing being selected");

    h.state_mut().session_for_test().selection = [a, b].into();
    h.run_steps(2);
    menu(&mut h, at, "Bhop");
    let (id, entity, boxes) = made(&mut h);
    assert_eq!((entity.classname.as_str(), boxes.len()), ("bhop_zone", 2), "through the start zone, one over every selected brush");
    h.get_by_label("Zone Shape");

    h.state_mut().session_for_test().selection.clear();
    h.run_steps(2);
    let row = h.get_all_by_label("Brush").map(|n| n.rect().center()).max_by(|a, b| a.y.total_cmp(&b.y)).unwrap();
    let before = h.state().node_count_for_test();
    h.hover_at(row);
    h.run_steps(1);
    menu(&mut h, row, "Booster");
    let (last, entity, _) = made(&mut h);
    assert_eq!(entity.classname, "zone_booster", "a row of the scene tree has the menu too");
    assert!(last != id && h.state().node_count_for_test() == before + 2);
}

#[test]
fn a_drawn_path_becomes_a_ramp_that_follows_it() {
    use mapcraft_geom::DVec3;
    use mapcraft_map::{NodeId, NodeKind, Path};
    fn path(h: &mut Harness<MapCraftApp>, ramp: NodeId) -> (NodeId, Path) {
        let map = &h.state_mut().session_for_test().map;
        let id = mapcraft_engine::generator_path(map, ramp).unwrap();
        match map.get(id).map(|n| &n.kind) {
            Some(NodeKind::Path(p)) => (id, p.clone()),
            other => panic!("{other:?}"),
        }
    }
    /// How far the ramp's nearest corner is from `at`.
    fn gap(h: &mut Harness<MapCraftApp>, ramp: NodeId, at: DVec3) -> f64 {
        let map = &h.state_mut().session_for_test().map;
        let brushes = map.subtree(ramp).into_iter().filter_map(|id| map.get(id)?.kind.brush()?.vertices().ok());
        brushes.flatten().map(|v| v.truncate().distance(at.truncate())).fold(f64::MAX, f64::min)
    }
    let settings = tempfile::tempdir().unwrap();
    let sample = concat!(env!("CARGO_MANIFEST_DIR"), "/../../sdks/surfsup/samples/surf_mapcraft.mcmap");
    let options = Options { settings_dir: Some(settings.path().to_path_buf()), open: Some(sample.into()), ..Options::default() };
    let mut h = Harness::builder().with_size(egui::Vec2::new(1600.0, 1000.0)).wgpu().build_eframe(|cc| MapCraftApp::new(cc, options));
    h.run_steps(3);
    h.state_mut().run_command_for_test("edit.select_all");
    h.state_mut().run_command_for_test("edit.delete");
    let corners = [DVec3::ZERO, DVec3::new(1536.0, 0.0, 0.0), DVec3::new(3072.0, 1024.0, 0.0)];
    let drawn = h.state_mut().session_for_test().create_path(corners.map(mapcraft_map::PathPoint::corner).to_vec()).unwrap();
    h.state_mut().run_command_for_test("view.frame_selection");
    h.run_steps(3);
    h.get_by_label("Surf Ramp Along Path").click();
    h.run_steps(3);
    let ramp = *h.state_mut().session_for_test().selection.first().unwrap();
    assert_eq!(path(&mut h, ramp).0, drawn, "the path moves into the ramp it makes");
    // The corner sits half the ramp's width from the line on either side.
    assert!(gap(&mut h, ramp, corners[1]) < 300.0);
    assert!(h.query_by_label("Points").is_none(), "the setting that carries the path is not shown");

    let moved = corners[1] - DVec3::Y * 1024.0;
    assert!(gap(&mut h, ramp, moved) > 700.0);
    let (from, to) = (h.state().screen_for_test(1, corners[1]), h.state().screen_for_test(1, moved));
    h.hover_at(from);
    h.run_steps(1);
    h.event(Event::PointerButton { pos: from, button: PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE });
    h.run_steps(1);
    for i in 1..=4 {
        h.hover_at(from + (to - from) * (i as f32 / 4.0));
        h.run_steps(1);
    }
    let held = gap(&mut h, ramp, moved);
    assert!(held < 300.0, "the ramp follows while the point is still held: {held}");
    h.event(Event::PointerButton { pos: to, button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE });
    h.run_steps(2);
    assert!(path(&mut h, ramp).1.points[1].pos.distance(moved) < 64.0);
    let next = h.state().start_params_for_test("surfsup", "surf_ramp_path");
    assert!(next.is_none(), "a ramp along a path is not a shape to place with the Block tool");

    h.state_mut().run_command_for_test("tool.path");
    h.run_steps(2);
    let line = path(&mut h, ramp).1.smoothed().polyline(2);
    let at = h.state().screen_for_test(1, line[1]);
    let click = |h: &mut Harness<MapCraftApp>, at: Pos2, modifiers: Modifiers| {
        h.hover_at(at);
        h.run_steps(1);
        h.event(Event::ModifiersChanged(modifiers));
        for pressed in [true, false] {
            h.event(Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers });
        }
        h.run_steps(2);
        h.event(Event::ModifiersChanged(Modifiers::NONE));
        h.run_steps(1);
    };
    click(&mut h, at, Modifiers::NONE);
    let four = path(&mut h, ramp).1.points;
    assert!(four.len() == 4 && four[1].pos.distance(line[1]) < 32.0, "a click on the line adds a point there: {four:?}");
    click(&mut h, at, Modifiers::COMMAND);
    assert_eq!(path(&mut h, ramp).1.points.len(), 3, "and Ctrl+click takes it out");

    for _ in 0..3 {
        h.state_mut().run_command_for_test("edit.undo");
    }
    h.run_steps(2);
    assert_eq!(path(&mut h, ramp).1.points[1].pos, corners[1], "one undo per edit");
    assert!(gap(&mut h, ramp, corners[1]) < 300.0 && gap(&mut h, ramp, moved) > 700.0, "the ramp goes back with its path");
    h.state_mut().run_command_for_test("edit.undo");
    h.run_steps(1);
    assert!(h.state_mut().session_for_test().map.get(ramp).is_none() && h.state_mut().session_for_test().map.get(drawn).is_some());
}
