//! Switching the map's SDK and dropping files on the window.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use mapcraft_geom::{Aabb, DVec3};
use mapcraft_ui::{MapCraftApp, Options};

#[derive(Debug)]
struct Dropped(PathBuf);

impl egui::DroppedFile for Dropped {
    fn path(&self) -> &Path {
        &self.0
    }

    fn bytes(&self) -> Result<Vec<u8>, String> {
        std::fs::read(&self.0).map_err(|e| e.to_string())
    }
}

fn editor() -> (Harness<'static, MapCraftApp>, tempfile::TempDir) {
    let settings = tempfile::tempdir().unwrap();
    let options = Options { settings_dir: Some(settings.path().to_path_buf()), ..Options::default() };
    let mut h = Harness::builder().with_size(egui::Vec2::new(1600.0, 1000.0)).wgpu().build_eframe(|cc| MapCraftApp::new(cc, options));
    h.run_steps(3);
    (h, settings)
}

fn drop_file(h: &mut Harness<MapCraftApp>, path: &Path) {
    h.input_mut().dropped_files.push(Arc::new(Dropped(path.to_path_buf())));
    h.run_steps(3);
}

const CUBE: &str = r#"{
"classname" "worldspawn"
{
( 0 64 64 ) ( 0 0 64 ) ( 0 0 0 ) wall 0 0 0 1 1
( 64 0 64 ) ( 64 64 64 ) ( 64 64 0 ) wall 0 0 0 1 1
( 0 0 64 ) ( 64 0 64 ) ( 64 0 0 ) wall 0 0 0 1 1
( 64 64 64 ) ( 0 64 64 ) ( 0 64 0 ) wall 0 0 0 1 1
( 0 64 0 ) ( 0 0 0 ) ( 64 0 0 ) wall 0 0 0 1 1
( 0 0 64 ) ( 0 64 64 ) ( 64 64 64 ) wall 0 0 0 1 1
}
}
"#;

#[test]
fn switching_the_sdk_reloads_the_project_and_imports_by_drop() {
    let (mut h, settings) = editor();
    let s = h.state_mut().session_for_test();
    s.create_brush(Aabb::new(DVec3::ZERO, DVec3::splat(64.0))).unwrap();
    s.save_as(&settings.path().join("room.mcmap")).unwrap();
    assert_eq!(h.state().project_sdk_for_test(), None);

    h.state_mut().run_command_for_test("file.switch_sdk");
    h.run_steps(2);
    h.get_by_label("Quake").click();
    h.run_steps(3);
    assert_eq!(h.state_mut().session_for_test().sdk.as_deref(), Some("quake"));
    assert_eq!(h.state().project_sdk_for_test(), Some("quake"), "the project reloads for the new SDK");
    assert!(h.state_mut().session_for_test().is_dirty(), "the SDK is saved with the map, so the map is unsaved");
    assert_eq!(h.state().node_count_for_test(), 2, "the map keeps its brushes");

    let quake_map = settings.path().join("cube.MAP");
    std::fs::write(&quake_map, CUBE).unwrap();
    drop_file(&mut h, &quake_map);
    assert!(h.state().status_for_test().starts_with("Imported"), "{}", h.state().status_for_test());
    assert!(h.state().node_count_for_test() > 3, "the Quake plugin imports the dropped .map into a new layer");

    h.state_mut().run_command_for_test("file.switch_sdk");
    h.run_steps(2);
    h.get_by_label("None").click();
    h.run_steps(2);
    assert_eq!(h.state_mut().session_for_test().sdk, None);
    assert_eq!(h.state().project_sdk_for_test(), None);
}

#[test]
fn dropping_a_gltf_adds_its_meshes_as_brushes_in_one_undo_step() {
    let (mut h, settings) = editor();
    let mut source = mapcraft_engine::Session::default();
    source.create_brush(Aabb::new(DVec3::ZERO, DVec3::splat(64.0))).unwrap();
    let path = settings.path().join("blockout.glb");
    std::fs::write(&path, mapcraft_render::export_glb(&source.map, &|_| None, &|_| None, 39.37).unwrap()).unwrap();

    let before = h.state().node_count_for_test();
    drop_file(&mut h, &path);
    assert_eq!(h.state().status_for_test(), "This SDK has no prop class, so the model came in as brushes. Imported blockout.glb");
    assert_eq!(h.state().node_count_for_test(), before + 2, "a group named after the file holding one brush");
    let s = h.state_mut().session_for_test();
    let brush = s.map.nodes().find_map(|(_, n)| n.kind.brush()).unwrap();
    assert!(brush.bounds().unwrap().max.abs_diff_eq(DVec3::splat(64.0), 1e-3));
    assert!(s.map.nodes().any(|(_, n)| matches!(&n.kind, mapcraft_map::NodeKind::Group(g) if g.name == "blockout.glb")));
    s.undo();
    assert_eq!(h.state().node_count_for_test(), before);
}

/// Saves a map of `count` blocks at `path`.
fn saved_map(path: &Path, count: usize) {
    let mut s = mapcraft_engine::Session::default();
    for i in 0..count {
        let at = DVec3::X * 128.0 * i as f64;
        s.create_brush(Aabb::new(at, at + DVec3::splat(64.0))).unwrap();
    }
    s.save_as(path).unwrap();
}

#[test]
fn maps_open_in_tabs_that_keep_their_work() {
    let (mut h, settings) = editor();
    let (one, two) = (settings.path().join("one.mcmap"), settings.path().join("two.mcmap"));
    saved_map(&one, 1);
    saved_map(&two, 2);
    let tabs = |h: &Harness<MapCraftApp>| h.state().tabs_for_test();
    drop_file(&mut h, &one);
    assert_eq!(tabs(&h), (vec!["one".into()], 0), "an untouched new map gives way");
    let s = h.state_mut().session_for_test();
    s.create_brush(Aabb::new(DVec3::splat(128.0), DVec3::splat(192.0))).unwrap();
    s.grid = 4.0;
    let selected = s.selection.clone();
    h.state_mut().look_for_test(0, DVec3::splat(900.0), DVec3::ZERO);
    let camera = h.state().camera_for_test(0);
    drop_file(&mut h, &two);
    assert_eq!(tabs(&h), (vec!["one".into(), "two".into()], 1), "a map with unsaved work keeps its tab, with no question asked");
    let s = h.state_mut().session_for_test();
    assert_eq!((s.map.len(), s.can_undo(), s.grid), (3, false, 4.0), "the other map has its own undo steps, and the grid carries over");

    drop_file(&mut h, &one);
    assert_eq!(tabs(&h).1, 0, "opening an open map shows its tab");
    assert_eq!(h.state().camera_for_test(0), camera, "with the views where they were");
    let s = h.state_mut().session_for_test();
    assert_eq!((s.map.len(), s.is_dirty(), &s.selection), (3, true, &selected));
    assert!(s.save_as(&one).is_ok() && !s.is_dirty());
    s.undo();
    assert_eq!(s.map.len(), 2, "and its undo steps");

    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Tab);
    h.run_steps(3);
    assert_eq!(tabs(&h).1, 1, "Ctrl+Tab goes to the next one");
    h.get_by_label("*one").click();
    h.run_steps(3);
    assert_eq!(tabs(&h).1, 0);
}

#[test]
fn closing_a_tab_asks_about_unsaved_changes_only() {
    let (mut h, settings) = editor();
    let (one, two) = (settings.path().join("one.mcmap"), settings.path().join("two.mcmap"));
    saved_map(&one, 1);
    saved_map(&two, 2);
    drop_file(&mut h, &one);
    drop_file(&mut h, &two);
    h.state_mut().session_for_test().create_brush(Aabb::new(DVec3::splat(512.0), DVec3::splat(576.0))).unwrap();
    h.get_by_label("Close one").click();
    h.run_steps(3);
    assert_eq!(h.state().tabs_for_test(), (vec!["two".into()], 0), "a saved map just closes");
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::W);
    h.run_steps(3);
    assert_eq!(h.state().node_count_for_test(), 4, "unsaved changes are kept until the prompt is answered");
    h.get_by_label("Cancel").click();
    h.run_steps(3);
    assert_eq!(h.state().node_count_for_test(), 4);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::W);
    h.run_steps(3);
    h.get_by_label("Don't Save").click();
    h.run_steps(3);
    assert_eq!((h.state().tabs_for_test(), h.state().node_count_for_test()), ((vec!["Untitled".into()], 0), 1), "the last tab leaves a new map");
    assert_eq!(mapcraft_engine::Session::open(&two).unwrap().map.len(), 3, "and the file as it was");
}

#[test]
fn saving_over_a_map_open_in_another_tab_is_refused() {
    let (mut h, settings) = editor();
    let (one, two) = (settings.path().join("one.mcmap"), settings.path().join("two.mcmap"));
    saved_map(&one, 1);
    saved_map(&two, 2);
    drop_file(&mut h, &one);
    drop_file(&mut h, &two);
    assert!(h.state_mut().save_to_for_test(&one).is_err());
    assert_eq!(mapcraft_engine::Session::open(&one).unwrap().map.len(), 2);
}

#[test]
fn the_maps_panel_opens_the_maps_of_the_project() {
    let (mut h, settings) = editor();
    let project = settings.path().join("game");
    std::fs::create_dir_all(project.join("maps")).unwrap();
    std::fs::write(project.join("project.godot"), "").unwrap();
    saved_map(&project.join("maps/alpha.mcmap"), 1);
    saved_map(&project.join("maps/beta.mcmap"), 2);
    drop_file(&mut h, &project.join("maps/alpha.mcmap"));
    h.state_mut().run_command_for_test("panel.maps");
    for _ in 0..100 {
        h.run_steps(1);
        if h.query_by_label("beta").is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    h.run_steps(2);
    h.get_by_label("beta").click();
    h.run_steps(3);
    assert_eq!(h.state().tabs_for_test(), (vec!["alpha".into(), "beta".into()], 1), "{}", h.state().status_for_test());
}

#[test]
fn dropping_an_unknown_file_leaves_the_map_alone() {
    let (mut h, settings) = editor();
    h.state_mut().session_for_test().create_brush(Aabb::new(DVec3::ZERO, DVec3::splat(64.0))).unwrap();
    let notes = settings.path().join("notes.txt");
    std::fs::write(&notes, "hello").unwrap();
    drop_file(&mut h, &notes);
    assert_eq!(h.state().node_count_for_test(), 2);
    assert!(h.state().status_for_test().contains("cannot open notes.txt"), "{}", h.state().status_for_test());
    assert!(h.state_mut().session_for_test().is_dirty(), "the map was not replaced");
}

#[test]
fn boolean_groups_switch_in_the_inspector_and_export_only_their_result() {
    use mapcraft_map::{NodeKind, Operation};
    let (mut h, settings) = editor();
    let s = h.state_mut().session_for_test();
    s.create_brush(Aabb::new(DVec3::new(-128.0, -8.0, 0.0), DVec3::new(128.0, 8.0, 128.0))).unwrap();
    let cutter = s.create_brush(Aabb::new(DVec3::new(-32.0, -32.0, 32.0), DVec3::new(32.0, 32.0, 96.0))).unwrap();
    s.save_as(&settings.path().join("wall.mcmap")).unwrap();
    h.state_mut().run_command_for_test("file.switch_sdk");
    h.run_steps(2);
    h.get_by_label("Quake").click();
    h.run_steps(3);

    h.state_mut().session_for_test().selection = std::collections::BTreeSet::from([cutter]);
    h.state_mut().run_command_for_test("tools.boolean_subtract");
    h.run_steps(2);
    let op = |h: &mut Harness<MapCraftApp>| h.state_mut().session_for_test().map.get(cutter).and_then(|n| n.kind.brush()).map(|b| b.operation);
    let s = h.state_mut().session_for_test();
    let group = s.map.get(cutter).and_then(|n| n.parent).unwrap();
    assert!(matches!(&s.map.get(group).unwrap().kind, NodeKind::Group(g) if g.boolean), "Subtract wraps the wall and the cutter");
    assert_eq!(op(&mut h), Some(Operation::Subtract));

    h.get_by_label("Add").click();
    h.run_steps(2);
    assert_eq!(op(&mut h), Some(Operation::Add), "the inspector switches the brush");
    h.get_by_label("Subtract").click();
    h.run_steps(2);
    assert_eq!(op(&mut h), Some(Operation::Subtract));

    let text = String::from_utf8(h.state_mut().export_for_test("map").unwrap()).unwrap();
    let (game, _) = mapcraft_map::mirror::expand(&h.state_mut().session_for_test().map);
    let pieces = game.nodes().filter(|(_, n)| n.kind.brush().is_some()).count();
    assert!(pieces > 2, "the wall is cut into pieces around the hole");
    assert_eq!(text.matches("// brush ").count(), pieces, "the .map holds the pieces and neither the wall nor the cutter");
}

#[test]
fn copies_paste_into_the_map_of_another_tab() {
    let (mut h, settings) = editor();
    let (a, b) = (settings.path().join("a.mcmap"), settings.path().join("b.mcmap"));
    saved_map(&a, 3);
    saved_map(&b, 1);
    drop_file(&mut h, &a);
    let s = h.state_mut().session_for_test();
    s.select_all();
    let group = s.group_selection().unwrap();
    let (tree, middle) = (s.map.subtree(group).len(), s.selection_center());
    let text = s.copy_selection().unwrap();
    drop_file(&mut h, &b);
    assert_eq!(h.state().tabs_for_test(), (vec!["a".into(), "b".into()], 1));
    let before = h.state().node_count_for_test();
    h.event(egui::Event::Paste(text));
    h.run_steps(2);
    assert_eq!(h.state().node_count_for_test(), before + tree, "the whole group lands in the other map");
    assert_eq!(h.state_mut().session_for_test().selection_center(), middle, "with the pointer over no view it keeps its place");
}

#[test]
fn a_live_array_is_made_in_the_dialog_and_a_group_switches_in_the_inspector() {
    use mapcraft_map::{CurveOp, NodeKind, Operation};
    let (mut h, settings) = editor();
    let s = h.state_mut().session_for_test();
    s.create_brush(Aabb::new(DVec3::new(-128.0, -8.0, 0.0), DVec3::new(512.0, 8.0, 128.0))).unwrap();
    s.create_brush(Aabb::new(DVec3::new(-96.0, -8.0, 32.0), DVec3::new(-64.0, 8.0, 96.0))).unwrap();
    s.save_as(&settings.path().join("wall.mcmap")).unwrap();
    h.state_mut().run_command_for_test("file.switch_sdk");
    h.run_steps(2);
    h.get_by_label("Quake").click();
    h.run_steps(3);

    let hole = h.state_mut().session_for_test().map.nodes().filter(|(_, n)| n.kind.brush().is_some()).last().map(|(id, _)| id).unwrap();
    h.state_mut().session_for_test().selection = std::collections::BTreeSet::from([hole]);
    h.state_mut().run_command_for_test("tools.boolean_subtract");
    h.state_mut().run_command_for_test("tools.array");
    h.run_steps(3);
    h.get_by_label("Live").click();
    h.run_steps(2);
    h.get_by_label("Make copies").click();
    h.run_steps(3);
    let s = h.state_mut().session_for_test();
    let array = *s.selection.first().unwrap();
    let kind = |h: &mut Harness<MapCraftApp>| h.state_mut().session_for_test().map.get(array).unwrap().kind.clone();
    assert!(matches!(kind(&mut h), NodeKind::Group(g) if matches!(g.curve.as_deref(), Some(CurveOp::Repeat { copies: 4, .. }))));
    assert_eq!(kind(&mut h).operation(), Some(Operation::Subtract), "an array of a cutter cuts");
    h.get_by_label("Add").click();
    h.run_steps(2);
    assert_eq!(kind(&mut h).operation(), Some(Operation::Add), "the inspector switches the group");
    h.get_by_label("Make real").click();
    h.run_steps(2);
    assert!(matches!(kind(&mut h), NodeKind::Group(g) if g.curve.is_none()));
}
