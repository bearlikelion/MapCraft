//! The Logic Graph: entities as nodes, and the outputs and keys that name other entities as wires between them.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::rc::Rc;

use egui::epaint::CubicBezierShape;
use egui::{Color32, FontId, PointerButton, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2, pos2, vec2};
use mapcraft_engine::{EngineError, Session};
use mapcraft_fgd::EntityClass;
use mapcraft_map::{Connection, Entity, Map, NodeId, NodeKind};

use crate::app::MapCraftApp;
use crate::chrome::{ACCENT, BG, ERROR, HEADER, LINE, PANEL, TEXT, TEXT_WEAK, WARN};
use crate::shader_canvas::wire_shape;
use crate::viewport::segment_distance;

const WIDTH: f32 = 230.0;
const TITLE_H: f32 = 28.0;
const CLASS_H: f32 = 16.0;
const ROW_H: f32 = 20.0;
const GAP: Vec2 = vec2(110.0, 28.0);
/// The graph leaves out entities past this many, and says so.
const MAX_NODES: usize = 400;
const MAX_WIRES: usize = 4000;
const ZOOM: std::ops::RangeInclusive<f32> = 0.05..=2.0;
/// Below this many points, text is left out.
const MIN_TEXT: f32 = 5.0;
/// At this zoom and below, icons and the dots to drag wires from are left out.
const MIN_DETAIL: f32 = 0.3;

/// Whether `key` names another entity, by its FGD type, or by its name on a class no FGD defines.
pub(crate) fn is_link_key(class: Option<&EntityClass>, key: &str) -> bool {
    match class {
        Some(c) => c.property(key).is_some_and(|p| p.ty == "target_destination"),
        None => ["target", "parentname", "respawn", "landmark"].contains(&key),
    }
}

/// A new connection to `target` that fires on every one of the class's first output.
pub(crate) fn new_connection(class: Option<&EntityClass>, target: String) -> Connection {
    let output = class.and_then(|c| c.outputs.first()).map(|o| o.name.clone()).unwrap_or_default();
    Connection { output, target, input: String::new(), param: String::new(), delay: 0.0, times_to_fire: -1 }
}

/// What a row of a node stands for: one of the entity's connections, or a key naming another entity.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Link {
    Output(usize),
    Key(String),
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum Key {
    Entity(NodeId),
    /// A target no entity is named by, such as a missing one or `!activator`.
    Name(String),
}

#[derive(Clone, Debug)]
struct Row {
    link: Link,
    label: String,
    tip: String,
    target: String,
}

#[derive(Clone, Debug)]
struct Node {
    key: Key,
    title: String,
    /// The class, when the title is the entity's name.
    class: String,
    rows: Vec<Row>,
}

impl Node {
    fn rows_top(&self) -> f32 {
        TITLE_H + if self.class.is_empty() { 0.0 } else { CLASS_H }
    }

    fn size(&self) -> Vec2 {
        let rows = self.rows.len() as f32 * ROW_H;
        vec2(WIDTH, self.rows_top() + rows + if self.rows.is_empty() { 0.0 } else { 6.0 })
    }

    /// The row `y` below the node's top.
    fn row_at(&self, y: f32) -> Option<usize> {
        let at = (y - self.rows_top()) / ROW_H;
        (at >= 0.0).then_some(at as usize).filter(|i| *i < self.rows.len())
    }

    fn row_y(&self, row: usize) -> f32 {
        self.rows_top() + (row as f32 + 0.5) * ROW_H
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Wire {
    from: usize,
    row: usize,
    to: usize,
}

#[derive(Debug, Default)]
struct Graph {
    nodes: Vec<Node>,
    wires: Vec<Wire>,
    /// How many entities belong in the graph, shown or not.
    total: usize,
}

fn row(link: Link, name: &str, target: &str, c: Option<&Connection>) -> Row {
    let or = |s: &str, none: &str| if s.is_empty() { none.to_string() } else { s.to_string() };
    let Some(c) = c else {
        return Row { link, label: name.to_string(), tip: format!("The {name} key names {target}"), target: target.to_string() };
    };
    let label = format!("{}: {}", or(&c.output, "(no output)"), or(&c.input, "(no input)"));
    let mut tip = format!("{} on {}", label, or(target, "(no target)"));
    if !c.param.is_empty() {
        tip += &format!("\nParameter {}", c.param);
    }
    if c.delay != 0.0 {
        tip += &format!("\nAfter {} s", c.delay);
    }
    if c.times_to_fire == 1 {
        tip += "\nOnce";
    }
    Row { link, label, tip, target: target.to_string() }
}

/// The entities among and around `selection`: those selected, inside a selected group, or holding a selected brush.
fn entities_of(map: &Map, selection: &BTreeSet<NodeId>) -> BTreeSet<NodeId> {
    let entity = |id: &NodeId| matches!(map.get(*id).map(|n| &n.kind), Some(NodeKind::Entity(_)));
    selection.iter().flat_map(|id| map.subtree(*id).into_iter().chain(map.ancestors(*id))).filter(entity).collect()
}

/// `roots` with every entity a chain of links joins to them, nearest first; without roots, every entity with a link.
fn build(map: &Map, roots: &BTreeSet<NodeId>, class: &dyn Fn(&str) -> Option<EntityClass>) -> Graph {
    let mut classes: BTreeMap<&str, Option<EntityClass>> = BTreeMap::new();
    let mut rows: BTreeMap<NodeId, Vec<Row>> = BTreeMap::new();
    let mut named: BTreeMap<&str, Vec<NodeId>> = BTreeMap::new();
    let mut senders: BTreeMap<String, Vec<NodeId>> = BTreeMap::new();
    let entity = |id: NodeId| map.get(id).and_then(|n| n.kind.entity());
    let name_of = |id: NodeId| entity(id).and_then(|e| e.get("targetname")).filter(|n| !n.is_empty());
    for (id, n) in map.nodes() {
        let NodeKind::Entity(e) = &n.kind else { continue };
        let class = classes.entry(&e.classname).or_insert_with(|| class(&e.classname)).as_ref();
        let outputs = e.connections.iter().enumerate().map(|(i, c)| row(Link::Output(i), &c.output, &c.target, Some(c)));
        let keys = e.properties.iter().filter(|(k, v)| !v.is_empty() && is_link_key(class, k)).map(|(k, v)| row(Link::Key(k.clone()), k, v, None));
        let own: Vec<Row> = outputs.chain(keys).collect();
        for r in &own {
            senders.entry(r.target.clone()).or_default().push(id);
        }
        rows.insert(id, own);
        if let Some(name) = name_of(id) {
            named.entry(name).or_default().push(id);
        }
    }

    let shown: Vec<NodeId> = if roots.is_empty() {
        rows.iter().filter(|(id, own)| !own.is_empty() || name_of(**id).is_some_and(|n| senders.contains_key(n))).map(|(id, _)| *id).collect()
    } else {
        let (mut seen, mut out) = (roots.clone(), Vec::new());
        let (mut reached, mut answered) = (BTreeSet::new(), BTreeSet::new());
        let mut queue: VecDeque<NodeId> = roots.iter().copied().collect();
        while let Some(id) = queue.pop_front() {
            out.push(id);
            let targets = rows.get(&id).into_iter().flatten().filter(|r| reached.insert(r.target.as_str())).filter_map(|r| named.get(r.target.as_str()));
            let mut next: Vec<NodeId> = targets.flatten().copied().collect();
            if let Some(name) = name_of(id).filter(|n| answered.insert(*n)) {
                next.extend(senders.get(name).into_iter().flatten());
            }
            queue.extend(next.into_iter().filter(|n| seen.insert(*n)));
        }
        out
    };

    let mut graph = Graph { total: shown.len(), ..Graph::default() };
    let mut index: BTreeMap<Key, usize> = BTreeMap::new();
    for id in shown.into_iter().take(MAX_NODES) {
        let Some(e) = entity(id) else { continue };
        let (title, class) = name_of(id).map_or((e.classname.clone(), String::new()), |n| (n.to_string(), e.classname.clone()));
        index.insert(Key::Entity(id), graph.nodes.len());
        graph.nodes.push(Node { key: Key::Entity(id), title, class, rows: rows.remove(&id).unwrap_or_default() });
    }
    for from in 0..graph.nodes.len() {
        let targets: Vec<String> = graph.nodes.get(from).map(|n| n.rows.iter().map(|r| r.target.clone()).collect()).unwrap_or_default();
        for (row, target) in targets.into_iter().enumerate().filter(|(_, t)| !t.is_empty()) {
            let ends: Vec<usize> = match named.get(target.as_str()) {
                Some(ids) => ids.iter().filter_map(|id| index.get(&Key::Entity(*id)).copied()).collect(),
                None => {
                    let key = Key::Name(target.clone());
                    if !index.contains_key(&key) && graph.nodes.len() < 2 * MAX_NODES {
                        index.insert(key.clone(), graph.nodes.len());
                        graph.nodes.push(Node { key: key.clone(), title: target, class: String::new(), rows: Vec::new() });
                    }
                    index.get(&key).copied().into_iter().collect()
                }
            };
            let room = MAX_WIRES.saturating_sub(graph.wires.len());
            graph.wires.extend(ends.into_iter().take(room).map(|to| Wire { from, row, to }));
        }
    }
    graph
}

/// Which of `edges` close a cycle, found by walking depth first from the nodes nothing leads to.
fn back_edges(out: &[Vec<usize>], starts: impl Iterator<Item = usize>) -> BTreeSet<(usize, usize)> {
    let mut back = BTreeSet::new();
    let (mut open, mut done) = (vec![false; out.len()], vec![false; out.len()]);
    for start in starts {
        let mut stack = vec![(start, 0usize)];
        while let Some((n, next)) = stack.pop() {
            if next == 0 {
                if done[n] || open[n] {
                    continue;
                }
                open[n] = true;
            }
            match out[n].get(next) {
                Some(&to) => {
                    stack.push((n, next + 1));
                    if open[to] {
                        back.insert((n, to));
                    } else if !done[to] {
                        stack.push((to, 0));
                    }
                }
                None => {
                    open[n] = false;
                    done[n] = true;
                }
            }
        }
    }
    back
}

/// Where each node goes: columns by how many links lead to it, one block for each set of joined nodes, blocks packed in rows.
fn layout(graph: &Graph) -> Vec<Pos2> {
    let n = graph.nodes.len();
    let links: BTreeSet<(usize, usize)> = graph.wires.iter().filter(|w| w.from != w.to && w.from < n && w.to < n).map(|w| (w.from, w.to)).collect();
    let mut out = vec![Vec::new(); n];
    let mut leading = vec![0usize; n];
    for (a, b) in &links {
        out[*a].push(*b);
        leading[*b] += 1;
    }
    let back = back_edges(&out, (0..n).filter(|i| leading[*i] == 0).chain(0..n));

    let mut before = vec![Vec::new(); n];
    for (a, b) in links.iter().filter(|l| !back.contains(l)) {
        before[*b].push(*a);
    }
    let mut waiting: Vec<usize> = before.iter().map(Vec::len).collect();
    let mut depth = vec![0usize; n];
    let mut ready: VecDeque<usize> = (0..n).filter(|i| waiting[*i] == 0).collect();
    while let Some(i) = ready.pop_front() {
        for &to in out[i].iter().filter(|to| !back.contains(&(i, **to))) {
            depth[to] = depth[to].max(depth[i] + 1);
            waiting[to] -= 1;
            if waiting[to] == 0 {
                ready.push_back(to);
            }
        }
    }

    let mut touching = out;
    for (a, b) in &links {
        touching[*b].push(*a);
    }
    let mut at = vec![Pos2::ZERO; n];
    let mut seen = vec![false; n];
    let mut blocks: Vec<(Vec<usize>, Vec2)> = Vec::new();
    for start in 0..n {
        if std::mem::replace(&mut seen[start], true) {
            continue;
        }
        let (mut members, mut k) = (vec![start], 0);
        while let Some(&i) = members.get(k) {
            k += 1;
            members.extend(touching[i].iter().filter(|j| !std::mem::replace(&mut seen[**j], true)));
        }
        let mut columns: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for &i in &members {
            columns.entry(depth[i]).or_default().push(i);
        }
        let height = |c: &[usize]| c.iter().map(|i| graph.nodes[*i].size().y + GAP.y).sum::<f32>() - GAP.y;
        let tall = columns.values().map(|c| height(c)).fold(0.0, f32::max);
        for (d, column) in &mut columns {
            let near = |i: &usize| before[*i].iter().map(|b| at[*b].y).sum::<f32>() / before[*i].len().max(1) as f32;
            column.sort_by(|a, b| near(a).total_cmp(&near(b)).then(a.cmp(b)));
            let mut y = (tall - height(column)) / 2.0;
            for &i in column.iter() {
                at[i] = pos2(*d as f32 * (WIDTH + GAP.x), y);
                y += graph.nodes[i].size().y + GAP.y;
            }
        }
        let wide = columns.keys().next_back().map_or(0.0, |d| *d as f32 * (WIDTH + GAP.x) + WIDTH);
        blocks.push((members, vec2(wide, tall)));
    }

    let area: f32 = blocks.iter().map(|(_, s)| (s.x + GAP.x) * (s.y + 2.0 * GAP.y)).sum();
    let limit = (area * 1.6).sqrt().max(blocks.iter().map(|(_, s)| s.x).fold(0.0, f32::max));
    let (mut corner, mut shelf) = (Vec2::ZERO, 0.0f32);
    for (members, size) in blocks {
        if corner.x > 0.0 && corner.x + size.x > limit {
            corner = vec2(0.0, corner.y + shelf + 2.0 * GAP.y);
            shelf = 0.0;
        }
        for i in members {
            at[i] += corner;
        }
        corner.x += size.x + GAP.x;
        shelf = shelf.max(size.y);
    }
    at
}

/// `base` with the lowest number that makes a name no entity has yet.
fn free_name(map: &Map, base: &str) -> String {
    let names: BTreeSet<String> = mapcraft_engine::target_names(map).into_iter().map(str::to_lowercase).collect();
    (1usize..).map(|i| format!("{base}_{i}")).find(|n| !names.contains(&n.to_lowercase())).unwrap_or_default()
}

/// Wires `from` to `to` in one undo step, naming `to` when it has no name, and returns the connection's index.
///
/// The new output copies the name of connection `like`, or fills that one in when it has no target yet.
fn connect(s: &mut Session, from: NodeId, like: Option<usize>, to: &Key, class: Option<&EntityClass>) -> Result<usize, EngineError> {
    let gone = || EngineError::Argument("that entity is no longer in the map".into());
    let entity = |s: &Session, id: NodeId| match s.map.get(id).map(|n| &n.kind) {
        Some(NodeKind::Entity(e)) => Ok(e.clone()),
        _ => Err(gone()),
    };
    let mut source = entity(s, from)?;
    let mut e = s.map.edit();
    let target = match to {
        Key::Name(name) => name.clone(),
        Key::Entity(id) => {
            let mut ent = entity(s, *id)?;
            match ent.get("targetname").filter(|n| !n.is_empty()) {
                Some(name) => name.to_string(),
                None => {
                    let name = free_name(&s.map, &ent.classname);
                    ent.set("targetname", name.clone());
                    if *id == from {
                        source.set("targetname", name.clone());
                    }
                    e.set_kind(*id, NodeKind::Entity(ent))?;
                    name
                }
            }
        }
    };
    let index = match like.and_then(|i| Some((i, source.connections.get_mut(i)?))) {
        Some((i, c)) if c.target.is_empty() => {
            c.target = target;
            i
        }
        copied => {
            let mut c = new_connection(class, target);
            if let Some((_, old)) = copied {
                c.output.clone_from(&old.output);
            }
            source.connections.push(c);
            source.connections.len() - 1
        }
    };
    e.set_kind(from, NodeKind::Entity(source))?;
    let c = e.finish();
    s.apply("Connect entities", c);
    Ok(index)
}

/// Removes the output or key a wire stands for.
fn disconnect(s: &mut Session, from: NodeId, link: &Link) -> Result<(), EngineError> {
    let Some(NodeKind::Entity(e)) = s.map.get(from).map(|n| &n.kind) else { return Ok(()) };
    let mut e: Entity = e.clone();
    match link {
        Link::Output(i) if *i < e.connections.len() => drop(e.connections.remove(*i)),
        Link::Output(_) => return Ok(()),
        Link::Key(k) => drop(e.remove(k)),
    }
    s.set_kind(from, NodeKind::Entity(e), "Remove connection", None)
}

pub(crate) struct LogicView {
    /// The graph fills the center of the window in place of the views.
    pub(crate) active: bool,
    graph: Option<Rc<Graph>>,
    /// The entities the graph is about, empty for the whole map.
    roots: BTreeSet<NodeId>,
    /// The selection last seen, so one made in the graph does not change what the graph shows.
    selection: BTreeSet<NodeId>,
    placed: BTreeMap<Key, Pos2>,
    /// The nodes of `placed` the user put there.
    moved: BTreeSet<Key>,
    picked: Option<(NodeId, Link)>,
    /// The entity a new wire is being pulled from, and the output it copies.
    pulling: Option<(NodeId, Option<usize>)>,
    center: Pos2,
    zoom: f32,
    fit: bool,
}

impl Default for LogicView {
    fn default() -> Self {
        Self {
            active: false,
            graph: None,
            roots: BTreeSet::new(),
            selection: BTreeSet::new(),
            placed: BTreeMap::new(),
            moved: BTreeSet::new(),
            picked: None,
            pulling: None,
            center: Pos2::ZERO,
            zoom: 1.0,
            fit: true,
        }
    }
}

impl LogicView {
    /// The map changed, so the graph is read from it again when next shown.
    pub(crate) fn changed(&mut self) {
        self.graph = None;
    }

    /// The connection picked in the graph when `selection` is just the entity it leaves.
    pub(crate) fn marked(&self, selection: &BTreeSet<NodeId>) -> Option<usize> {
        match &self.picked {
            Some((id, Link::Output(i))) if self.active && selection.len() == 1 && selection.contains(id) => Some(*i),
            _ => None,
        }
    }

    fn show(&mut self, roots: BTreeSet<NodeId>) {
        self.roots = roots;
        self.arrange();
    }

    /// Lays the nodes the user has not moved out again, and fits them all in view.
    fn arrange(&mut self) {
        self.placed.retain(|k, _| self.moved.contains(k));
        self.graph = None;
        self.fit = true;
    }

    fn position(&self, key: &Key) -> Pos2 {
        self.placed.get(key).copied().unwrap_or_default()
    }

    fn screen(&self, rect: Rect, p: Pos2) -> Pos2 {
        rect.center() + (p - self.center) * self.zoom
    }

    fn fit_in(&mut self, rect: Rect, graph: &Graph) {
        let all = graph.nodes.iter().map(|n| Rect::from_min_size(self.position(&n.key), n.size())).reduce(|a, b| a.union(b));
        if let Some(all) = all {
            let room = rect.size() / all.expand(40.0).size();
            self.center = all.center();
            self.zoom = room.min_elem().clamp(*ZOOM.start(), 1.0);
        }
        self.fit = false;
    }
}

/// `text` on one line `width` wide at most, its left middle at `at`.
fn line(painter: &egui::Painter, at: Pos2, text: &str, size: f32, color: Color32, width: f32) {
    if size < MIN_TEXT {
        return;
    }
    // Half point steps, so zooming does not fill the font atlas with sizes.
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), FontId::proportional((size * 2.0).round() / 2.0), color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(width.max(1.0));
    let galley = painter.layout_job(job);
    painter.galley(at - vec2(0.0, galley.size().y / 2.0), galley, color);
}

/// The curve of a wire; one that leads back dips under the nodes between instead of running through them.
fn link_shape(from: Pos2, to: Pos2, color: Color32, zoom: f32) -> CubicBezierShape {
    if to.x > from.x {
        return wire_shape(from, to, color);
    }
    let (out, dip) = (70.0 * zoom, 90.0 * zoom + (from.x - to.x) * 0.12);
    let low = from.y.max(to.y) + dip;
    let points = [from, pos2(from.x + out, low), pos2(to.x - out, low), to];
    CubicBezierShape::from_points_stroke(points, false, Color32::TRANSPARENT, Stroke::new(2.0, color))
}

impl MapCraftApp {
    pub(crate) fn logic_active(&self) -> bool {
        self.logic.active && !self.shader_editor.is_active()
    }

    pub(crate) fn toggle_logic(&mut self) {
        self.logic.active = !self.logic_active();
        self.shader_editor.show_viewport();
    }

    fn logic_graph(&mut self) -> Rc<Graph> {
        if self.logic.selection != self.session.selection {
            self.logic.selection.clone_from(&self.session.selection);
            self.logic.picked = None;
            let roots = entities_of(&self.session.map, &self.session.selection);
            if roots != self.logic.roots {
                self.logic.show(roots);
            }
        }
        if let Some(g) = &self.logic.graph {
            return g.clone();
        }
        let graph = Rc::new(build(&self.session.map, &self.logic.roots, &|c| self.project.game.class(c)));
        if graph.nodes.iter().any(|n| !self.logic.placed.contains_key(&n.key)) {
            let moved = &self.logic.moved;
            self.logic.placed.retain(|k, _| moved.contains(k));
            for (node, at) in graph.nodes.iter().zip(layout(&graph)) {
                self.logic.placed.entry(node.key.clone()).or_insert(at);
            }
        }
        self.logic.graph = Some(graph.clone());
        graph
    }

    /// Selects `id` in the map, leaving what the graph shows as it is.
    fn logic_select(&mut self, id: NodeId, link: Option<Link>) {
        self.session.selection = BTreeSet::from([id]);
        self.logic.selection.clone_from(&self.session.selection);
        self.logic.picked = link.map(|l| (id, l));
        self.mark_changed();
    }

    fn logic_bar(&mut self, ui: &mut egui::Ui, graph: &Graph) {
        ui.horizontal(|ui| {
            if ui.add(crate::icons::button(Some("expand"), "Fit")).on_hover_text("Fit the graph in the view  (F)").clicked() {
                self.logic.fit = true;
            }
            if ui.add(crate::icons::button(Some("list_unordered"), "Arrange")).on_hover_text("Put every node back in columns").clicked() {
                self.logic.moved.clear();
                self.logic.arrange();
            }
            let narrowed = !self.logic.roots.is_empty();
            let tip = "Show every entity with an output or a target, not just those linked to the selection";
            if ui.add_enabled(narrowed, crate::icons::button(Some("map"), "Whole map")).on_hover_text(tip).clicked() {
                self.logic.show(BTreeSet::new());
            }
            let count = |n: usize, one: &str, many: &str| format!("{n} {}", if n == 1 { one } else { many });
            let text = format!("{}, {}", count(graph.total, "entity", "entities"), count(graph.wires.len(), "link", "links"));
            ui.label(egui::RichText::new(text).color(TEXT_WEAK));
            if graph.total > MAX_NODES {
                ui.label(egui::RichText::new(format!("Only the first {MAX_NODES} show; select some entities to see theirs")).color(WARN));
            } else if graph.wires.len() >= MAX_WIRES {
                ui.label(egui::RichText::new(format!("Only the first {MAX_WIRES} links show; select some entities to see theirs")).color(WARN));
            }
        });
    }

    /// The tab's content: the bar, then the graph.
    pub(crate) fn logic_view(&mut self, ui: &mut egui::Ui) {
        let graph = self.logic_graph();
        egui::Frame::new().inner_margin(egui::Margin::symmetric(8, 2)).show(ui, |ui| self.logic_bar(ui, &graph));
        let rect = ui.available_rect_before_wrap();
        if !rect.is_positive() {
            return;
        }
        ui.painter().rect_filled(rect, 0.0, BG);
        if self.logic.fit {
            self.logic.fit_in(rect, &graph);
        }
        ui.scope_builder(egui::UiBuilder::new().id_salt("logic-graph").max_rect(rect), |ui| {
            ui.set_clip_rect(rect.intersect(ui.clip_rect()));
            self.logic_canvas(ui, rect, &graph);
        });
        if graph.nodes.is_empty() {
            let text = "No entity here has an output or names another one.\nSelect two or more, then drag from the ring beside one to another to connect them.";
            ui.put(rect, egui::Label::new(egui::RichText::new(text).size(14.0).color(TEXT_WEAK)).halign(egui::Align::Center).selectable(false));
        }
    }

    fn logic_canvas(&mut self, ui: &mut egui::Ui, rect: Rect, graph: &Graph) {
        let canvas = ui.interact(rect, ui.id().with("canvas"), Sense::click_and_drag());
        self.logic_input(ui, rect);
        let zoom = self.logic.zoom;
        let boxes: Vec<Rect> = graph.nodes.iter().map(|n| Rect::from_min_size(self.logic.screen(rect, self.logic.position(&n.key)), n.size() * zoom)).collect();
        let marked = self.logic.picked.clone();
        let picked =
            |n: &Node, row: usize| matches!((&marked, &n.key, n.rows.get(row)), (Some((id, link)), Key::Entity(of), Some(r)) if id == of && *link == r.link);
        let chosen = |i: usize| matches!(graph.nodes.get(i).map(|n| &n.key), Some(Key::Entity(id)) if self.session.selection.contains(id));
        let any = (0..graph.nodes.len()).any(chosen);

        let pointer = ui.input(|i| i.pointer.latest_pos());
        let clicked = canvas.clicked_by(PointerButton::Primary).then_some(pointer).flatten();
        let mut hit: Option<(f32, usize)> = None;
        let mut on_top = None;
        for (w, wire) in graph.wires.iter().enumerate() {
            let (Some(node), Some(from), Some(to)) = (graph.nodes.get(wire.from), boxes.get(wire.from), boxes.get(wire.to)) else { continue };
            let start = pos2(from.right(), from.top() + node.row_y(wire.row) * zoom);
            let end = pos2(to.left(), to.top() + TITLE_H / 2.0 * zoom);
            let missing = matches!(graph.nodes.get(wire.to).map(|n| &n.key), Some(Key::Name(n)) if is_missing(n));
            let base = match node.rows.get(wire.row).map(|r| &r.link) {
                _ if missing => ERROR,
                Some(Link::Output(_)) => WARN,
                _ => TEXT_WEAK,
            };
            let near = !any || chosen(wire.from) || chosen(wire.to);
            let shape = link_shape(start, end, if near { base } else { base.gamma_multiply(0.35) }, zoom);
            if !shape.visual_bounding_rect().intersects(rect) {
                continue;
            }
            if let Some(p) = clicked {
                let points: Vec<Pos2> = (0..=24).map(|k| shape.sample(k as f32 / 24.0)).collect();
                let d = points.iter().zip(points.iter().skip(1)).map(|(a, b)| segment_distance(p, *a, *b)).fold(f32::INFINITY, f32::min);
                if d < 7.0 && hit.is_none_or(|(best, _)| d < best) {
                    hit = Some((d, w));
                }
            }
            if picked(node, wire.row) {
                on_top = Some(CubicBezierShape { stroke: Stroke::new(3.5, ACCENT).into(), ..shape });
            } else {
                ui.painter().add(shape);
            }
        }
        ui.painter().extend(on_top.map(egui::Shape::from));

        let mut select = hit.and_then(|(_, w)| {
            let wire = graph.wires.get(w)?;
            let node = graph.nodes.get(wire.from)?;
            let Key::Entity(id) = node.key else { return None };
            Some((id, node.rows.get(wire.row).map(|r| r.link.clone())))
        });
        if clicked.is_some() && select.is_none() {
            self.logic.picked = None;
        }

        for (i, (node, r)) in graph.nodes.iter().zip(&boxes).enumerate() {
            if !r.expand(12.0).intersects(rect) {
                continue;
            }
            let id = ui.id().with(&node.key);
            let body = ui.interact(*r, id, Sense::click_and_drag());
            body.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, format!("Logic node {}", node.title)));
            let row = pointer.filter(|p| r.contains(*p)).and_then(|p| node.row_at((p.y - r.top()) / zoom.max(1e-3)));
            if let Key::Entity(of) = node.key
                && body.clicked_by(PointerButton::Primary)
            {
                select = Some((of, row.and_then(|k| node.rows.get(k)).map(|r| r.link.clone())));
            }
            if body.dragged_by(PointerButton::Primary) {
                let at = self.logic.position(&node.key) + body.drag_delta() / zoom.max(1e-3);
                self.logic.placed.insert(node.key.clone(), at);
                self.logic.moved.insert(node.key.clone());
            }
            let selected = chosen(i);
            let target = self.logic.pulling.is_some_and(|(from, _)| node.key != Key::Entity(from)) && pointer.is_some_and(|p| r.contains(p));
            self.draw_logic_node(ui, node, *r, selected || target, |row| picked(node, row));
            if let Key::Entity(of) = node.key
                && zoom > MIN_DETAIL
            {
                let ports = std::iter::once((None, TITLE_H / 2.0))
                    .chain(node.rows.iter().enumerate().filter_map(|(k, r)| if let Link::Output(o) = r.link { Some((Some(o), node.row_y(k))) } else { None }));
                for (like, y) in ports {
                    let at = pos2(r.right(), r.top() + y * zoom);
                    if !rect.y_range().contains(at.y) {
                        continue;
                    }
                    let port = ui.interact(Rect::from_center_size(at, Vec2::splat((16.0 * zoom).max(8.0))), id.with(("port", like)), Sense::click_and_drag());
                    let color = if port.hovered() || self.logic.pulling == Some((of, like)) { Color32::WHITE } else { ACCENT };
                    ui.painter().circle(at, 4.5 * zoom, if like.is_none() { PANEL } else { color }, Stroke::new(1.5, color));
                    if port.drag_started_by(PointerButton::Primary) {
                        self.logic.pulling = Some((of, like));
                    }
                    port.on_hover_text("Drag to another entity to connect them");
                }
            }
            if body.hovered() {
                let tip = row.and_then(|k| node.rows.get(k)).map_or_else(|| node_tip(node), |r| r.tip.clone());
                body.on_hover_text_at_pointer(tip);
            }
        }

        if let Some((from, like)) = self.logic.pulling {
            let node = graph.nodes.iter().position(|n| n.key == Key::Entity(from));
            if let (Some((node, r)), Some(p)) = (node.and_then(|i| Some((graph.nodes.get(i)?, boxes.get(i)?))), pointer) {
                let row = like.and_then(|o| node.rows.iter().position(|r| r.link == Link::Output(o)));
                let y = row.map_or(TITLE_H / 2.0, |k| node.row_y(k));
                ui.painter().add(wire_shape(pos2(r.right(), r.top() + y * zoom), p, Color32::WHITE));
            }
            if ui.input(|i| !i.pointer.primary_down()) {
                self.logic.pulling = None;
                // The last node drawn is on top, and nodes run on unseen behind the side panels.
                let over = pointer.filter(|p| rect.contains(*p)).and_then(|p| graph.nodes.iter().zip(&boxes).rev().find(|(_, r)| r.contains(p)));
                if let Some((node, _)) = over.filter(|(n, _)| n.key != Key::Entity(from)) {
                    self.logic_connect(from, like, &node.key);
                }
            }
        }
        if let Some((id, link)) = select {
            self.logic_select(id, link);
        }
    }

    fn draw_logic_node(&self, ui: &egui::Ui, node: &Node, r: Rect, lit: bool, picked: impl Fn(usize) -> bool) {
        let zoom = self.logic.zoom;
        let painter = ui.painter();
        let round = 4.0 * zoom;
        let kind = if let Key::Entity(id) = node.key { self.session.map.get(id).map(|n| &n.kind) } else { None };
        let (icon, color) = match (kind, &node.key) {
            (Some(kind), _) => crate::inspect::node_icon_for(&self.project, kind),
            (None, Key::Name(n)) if is_missing(n) => ("danger", ERROR),
            _ => ("reticle", TEXT_WEAK),
        };
        painter.rect_filled(r, round, PANEL);
        painter.rect_filled(Rect::from_min_size(r.min, vec2(r.width(), node.rows_top() * zoom)), round, HEADER);
        painter.rect_stroke(r, round, if lit { Stroke::new(2.0, ACCENT) } else { Stroke::new(1.0, LINE) }, StrokeKind::Outside);
        let at = |x: f32, y: f32| r.min + vec2(x, y) * zoom;
        if zoom > MIN_DETAIL {
            crate::icons::paint(ui, icon, Rect::from_center_size(at(16.0, TITLE_H / 2.0), Vec2::splat(16.0 * zoom)), 16.0 * zoom, color);
        }
        line(painter, at(30.0, TITLE_H / 2.0), &node.title, 13.5 * zoom, color, (WIDTH - 44.0) * zoom);
        line(painter, at(30.0, TITLE_H + 4.0), &node.class, 11.0 * zoom, TEXT_WEAK, (WIDTH - 44.0) * zoom);
        for (k, row) in node.rows.iter().enumerate() {
            let y = node.row_y(k);
            if !ui.clip_rect().y_range().contains(at(0.0, y).y) {
                continue;
            }
            if picked(k) {
                painter.rect_filled(Rect::from_min_max(at(2.0, y - ROW_H / 2.0), at(WIDTH - 2.0, y + ROW_H / 2.0)), round, crate::chrome::ACCENT_DIM);
            }
            let color = if matches!(row.link, Link::Key(_)) || row.target.is_empty() { TEXT_WEAK } else { TEXT };
            line(painter, at(12.0, y), &row.label, 12.0 * zoom, color, (WIDTH - 26.0) * zoom);
        }
    }

    /// Pans, zooms and answers the graph's own keys.
    fn logic_input(&mut self, ui: &egui::Ui, rect: Rect) {
        if ui.rect_contains_pointer(rect) {
            let (scroll, at) = ui.ctx().input_mut(|i| (std::mem::take(&mut i.smooth_scroll_delta).y, i.pointer.latest_pos()));
            if let Some(at) = at.filter(|_| scroll != 0.0) {
                let under = self.logic.center + (at - rect.center()) / self.logic.zoom;
                self.logic.zoom = (self.logic.zoom * (scroll / 200.0).exp()).clamp(*ZOOM.start(), *ZOOM.end());
                self.logic.center = under - (at - rect.center()) / self.logic.zoom;
            }
        }
        let pan = ui.input(|i| {
            let held = i.pointer.middle_down() || i.pointer.secondary_down();
            (held && i.pointer.press_origin().is_some_and(|p| rect.contains(p))).then(|| i.pointer.delta())
        });
        if let Some(d) = pan {
            self.logic.center -= d / self.logic.zoom;
        }
        if ui.ctx().egui_wants_keyboard_input() {
            return;
        }
        let pressed = |k| ui.ctx().input_mut(|i| i.consume_key(egui::Modifiers::NONE, k));
        if pressed(egui::Key::F) {
            self.logic.fit = true;
        }
        if pressed(egui::Key::Escape) && self.logic.pulling.take().is_none() {
            self.logic.picked = None;
        }
        if pressed(egui::Key::Delete) {
            self.logic_disconnect();
        }
    }

    fn logic_connect(&mut self, from: NodeId, like: Option<usize>, to: &Key) {
        let class = self.session.map.get(from).and_then(|n| n.kind.entity()).and_then(|e| self.project.game.class(&e.classname));
        match connect(&mut self.session, from, like, to, class.as_ref()) {
            Ok(i) => {
                self.logic_select(from, Some(Link::Output(i)));
                self.status = "Connected; pick the output and its input in the inspector's Outputs section".into();
            }
            Err(e) => self.status = e.to_string(),
        }
    }

    fn logic_disconnect(&mut self) {
        let Some((from, link)) = self.logic.picked.take() else {
            self.status = "Click a link in the graph first, then press Delete to remove it".into();
            return;
        };
        // What the link led to stays in view, to be linked again.
        if let Some(g) = self.logic.graph.as_ref().filter(|_| !self.logic.roots.is_empty()) {
            self.logic.roots.extend(g.nodes.iter().filter_map(|n| if let Key::Entity(id) = n.key { Some(id) } else { None }));
        }
        match disconnect(&mut self.session, from, &link) {
            Ok(()) => self.status = "Removed the link".into(),
            Err(e) => self.status = e.to_string(),
        }
        self.mark_changed();
    }
}

/// Whether target `name` should be an entity's; `!activator` and wildcards never are.
fn is_missing(name: &str) -> bool {
    mapcraft_engine::is_unresolved(&BTreeSet::new(), name)
}

fn node_tip(node: &Node) -> String {
    match &node.key {
        Key::Name(n) if is_missing(n) => format!("No entity is named {n}"),
        Key::Name(n) => format!("{n} is settled while the game runs"),
        Key::Entity(_) if node.class.is_empty() => node.title.clone(),
        Key::Entity(_) => format!("{} ({})", node.title, node.class),
    }
}

#[cfg(test)]
mod tests {
    use mapcraft_map::ROOT;

    use super::*;

    /// A session with one `test_relay` for each `(name, targets)`, and their ids.
    fn relays(of: &[(&str, &[&str])]) -> (Session, Vec<NodeId>) {
        let mut s = Session::default();
        let mut e = s.map.edit();
        let mut ids = Vec::new();
        for (name, targets) in of {
            let mut ent = Entity::new("test_relay");
            if !name.is_empty() {
                ent.set("targetname", *name);
            }
            ent.connections = targets.iter().map(|t| Connection { output: "OnTrigger".into(), ..new_connection(None, t.to_string()) }).collect();
            ids.push(e.insert(ROOT, NodeKind::Entity(ent)).unwrap());
        }
        let c = e.finish();
        s.apply("setup", c);
        (s, ids)
    }

    fn graph(s: &Session, roots: &[NodeId]) -> Graph {
        build(&s.map, &roots.iter().copied().collect(), &|_| None)
    }

    fn ends(g: &Graph) -> Vec<(&str, &str)> {
        g.wires.iter().map(|w| (g.nodes[w.from].title.as_str(), g.nodes[w.to].title.as_str())).collect()
    }

    #[test]
    fn shared_names_missing_targets_and_scope() {
        let (s, ids) = relays(&[("a", &["door", "gone", "!activator"]), ("door", &[]), ("door", &[]), ("alone", &[]), ("b", &["c"]), ("c", &[])]);
        let g = graph(&s, &[]);
        assert_eq!(ends(&g), [("a", "door"), ("a", "door"), ("a", "gone"), ("a", "!activator"), ("b", "c")]);
        assert_eq!(g.total, 5, "an entity with no links is left out, and names without an entity are not counted");
        assert!(g.nodes.iter().any(|n| n.key == Key::Name("gone".into())));
        assert!(is_missing("gone") && !is_missing("!activator"));

        let near = graph(&s, &[ids[1]]);
        assert_eq!(near.total, 3, "a door reaches the relay that opens it, and the other door through that");
        assert_eq!(graph(&s, &[ids[3]]).nodes.len(), 1, "a selected entity shows even with no links");
    }

    #[test]
    fn keys_naming_an_entity_are_links() {
        let (mut s, ids) = relays(&[("a", &[]), ("b", &[])]);
        let mut e = Entity::new("path_corner");
        e.set("targetname", "a");
        e.set("target", "b");
        s.set_kind(ids[0], NodeKind::Entity(e), "edit", None).unwrap();
        let g = graph(&s, &[]);
        assert_eq!(ends(&g), [("a", "b")]);
        disconnect(&mut s, ids[0], &g.nodes[0].rows[0].link).unwrap();
        assert!(graph(&s, &[]).wires.is_empty());
    }

    #[test]
    fn cycles_lay_out_in_columns_without_overlaps() {
        let (s, _) = relays(&[("a", &["b"]), ("b", &["c", "b"]), ("c", &["a", "d"]), ("d", &[]), ("x", &["y"]), ("y", &["x"])]);
        let g = graph(&s, &[]);
        assert_eq!(g.wires.len(), 7);
        let at = layout(&g);
        let column = |t: &str| g.nodes.iter().position(|n| n.title == t).map(|i| at[i].x).unwrap();
        assert!(column("a") < column("b") && column("b") < column("c") && column("c") < column("d"));
        let boxes: Vec<Rect> = g.nodes.iter().zip(&at).map(|(n, p)| Rect::from_min_size(*p, n.size())).collect();
        for (i, a) in boxes.iter().enumerate() {
            assert!(boxes.iter().skip(i + 1).all(|b| !a.intersects(*b)), "node {i} overlaps another");
        }
    }

    #[test]
    fn big_maps_are_capped() {
        let names: Vec<String> = (0..MAX_NODES + 50).map(|i| format!("e{i}")).collect();
        let targets: Vec<Vec<&str>> = (0..names.len()).map(|i| names.get(i + 1).map(String::as_str).into_iter().collect()).collect();
        let of: Vec<(&str, &[&str])> = names.iter().zip(&targets).map(|(n, t)| (n.as_str(), t.as_slice())).collect();
        let (s, _) = relays(&of);
        let g = graph(&s, &[]);
        assert_eq!((g.nodes.len(), g.total), (MAX_NODES, MAX_NODES + 50));
        assert_eq!(layout(&g).len(), MAX_NODES);
    }

    #[test]
    fn connecting_names_an_unnamed_target_in_one_step() {
        let (mut s, ids) = relays(&[("a", &[""]), ("", &[]), ("test_relay_1", &[])]);
        let of = |s: &Session, i: usize| s.map.get(ids[i]).and_then(|n| n.kind.entity()).cloned().unwrap();
        let before = (of(&s, 0), of(&s, 1));
        assert_eq!(connect(&mut s, ids[0], Some(0), &Key::Entity(ids[1]), None).unwrap(), 0, "an output with no target is filled in");
        assert_eq!(of(&s, 1).get("targetname"), Some("test_relay_2"), "a name no entity has");
        assert_eq!(of(&s, 0).connections[0].target, "test_relay_2");
        s.undo();
        assert_eq!((of(&s, 0), of(&s, 1)), before, "one undo takes back the connection and the name");
        s.redo();
        assert_eq!(connect(&mut s, ids[0], Some(0), &Key::Entity(ids[2]), None).unwrap(), 1);
        let c = of(&s, 0).connections[1].clone();
        assert_eq!((c.output.as_str(), c.target.as_str()), ("OnTrigger", "test_relay_1"), "a new output takes the name of the one it was pulled from");
        disconnect(&mut s, ids[0], &Link::Output(0)).unwrap();
        assert_eq!(of(&s, 0).connections, [c]);
    }
}
