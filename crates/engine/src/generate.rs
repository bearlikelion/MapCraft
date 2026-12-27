use std::collections::BTreeSet;

use mapcraft_format::Fragment;
use mapcraft_geom::{DMat4, DVec3};
use mapcraft_map::{Changes, Edit, FaceId, Generator, Group, Map, Node, NodeId, NodeKind, Path};

use crate::hand_paint::{faces_in, fill as fill_faces, keep, placed};
use crate::ops::{insert_fragments, placed_kind};
use crate::{EngineError, Session};

/// Where a generator's output goes.
pub fn generator_transform(g: &Generator) -> DMat4 {
    crate::prefab::placement(g.origin, g.angles) * g.stretch.as_deref().map_or(DMat4::IDENTITY, |s| DMat4::from_mat3(*s))
}

/// The text parameter a generator is given its path in: a [`Path`] as JSON, corners rounded, in the generator's own space.
pub const PATH_PARAM: &str = "path_points";

/// The path generator group `group` is built along: the one inside it.
pub fn generator_path(map: &Map, group: NodeId) -> Option<NodeId> {
    let node = map.get(group)?;
    let NodeKind::Group(Group { generator: Some(g), .. }) = &node.kind else { return None };
    g.params.get(PATH_PARAM)?;
    node.children.iter().copied().find(|c| map.get(*c).is_some_and(|n| matches!(n.kind, NodeKind::Path(_))))
}

/// `generator` with its path parameter set to follow `path`.
pub fn along_path(mut generator: Generator, path: &Path) -> Generator {
    let local = path.smoothed().transformed(&generator_transform(&generator).inverse());
    if let (Some(params), Ok(text)) = (generator.params.as_object_mut(), serde_json::to_string(&local)) {
        params.insert(PATH_PARAM.into(), text.into());
    }
    generator
}

/// Whether both generators follow the same path, but for rounding.
fn same_path(a: &Generator, b: &Generator) -> bool {
    let path = |g: &Generator| g.params.get(PATH_PARAM).and_then(|v| v.as_str()).and_then(|s| serde_json::from_str::<Path>(s).ok());
    let near = |a: DVec3, b: DVec3| a.abs_diff_eq(b, 1e-4);
    path(a).zip(path(b)).is_some_and(|(a, b)| {
        a.closed == b.closed
            && a.points.len() == b.points.len()
            && a.points.iter().zip(&b.points).all(|(p, q)| near(p.pos, q.pos) && near(p.handle_in, q.handle_in) && near(p.handle_out, q.handle_out))
    })
}

/// Whether `frags` are the brushes and brush entities `ids` already are, so a rebuild can change those in place.
fn same_nodes(map: &Map, ids: &[NodeId], frags: &[Fragment]) -> bool {
    ids.len() == frags.len()
        && ids.iter().zip(frags).all(|(id, f)| {
            map.get(*id).is_some_and(|n| match (&n.kind, &f.kind) {
                (NodeKind::Brush(_), NodeKind::Brush(_)) => true,
                (NodeKind::Entity(_), NodeKind::Entity(_)) => same_nodes(map, &n.children, &f.children),
                _ => false,
            })
        })
}

/// Gives `ids` the contents of `frags`; keeping the nodes lets a view redraw them alone, and picked faces stay picked.
fn rewrite(e: &mut Edit, ids: &[NodeId], frags: &[Fragment], m: &DMat4) -> Result<(), EngineError> {
    for (id, f) in ids.iter().zip(frags) {
        let mut kind = placed_kind(f, m, true)?;
        if let (NodeKind::Brush(new), Some(old)) = (&mut kind, e.node(*id).and_then(|n| n.kind.brush()))
            && new.faces.len() == old.faces.len()
        {
            new.faces.iter_mut().zip(&old.faces).for_each(|(f, was)| f.id = was.id);
        }
        e.set_kind(*id, kind)?;
        crate::shader::put_shader(e, *id, f.shader.clone())?;
        let children = e.node(*id).map(|n| n.children.clone()).unwrap_or_default();
        rewrite(e, &children, &f.children, m)?;
    }
    Ok(())
}

impl Session {
    /// Inserts a plugin command's output at `origin` and selects it; several nodes come in a group named `label`.
    pub fn insert_output(&mut self, label: &str, frags: Vec<Fragment>, origin: DVec3) -> Result<Vec<NodeId>, EngineError> {
        let mut e = self.map.edit();
        let group = if frags.iter().filter(|f| !matches!(f.kind, NodeKind::World(_))).count() > 1 {
            Some(e.insert(self.active_parent, NodeKind::Group(Group { name: label.into(), ..Group::default() }))?)
        } else {
            None
        };
        let roots = insert_fragments(&mut e, group.unwrap_or(self.active_parent), frags, &DMat4::from_translation(origin), true)?;
        let c = e.finish();
        self.apply(label, c);
        self.selection = group.map_or_else(|| roots.iter().copied().collect(), |g| BTreeSet::from([g]));
        Ok(roots)
    }

    /// Puts imported nodes, already in map space, in a new layer named `name`.
    pub fn import_layer(&mut self, name: &str, frags: Vec<Fragment>) -> Result<NodeId, EngineError> {
        let mut e = self.map.edit();
        // An imported `worldspawn` point entity carries the world's keys; the open map's own keys win.
        let (worlds, frags): (Vec<Fragment>, Vec<Fragment>) = frags.into_iter().partition(|f| {
            f.children.is_empty() && f.kind.entity().is_some_and(|x| matches!(f.kind, NodeKind::Entity(_)) && x.classname.eq_ignore_ascii_case("worldspawn"))
        });
        if let Some(NodeKind::World(mut world)) = e.node(mapcraft_map::ROOT).map(|n| n.kind.clone()) {
            let before = world.properties.len();
            for (key, value) in worlds.iter().filter_map(|f| f.kind.entity()).flat_map(|x| x.properties.iter()) {
                if key != "classname" && key != "origin" && world.get(key).is_none() {
                    world.set(key, value);
                }
            }
            if world.properties.len() != before {
                e.set_kind(mapcraft_map::ROOT, NodeKind::World(world))?;
            }
        }
        let layer = e.insert(mapcraft_map::ROOT, NodeKind::Layer(mapcraft_map::Layer { name: name.into(), ..Default::default() }))?;
        insert_fragments(&mut e, layer, frags, &DMat4::IDENTITY, true)?;
        let c = e.finish();
        self.apply(&format!("Import {name}"), c);
        self.selection.clear();
        Ok(layer)
    }

    /// Creates a group that holds a generator's output and runs it again when edited.
    pub fn create_generator(&mut self, name: &str, generator: Generator, frags: Vec<Fragment>) -> Result<NodeId, EngineError> {
        let generator = placed(generator, &self.tex);
        let m = generator_transform(&generator);
        let mut e = self.map.edit();
        let group = e.insert(self.active_parent, NodeKind::Group(Group { name: name.into(), generator: Some(generator), ..Group::default() }))?;
        insert_fragments(&mut e, group, frags, &m, true)?;
        let c = e.finish();
        self.apply(&format!("Create {name}"), c);
        self.selection = BTreeSet::from([group]);
        Ok(group)
    }

    /// Like [`Session::create_generator`] for output built along `path`, which moves into the group and keeps shaping it.
    pub fn create_along_path(&mut self, path: NodeId, name: &str, generator: Generator, frags: Vec<Fragment>) -> Result<NodeId, EngineError> {
        let parent = self.map.get(path).and_then(|n| n.parent).ok_or(mapcraft_map::EditError::Missing(path))?;
        if generator_path(&self.map, parent) == Some(path) {
            return Err(EngineError::Refused("this path already has one; duplicate the path for another"));
        }
        let generator = placed(generator, &self.tex);
        let m = generator_transform(&generator);
        let mut e = self.map.edit();
        let group = e.insert(parent, NodeKind::Group(Group { name: name.into(), generator: Some(generator), ..Group::default() }))?;
        e.reparent(path, group, None)?;
        insert_fragments(&mut e, group, frags, &m, true)?;
        let c = e.finish();
        self.apply(&format!("Create {name}"), c);
        self.selection = BTreeSet::from([group]);
        Ok(group)
    }

    /// `generator` following the path inside `group`, when there is one.
    pub fn follow_path(&self, group: NodeId, generator: Generator) -> Generator {
        match generator_path(&self.map, group).and_then(|p| self.map.get(p)).map(|n| &n.kind) {
            Some(NodeKind::Path(p)) => along_path(generator, p),
            _ => generator,
        }
    }

    /// The generator a group in [`Session::repathed`] needs to follow its path again; `None` when it still does.
    pub fn repath(&self, group: NodeId) -> Option<Generator> {
        let NodeKind::Group(Group { generator: Some(g), .. }) = &self.map.get(group)?.kind else { return None };
        let new = self.follow_path(group, g.clone());
        (!same_path(g, &new)).then_some(new)
    }

    /// Replaces a generator group's contents with new output for `generator`'s parameters; what was painted on it by hand stays.
    pub fn regenerate(&mut self, group: NodeId, generator: Generator, frags: Vec<Fragment>, coalesce: Option<&str>) -> Result<(), EngineError> {
        let before = coalesce.and_then(|key| self.before_joined(Some(key)));
        let (c, lost) = self.regeneration(group, generator, frags, before, &BTreeSet::new(), None)?;
        self.apply_built("Edit generator", c, coalesce);
        self.tell_lost_paint(lost);
        Ok(())
    }

    /// Like [`Session::regenerate`] for a group in [`Session::stretched`] or [`Session::repathed`], as part of the edit that put it there.
    pub fn refit(&mut self, group: NodeId, generator: Generator, frags: Vec<Fragment>) -> Result<(), EngineError> {
        let (c, lost) = self.regeneration(group, generator, frags, self.before_joined(None), &BTreeSet::new(), None)?;
        self.amend("Edit generator", c);
        self.tell_lost_paint(lost);
        Ok(())
    }

    /// Like [`Session::regenerate`], with `faces` painted by the parameters again; one step for several groups until [`Session::end_coalesce`].
    pub fn reset_paint(&mut self, group: NodeId, generator: Generator, frags: Vec<Fragment>, faces: &BTreeSet<(NodeId, FaceId)>) -> Result<(), EngineError> {
        let (c, lost) = self.regeneration(group, generator, frags, None, faces, None)?;
        self.apply_built("Reset painted faces", c, Some("reset-paint"));
        if lost > 0 {
            self.tell_lost_paint(lost);
        }
        Ok(())
    }

    /// Like [`Session::regenerate`], with `material` on the faces that `frags` has in `stand_in`; one step with others under `key`.
    /// Paint stays, unless all of those faces were painted by hand.
    pub fn fill_part(
        &mut self,
        group: NodeId,
        generator: Generator,
        frags: Vec<Fragment>,
        (stand_in, material): (&str, &str),
        label: &str,
        key: &str,
    ) -> Result<(), EngineError> {
        let (c, lost) = self.regeneration(group, generator, frags, None, &BTreeSet::new(), Some((stand_in, material)))?;
        self.apply_built(label, c, Some(key));
        if lost > 0 {
            self.tell_lost_paint(lost);
        }
        Ok(())
    }

    /// Says how many painted faces an edit left without a place, once per change of that number.
    fn tell_lost_paint(&mut self, lost: usize) {
        let step = self.current_serial();
        let told = if self.lost_paint.0 == step { self.lost_paint.1 } else { 0 };
        self.lost_paint = (step, lost);
        if lost != told {
            self.notice = Some(match lost {
                0 => "The faces painted by hand are all back".into(),
                1 => "1 face painted by hand has no place in the new shape, so its paint is gone; undo brings it back".into(),
                n => format!("{n} faces painted by hand have no place in the new shape, so their paint is gone; undo brings it back"),
            });
        }
    }

    /// Changes that put `frags` in `group`, and how many painted faces they lose; `before` holds nodes as they were before the step this joins,
    /// and `fill` a material in `frags` with the one to put in its place.
    fn regeneration(
        &self,
        group: NodeId,
        generator: Generator,
        mut frags: Vec<Fragment>,
        before: Option<&Changes>,
        forget: &BTreeSet<(NodeId, FaceId)>,
        fill: Option<(&str, &str)>,
    ) -> Result<(Changes, usize), EngineError> {
        let Some(node) = self.map.get(group) else { return Err(mapcraft_map::EditError::Missing(group).into()) };
        let mut e = self.map.edit();
        let NodeKind::Group(mut g) = node.kind.clone() else { return Ok((e.finish(), 0)) };
        let was = |id: NodeId| before.and_then(|b| b.nodes.get(&id)).map_or_else(|| self.map.get(id), Option::<Node>::as_ref);
        let chosen = fill.map(|(stand_in, material)| (faces_in(&mut frags, stand_in), material));
        let lost = keep(&was, group, &mut frags, forget);
        if let Some((chosen, material)) = chosen {
            fill_faces(&mut frags, &chosen, material);
        }
        let m = generator_transform(&generator);
        g.generator = Some(generator);
        e.set_kind(group, NodeKind::Group(g))?;
        let old: Vec<NodeId> = node.children.iter().copied().filter(|c| !self.map.get(*c).is_some_and(|n| matches!(n.kind, NodeKind::Path(_)))).collect();
        if same_nodes(&self.map, &old, &frags) {
            rewrite(&mut e, &old, &frags, &m)?;
        } else {
            for child in old {
                e.remove(child)?;
            }
            insert_fragments(&mut e, group, frags, &m, true)?;
        }
        Ok((e.finish(), lost))
    }
}

#[cfg(test)]
mod tests {
    use mapcraft_geom::Aabb;
    use mapcraft_map::{Brush, TexDefaults};
    use serde_json::json;

    use super::*;

    fn block(size: f64) -> Vec<Fragment> {
        let b = Brush::cuboid(Aabb::new(DVec3::ZERO, DVec3::splat(size)), &TexDefaults::default());
        vec![Fragment::new(NodeKind::Brush(b), Vec::new())]
    }

    fn bounds(s: &Session, group: NodeId) -> Aabb {
        let child = s.map.get(group).unwrap().children[0];
        s.map.get(child).unwrap().kind.brush().unwrap().bounds().unwrap()
    }

    fn generator(s: &Session, group: NodeId) -> Generator {
        let NodeKind::Group(Group { generator: Some(g), .. }) = s.map.get(group).unwrap().kind.clone() else { panic!() };
        g
    }

    fn near(a: Aabb, min: DVec3, max: DVec3) -> bool {
        a.min.abs_diff_eq(min, 1e-9) && a.max.abs_diff_eq(max, 1e-9)
    }

    /// A resize the parameters do not hold stays on the group, so editing them keeps it; folding it into them is part of the resize.
    #[test]
    fn resizes_survive_parameter_edits() {
        use mapcraft_geom::DMat3;
        let mut s = Session::default();
        let g = Generator {
            plugin: "surfsup".into(),
            command: "bhop".into(),
            params: json!({"size": [32, 32, 32]}),
            origin: DVec3::ZERO,
            angles: DVec3::new(0.0, 90.0, 0.0),
            stretch: None,
            texture: None,
        };
        let group = s.create_generator("Bhop", g, block(32.0)).unwrap();
        let wide = DMat4::from_scale(DVec3::new(2.0, 1.0, 1.0));
        s.transform_selection(&wide, "Scale", None).unwrap();
        assert_eq!(s.stretched, BTreeSet::from([group]));
        let stretched = generator(&s, group);
        assert!(stretched.stretch.as_deref().unwrap().abs_diff_eq(DMat3::from_diagonal(DVec3::new(1.0, 2.0, 1.0)), 1e-9), "world X is the turned output's Y");

        let tall = Brush::cuboid(Aabb::new(DVec3::ZERO, DVec3::new(32.0, 64.0, 32.0)), &TexDefaults::default());
        let fitted = Generator { params: json!({"size": [32, 64, 32]}), stretch: None, ..stretched };
        s.refit(group, fitted, vec![Fragment::new(NodeKind::Brush(tall.clone()), Vec::new())]).unwrap();
        assert!(near(bounds(&s, group), DVec3::new(-64.0, 0.0, 0.0), DVec3::new(0.0, 32.0, 32.0)));
        s.undo();
        assert!(near(bounds(&s, group), DVec3::new(-32.0, 0.0, 0.0), DVec3::new(0.0, 32.0, 32.0)), "one undo takes back the resize and its refit");
        assert_eq!(generator(&s, group).params, json!({"size": [32, 32, 32]}));
        s.redo();

        s.transform_selection(&wide, "Scale", None).unwrap();
        s.regenerate(group, generator(&s, group), vec![Fragment::new(NodeKind::Brush(tall.clone()), Vec::new())], None).unwrap();
        assert!(near(bounds(&s, group), DVec3::new(-128.0, 0.0, 0.0), DVec3::new(0.0, 32.0, 32.0)), "an edit keeps the resize");

        s.rotate_selection(DVec3::X, 90.0).unwrap();
        let turned = bounds(&s, group);
        s.regenerate(group, generator(&s, group), vec![Fragment::new(NodeKind::Brush(tall), Vec::new())], None).unwrap();
        assert!(near(bounds(&s, group), turned.min, turned.max), "and so does a tilt");
    }

    /// A generator built along a path moves with it, keeps it through rebuilds and asks for a new one only when the path changed shape.
    #[test]
    fn a_path_shapes_the_generator_it_is_in() {
        use mapcraft_map::PathPoint;
        let mut s = Session::default();
        let corners = [DVec3::splat(64.0), DVec3::new(1064.0, 64.0, 64.0), DVec3::new(2064.0, 1064.0, 0.0)];
        let path = s.create_path(corners.map(PathPoint::corner).to_vec()).unwrap();
        let line = |s: &Session| match &s.map.get(path).unwrap().kind {
            NodeKind::Path(p) => p.clone(),
            _ => panic!(),
        };
        let g = Generator {
            plugin: "surfsup".into(),
            command: "surf_ramp_path".into(),
            params: json!({"width": 416}),
            origin: corners[0],
            angles: DVec3::ZERO,
            stretch: None,
            texture: None,
        };
        let group = s.create_along_path(path, "Ramp", along_path(g.clone(), &line(&s)), block(32.0)).unwrap();
        assert_eq!((s.map.get(group).unwrap().children.len(), s.map.get(path).unwrap().parent), (2, Some(group)));
        let given = |s: &Session| serde_json::from_str::<Path>(generator(s, group).params[PATH_PARAM].as_str().unwrap()).unwrap();
        assert_eq!(given(&s).points[0].pos, DVec3::ZERO, "the path comes in the generator's own space");
        assert!(given(&s).points[1].handle_out != given(&s).points[1].pos, "and with its corners rounded");
        assert!(s.create_along_path(path, "Ramp", g, Vec::new()).is_err(), "one path shapes one generator");
        let ball = s.create_shape(crate::ops::Shape::Sphere(8), mapcraft_geom::Aabb::new(DVec3::ZERO, DVec3::splat(128.0))).unwrap()[0];
        s.selection = BTreeSet::from([ball, path]);
        s.make_tube().unwrap();
        assert_eq!(s.map.get(path).unwrap().parent, Some(group), "a tube along it leaves the generator its path");
        s.undo();
        s.undo();

        s.repathed.clear();
        s.selection = BTreeSet::from([group]);
        s.translate_selection(DVec3::new(0.0, 0.0, 512.0), None).unwrap();
        s.rotate_selection(DVec3::Z, 37.0).unwrap();
        assert_eq!(s.repathed, BTreeSet::from([group]));
        assert!(s.repath(group).is_none(), "moving and turning the whole group is not a new path");

        let mut bent = line(&s);
        bent.points[2] = PathPoint::corner(bent.points[2].pos + DVec3::Y * 500.0);
        s.set_kind(path, NodeKind::Path(bent.clone()), "Edit path", Some("drag-path")).unwrap();
        let old = given(&s);
        let new = s.repath(group).unwrap();
        s.refit(group, new, block(64.0)).unwrap();
        assert!(s.repath(group).is_none() && given(&s) != old);
        assert_eq!((line(&s), s.map.get(group).unwrap().children.len()), (bent, 2), "the path outlives the rebuild");
        let there = generator_transform(&generator(&s, group)).transform_point3(given(&s).points[2].pos);
        assert!(there.abs_diff_eq(line(&s).points[2].pos, 1e-6), "a turned generator still lands on its path");
        s.undo();
        assert!(given(&s) == old && s.repath(group).is_none(), "one undo takes back the path and what follows it");
        s.undo();
        s.undo();
        s.undo();
        assert_eq!((s.map.get(group).is_none(), line(&s).points[0].pos), (true, corners[0]), "and then the path is its own again");
    }

    /// An import's `worldspawn` fills in the world's keys without replacing the open map's own.
    #[test]
    fn imports_give_the_world_their_keys() {
        let mut s = Session::default();
        let mut world = s.map.get(mapcraft_map::ROOT).unwrap().kind.entity().unwrap().clone();
        world.set("message", "Mine");
        let mut e = s.map.edit();
        e.set_kind(mapcraft_map::ROOT, NodeKind::World(world)).unwrap();
        s.map.apply(e.finish());
        let mut imported = mapcraft_map::Entity::new("worldspawn");
        imported.set("message", "Theirs");
        imported.set("_sunlight", "300");
        let mut frags = block(32.0);
        frags.push(Fragment::new(NodeKind::Entity(imported), Vec::new()));
        let layer = s.import_layer("map", frags).unwrap();
        let world = s.map.get(mapcraft_map::ROOT).unwrap().kind.entity().unwrap();
        assert_eq!((world.get("message"), world.get("_sunlight")), (Some("Mine"), Some("300")));
        assert_eq!(s.map.get(layer).unwrap().children.len(), 1, "the world's keys are not placed as an entity");
        s.undo();
        assert!(s.map.get(mapcraft_map::ROOT).unwrap().kind.entity().unwrap().get("_sunlight").is_none(), "one undo takes them back");
    }

    #[test]
    fn generators_follow_their_group() {
        let mut s = Session::default();
        let g = Generator {
            plugin: "surfsup".into(),
            command: "bhop".into(),
            params: json!({"size": 32}),
            origin: DVec3::new(100.0, 0.0, 0.0),
            angles: DVec3::ZERO,
            stretch: None,
            texture: None,
        };
        let group = s.create_generator("Bhop", g.clone(), block(32.0)).unwrap();
        assert_eq!(bounds(&s, group).min, DVec3::new(100.0, 0.0, 0.0));

        s.translate_selection(DVec3::new(0.0, 64.0, 0.0), None).unwrap();
        let moved = s.map.get(group).unwrap().kind.clone();
        let NodeKind::Group(Group { generator: Some(stored), .. }) = moved else { panic!() };
        assert_eq!(stored.origin, DVec3::new(100.0, 64.0, 0.0));

        let edited = Generator { params: json!({"size": 64}), ..stored };
        for _ in 0..3 {
            s.regenerate(group, edited.clone(), block(64.0), Some("gen")).unwrap();
        }
        assert_eq!(bounds(&s, group), Aabb::new(DVec3::new(100.0, 64.0, 0.0), DVec3::new(164.0, 128.0, 64.0)));
        assert_eq!(s.map.get(group).unwrap().children.len(), 1);
        s.undo();
        assert_eq!(bounds(&s, group).size(), DVec3::splat(32.0), "a run of edits undoes in one step");

        let children = |s: &Session| s.map.get(group).unwrap().children.clone();
        let tied = |n: usize| {
            let mut out = block(16.0);
            out.push(Fragment::new(NodeKind::Entity(mapcraft_map::Entity::new("func_illusionary")), vec![block(8.0).remove(0); n]));
            out
        };
        s.regenerate(group, generator(&s, group), tied(2), None).unwrap();
        let before = children(&s);
        s.regenerate(group, generator(&s, group), tied(2), None).unwrap();
        assert_eq!(children(&s), before, "output of the same makeup changes its nodes in place");
        s.regenerate(group, generator(&s, group), tied(3), None).unwrap();
        assert!(children(&s).iter().all(|c| !before.contains(c)), "and new nodes come when it does not fit");
        assert_eq!(s.map.subtree(group).len(), 6);
        (0..3).for_each(|_| assert!(s.undo()));

        let ids = s.insert_output("Run", block(16.0), DVec3::splat(8.0)).unwrap();
        assert_eq!(s.map.get(ids[0]).unwrap().kind.brush().unwrap().bounds().unwrap().min, DVec3::splat(8.0));
        assert_eq!(s.selection, BTreeSet::from([ids[0]]), "one node stays loose");

        let ids = s.insert_output("Run", [block(16.0), block(16.0)].concat(), DVec3::ZERO).unwrap();
        let made = s.map.get(ids[0]).unwrap().parent.unwrap();
        assert_eq!(s.selection, BTreeSet::from([made]), "several nodes come grouped");
        assert!(matches!(&s.map.get(made).unwrap().kind, NodeKind::Group(g) if g.name == "Run"));
        assert_eq!(s.map.get(made).unwrap().children, ids);
    }
}
