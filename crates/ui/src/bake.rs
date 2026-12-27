//! Baked lighting for the Lit view: an SDK's bake profile compiles the map in the background, and the
//! plugin that reads the result gives back the compiled faces with their lightmaps.

use std::collections::{BTreeMap, BTreeSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

use mapcraft_map::{Map, NodeId};
use mapcraft_render::{Bake, BakePart, Picture, RenderMode};

use crate::app::MapCraftApp;

/// How long edits pause before the Lit view bakes again.
const SETTLE: Duration = Duration::from_millis(600);

#[derive(Default)]
pub(crate) struct BakeState {
    /// The last change to the scene, which a bake waits to settle.
    changed: Option<Instant>,
    job: Option<Job>,
    /// The export the shown bake, or the last one that failed, was made from.
    baked: Option<Vec<u8>>,
    /// The open map the shown bake belongs to, and its file.
    map: Option<(u64, Option<PathBuf>)>,
    /// [`brush_print`] of the brushes on screen, and of those the shown bake was made from.
    brushes: u64,
    /// Each brush's share of `brushes`, so an edit rereads only the brushes it wrote.
    prints: BTreeMap<NodeId, u64>,
    shown: Option<u64>,
    native: Option<Native>,
    /// [`mapcraft_light::fingerprint`] of the map the last native bake started from.
    print: Option<u64>,
    /// [`mapcraft_light::fingerprint`] of the map the Lit view's bake was made from.
    shown_print: Option<u64>,
    /// The map has changed since the shown bake, so its lighting is out of date.
    lighting_stale: bool,
    /// A compile profile waiting for the full bake to finish before it packs the map.
    pub(crate) then_compile: Option<usize>,
    /// A full bake asked for while a draft ran; it starts once the draft stops.
    queued: bool,
    /// What the last finished native bake did, until the `bake_lighting` tool reports it.
    last: Option<String>,
    /// Each material's albedo, kept until the material changes.
    albedo: std::collections::HashMap<String, [f32; 3]>,
    /// The light each material of the map gave off when its fingerprint was last taken.
    glow: Glow,
}

type Glow = std::collections::HashMap<String, [f32; 3]>;

/// The first of `files` that holds compiled lightmaps.
fn read_vrad(files: &[PathBuf]) -> Option<mapcraft_light::vrad::Vrad> {
    files.iter().find_map(|f| std::fs::read(f).ok().and_then(|b| mapcraft_light::vrad::Vrad::read(&b)))
}

/// The lightmaps a ported map was compiled with, kept in its asset folder; faces they still fit bake from them.
pub(crate) const LIGHT_FILE: &str = "compiled.lighting";
/// What ports made before v0.9.5 call [`LIGHT_FILE`].
const OLD_LIGHT_FILE: &str = "vrad.lighting";

/// The compiled lightmaps an asset folder holds.
pub(crate) fn light_file(assets: &std::path::Path) -> Option<PathBuf> {
    [LIGHT_FILE, OLD_LIGHT_FILE].iter().map(|f| assets.join(f)).find(|f| f.is_file())
}

/// `material` as the bake's fingerprint reads it: by the light it gives off.
fn glowing(glow: &Glow, material: &str) -> mapcraft_light::Surface {
    mapcraft_light::Surface { emission: glow.get(material).copied().unwrap_or_default(), ..Default::default() }
}

/// A picture's average color, linear.
fn average(p: &mapcraft_render::Picture) -> [f32; 3] {
    // An odd step, as an even one lands on the same few columns of every row.
    let px: Vec<&[u8; 4]> = p.rgba.as_chunks::<4>().0.iter().step_by((p.rgba.len() / 4 / 4096).max(1) | 1).collect();
    let n = px.len().max(1) as f32;
    [0, 1, 2].map(|k| px.iter().map(|c| (f32::from(c[k]) / 255.0).powf(2.2)).sum::<f32>() / n)
}

/// A bake by MapCraft's own baker, running on its own thread.
struct Native {
    /// The open map it bakes, and that map's file.
    map: (u64, Option<PathBuf>),
    job: std::thread::JoinHandle<Result<(mapcraft_light::Lightmap, Vec<String>, Bake), mapcraft_light::BakeError>>,
    progress: Arc<mapcraft_light::Progress>,
    manual: bool,
    brushes: u64,
    print: u64,
}

impl BakeState {
    pub(crate) fn changed(&mut self) {
        self.changed = Some(Instant::now());
    }

    /// Forgets how `material` takes and gives light, or every material with `None`, so the next bake reads it again.
    pub(crate) fn material_changed(&mut self, material: Option<&str>) {
        match material {
            Some(m) => {
                self.albedo.remove(m);
                self.glow.remove(m);
            }
            None => {
                self.albedo.clear();
                self.glow.clear();
            }
        }
        self.print = None;
        self.changed();
    }

    /// Notes the brushes on screen, rereading only the nodes of `touched` when the rest are as last noted; true while they differ from those the shown bake was made from.
    pub(crate) fn stale(&mut self, map: &Map, touched: Option<&BTreeSet<NodeId>>) -> bool {
        let Some(touched) = touched else {
            self.prints = map.nodes().filter_map(|(id, n)| Some((id, one_print(id, n.kind.brush()?)))).collect();
            self.brushes = self.prints.values().fold(0, |sum, p| sum.wrapping_add(*p));
            return self.shown.is_some_and(|b| b != self.brushes);
        };
        for id in touched {
            let new = map.get(*id).and_then(|n| n.kind.brush()).map(|b| one_print(*id, b));
            let old = match new {
                Some(p) => self.prints.insert(*id, p),
                None => self.prints.remove(id),
            };
            self.brushes = self.brushes.wrapping_sub(old.unwrap_or(0)).wrapping_add(new.unwrap_or(0));
        }
        self.shown.is_some_and(|b| b != self.brushes)
    }
}

/// A fingerprint of every brush face's corners, material and alignment: the sum of each brush's own.
fn brush_print(map: &Map) -> u64 {
    map.nodes().filter_map(|(id, n)| Some(one_print(id, n.kind.brush()?))).fold(0, u64::wrapping_add)
}

fn one_print(id: NodeId, b: &mapcraft_map::Brush) -> u64 {
    let mut h = DefaultHasher::new();
    id.0.hash(&mut h);
    for f in &b.faces {
        let numbers =
            f.points.iter().chain([&f.u.axis, &f.v.axis]).flat_map(|p| p.to_array()).chain([f.u.offset, f.u.scale, f.v.offset, f.v.scale, f.rotation]);
        numbers.for_each(|x| x.to_bits().hash(&mut h));
        f.material.hash(&mut h);
    }
    h.finish()
}

struct Job {
    /// The open map it bakes.
    map: u64,
    rx: mpsc::Receiver<String>,
    done: Arc<AtomicBool>,
    ok: Arc<AtomicBool>,
    export: Vec<u8>,
    /// The bake's output, as a path the SDK's plugins can read.
    file: String,
    log: Vec<String>,
    manual: bool,
    brushes: u64,
}

impl MapCraftApp {
    /// Whether the SDK bakes with MapCraft's own baker.
    pub(crate) fn native_lightmaps(&self) -> bool {
        self.project.sdk.as_ref().is_some_and(|s| s.manifest.lightmaps.is_some())
    }

    fn lightmap_settings(&self, map: &Map) -> mapcraft_light::Settings {
        let mut settings = mapcraft_light::Settings::default();
        if let Some(l) = self.project.sdk.as_ref().and_then(|s| s.manifest.lightmaps.as_ref()) {
            settings.luxel = l.luxel.filter(|v| v.is_finite() && *v >= 1.0).unwrap_or(settings.luxel);
            settings.bounces = l.bounces.map_or(settings.bounces, |b| b.min(16));
            settings.rays = l.rays.map_or(settings.rays, |r| r.clamp(1, 4096));
        }
        settings.for_map(map)
    }

    /// The settings a full bake of `map` uses, leaving cores for the editor, which keeps drawing while it runs.
    fn full_settings(&self, map: &Map) -> mapcraft_light::Settings {
        let mut settings = self.lightmap_settings(map);
        settings.threads = std::thread::available_parallelism().map_or(2, |n| n.get().saturating_sub(2).max(1));
        settings
    }

    /// The share of light a material bounces: its picture's average color, kept until the material changes.
    fn albedo(&mut self, material: &str) -> [f32; 3] {
        if let Some(a) = self.bake.albedo.get(material) {
            return *a;
        }
        let albedo = self.project.material_picture(material).map_or(mapcraft_light::Surface::default().albedo, |p| average(&p).map(|v| v.clamp(0.0, 0.95)));
        self.bake.albedo.insert(material.to_string(), albedo);
        albedo
    }

    /// The light a material gives off: its emission color and picture, at its emission energy.
    fn read_glow(&self, material: &str) -> [f32; 3] {
        let Some(m) = self.project.find_material(material) else { return [0.0; 3] };
        let Some(d) = &m.descriptor else { return [0.0; 3] };
        let base = m.emission.as_ref().and_then(|path| image::open(path).ok()).map_or([0.0; 3], |i| {
            let i = i.to_rgba8();
            average(&mapcraft_render::Picture { width: i.width(), height: i.height(), rgba: i.into_raw() })
        });
        [0, 1, 2].map(|k| (base[k] + d.emission[k]) * d.emission_energy)
    }

    /// The light every material the shown map's faces use gives off, read where `bake.glow` lacks it.
    fn glows(&self) -> Glow {
        let mut out = Glow::new();
        for f in self.view_map().nodes().filter_map(|(_, n)| n.kind.brush()).flat_map(|b| &b.faces) {
            if !out.contains_key(&f.material) {
                let known = self.bake.glow.get(&f.material).copied();
                out.insert(f.material.clone(), known.unwrap_or_else(|| self.read_glow(&f.material)));
            }
        }
        out
    }

    /// [`mapcraft_light::fingerprint`] of the shown map with its materials as they are now.
    fn light_print(&mut self) -> u64 {
        self.bake.glow = self.glows();
        let glow = &self.bake.glow;
        mapcraft_light::fingerprint(self.view_map(), &|m| glowing(glow, m))
    }

    /// [`mapcraft_light::bake_fingerprint`] a full bake of the shown map would carry.
    fn bake_print(&self) -> u64 {
        let glow = self.glows();
        let vrad = read_vrad(&self.vrad_files());
        mapcraft_light::bake_fingerprint(self.view_map(), &self.full_settings(self.view_map()), &|m| glowing(&glow, m), vrad.as_ref())
    }

    fn vrad_files(&self) -> Vec<PathBuf> {
        crate::assets::folders(&self.session.view).iter().filter_map(|f| light_file(f)).collect()
    }

    /// Bakes the shown map with MapCraft's own baker on a background thread.
    pub(crate) fn start_native_bake(&mut self, manual: bool) {
        if let Some(n) = &self.bake.native {
            // A full bake replaces a running draft; a second request for one is already in hand.
            if manual && !n.manual {
                n.progress.cancel.store(true, Ordering::Relaxed);
                self.bake.queued = true;
            }
            return;
        }
        let map = self.view_map().clone();
        let brushes = brush_print(&map);
        let print = self.light_print();
        self.bake.print = Some(print);
        let glow = self.bake.glow.clone();
        let sizes = self.texture_sizes(glow.keys().cloned());
        let surfaces: std::collections::HashMap<String, mapcraft_light::Surface> =
            glow.into_iter().map(|(n, emission)| (n.clone(), mapcraft_light::Surface { albedo: self.albedo(&n), emission })).collect();
        let see_through = self.session.see_through.clone();
        let vrad_files = self.vrad_files();
        let mut settings = self.full_settings(&map);
        if !manual {
            // Automatic bakes are drafts, quick enough to follow edits; Bake Lighting makes the full one.
            settings.luxel = (settings.luxel * 2.0).max(48.0);
            settings.rays = settings.rays.min(8);
            settings.bounces = settings.bounces.min(1);
            settings.sun_samples = settings.sun_samples.min(2);
            settings.extra = 1;
        }

        let progress = Arc::new(mapcraft_light::Progress::default());
        let watch = progress.clone();
        // Marks the map as tried, so a failed automatic bake waits for the next edit.
        self.bake.baked = Some(Vec::new());
        let job = std::thread::spawn(move || {
            let skip = mapcraft_map::covered_faces(&map, None, &|m| see_through.contains(m));
            let surface = |m: &str| surfaces.get(m).copied().unwrap_or_default();
            let vrad = read_vrad(&vrad_files);
            let (lightmap, warnings) = mapcraft_light::bake(&map, &surface, &skip, &settings, vrad.as_ref(), &watch)?;
            let bake = native_parts(&map, &lightmap, &sizes);
            Ok((lightmap, warnings, bake))
        });
        self.bake.native = Some(Native { map: (self.tabs.shown(), self.session.path.clone()), job, progress, manual, brushes, print });
    }

    /// Shows a finished native bake; true while one is still running.
    fn poll_native(&mut self, ctx: &egui::Context) -> bool {
        let Some(native) = &self.bake.native else { return false };
        if !native.job.is_finished() {
            ctx.request_repaint_after(Duration::from_millis(250));
            return true;
        }
        let Some(native) = self.bake.native.take() else { return false };
        if std::mem::take(&mut self.bake.queued) {
            self.start_native_bake(true);
            return true;
        }
        let (lightmap, warnings, bake) = match native.job.join() {
            Ok(Ok(r)) => r,
            // A draft stopped because the map changed again; the next one follows the edit.
            Ok(Err(mapcraft_light::BakeError::Cancelled)) if !native.manual => return false,
            Ok(Err(e)) => {
                self.bake.last = Some(format!("Lighting bake failed: {e}"));
                self.bake_failed(&[], &e.to_string(), native.manual);
                self.stop_waiting_compile(&e.to_string());
                return false;
            }
            Err(_) => {
                self.bake_failed(&[], "the bake thread failed", native.manual);
                self.stop_waiting_compile("the bake thread failed");
                return false;
            }
        };
        self.output.extend(warnings.into_iter().map(|w| format!("Lighting: {w}")));
        if native.map.0 != self.tabs.shown() {
            if let Some(path) = native.map.1.filter(|_| native.manual).map(|p| p.with_extension("mclight")) {
                self.status = match std::fs::write(&path, mapcraft_light::write(&lightmap)) {
                    Ok(()) => format!("Baked lighting into {}", path.display()),
                    Err(e) => format!("Cannot write {}: {e}", path.display()),
                };
                self.bake.last = Some(self.status.clone());
            }
            return false;
        }
        self.bake.shown_print = Some(native.print);
        self.bake.lighting_stale = Some(self.light_print()) != self.bake.shown_print;
        self.bake.shown = Some(native.brushes);
        self.show_bake(Some(&bake));
        if native.manual {
            self.status = match self.session.path.as_ref().map(|p| p.with_extension("mclight")) {
                Some(path) => match std::fs::write(&path, mapcraft_light::write(&lightmap)) {
                    Ok(()) => format!("Baked lighting into {}", path.display()),
                    Err(e) => format!("Baked lighting, but cannot write {}: {e}", path.display()),
                },
                None => "Baked lighting; save the map to keep it".into(),
            };
            self.bake.last = Some(self.status.clone());
            if let Some(index) = self.bake.then_compile.take() {
                match self.session.path.clone() {
                    Some(path) if self.saved_bake_current(&path) => self.start_compile(index),
                    _ => self.output.push("== stopped: the lighting bake was not saved beside the map ==".into()),
                }
            }
        }
        false
    }

    /// Whether the `.mclight` beside the map at `path` was baked from the map as it is now.
    pub(crate) fn saved_bake_current(&self, path: &std::path::Path) -> bool {
        let mut header = [0u8; 16];
        let read = std::fs::File::open(path.with_extension("mclight")).and_then(|mut f| std::io::Read::read_exact(&mut f, &mut header));
        read.is_ok() && mapcraft_light::fingerprint_of(&header) == Some(self.bake_print())
    }

    /// Drops a compile that was waiting on a bake that did not finish.
    fn stop_waiting_compile(&mut self, why: &str) {
        if self.bake.then_compile.take().is_some() {
            self.output.push(format!("== stopped: the lighting bake failed: {why} =="));
            self.show_bottom = true;
        }
    }

    fn bake_profile(&self) -> Option<usize> {
        self.project.sdk.as_ref()?.manifest.compile.iter().position(|p| p.bake.is_some())
    }

    /// Bakes the map with compile profile `index` without saving it; an automatic bake skips a map that exports as it did last time.
    pub(crate) fn start_bake(&mut self, index: usize, manual: bool) {
        if self.bake.job.is_some() {
            if manual {
                self.status = "Lighting is already baking".into();
            }
            return;
        }
        let Some(sdk) = self.project.sdk.clone() else { return };
        let Some(profile) = sdk.manifest.compile.get(index).cloned() else { return };
        let Some(file) = profile.bake.clone() else { return };
        let Some(dir) = self.project.vars.get("bake_dir").map(PathBuf::from) else {
            self.status = "Lighting cannot be baked without a settings folder".into();
            return;
        };
        let stem = self.session.path.as_ref().and_then(|p| p.file_stem()).map_or("untitled".into(), |s| s.to_string_lossy().into_owned());
        let mut vars = self.project.vars.clone();
        vars.extend(mapcraft_sdk::builtin_vars(&dir.join(format!("{stem}.mcmap")), &sdk.dir));
        let (mut export, mut log) = (Vec::new(), Vec::new());
        let mut written = mapcraft_sdk::expand(&file, &vars).map_err(|e| e.to_string());
        for step in &profile.steps {
            let mapcraft_sdk::Step::Export { export: id, to } = step else { continue };
            written = written.and_then(|file| {
                let to = mapcraft_sdk::expand(to, &vars).map_err(|e| e.to_string())?;
                let bytes = self.export_bytes(id, &mut log)?;
                std::fs::create_dir_all(&dir).and_then(|()| std::fs::write(&to, &bytes)).map_err(|e| format!("cannot write {to}: {e}"))?;
                export.extend(bytes);
                Ok(file)
            });
        }
        let file = match written {
            Ok(file) => file,
            Err(e) => {
                self.bake.baked = Some(export);
                self.bake_failed(&log, &e, manual);
                return;
            }
        };
        if !manual && self.bake.baked.as_ref() == Some(&export) {
            return;
        }
        let (tx, rx) = mpsc::channel();
        let (done, ok) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)));
        let (d, o) = (done.clone(), ok.clone());
        std::thread::spawn(move || {
            let result = mapcraft_sdk::run_profile(
                &profile,
                &vars,
                &mut |line| {
                    let _ = tx.send(line.to_string());
                },
                &AtomicBool::new(false),
            );
            match result {
                Ok(()) => o.store(true, Ordering::Relaxed),
                Err(e) => {
                    let _ = tx.send(format!("== failed: {e} =="));
                }
            }
            d.store(true, Ordering::Relaxed);
        });
        if manual {
            self.status = "Baking lighting".into();
        }
        self.bake.job = Some(Job { map: self.tabs.shown(), rx, done, ok, export, file, log, manual, brushes: self.bake.brushes });
    }

    /// Shows a finished bake, and starts the next once edits settle while a view is Lit.
    pub(crate) fn poll_bake(&mut self, ctx: &egui::Context) {
        let here = (self.tabs.shown(), self.session.path.clone());
        if self.bake.map.as_ref() != Some(&here) {
            if self.bake.map.as_ref().is_some_and(|m| m.0 != here.0) {
                self.bake.queued = false;
                self.stop_waiting_compile("another map shows now");
                if let Some(n) = self.bake.native.as_ref().filter(|n| !n.manual) {
                    n.progress.cancel.store(true, Ordering::Relaxed);
                }
            }
            self.bake.map = Some(here);
            self.bake.baked = None;
            self.bake.albedo.clear();
            self.bake.glow.clear();
            self.bake.print = None;
            self.bake.shown_print = None;
            self.show_bake(None);
            self.load_saved_bake();
        }
        // A draft of a map that has changed since is wasted work, and slows the editor while it runs.
        let draft = self.bake.native.as_ref().is_some_and(|n| !n.manual && !n.progress.cancel.load(Ordering::Relaxed));
        if self.bake.changed.is_some()
            && draft
            && Some(self.light_print()) != self.bake.print
            && let Some(n) = &self.bake.native
        {
            n.progress.cancel.store(true, Ordering::Relaxed);
        }
        if self.poll_native(ctx) {
            return;
        }
        if self.native_lightmaps() {
            if !self.prefs.get().view.auto_bake {
                // Without automatic bakes, edits only mark the lighting out of date.
                if self.bake.changed.take().is_some() || self.bake.shown_print.is_none() {
                    self.bake.lighting_stale = Some(self.light_print()) != self.bake.shown_print;
                }
                return;
            }
            if self.render_mode != RenderMode::Lit {
                return;
            }
            let wanted = self.bake.changed.is_some() || self.bake.baked.is_none();
            if !matches!(self.drag, crate::viewport::Drag::None) {
                return;
            }
            match self.bake.changed {
                Some(t) if t.elapsed() < SETTLE => ctx.request_repaint_after(SETTLE.saturating_sub(t.elapsed())),
                _ if wanted => {
                    self.bake.changed = None;
                    // Selecting and other edits that leave what the bake reads alone need no new bake.
                    if Some(self.light_print()) != self.bake.print {
                        self.start_native_bake(false);
                    }
                }
                _ => {}
            }
            return;
        }
        if let Some(job) = &self.bake.job {
            if !job.done.load(Ordering::Relaxed) {
                ctx.request_repaint_after(Duration::from_millis(100));
                return;
            }
            let Some(mut job) = self.bake.job.take() else { return };
            if job.map != self.tabs.shown() {
                if job.manual {
                    self.output.push("The lighting of a map in another tab finished baking; bake it again there to see it".into());
                }
                return;
            }
            job.log.extend(job.rx.try_iter());
            self.bake.baked = Some(std::mem::take(&mut job.export));
            if !job.ok.load(Ordering::Relaxed) {
                self.bake_failed(&job.log, "a compile step failed", job.manual);
                return;
            }
            match self.read_bake(&job.file) {
                Ok(bake) => {
                    self.bake.shown = Some(job.brushes);
                    self.show_bake(Some(&bake));
                    if job.manual {
                        self.output.extend(job.log);
                        self.status = "Baked lighting".into();
                    }
                }
                Err(e) => self.bake_failed(&job.log, &e, job.manual),
            }
            return;
        }
        let Some(index) = self.bake_profile().filter(|_| self.render_mode == RenderMode::Lit) else { return };
        let approved = self.project.id().is_some_and(|id| self.prefs.get().approved_tools.contains(id));
        let wanted = self.bake.changed.is_some() || self.bake.baked.is_none();
        match self.bake.changed {
            Some(t) if t.elapsed() < SETTLE => ctx.request_repaint_after(SETTLE.saturating_sub(t.elapsed())),
            _ if approved && wanted => {
                self.bake.changed = None;
                self.start_bake(index, false);
            }
            _ => {}
        }
    }

    /// How far a running native bake has come, from 0 to 1.
    pub(crate) fn bake_progress(&self) -> Option<f32> {
        self.bake.native.as_ref().map(|n| n.progress.fraction())
    }

    /// Shows the `.mclight` saved beside the map when it was baked from the map as it is now.
    fn load_saved_bake(&mut self) {
        if !self.native_lightmaps() {
            return;
        }
        let Some(path) = self.session.path.as_ref().map(|p| p.with_extension("mclight")) else { return };
        let Ok(bytes) = std::fs::read(&path) else { return };
        let lightmap = match mapcraft_light::read(&bytes) {
            Ok(l) => l,
            Err(e) => {
                self.output.push(format!("Lighting: cannot read {}: {e}", path.display()));
                return;
            }
        };
        let print = self.light_print();
        if lightmap.fingerprint != self.bake_print() {
            return;
        }
        let names: Vec<String> = self.view_map().nodes().filter_map(|(_, n)| n.kind.brush()).flat_map(|b| b.faces.iter().map(|f| f.material.clone())).collect();
        let sizes = self.texture_sizes(names.into_iter());
        let bake = native_parts(self.view_map(), &lightmap, &sizes);
        (self.bake.print, self.bake.shown_print, self.bake.lighting_stale) = (Some(print), Some(print), false);
        self.bake.shown = Some(brush_print(self.view_map()));
        self.bake.baked = Some(Vec::new());
        self.show_bake(Some(&bake));
    }

    /// Texel sizes of `names`, uploading them first so a bake made before the scene loads them is not mapped at 64.
    fn texture_sizes(&mut self, names: impl Iterator<Item = String>) -> std::collections::HashMap<String, mapcraft_geom::DVec2> {
        let layers = self.view_map().nodes().filter_map(|(_, n)| n.kind.brush()).flat_map(|b| &b.faces).filter_map(|f| f.blend_layer().map(String::from));
        let names: std::collections::BTreeSet<String> = names.chain(layers).collect();
        if let Some(gpu) = &mut self.gpu {
            self.project.upload_materials(&mut gpu.renderer, names.iter().map(String::as_str));
        }
        let renderer = self.gpu.as_ref().map(|g| &g.renderer);
        names
            .into_iter()
            .map(|n| {
                let size = crate::uv::texture_size(renderer, &n);
                (n, size)
            })
            .collect()
    }

    /// Whether to warn that the lighting is out of date: automatic bakes are off and nothing is baking.
    pub(crate) fn lighting_stale(&self) -> bool {
        self.native_lightmaps() && !self.prefs.get().view.auto_bake && self.bake.native.is_none() && self.bake.lighting_stale
    }

    /// Whether MapCraft's own baker is running.
    pub(crate) fn baking(&self) -> bool {
        self.bake.native.is_some()
    }

    /// The editor's `bake_lighting` tool: starts a bake, or reports the running one or the last result.
    pub(crate) fn bake_tool(&mut self) -> Result<serde_json::Value, String> {
        if !self.native_lightmaps() {
            return Err("this map's SDK does not bake with MapCraft's baker".into());
        }
        if let Some(n) = &self.bake.native {
            return Ok(serde_json::json!({"baking": true, "progress": n.progress.fraction()}));
        }
        if let Some(done) = self.bake.last.take() {
            return Ok(serde_json::json!({"baking": false, "result": done}));
        }
        self.start_native_bake(true);
        Ok(serde_json::json!({"baking": true, "progress": 0.0}))
    }

    /// Cancels a running native bake.
    pub(crate) fn cancel_native_bake(&mut self) {
        if let Some(n) = &self.bake.native {
            n.progress.cancel.store(true, Ordering::Relaxed);
        }
    }

    fn bake_failed(&mut self, log: &[String], error: &str, manual: bool) {
        self.show_bake(None);
        self.output.extend(log.iter().cloned());
        self.output.push(format!("Lighting bake failed: {error}; the Lit view shows live lights until the next bake"));
        if manual {
            self.status = format!("Lighting bake failed: {error}");
        }
    }

    fn show_bake(&mut self, bake: Option<&Bake>) {
        let light = bake.map(|b| b.vertex_light.clone()).unwrap_or_default();
        if light != self.project.vertex_light {
            (self.project.vertex_light, self.scene_dirty) = (light, true);
        }
        let Some(gpu) = &mut self.gpu else { return };
        if let Some(b) = bake {
            self.project.upload_materials(&mut gpu.renderer, b.parts.iter().flat_map(|p| [p.material.as_str(), p.blend.as_str()]));
        }
        gpu.renderer.set_bake(bake);
        gpu.renderer.set_bake_stale(bake.is_some() && self.bake.shown != Some(self.bake.brushes));
    }

    /// The compiled faces a plugin reads from `file`, keeping only the pictures they use as lightmaps.
    fn read_bake(&mut self, file: &str) -> Result<Bake, String> {
        let plugin = self.project.plugins.iter_mut().find(|p| p.reads_model(file)).ok_or_else(|| format!("no plugin reads {file}"))?;
        let model = plugin.load_model(file).map_err(|e| e.to_string());
        self.output.extend(plugin.take_log());
        let model = model?;
        let mut lightmaps: Vec<Picture> = Vec::new();
        let mut index_of = vec![None; model.textures.len()];
        let mut parts = Vec::new();
        for p in model.parts {
            let Some(material) = p.material else { continue };
            let lightmap = p.lightmap.and_then(|l| {
                let slot = index_of.get_mut(l)?;
                if slot.is_none() {
                    let t = model.textures.get(l)?;
                    lightmaps.push(Picture { width: t.width, height: t.height, rgba: t.rgba.clone() });
                    *slot = Some(lightmaps.len() - 1);
                }
                *slot
            });
            let positions = p.positions.iter().map(|v| v.as_vec3().to_array()).collect();
            parts.push(BakePart { material, lightmap, positions, uvs: p.uvs, lightmap_uvs: p.lightmap_uvs, indices: p.indices, ..BakePart::default() });
        }
        if parts.is_empty() {
            return Err(format!("{file} has no faces"));
        }
        Ok(Bake { parts, lightmaps, ..Bake::default() })
    }
}

/// The Lit view's picture of a native bake: every drawn face with its lightmap, and faces without one unlit.
fn native_parts(map: &Map, lm: &mapcraft_light::Lightmap, sizes: &std::collections::HashMap<String, mapcraft_geom::DVec2>) -> Bake {
    let size = |m: &str| sizes.get(m).copied().unwrap_or(mapcraft_geom::DVec2::splat(64.0));
    // Each part draws from one lightmap slice with one anti-tiling, so parts are kept per material, blend layer, slice and anti-tiling.
    let mut parts: std::collections::BTreeMap<(String, String, Option<u32>, mapcraft_map::AntiTile), BakePart> = std::collections::BTreeMap::new();
    for (id, node) in map.nodes() {
        let Some(b) = node.kind.brush() else { continue };
        if mapcraft_map::boolean::source_op(map, id).is_some() {
            continue;
        }
        let Ok(solid) = b.solid() else { continue };
        let displaced: std::collections::BTreeMap<usize, Vec<mapcraft_geom::DVec3>> = b.displaced(&solid).into_iter().collect();
        for (index, (face, winding)) in b.faces.iter().zip(&solid.faces).enumerate() {
            let Some(w) = winding.as_ref().filter(|_| b.draws(face) && !face.material.is_empty()) else { continue };
            let entry = lm.face(id, index);
            let grid = displaced.get(&index).zip(face.disp.as_ref());
            let layer = face.blend_layer().filter(|_| grid.is_some()).unwrap_or_default();
            if b.has_displacement() && grid.is_none() {
                continue;
            }
            let slice = entry.map(|e| e.slice);
            let part = parts.entry((face.material.clone(), layer.to_string(), slice, face.anti_tile())).or_insert_with(|| BakePart {
                material: face.material.clone(),
                blend: layer.to_string(),
                anti_tile: face.anti_tile(),
                lightmap: slice.map(|s| s as usize),
                ..BakePart::default()
            });
            let texture = size(&face.material);
            let first = part.positions.len() as u32;
            let points = displaced.get(&index).unwrap_or(&w.0);
            // A displacement's texture and luxels are laid out over its vertices before they move along the face.
            let flat = grid.and_then(|(_, d)| d.unshifted(&w.0, face.plane()?.normal));
            for (k, p) in points.iter().enumerate() {
                let at = flat.as_ref().and_then(|f| f.get(k)).unwrap_or(p);
                part.positions.push(p.as_vec3().to_array());
                part.uvs.push(face.uv(*at, texture).as_vec2().to_array());
                part.lightmap_uvs.push(entry.map_or([0.0; 2], |e| e.uv_at(at.to_array())));
                if let (Some((_, d)), false) = (grid, layer.is_empty()) {
                    part.blend_uvs.push(face.uv(*at, size(layer)).as_vec2().to_array());
                    part.weights.push(d.blend_at(k) as f32);
                }
            }
            match (displaced.contains_key(&index), &face.disp) {
                (true, Some(d)) => part.indices.extend(d.triangles().into_iter().flatten().map(|k| first + k as u32)),
                _ => (1..w.0.len().saturating_sub(1) as u32).for_each(|k| part.indices.extend([first, first + k, first + k + 1])),
            }
            part.brushes.pop_if(|(brush, _)| *brush == id);
            part.brushes.push((id, part.indices.len() as u32));
        }
    }
    let lightmaps = mapcraft_light::irradiance(lm, map)
        .into_iter()
        .map(|texels| Picture { width: lm.size, height: lm.size, rgba: texels.iter().flat_map(|t| t.to_le_bytes()).collect() })
        .collect();
    let gain = prelit_gain(map);
    let light =
        |c: &u32| (mapcraft_light::rgbe::decode(*c).min(mapcraft_geom::DVec3::splat(VERTEX_LIGHT_PEAK)) * f64::from(gain.unwrap_or(1.0))).as_vec3().to_array();
    let vertex_light = lm.vertex_light.iter().map(|l| Arc::new(l.iter().map(light).collect())).collect();
    Bake { parts: parts.into_values().collect(), lightmaps, linear: true, unshaded: gain, vertex_light }
}

/// The most light a prop's vertex shows before the gain, as the Godot addon's `VERTEX_LIGHT_PEAK`.
const VERTEX_LIGHT_PEAK: f64 = 8.0;

/// How many times its lightmap a game draws the map's faces at, unshaded: the world's `lightmap_gain` when its `lightmap_mode` is `unshaded`, as the Godot addon reads them.
fn prelit_gain(map: &Map) -> Option<f32> {
    let key = |k: &str| map.world().get(k).map(|v| v.trim().to_ascii_lowercase());
    let gain = key("lightmap_gain").and_then(|g| g.parse::<f32>().ok()).filter(|g| g.is_finite());
    (key("lightmap_mode").as_deref() == Some("unshaded")).then(|| gain.map_or(1.0, |g| g.clamp(0.01, 64.0)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_s_average_counts_every_column() {
        // White, with a black line down every 256th column, as grid and brick textures have.
        let rgba = (0..1024 * 1024).flat_map(|i| [if i % 256 == 0 { 0 } else { 255 }; 4]).collect();
        let [r, ..] = average(&Picture { width: 1024, height: 1024, rgba });
        assert!((r - 255.0 / 256.0).abs() < 0.01, "{r}");
    }

    #[test]
    fn an_unshaded_map_draws_its_bake_at_its_gain() {
        let mut map = Map::new();
        let world = |map: &mut Map, key: &str, value: &str| {
            let mut w = map.world().clone();
            w.set(key, value);
            let mut e = map.edit();
            e.set_kind(mapcraft_map::ROOT, mapcraft_map::NodeKind::World(w)).unwrap();
            map.apply(e.finish());
        };
        assert_eq!(prelit_gain(&map), None, "Godot's lightmaps shade the faces");
        world(&mut map, "lightmap_mode", "Unshaded");
        assert_eq!(prelit_gain(&map), Some(1.0));
        world(&mut map, "lightmap_gain", "2");
        assert_eq!(prelit_gain(&map), Some(2.0));
        let light = mapcraft_light::rgbe::encode(mapcraft_geom::DVec3::new(0.5, 1.0, 100.0));
        let lm = mapcraft_light::Lightmap { fingerprint: 0, size: 1, slices: Vec::new(), faces: Vec::new(), vertex_light: vec![vec![light]] };
        let bake = native_parts(&map, &lm, &Default::default());
        assert_eq!(bake.unshaded, Some(2.0));
        assert_eq!(bake.vertex_light[0].as_slice(), [[1.0, 2.0, 16.0]], "a prop's light tops out at 8 and takes the gain too");

        let tex = mapcraft_map::TexDefaults { material: "wall".into(), scale: 1.0 };
        let mut e = map.edit();
        let [a, b] = [0.0, 64.0].map(|x| {
            let bounds = mapcraft_geom::Aabb::new(mapcraft_geom::DVec3::splat(x), mapcraft_geom::DVec3::splat(x + 64.0));
            e.insert(mapcraft_map::ROOT, mapcraft_map::NodeKind::Brush(mapcraft_map::Brush::cuboid(bounds, &tex))).unwrap()
        });
        map.apply(e.finish());
        let bake = native_parts(&map, &lm, &Default::default());
        assert_eq!(bake.parts[0].brushes, [(a, 36), (b, 72)], "each brush's share of a part, so a shader can draw in its place");
    }

    #[test]
    fn a_changed_material_is_read_again_by_the_next_bake() {
        let mut bake = BakeState::default();
        for name in ["lamp", "wall"] {
            bake.albedo.insert(name.into(), [0.5; 3]);
            bake.glow.insert(name.into(), [1.0; 3]);
        }
        bake.print = Some(7);
        bake.material_changed(Some("lamp"));
        assert!(!bake.glow.contains_key("lamp") && !bake.albedo.contains_key("lamp"));
        assert!(bake.glow.contains_key("wall"), "other materials keep what was read");
        assert!(bake.print.is_none() && bake.changed.is_some(), "and the Lit view bakes again");
        bake.material_changed(None);
        assert!(bake.glow.is_empty() && bake.albedo.is_empty());
    }
}
