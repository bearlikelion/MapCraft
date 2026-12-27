//! Quake BSPs compiled here from a few brushes, read back.

use glam::DVec3;

use super::bsp::{Bsp, EMPTY, SOLID, is_quake};
use super::carve::Tree;
use super::*;
use crate::world::{STANDABLE, WALL};

type Plane = (DVec3, f64);

#[derive(Clone)]
struct Solid {
    planes: Vec<Plane>,
    contents: i32,
    /// The texinfo of all sides.
    texture: usize,
}

fn block(lo: [f64; 3], hi: [f64; 3], texture: usize) -> Solid {
    let (lo, hi) = (DVec3::from(lo), DVec3::from(hi));
    let planes = vec![(DVec3::X, hi.x), (DVec3::NEG_X, -lo.x), (DVec3::Y, hi.y), (DVec3::NEG_Y, -lo.y), (DVec3::Z, hi.z), (DVec3::NEG_Z, -lo.z)];
    Solid { planes, contents: SOLID, texture }
}

/// A surf ramp along y: a wedge 256 wide whose two faces rise 512 to a ridge at x.
fn ramp(x: f64, y: (f64, f64), texture: usize) -> Solid {
    let n = DVec3::new(512.0, 0.0, 256.0).normalize();
    let m = DVec3::new(-n.x, 0.0, n.z);
    let top = DVec3::new(x, 0.0, 512.0);
    let planes = vec![(n, n.dot(top)), (m, m.dot(top)), (DVec3::NEG_Z, 0.0), (DVec3::Y, y.1), (DVec3::NEG_Y, -y.0)];
    Solid { planes, contents: SOLID, texture }
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    V29,
    Bsp2,
    Psb2,
}

/// A naive compiler: one tree a model, cut by every brush plane that crosses a cell.
struct Compiler {
    kind: Kind,
    planes: Vec<Plane>,
    nodes: Vec<(usize, [i32; 2])>,
    leafs: Vec<i32>,
    vertexes: Vec<DVec3>,
    /// Plane, corners' first edge and count, and texinfo.
    faces: Vec<(usize, usize, usize, usize)>,
    models: Vec<(DVec3, DVec3, i32, usize, usize)>,
    /// Where the tree players collide with starts.
    hull: i32,
    entities: String,
    textures: Vec<Vec<u8>>,
    light: Vec<u8>,
    bspx: Vec<(&'static str, Vec<u8>)>,
}

impl Compiler {
    fn new(kind: Kind, entities: &str) -> Self {
        let textures = ["brick", "ramp1", "*lava1", "sky1", "{fence", "trigger"].map(|n| wad::tests::miptex(n, 64, 64, None)).to_vec();
        let (planes, nodes, leafs, vertexes) = (Vec::new(), Vec::new(), vec![SOLID], Vec::new());
        Compiler {
            kind,
            planes,
            nodes,
            leafs,
            vertexes,
            faces: Vec::new(),
            models: Vec::new(),
            hull: EMPTY,
            entities: entities.into(),
            textures,
            light: Vec::new(),
            bspx: Vec::new(),
        }
    }

    fn plane(&mut self, p: Plane) -> usize {
        self.planes.iter().position(|q| *q == p).unwrap_or_else(|| {
            self.planes.push(p);
            self.planes.len() - 1
        })
    }

    fn tree(&mut self, cell: carve::Cell, solids: &[Solid]) -> i32 {
        let crossing = solids.iter().flat_map(|s| &s.planes).copied().find(|(n, d)| {
            let (lo, hi) = carve::reach(cell.iter().flat_map(|s| &s.winding), *n, *d);
            lo < -0.1 && hi > 0.1
        });
        let Some((n, d)) = crossing else {
            let middle = cell.iter().flat_map(|s| &s.winding).sum::<DVec3>() / cell.iter().map(|s| s.winding.len()).sum::<usize>() as f64;
            let inside = |s: &&Solid| s.planes.iter().all(|(n, d)| n.dot(middle) < *d);
            // Every solid leaf is leaf 0, as compilers write them.
            return match solids.iter().find(inside).map_or(EMPTY, |s| s.contents) {
                SOLID => -1,
                contents => {
                    self.leafs.push(contents);
                    -(self.leafs.len() as i32)
                }
            };
        };
        let plane = self.plane((n, d));
        let at = self.nodes.len();
        self.nodes.push((plane, [0; 2]));
        let [front, back] = carve::split(&cell, n, d, 0);
        self.nodes[at].1 = [self.tree(front, solids), self.tree(back, solids)];
        at as i32
    }

    fn model(&mut self, solids: &[Solid]) {
        let corners: Vec<DVec3> = solids.iter().flat_map(|s| windings(&s.planes)).flatten().collect();
        let (lo, hi) = corners.iter().fold((DVec3::MAX, DVec3::MIN), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
        let head = self.tree(carve::boxed(lo - 512.0, hi + 512.0), solids);
        let first = self.faces.len();
        for s in solids {
            for (w, p) in windings(&s.planes).into_iter().zip(&s.planes) {
                let plane = self.plane(*p);
                let mut seen = Vec::new();
                let planes: Vec<_> = self.planes.iter().map(|(n, d)| (*n, *d, 0)).collect();
                let nodes: Vec<_> = self.nodes.iter().map(|n| bsp::Node { plane: n.0, children: n.1 }).collect();
                Tree { planes: &planes, nodes: &nodes, leafs: Some(&self.leafs), head }.cast(w, p.0, |(_, c), w| {
                    if c != SOLID && c != s.contents && w.len() >= 3 && area(&w) > 1.0 {
                        seen.push(w);
                    }
                });
                for w in seen {
                    self.faces.push((plane, self.vertexes.len(), w.len(), s.texture));
                    self.vertexes.extend(w);
                }
            }
        }
        self.models.push((lo + 1.0, hi - 1.0, head, first, self.faces.len() - first));
    }

    /// Compiles what players collide with: solids grown by their box, with no bevels on sharp edges.
    fn collide(&mut self, solids: &[Solid]) {
        let (lo, hi) = entity::PLAYER;
        let grown = |s: &Solid| Solid { planes: s.planes.iter().map(|&(n, d)| (n, d + (-n * lo).max(-n * hi).element_sum())).collect(), ..*s };
        let grown: Vec<Solid> = solids.iter().map(grown).collect();
        self.hull = self.tree(carve::boxed(DVec3::splat(-4096.0), DVec3::splat(4096.0)), &grown);
    }

    fn file(&self) -> Vec<u8> {
        let wide = self.kind != Kind::V29;
        let vec = |v: DVec3| v.to_array().into_iter().flat_map(|c| (c as f32).to_le_bytes()).collect::<Vec<u8>>();
        let int = |v: usize| (v as i32).to_le_bytes().to_vec();
        // The sizes version 29 keeps in 16 bits.
        let short = |v: usize| if wide { int(v) } else { (v as u16).to_le_bytes().to_vec() };
        let child = |c: i32| if wide { c.to_le_bytes().to_vec() } else { (c as i16).to_le_bytes().to_vec() };
        let contents = |c: i32| if c < 0 { self.leafs[(-(c + 1)) as usize] } else { c };
        let bounds = vec![0u8; if self.kind == Kind::Bsp2 { 24 } else { 12 }];
        let mut textures = int(self.textures.len());
        let mut at = 4 + self.textures.len() * 4;
        for t in &self.textures {
            textures.extend(int(at));
            at += t.len();
        }
        textures.extend(self.textures.concat());
        let axes = |i: usize| [vec(DVec3::X), 8f32.to_le_bytes().to_vec(), vec(DVec3::NEG_Y), 0f32.to_le_bytes().to_vec(), int(i), int(0)].concat();
        let edges: Vec<u8> = std::iter::once([short(0), short(0)].concat())
            .chain(self.faces.iter().flat_map(|f| (0..f.2).map(|k| [short(f.1 + k), short(f.1 + (k + 1) % f.2)].concat())))
            .flatten()
            .collect();
        let face = |f: &(usize, usize, usize, usize)| {
            let light = if self.light.is_empty() { [255u8, 255, 255, 255, 255, 255, 255, 255] } else { [0, 255, 255, 255, 0, 0, 0, 0] };
            [short(f.0), short(0), int(f.1), short(f.2), short(f.3), light.to_vec()].concat()
        };
        let lumps: [Vec<u8>; 15] = [
            [self.entities.as_bytes(), b"\0"].concat(),
            self.planes.iter().flat_map(|(n, d)| [vec(*n), (*d as f32).to_le_bytes().to_vec(), int(0)].concat()).collect(),
            textures,
            self.vertexes.iter().flat_map(|v| vec(*v)).collect(),
            Vec::new(),
            self.nodes.iter().flat_map(|(p, [f, b])| [int(*p), child(*f), child(*b), bounds.clone(), short(0), short(0)].concat()).collect(),
            (0..self.textures.len()).flat_map(axes).collect(),
            self.faces.iter().flat_map(face).collect(),
            self.light.clone(),
            self.nodes.iter().flat_map(|(p, c)| [int(*p), child(contents(c[0])), child(contents(c[1]))].concat()).collect(),
            self.leafs.iter().flat_map(|c| [c.to_le_bytes().to_vec(), int(0), bounds.clone(), short(0), short(0), int(0)].concat()).collect(),
            Vec::new(),
            edges,
            (0..self.vertexes.len()).flat_map(|i| int(i + 1)).collect(),
            self.models
                .iter()
                .flat_map(|m| {
                    [
                        vec(m.0),
                        vec(m.1),
                        vec(DVec3::ZERO),
                        m.2.to_le_bytes().to_vec(),
                        self.hull.to_le_bytes().to_vec(),
                        int(0),
                        int(0),
                        int(0),
                        int(m.3),
                        int(m.4),
                    ]
                    .concat()
                })
                .collect(),
        ];
        let magic: &[u8] = match self.kind {
            Kind::V29 => b"\x1d\0\0\0",
            Kind::Bsp2 => b"BSP2",
            Kind::Psb2 => b"2PSB",
        };
        let mut out = magic.to_vec();
        let mut at = 124;
        for l in &lumps {
            out.extend([int(at), int(l.len())].concat());
            at += l.len();
        }
        out.extend(lumps.concat());
        if !self.bspx.is_empty() {
            out.resize(out.len().next_multiple_of(4), 0);
            let mut at = out.len() + 8 + self.bspx.len() * 32;
            out.extend([b"BSPX".to_vec(), int(self.bspx.len())].concat());
            for (name, data) in &self.bspx {
                let mut field = [0u8; 24];
                field[..name.len()].copy_from_slice(name.as_bytes());
                out.extend([field.to_vec(), int(at), int(data.len())].concat());
                at += data.len();
            }
            out.extend(self.bspx.iter().flat_map(|b| b.1.clone()));
        }
        out
    }
}

struct NoFiles;

impl valve::Files for NoFiles {
    fn read(&self, _path: &str) -> Option<Vec<u8>> {
        None
    }

    fn read_range(&self, _path: &str, _offset: u64, _length: u64) -> Option<Vec<u8>> {
        None
    }
}

struct WithPalette;

impl valve::Files for WithPalette {
    fn read(&self, _path: &str) -> Option<Vec<u8>> {
        None
    }

    fn read_range(&self, path: &str, offset: u64, length: u64) -> Option<Vec<u8>> {
        let pak = wad::tests::pak(&[("gfx/palette.lmp", wad::tests::test_palette())]);
        (path == "id1/pak0.pak").then(|| pak[(offset as usize).min(pak.len())..((offset + length) as usize).min(pak.len())].to_vec())
    }
}

fn group<'a>(output: &'a Output, name: &str) -> &'a Group {
    output.groups.iter().find(|g| g.name == name).unwrap()
}

fn faces(brush: &Brush) -> &[Face] {
    let Brush::Faces(faces) = brush else { panic!("a hull") };
    faces
}

fn normal(f: &Face) -> DVec3 {
    let [a, b, c] = [&f.points.0, &f.points.1, &f.points.2].map(|p| DVec3::new(p.x, p.y, p.z));
    (a - b).cross(c - b).normalize()
}

/// A floor with a long ramp on it, its texture changing halfway, that the floor's own cuts slice up.
fn course() -> Vec<Solid> {
    vec![
        block([-512.0, -1024.0, -64.0], [512.0, 1024.0, 0.0], 0),
        ramp(0.0, (-1024.0, 0.0), 1),
        ramp(0.0, (0.0, 1024.0), 0),
        block([300.0, -200.0, 0.0], [332.0, 300.0, 128.0], 0),
        block([-400.0, 100.0, 0.0], [-300.0, 200.0, 400.0], 0),
    ]
}

#[test]
fn a_ramp_comes_back_whole_from_every_format() {
    for kind in [Kind::V29, Kind::Bsp2, Kind::Psb2] {
        let mut c = Compiler::new(kind, "{\n\"classname\" \"worldspawn\"\n\"message\" \"Ramps by Someone (2026)\"\n}");
        c.model(&course());
        let file = c.file();
        assert!(is_quake(&file));
        let map = import(&file, "surf_test.bsp", &NoFiles).unwrap();
        let world = &group(&map.output, "World").brushes;
        let ramps: Vec<&Face> = world.iter().flat_map(faces).filter(|f| f.material != NODRAW && normal(f).z > WALL && normal(f).z < STANDABLE).collect();
        assert_eq!(ramps.len(), 4, "two sides of each ramp, in one piece");
        assert_eq!(ramps.iter().filter(|f| f.material == "quake/ramp1").count(), 2);
        let (u, v) = ramps[0].uv.as_ref().unwrap();
        assert_eq!((u.axis.x, u.offset, u.scale, v.axis.y), (1.0, 8.0, 1.0, -1.0));
        assert!(world.len() <= 7, "{} brushes from 5", world.len());
        let bsp = Bsp::open(&file).unwrap();
        let tree = Tree::drawn(&bsp, 0);
        let hulls: Vec<Vec<Plane>> =
            world.iter().map(|b| faces(b).iter().map(|f| (normal(f), normal(f).dot(DVec3::new(f.points.0.x, f.points.0.y, f.points.0.z)))).collect()).collect();
        for x in -11..11 {
            for y in -21..21 {
                for z in -1..11 {
                    let p = DVec3::new(f64::from(x) * 48.0 + 5.0, f64::from(y) * 49.0 + 3.0, f64::from(z) * 49.0 + 7.0);
                    let inside = hulls.iter().any(|h| h.iter().all(|(n, d)| n.dot(p) < *d));
                    assert_eq!(inside, tree.contents_at(p) == SOLID, "{p}");
                }
            }
        }
        let spawnless: Vec<&Entity> = map.output.entities.iter().collect();
        assert_eq!(spawnless.len(), 1, "only the world");
        assert_eq!((key(&spawnless[0].properties, "author"), key(&spawnless[0].properties, "game_mode")), (Some("Someone"), Some("surf")));
    }
}

#[test]
fn a_cobweb_becomes_a_sheet_players_pass() {
    let mut c = Compiler::new(Kind::V29, "{\n\"classname\" \"worldspawn\"\n}");
    c.model(&[block([-256.0, -256.0, -64.0], [256.0, 256.0, 0.0], 0)]);
    let web = [[0.0, -32.0, 64.0], [0.0, 32.0, 64.0], [0.0, 32.0, 128.0], [0.0, -32.0, 128.0]].map(DVec3::from);
    let plane = c.plane((DVec3::X, 0.0));
    c.faces.push((plane, c.vertexes.len(), web.len(), 4));
    c.vertexes.extend(web);
    c.models[0].4 += 1;
    let map = import(&c.file(), "a.bsp", &NoFiles).unwrap();
    let web = group(&map.output, "World").brushes.iter().map(faces).find(|b| b.iter().any(|f| f.material == "quake/_fence")).unwrap();
    assert!(web.len() == 6 && web.iter().all(|f| f.attrs.len() == 1), "one pass-through box");
    assert!(web.iter().all(|f| (f.material == NODRAW) == (normal(f).x < 0.9)), "drawn on its front only");
}

#[test]
fn walls_only_players_feel_come_back() {
    let mut c = Compiler::new(Kind::V29, "{\n\"classname\" \"worldspawn\"\n}");
    c.model(&course());
    c.collide(&course());
    let map = import(&c.file(), "a.bsp", &NoFiles).unwrap();
    assert!(map.output.groups.iter().all(|g| g.name != "Collision"), "what is drawn collides by itself");
    let wall = block([-512.0, -900.0, 0.0], [512.0, -892.0, 256.0], 0);
    c.collide(&[course(), vec![wall]].concat());
    let map = import(&c.file(), "a.bsp", &NoFiles).unwrap();
    let wall = &group(&map.output, "Collision").brushes;
    assert!(wall.iter().flat_map(faces).all(|f| f.material == CLIP));
    let side = |d: DVec3| wall.iter().flat_map(faces).filter(|f| normal(f).dot(d) > 0.9).map(|f| f.points.0.y).collect::<Vec<_>>();
    assert!(side(DVec3::Y).iter().any(|y| (y + 892.0).abs() < 0.1) && side(DVec3::NEG_Y).iter().any(|y| (y + 900.0).abs() < 0.1));
}

#[test]
fn listed_brushes_come_first() {
    let mut c = Compiler::new(Kind::V29, "{\n\"classname\" \"worldspawn\"\n}");
    let lava = Solid { contents: LAVA, ..block([-64.0, 0.0, 0.0], [0.0, 64.0, 64.0], 2) };
    c.model(&[block([0.0; 3], [64.0; 3], 0), lava]);
    let float = |v: f64| (v as f32).to_le_bytes();
    let brush =
        |lo: f64, hi: f64, contents: i16| [[lo, lo, lo, hi, hi, hi].map(float).concat(), contents.to_le_bytes().to_vec(), 0u16.to_le_bytes().to_vec()].concat();
    let head = [1i32, 0, 2, 0].map(i32::to_le_bytes).concat();
    c.bspx.push(("BRUSHLIST", [head, brush(0.0, 64.0, -2), brush(128.0, 256.0, -8)].concat()));
    let map = import(&c.file(), "a.bsp", &NoFiles).unwrap();
    let world = &group(&map.output, "World").brushes;
    assert_eq!((world.len(), faces(&world[0]).iter().filter(|f| f.material == "quake/brick").count()), (1, 6));
    let clip = group(&map.output, "Collision");
    assert!(clip.hidden && clip.brushes.len() == 1 && faces(&clip.brushes[0]).iter().all(|f| f.material == CLIP));
    assert_eq!(group(&map.output, "Liquids").brushes.len(), 1, "the list leaves out the lava");
}

#[test]
fn sides_a_hair_apart_become_one() {
    let tilted = DVec3::new(0.0, 5e-5, 1.0).normalize();
    let [_, cell] = carve::split(&carve::boxed(DVec3::ZERO, DVec3::splat(128.0)), tilted, tilted.dot(DVec3::new(0.0, 64.0, 128.0)), 0);
    assert_eq!((cell.len(), carve::merged(cell).len()), (7, 6));
}

#[test]
fn materials_have_names_a_pack_takes() {
    let mut c = Compiler::new(Kind::V29, "{\n\"classname\" \"worldspawn\"\n}");
    c.textures = ["{a", "+a"].map(|n| wad::tests::miptex(n, 64, 64, None)).to_vec();
    c.model(&[block([0.0; 3], [64.0; 3], 0), block([128.0; 3], [192.0; 3], 1)]);
    let map = import(&c.file(), "a.bsp", &NoFiles).unwrap();
    let names: Vec<&str> = map.output.materials.iter().map(|m| m.name.as_str()).filter(|n| n.starts_with("quake/")).collect();
    assert_eq!(names, ["quake/_a", "quake/_a_1"]);
}

#[test]
fn liquids_pass_players_and_lava_kills() {
    let mut c = Compiler::new(Kind::Bsp2, "{\n\"classname\" \"worldspawn\"\n}");
    let lava = Solid { contents: LAVA, ..block([-256.0, -256.0, 0.0], [256.0, 256.0, 32.0], 2) };
    c.model(&[block([-256.0, -256.0, -64.0], [256.0, 256.0, 0.0], 0), lava]);
    let map = import(&c.file(), "a.bsp", &NoFiles).unwrap();
    let pool = &group(&map.output, "Liquids").brushes;
    assert_eq!(pool.len(), 1);
    assert!(faces(&pool[0]).iter().all(|f| f.attrs == [("collision".to_string(), "none".to_string())]));
    assert!(faces(&pool[0]).iter().any(|f| f.material == "quake/_lava1" && normal(f).z > 0.9));
    let kill = &group(&map.output, "Entities").entities[0];
    assert_eq!((kill.classname.as_str(), key(&kill.properties, "kill_kind"), kill.brushes.len()), ("trigger_hurt", Some("lava"), 1));
}

#[test]
fn entities_become_what_a_port_converts() {
    let text = r#"
{ "classname" "worldspawn" "light" "64" "_dirt" "1" "_sunlight2" "80" }
{ "classname" "info_player_deathmatch" "origin" "9 9 9" }
{ "classname" "info_player_start" "origin" "100 0 24" "angle" "90" }
{ "classname" "race_route_start" "origin" "0 0 24" "race_route_start_yaw" "45" "target" "a" }
{ "classname" "race_route_marker" "targetname" "a" "origin" "500 0 0" "size" "256 8 256" "target" "b" }
{ "classname" "race_route_marker" "targetname" "b" "origin" "900 0 24" }
{ "classname" "race_route_start" "origin" "0 0 24" "race_route_name" "Other" "target" "b" }
{ "classname" "trigger_teleport" "model" "*1" "target" "t" }
{ "classname" "trigger_teleport" "model" "*1" "target" "nowhere" }
{ "classname" "info_teleport_destination" "targetname" "t" "origin" "0 0 0" "angle" "180" }
{ "classname" "trigger_push" "model" "*1" "angle" "-1" "speed" "50" }
{ "classname" "func_illusionary" "model" "*1" "alpha" ".4" }
{ "classname" "func_door" "model" "*1" "angle" "90" }
{ "classname" "light_torch_small_walltorch" "origin" "1 2 3" "light" "128" "wait" "2" "target" "lit" }
{ "classname" "info_null" "targetname" "lit" "origin" "1 50 3" }
{ "classname" "light" "origin" "1 2 3" "light" "400" "_surface" "lamp" }
{ "classname" "item_health" "origin" "1 2 3" }"#;
    let mut c = Compiler::new(Kind::V29, text);
    c.model(&[block([-256.0, -256.0, -64.0], [256.0, 256.0, 0.0], 0)]);
    c.model(&[block([0.0, 0.0, 0.0], [64.0, 64.0, 64.0], 4)]);
    let map = import(&c.file(), "race_test.bsp", &WithPalette).unwrap();
    let spawn = &map.output.entities[0];
    assert_eq!(
        (spawn.classname.as_str(), key(&spawn.properties, "origin"), key(&spawn.properties, "angles")),
        ("info_player_start", Some("0 0 0"), Some("0 45 0"))
    );
    let placed = &group(&map.output, "Entities").entities;
    let all = |class: &str| placed.iter().filter(|e| e.classname == class).collect::<Vec<_>>();
    assert_eq!(all("trigger_teleport").len(), 1, "a teleport to nowhere is left out");
    let exit = all("info_teleport_destination")[0];
    assert_eq!((key(&exit.properties, "origin"), key(&exit.properties, "angles")), (Some("0 0 3"), Some("0 180 0")));
    let push = all("trigger_push")[0];
    assert_eq!(["speed", "boost_mode", "boost_direction"].map(|k| key(&push.properties, k)), [Some("500"), Some("0"), Some("0 0 1")]);
    let zones = [all("zone_start").len(), all("zone_split").len(), all("zone_finish").len()];
    assert_eq!(zones, [1, 1, 1], "a route from another's start is left out");
    let split = faces(&all("zone_split")[0].brushes[0]);
    let side = split.iter().find(|f| normal(f).y > 0.9).unwrap();
    assert_eq!(side.points.1.y, 32.0, "a zone 8 units thin grows to 64");
    assert_eq!((all("func_illusionary").len(), all("func_detail").len()), (2, 0), "a door lets players through");
    let fence = faces(&all("func_illusionary")[0].brushes[0]);
    assert!(fence.iter().all(|f| f.material == "quake/_fence_alpha40"));
    let picture = map.output.materials.iter().find(|m| m.name == "quake/_fence_alpha40").and_then(|m| m.pixels.as_ref()).unwrap();
    assert_eq!(picture.rgba[..4], [0, 194, 0, 102]);
    let lights = &group(&map.output, "Lights").entities;
    assert_eq!(lights.iter().filter(|e| e.classname == "light").count(), 1, "a surface light is no lamp where it stands");
    let lamp = &lights[0];
    assert_eq!(["light", "wait", "_light", "mangle"].map(|k| key(&lamp.properties, k)), [Some("128"), Some("2"), None, Some("90 0 0")]);
    assert!(map.log.iter().any(|l| l.contains("1 item_health")), "{:?}", map.log);
    let world = &map.output.entities[1].properties;
    assert_eq!(["_dirt", "_sunlight2", "_bounce"].map(|k| key(world, k)), [Some("1"), Some("80"), Some("0")]);
    assert_eq!(key(world, "_minlight"), Some("255 255 255 128"), "a map with no lightmaps is fully bright");
    c.light = vec![128; 65536];
    let map = import(&c.file(), "race_test.bsp", &WithPalette).unwrap();
    assert_eq!(key(&map.output.entities[1].properties, "_minlight"), Some("255 255 255 6"), "64 fills a lightmap with 32");
}

#[test]
fn a_sky_becomes_six_pictures() {
    let mut c = Compiler::new(Kind::V29, "{\n\"classname\" \"worldspawn\"\n}");
    let sky = Solid { contents: bsp::SKY, ..block([-256.0, -256.0, 512.0], [256.0, 256.0, 528.0], 3) };
    c.model(&[block([-256.0, -256.0, -64.0], [256.0, 256.0, 0.0], 0), sky]);
    let map = import(&c.file(), "a.bsp", &WithPalette).unwrap();
    assert_eq!(key(&map.output.entities[0].properties, "skyname"), Some("quake_sky1"));
    assert_eq!(map.output.materials.iter().filter(|m| m.name.starts_with("skybox/quake_sky1")).count(), 6);
    let lid = group(&map.output, "World").brushes.iter().find(|b| faces(b).iter().any(|f| f.material == material::SKY));
    assert!(lid.is_some(), "players walk on the sky");
}

#[test]
fn lightmaps_reach_the_baker() {
    let mut c = Compiler::new(Kind::V29, "{\n\"classname\" \"worldspawn\"\n}");
    c.light = vec![128; 4096];
    c.model(&[block([0.0; 3], [64.0; 3], 0)]);
    let map = import(&c.file(), "a.bsp", &NoFiles).unwrap();
    let blob = &map.output.lighting;
    assert_eq!((&blob[..4], blob[8]), (&b"MCVR"[..], 6));
    // The first face looks along x: plane, rows, then 2 by 5 luxels of 16 units and 4 corners.
    assert_eq!([60, 64, 68].map(|at| valve::u32_at(blob, at)), [2, 5, 4]);
    let luxel = &blob[72 + 48..][..4];
    let light = f64::from(luxel[0]) * 2f64.powi(i32::from(luxel[3] as i8)) / 255.0;
    assert!((light - 0.5).abs() < 0.01, "128 shows a texture as it is under the port's gain of 2: {light}");

    // What tints the glass of a map that lights it on a channel of its own.
    c.bspx = vec![("RGBLIGHTING", [26, 255, 2].repeat(4096))];
    let map = import(&c.file(), "a.bsp", &NoFiles).unwrap();
    let luxel = &map.output.lighting[72 + 48..][..4];
    assert!(luxel[1] > 120 && luxel[0] <= 1 && luxel[2] == 0, "green stays green: {luxel:?}");
}

#[test]
fn broken_files_are_errors() {
    let error = |file: &[u8]| import(file, "a.bsp", &NoFiles).err().unwrap_or_default();
    assert!(error(b"\x1e\0\0\0").contains("Half-Life"));
    assert!(error(b"\x1d\0\0\0\xff\0\0\0\xff\0\0\0").contains("entities lump"));
    assert!(!is_quake(b"VBSP\x14\0\0\0"));
    let mut c = Compiler::new(Kind::Bsp2, "{\n\"classname\" \"worldspawn\"\n}{ \"classname\" \"func_wall\" \"model\" \"*1\" }");
    c.light = vec![100; 2000];
    c.model(&course());
    c.model(&[block([0.0; 3], [64.0; 3], 4)]);
    c.nodes[1].1 = [0, 0];
    assert!(error(&c.file()).contains("circles"));
    let mut c = Compiler::new(Kind::V29, "{\n\"classname\" \"worldspawn\"\n}{ \"classname\" \"func_wall\" \"model\" \"*1\" }");
    c.light = vec![100; 2000];
    c.model(&course()[..2]);
    c.model(&[block([0.0; 3], [64.0; 3], 4)]);
    let file = c.file();
    let mut inputs: Vec<Vec<u8>> = (0..file.len()).step_by(997).map(|n| file[..n].to_vec()).collect();
    let textures = valve::u32_at(&file, 4 + 16) as usize..(valve::u32_at(&file, 4 + 16) + valve::u32_at(&file, 4 + 20)) as usize;
    for at in (0..file.len()).step_by(5).filter(|at| !textures.contains(at) || at % 211 == 0) {
        let mut bent = file.clone();
        bent[at] ^= 0xa5;
        inputs.push(bent);
    }
    for input in inputs {
        let _ = import(&input, "a.bsp", &NoFiles);
    }
}
