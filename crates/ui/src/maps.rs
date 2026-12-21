//! The Maps panel: the maps in the user's project folders, each a click away.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::mpsc;

use egui::RichText;
use mapcraft_engine::project_of;

use crate::app::MapCraftApp;
use crate::chrome::{TEXT_WEAK, icon_button};
use crate::icons;

const ROW: f32 = 20.0;
const MAX_DEPTH: usize = 12;
/// A scan stops after this many files and folders, so a huge folder cannot run on.
const MAX_ENTRIES: usize = 100_000;

/// A folder the panel lists and the maps under it, by path from it.
#[derive(Clone, Debug, PartialEq)]
struct Folder {
    root: PathBuf,
    maps: Vec<PathBuf>,
}

#[derive(Default)]
pub(crate) struct MapsPanel {
    filter: String,
    folders: Vec<Folder>,
    /// The folders last scanned for: the user's own, and those holding maps opened lately.
    asked: Option<(BTreeSet<PathBuf>, BTreeSet<PathBuf>)>,
    scan: Option<mpsc::Receiver<Vec<Folder>>>,
    /// Folders folded shut.
    closed: BTreeSet<PathBuf>,
    /// Maps came or went, so the folders need another look.
    pub(crate) stale: bool,
}

enum Row {
    Folder { path: PathBuf, depth: usize, count: Option<usize> },
    Map { path: PathBuf, depth: usize },
}

/// The maps under `root`, looking into its folders only when `deep`.
fn find_maps(root: &Path, deep: bool, left: &mut usize) -> Vec<PathBuf> {
    let mut maps = Vec::new();
    let mut open = vec![(root.to_path_buf(), 0)];
    while let Some((dir, depth)) = open.pop() {
        for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            if *left == 0 {
                return maps;
            }
            *left -= 1;
            let (path, name) = (entry.path(), entry.file_name().to_string_lossy().into_owned());
            let Ok(kind) = entry.file_type() else { continue };
            if kind.is_dir() {
                let skip = name.starts_with('.') || ["backups", "target", "node_modules"].contains(&name.as_str());
                if deep && !skip && depth < MAX_DEPTH {
                    open.push((path, depth + 1));
                }
            } else if path.extension().is_some_and(|x| x == mapcraft_format::EXTENSION)
                && !name.contains(".autosave.")
                && let Ok(rel) = path.strip_prefix(root)
            {
                maps.push(rel.to_path_buf());
            }
        }
    }
    maps
}

fn sort_key(p: &Path) -> (String, String) {
    let lower = |s: Option<&std::ffi::OsStr>| s.map_or(String::new(), |s| s.to_string_lossy().to_lowercase());
    (lower(p.parent().map(Path::as_os_str)), lower(p.file_name()))
}

/// The folders to list: `own` and the projects around `near` with all in them, and what is left of `near` by itself.
fn scan(own: &BTreeSet<PathBuf>, near: &BTreeSet<PathBuf>, home: Option<&Path>) -> Vec<Folder> {
    let mut deep: BTreeSet<PathBuf> = own.iter().filter(|d| d.is_dir()).cloned().collect();
    deep.extend(near.iter().filter(|d| !own.iter().any(|o| d.starts_with(o))).filter_map(|d| project_of(d, home)));
    let roots: Vec<PathBuf> = deep.iter().filter(|d| !deep.iter().any(|o| o != *d && d.starts_with(o))).cloned().collect();
    let alone = near.iter().filter(|d| !roots.iter().any(|r| d.starts_with(r))).map(|d| (d.clone(), false));
    let all: Vec<(PathBuf, bool)> = roots.iter().map(|r| (r.clone(), true)).chain(alone).collect();
    let mut left = MAX_ENTRIES;
    all.into_iter()
        .map(|(root, deep)| {
            let mut maps = find_maps(&root, deep, &mut left);
            maps.sort_by_cached_key(|p| sort_key(p));
            Folder { root, maps }
        })
        // A folder the user added stays listed while it is empty, so it can be taken off the list.
        .filter(|f| !f.maps.is_empty() || own.contains(&f.root))
        .collect()
}

impl MapsPanel {
    fn rows(&self) -> Vec<Row> {
        let query = self.filter.trim().to_lowercase();
        let mut rows = Vec::new();
        for f in &self.folders {
            let maps: Vec<&PathBuf> = f.maps.iter().filter(|m| query.is_empty() || m.to_string_lossy().to_lowercase().contains(&query)).collect();
            if maps.is_empty() && !query.is_empty() {
                continue;
            }
            rows.push(Row::Folder { path: f.root.clone(), depth: 0, count: Some(maps.len()) });
            if query.is_empty() && self.closed.contains(&f.root) {
                continue;
            }
            let mut last: Option<&Path> = None;
            for m in maps {
                let folder = m.parent().filter(|p| !p.as_os_str().is_empty());
                if folder != last {
                    last = folder;
                    rows.extend(folder.map(|p| Row::Folder { path: f.root.join(p), depth: 1, count: None }));
                }
                if query.is_empty() && folder.is_some_and(|p| self.closed.contains(&f.root.join(p))) {
                    continue;
                }
                rows.push(Row::Map { path: f.root.join(m), depth: if folder.is_some() { 2 } else { 1 } });
            }
        }
        rows
    }
}

impl MapCraftApp {
    /// Looks through the folders again when they changed, on a thread of its own.
    fn scan_maps(&mut self, ctx: &egui::Context) {
        if ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::WindowFocused(true)))) {
            self.maps.stale = true;
        }
        if let Some(found) = self.maps.scan.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.maps.folders = found;
            self.maps.scan = None;
        }
        if self.maps.scan.is_some() {
            return;
        }
        let prefs = self.prefs.get();
        let own: BTreeSet<PathBuf> = prefs.map_folders.iter().map(PathBuf::from).collect();
        let recent = prefs.recent.iter().map(PathBuf::from);
        let open = self.open_maps().filter_map(|(_, s)| s.path.clone());
        let near = recent.chain(open).filter_map(|p| Some(p.parent()?.to_path_buf())).filter(|p| p.is_absolute()).collect();
        let ask = (own, near);
        if !self.maps.stale && self.maps.asked.as_ref() == Some(&ask) {
            return;
        }
        self.maps.stale = false;
        self.maps.asked = Some(ask.clone());
        let (tx, rx) = mpsc::channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(scan(&ask.0, &ask.1, std::env::home_dir().as_deref()));
            ctx.request_repaint();
        });
        self.maps.scan = Some(rx);
    }

    fn add_map_folder(&mut self) {
        let picked = if self.new_assets.picks.is_empty() {
            rfd::FileDialog::new().set_title("Folder of maps to list").pick_folder()
        } else {
            Some(self.new_assets.picks.remove(0))
        };
        let Some(dir) = picked.map(|d| d.to_string_lossy().into_owned()) else { return };
        self.prefs.update(|p| {
            if !p.map_folders.contains(&dir) {
                p.map_folders.push(dir);
            }
        });
    }

    pub(crate) fn maps_panel(&mut self, ui: &mut egui::Ui) {
        self.scan_maps(ui.ctx());
        ui.horizontal(|ui| {
            ui.strong("Maps");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.add(icons::button(Some("folder"), "Add Folder…")).on_hover_text("List the maps in another folder and all folders in it").clicked() {
                    self.add_map_folder();
                }
                if icon_button(ui, "arrows_clockwise", "Look for maps again", 22.0, false).on_hover_text("Look for maps again").clicked() {
                    self.maps.stale = true;
                }
            });
        });
        crate::panels::search_field(ui, &mut self.maps.filter, "Filter maps");
        let rows = self.maps.rows();
        if rows.is_empty() {
            let text = if self.maps.scan.is_some() {
                "Looking for maps…"
            } else if self.maps.filter.trim().is_empty() {
                "Open a map or add a folder, and the maps of its project show here."
            } else {
                "No map matches"
            };
            ui.label(RichText::new(text).color(TEXT_WEAK));
            return;
        }
        let shown = self.session.path.clone();
        let open: Vec<(PathBuf, bool)> = self.open_maps().filter_map(|(_, s)| Some((s.path.clone()?, s.is_dirty()))).collect();
        let (mut go, mut fold, mut place, mut remove) = (None, None, None, None);
        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
        let spacing = ui.spacing_mut();
        (spacing.item_spacing.y, spacing.button_padding.y, spacing.interact_size.y) = (0.0, 0.0, ROW);
        egui::ScrollArea::vertical().id_salt("maps").auto_shrink(false).show_rows(ui, ROW, rows.len(), |ui, range| {
            for row in rows.get(range).unwrap_or_default() {
                let (Row::Folder { path, depth, .. } | Row::Map { path, depth }) = row;
                ui.horizontal(|ui| {
                    ui.set_height(ROW);
                    ui.add_space(*depth as f32 * 14.0);
                    let name = path.file_name().map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned());
                    match row {
                        Row::Folder { count, .. } => {
                            let closed = self.maps.closed.contains(path);
                            let text = count.map_or(name.clone(), |n| format!("{name}  {n}"));
                            let r = ui.add(icons::selectable(false, Some(if closed { "folder" } else { "folder_open" }), RichText::new(text).color(TEXT_WEAK)));
                            if r.clicked() {
                                fold = Some(path.clone());
                            }
                            r.context_menu(|ui| {
                                self.show_in_folder(ui, path);
                                let own = self.prefs.get().map_folders.iter().any(|f| Path::new(f) == path);
                                if own
                                    && ui
                                        .add(icons::button(Some("trash_can"), "Remove from List"))
                                        .on_hover_text("The folder and its maps stay on disk")
                                        .clicked()
                                {
                                    remove = Some(path.clone());
                                }
                            });
                            r.on_hover_text(path.display().to_string());
                        }
                        Row::Map { .. } => {
                            let on = shown.as_ref() == Some(path);
                            let is_open = open.iter().find(|(p, _)| p == path);
                            let stem = name.strip_suffix(".mcmap").unwrap_or(&name);
                            let mut text = RichText::new(format!("{}{stem}", if is_open.is_some_and(|o| o.1) { "*" } else { "" }));
                            if is_open.is_some() {
                                text = text.strong();
                            }
                            let r = ui.add(icons::selectable(on, Some("map"), text));
                            if r.clicked() {
                                go = Some(path.clone());
                            }
                            r.context_menu(|ui| {
                                if ui.add(icons::button(Some("map"), "Open")).clicked() {
                                    go = Some(path.clone());
                                }
                                if ui.add_enabled(!on, icons::button(Some("PackedScene"), "Place as Prefab")).clicked() {
                                    place = Some(path.clone());
                                }
                                self.show_in_folder(ui, path.parent().unwrap_or(path));
                            });
                            r.on_hover_text(path.display().to_string());
                        }
                    }
                });
            }
        });
        if let Some(path) = go {
            self.open_now(&path);
        }
        if let Some(path) = place {
            self.place_prefab(&path);
        }
        if let Some(path) = fold
            && !self.maps.closed.remove(&path)
        {
            self.maps.closed.insert(path);
        }
        if let Some(path) = remove {
            self.prefs.update(|p| p.map_folders.retain(|f| Path::new(f) != path));
        }
    }

    fn show_in_folder(&mut self, ui: &mut egui::Ui, dir: &Path) {
        if ui.add(icons::button(Some("folder_open"), "Show in Folder")).clicked()
            && let Err(e) = crate::sdk_manager::open_folder(dir)
        {
            self.status = e;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn projects_list_whole_and_stray_folders_by_themselves() {
        let dir = tempfile::tempdir().unwrap();
        let at = |p: &str| dir.path().join(p);
        let put = |p: &str| {
            std::fs::create_dir_all(at(p).parent().unwrap()).unwrap();
            std::fs::write(at(p), "").unwrap();
        };
        for p in [
            "game/project.godot",
            "game/maps/b.mcmap",
            "game/maps/A.mcmap",
            "game/maps/backups/b.1.mcmap",
            "game/maps/x.autosave.mcmap",
            "game/.godot/c.mcmap",
            "game/readme.md",
            "game/prefabs/door.mcmap",
            "loose/one.mcmap",
            "loose/deep/two.mcmap",
        ] {
            put(p);
        }
        std::fs::create_dir_all(at("empty")).unwrap();
        let near = BTreeSet::from([at("game/maps"), at("loose"), at("gone")]);
        let found = scan(&BTreeSet::from([at("empty")]), &near, None);
        let list =
            |of: &str| found.iter().find(|f| f.root == at(of)).map(|f| f.maps.iter().map(|m| m.to_string_lossy().replace('\\', "/")).collect::<Vec<_>>());
        assert_eq!(
            list("game"),
            Some(vec!["maps/A.mcmap".into(), "maps/b.mcmap".into(), "prefabs/door.mcmap".into()]),
            "the whole project, less backups and autosaves"
        );
        assert_eq!(list("loose"), Some(vec!["one.mcmap".into()]), "a folder in no project lists only what is right in it");
        assert_eq!(list("empty"), Some(vec![]), "a folder the user added shows even empty");
        assert_eq!(found.len(), 3);

        assert_eq!(scan(&BTreeSet::from([at("")]), &near, None).len(), 1, "a folder inside a listed one is not listed twice");
        assert_eq!(project_of(&at("game/maps"), Some(&at("game"))), None, "the home folder is no project");
        assert_eq!(find_maps(&at("game"), true, &mut 3).len().min(3), find_maps(&at("game"), true, &mut 3).len(), "a scan stops at its limit");
    }

    #[test]
    fn rows_fold_and_filter() {
        let mut p = MapsPanel {
            folders: vec![Folder { root: "/m".into(), maps: vec!["a.mcmap".into(), "s/b.mcmap".into(), "s/c.mcmap".into()] }],
            ..MapsPanel::default()
        };
        let shape = |p: &MapsPanel| {
            p.rows()
                .iter()
                .map(|r| match r {
                    Row::Folder { depth, .. } => format!("+{depth}"),
                    Row::Map { path, depth } => format!("{}{depth}", path.file_stem().unwrap().to_string_lossy()),
                })
                .collect::<Vec<_>>()
                .join(" ")
        };
        assert_eq!(shape(&p), "+0 a1 +1 b2 c2");
        p.closed.insert("/m/s".into());
        assert_eq!(shape(&p), "+0 a1 +1");
        p.filter = "C.mc".into();
        assert_eq!(shape(&p), "+0 +1 c2", "a filter looks into folded folders");
        p.filter = "none".into();
        assert_eq!(shape(&p), "");
    }
}
