//! Catalogs tab: the catalogs as a sortable table, and the comparison of the selected ones.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::{Duration, SystemTime};

use egui::{Align, Color32, Layout, RichText, Sense};
use egui_extras::{Column, TableBuilder};

use super::app::OxycatApp;
use super::list::{Selection, column_menu_popup, columns_menu, entry_icon};
use super::tree::{toggle_folder, tree_view};
use crate::catalog::store::CatalogInfo;
use crate::compare::{CompareResult, compare};
use crate::core::columns::normalize;
use crate::core::diff::{Attrs, Cell, Diff};
use crate::core::listing::{
    CatalogCol, DirTree, TreeKey, TreeMove, selection_total, sort_catalogs, tree_key, used_bytes, visible_tree,
};
use crate::i18n::{Strings, fill};

/// Label of the root of the comparison tree.
const ROOT: &str = "/";

/// State of the Catalogs tab.
pub(super) struct CatalogsTab {
    /// Selected rows, as indices in the displayed (sorted) order.
    pub selection: Selection,
    sort: (CatalogCol, bool),
    /// The comparison shown instead of the table, if any.
    pub view: Option<DiffView>,
}

impl Default for CatalogsTab {
    fn default() -> Self {
        CatalogsTab { selection: Selection::default(), sort: (CatalogCol::Name, true), view: None }
    }
}

/// A comparison of catalogs: running, failed or done.
pub(super) struct DiffView {
    /// Compared catalogs: file, name, and modification time when compared (to notice changes).
    catalogs: Vec<(PathBuf, String, SystemTime)>,
    job: Option<CompareJob>,
    /// The outcome once done; an error is kept as its message.
    pub result: Option<Result<CompareResult, String>>,
    /// Folder tree of the differences, and the parent of each node (to expand the way to a folder).
    tree: DirTree,
    parents: HashMap<i64, Option<i64>>,
    expanded: HashSet<Option<i64>>,
    /// Folder whose differences are listed (`None` = root).
    current: Option<i64>,
    tree_scroll: bool,
    tree_offset: f32,
    /// Rows listed in reverse name order.
    descending: bool,
}

/// A comparison running on a background thread.
struct CompareJob {
    cancel: Arc<AtomicBool>,
    loaded: Arc<AtomicUsize>,
    rx: Receiver<anyhow::Result<Option<CompareResult>>>,
}

impl Drop for CompareJob {
    /// A comparison nobody waits for any more stops as soon as it can.
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

impl DiffView {
    /// Picks up the result of the running comparison, if it is done.
    fn poll(&mut self) {
        let Some(job) = &self.job else {
            return;
        };
        let outcome = match job.rx.try_recv() {
            Ok(Ok(None)) | Err(TryRecvError::Empty) => return,
            Ok(Ok(Some(result))) => Ok(result),
            Ok(Err(e)) => Err(format!("{e:#}")),
            Err(TryRecvError::Disconnected) => Err("comparison thread stopped".to_owned()),
        };
        self.job = None;
        if let Ok(result) = &outcome {
            self.tree = result.diff.dir_tree();
            self.parents = result
                .diff
                .children
                .iter()
                .flat_map(|(&parent, kids)| kids.iter().map(move |&k| (k, parent)))
                .collect();
        }
        self.expanded = HashSet::from([None]);
        self.current = None;
        self.result = Some(outcome);
    }

    /// The differences, once compared successfully.
    fn diff(&self) -> Option<&Diff> {
        self.result.as_ref().and_then(|r| r.as_ref().ok()).map(|r| &r.diff)
    }

    /// Shows a folder, expanding the folders above it.
    fn go(&mut self, id: Option<i64>) {
        let mut up = id.and_then(|i| self.parents.get(&i).copied());
        while let Some(parent) = up {
            self.expanded.insert(parent);
            up = parent.and_then(|p| self.parents.get(&p).copied());
        }
        self.current = id;
        self.tree_scroll = true;
    }

    /// Applies a key pressed in the tree.
    fn tree_key(&mut self, key: TreeKey) {
        let rows = visible_tree(ROOT, &self.tree, &self.expanded);
        match tree_key(&rows, &self.expanded, self.current, key) {
            Some(TreeMove::Go(id)) => self.go(id),
            Some(TreeMove::Toggle(id)) => toggle_folder(&mut self.expanded, id),
            None => {}
        }
    }
}

/// Title of a column.
fn title(s: &Strings, col: CatalogCol) -> &'static str {
    match col {
        CatalogCol::Name => s.col_name,
        CatalogCol::Comment => s.comment,
        CatalogCol::Archive => s.archive,
        CatalogCol::Preserved => s.preserved,
        CatalogCol::FilesSize => s.col_files_size,
        CatalogCol::Used => s.used,
        CatalogCol::Capacity => s.total,
        CatalogCol::Free => s.free,
        CatalogCol::Files => s.files,
        CatalogCol::Folders => s.folders,
        CatalogCol::Serial => s.serial,
        CatalogCol::Filesystem => s.filesystem,
        CatalogCol::Source => s.source,
        CatalogCol::CatalogedOn => s.cataloged_on,
    }
}

/// Whether a column holds numbers (right-aligned).
fn numeric(col: CatalogCol) -> bool {
    matches!(
        col,
        CatalogCol::FilesSize
            | CatalogCol::Used
            | CatalogCol::Capacity
            | CatalogCol::Free
            | CatalogCol::Files
            | CatalogCol::Folders
    )
}

impl OxycatApp {
    /// The catalogs in the table's order.
    fn sorted_catalogs(&self) -> Vec<&CatalogInfo> {
        let mut cats: Vec<&CatalogInfo> = self.listing.catalogs.iter().collect();
        sort_catalogs(&mut cats, self.catalogs.sort.0, self.catalogs.sort.1);
        cats
    }

    /// Files of the selected catalogs, in the table's order.
    pub(super) fn selected_files(&self) -> Vec<PathBuf> {
        let cats = self.sorted_catalogs();
        self.catalogs.selection.rows.iter().filter_map(|&i| cats.get(i)).map(|c| c.file.clone()).collect()
    }

    /// Text of a cell.
    fn cell(&self, c: &CatalogInfo, col: CatalogCol) -> String {
        let v = &c.volume;
        let dash = || "—".to_owned();
        let size = |b: Option<u64>| b.map_or_else(dash, |b| self.fmt.size(b));
        let flag = |on: bool| if on { "✔".to_owned() } else { String::new() };
        match col {
            CatalogCol::Name => v.name.clone(),
            CatalogCol::Comment => v.comment.clone(),
            CatalogCol::Archive => flag(v.archive),
            CatalogCol::Preserved => flag(v.preserved),
            CatalogCol::FilesSize => self.fmt.size(c.bytes),
            CatalogCol::Used => size(used_bytes(v)),
            CatalogCol::Capacity => size(v.total_bytes),
            CatalogCol::Free => size(v.free_bytes),
            CatalogCol::Files => self.fmt.int(v.file_count),
            CatalogCol::Folders => self.fmt.int(v.dir_count),
            CatalogCol::Serial => v.serial.clone().unwrap_or_else(dash),
            CatalogCol::Filesystem => v.filesystem.clone().unwrap_or_else(dash),
            CatalogCol::Source => v.source_path.clone(),
            CatalogCol::CatalogedOn => self.fmt.date(Some(v.cataloged_at)),
        }
    }

    pub(super) fn catalogs_ui(&mut self, ui: &mut egui::Ui) {
        match self.catalogs.view.take() {
            Some(view) => self.catalogs.view = self.diff_ui(ui, view),
            None => self.catalogs_table(ui),
        }
    }

    /// Picks up the result of a running comparison (called every frame).
    pub(super) fn poll_compare(&mut self) {
        if let Some(view) = &mut self.catalogs.view {
            view.poll();
            if view.job.is_some() {
                // Keeps the loading progress moving.
                self.ctx.request_repaint_after(Duration::from_millis(100));
            }
        }
    }

    /// A key pressed in the comparison tree.
    pub(super) fn diff_tree_key(&mut self, key: TreeKey) {
        if let Some(view) = self.catalogs.view.as_mut().filter(|v| v.diff().is_some()) {
            view.tree_key(key);
        }
    }

    /// Starts comparing the selected catalogs.
    fn start_compare(&mut self) {
        let catalogs = self
            .selected_files()
            .into_iter()
            .filter_map(|f| self.catalog(&f).map(|c| (f, c.volume.name.clone(), c.modified)))
            .collect();
        let mut view = DiffView {
            catalogs,
            job: None,
            result: None,
            tree: DirTree::new(),
            parents: HashMap::new(),
            expanded: HashSet::from([None]),
            current: None,
            tree_scroll: false,
            tree_offset: 0.0,
            descending: false,
        };
        self.restart_compare(&mut view);
        self.catalogs.view = Some(view);
    }

    /// (Re)starts the comparison of a view's catalogs on a background thread, with the current options.
    fn restart_compare(&mut self, view: &mut DiffView) {
        let files: Vec<PathBuf> = view.catalogs.iter().map(|(f, _, _)| f.clone()).collect();
        // The compared versions are the ones read now.
        for (file, _, modified) in &mut view.catalogs {
            if let Some(c) = self.listing.catalogs.iter().find(|c| c.file == *file) {
                *modified = c.modified;
            }
        }
        let (cancel, loaded) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicUsize::new(0)));
        let (tx, rx) = channel();
        let (thread_cancel, thread_loaded, ctx, opts) =
            (Arc::clone(&cancel), Arc::clone(&loaded), self.ctx.clone(), self.settings.diff);
        let spawned = std::thread::Builder::new().name("oxycat-compare".to_owned()).spawn(move || {
            let _ = tx.send(compare(&files, opts, &thread_cancel, &thread_loaded));
            ctx.request_repaint();
        });
        view.result = None;
        // Replacing the job drops (and so cancels) the previous one.
        view.job = None;
        match spawned {
            Ok(_) => view.job = Some(CompareJob { cancel, loaded, rx }),
            Err(e) => view.result = Some(Err(e.to_string())),
        }
    }

    /// The comparison view; returns the view to keep, `None` to go back to the table.
    fn diff_ui(&mut self, ui: &mut egui::Ui, mut view: DiffView) -> Option<DiffView> {
        let s = self.fmt.s;
        let present: Vec<Option<SystemTime>> =
            view.catalogs.iter().map(|(f, _, _)| self.catalog(f).map(|c| c.modified)).collect();
        let gone = present.iter().any(Option::is_none);
        let stale = gone || present.iter().zip(&view.catalogs).any(|(now, (_, _, then))| *now != Some(*then));
        let (mut back, mut again) = (false, false);
        ui.horizontal(|ui| {
            back = ui.button(s.back_to_catalogs).clicked();
            let names: Vec<&str> = view.catalogs.iter().map(|(_, n, _)| n.as_str()).collect();
            ui.label(fill(s.comparing, &[("names", &names.join(" · "))]));
            ui.separator();
            let mut opts = self.settings.diff;
            let mut ignore_sizes = !opts.sizes;
            ui.checkbox(&mut opts.dates, s.diff_dates);
            ui.checkbox(&mut ignore_sizes, s.diff_ignore_sizes);
            opts.sizes = !ignore_sizes;
            if opts != self.settings.diff {
                self.settings.diff = opts;
                self.save_settings();
                again = !gone;
            }
            again |= ui.add_enabled(!gone, egui::Button::new(s.compare_again)).clicked();
        });
        if stale && view.job.is_none() {
            ui.colored_label(ui.visuals().warn_fg_color, s.diff_stale);
        }
        ui.separator();
        if back {
            return None;
        }
        if again {
            self.restart_compare(&mut view);
        }
        if let Some(job) = &view.job {
            let mut cancel = false;
            ui.horizontal(|ui| {
                ui.spinner();
                let n = job.loaded.load(Ordering::Relaxed).to_string();
                ui.label(fill(s.diff_loading, &[("n", &n), ("total", &view.catalogs.len().to_string())]));
                cancel = ui.button(s.cancel).clicked();
            });
            return (!cancel).then_some(view);
        }
        match &view.result {
            Some(Err(e)) => {
                ui.colored_label(ui.visuals().error_fg_color, fill(s.diff_failed, &[("error", e)]));
            }
            Some(Ok(r)) if r.diff.is_empty() => {
                ui.label(RichText::new(s.diff_none).heading());
            }
            Some(Ok(_)) => self.diff_panes(ui, &mut view),
            None => {}
        }
        Some(view)
    }

    /// The tree of folders with differences and the differences of the current folder.
    fn diff_panes(&self, ui: &mut egui::Ui, view: &mut DiffView) {
        egui::Panel::left("diff_tree").resizable(true).default_size(260.0).min_size(120.0).show(ui, |ui| {
            let rows = visible_tree(ROOT, &view.tree, &view.expanded);
            let event = tree_view(
                ui,
                "diff_tree_scroll",
                &rows,
                &view.expanded,
                view.current,
                &mut view.tree_scroll,
                &mut view.tree_offset,
            );
            match event {
                Some(TreeMove::Go(id)) => view.go(id),
                Some(TreeMove::Toggle(id)) => toggle_folder(&mut view.expanded, id),
                None => {}
            }
        });
        egui::CentralPanel::default().show(ui, |ui| {
            if let Some(id) = self.diff_rows(ui, view) {
                view.go(Some(id));
            }
        });
    }

    /// Rows of the current folder; returns the folder double-clicked, if any.
    fn diff_rows(&self, ui: &mut egui::Ui, view: &mut DiffView) -> Option<i64> {
        let s = self.fmt.s;
        let diff = view.diff()?;
        let mut rows: Vec<i64> = diff.children.get(&view.current).cloned().unwrap_or_default();
        if view.descending {
            rows.reverse();
        }
        let (mut flip, mut open) = (false, None);
        let mut table = TableBuilder::new(ui)
            .id_salt("diff_rows")
            .striped(true)
            .resizable(true)
            .sense(Sense::click())
            .auto_shrink([false, false])
            .cell_layout(Layout::left_to_right(Align::Center))
            .column(Column::initial(360.0).at_least(80.0).clip(true));
        for _ in &view.catalogs {
            table = table.column(Column::initial(110.0).at_least(40.0).clip(true));
        }
        table
            .header(22.0, |mut header| {
                header.col(|ui| {
                    let arrow = if view.descending { " ⏷" } else { " ⏶" };
                    let text = RichText::new(format!("{}{arrow}", s.col_name)).strong();
                    flip = ui.add(egui::Label::new(text).sense(Sense::click())).clicked();
                });
                for (_, name, _) in &view.catalogs {
                    header.col(|ui| {
                        ui.add(egui::Label::new(RichText::new(name).strong()).truncate());
                    });
                }
            })
            .body(|body| {
                body.rows(20.0, rows.len(), |mut row| {
                    let id = rows[row.index()];
                    let node = diff.node(id);
                    row.col(|ui| {
                        entry_icon(ui, node.is_dir, &node.name);
                        ui.add(egui::Label::new(&node.name).truncate().selectable(false));
                    });
                    for cell in &node.cells {
                        row.col(|ui| self.diff_cell(ui, *cell));
                    }
                    if row.response().double_clicked() && node.is_dir {
                        open = Some(id);
                    }
                });
            });
        if flip {
            view.descending = !view.descending;
        }
        open
    }

    /// One catalog's cell of a comparison row: present, missing or different, with details on hover.
    fn diff_cell(&self, ui: &mut egui::Ui, cell: Cell) {
        let s = self.fmt.s;
        let details = |a: Attrs| {
            if a.is_dir {
                s.diff_folder.to_owned()
            } else {
                format!("{} · {}", a.size.map_or_else(|| "—".to_owned(), |b| self.fmt.size(b)), self.fmt.date(a.mtime))
            }
        };
        let (glyph, color, hint) = match cell {
            Cell::NoParent => return,
            Cell::Missing => ("⛔", Color32::from_rgb(0xD9, 0x3B, 0x3B), s.diff_missing.to_owned()),
            Cell::Same(a) => ("✅", Color32::from_rgb(0x2E, 0xA0, 0x43), details(a)),
            Cell::Different(a) => ("⚠", Color32::from_rgb(0xE0, 0x8A, 0x00), details(a)),
        };
        ui.add(egui::Label::new(RichText::new(glyph).color(color)).selectable(false)).on_hover_text(hint);
    }

    /// The table of catalogs and the Compare button.
    fn catalogs_table(&mut self, ui: &mut egui::Ui) {
        let s = self.fmt.s;
        let can_compare = self.catalogs.selection.rows.len() >= 2;
        let mut start = false;
        ui.horizontal(|ui| {
            let button = ui.add_enabled(can_compare, egui::Button::new(s.compare));
            start = button.on_disabled_hover_text(s.compare_hint).clicked();
        });
        if start {
            self.start_compare();
            return;
        }
        ui.add_space(4.0);
        let layout = normalize(&self.settings.columns.catalogs, &CatalogCol::ALL);
        let cells: Vec<Vec<String>> =
            self.sorted_catalogs().iter().map(|c| layout.iter().map(|&col| self.cell(c, col)).collect()).collect();
        let files: Vec<PathBuf> = self.sorted_catalogs().iter().map(|c| c.file.clone()).collect();
        let modifiers = ui.input(|i| i.modifiers);
        let (mut sort_by, mut open, mut changed) = (None, None, false);
        let CatalogsTab { selection, sort, .. } = &mut self.catalogs;
        let chosen = &mut self.settings.columns.catalogs;
        let mut table = TableBuilder::new(ui)
            // Column widths are kept by position: a new column layout starts afresh.
            .id_salt(("catalogs_table", &layout))
            .striped(true)
            .resizable(true)
            .sense(Sense::click())
            .auto_shrink([false, false])
            .cell_layout(Layout::left_to_right(Align::Center));
        for i in 0..layout.len() {
            let column = if i + 1 == layout.len() { Column::remainder() } else { Column::initial(110.0) };
            table = table.column(column.at_least(40.0).clip(true));
        }
        table
            .header(22.0, |mut header| {
                for &col in &layout {
                    header.col(|ui| {
                        let arrow = match *sort {
                            (c, true) if c == col => " ⏶",
                            (c, false) if c == col => " ⏷",
                            _ => "",
                        };
                        let text = RichText::new(format!("{}{arrow}", title(s, col))).strong();
                        let response =
                            ui.add(egui::Label::new(text).sense(Sense::click())).on_hover_text(s.columns_hint);
                        if response.clicked() {
                            sort_by = Some(col);
                        }
                        column_menu_popup(&response, ("catalogs_table", col), |ui| {
                            *chosen = normalize(chosen, &CatalogCol::ALL);
                            let title = |c| title(s, c);
                            changed |= columns_menu(ui, s, chosen, &CatalogCol::ALL, &CatalogCol::DEFAULT, title);
                        });
                    });
                }
            })
            .body(|body| {
                body.rows(20.0, cells.len(), |mut row| {
                    let index = row.index();
                    row.set_selected(selection.rows.contains(&index));
                    for (c, &col) in layout.iter().enumerate() {
                        row.col(|ui| {
                            let label = egui::Label::new(&cells[index][c]).truncate().selectable(false);
                            if numeric(col) {
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| ui.add(label));
                            } else {
                                ui.add(label);
                            }
                        });
                    }
                    let response = row.response();
                    if response.clicked() {
                        selection.click(index, modifiers);
                    }
                    if response.double_clicked() {
                        open = Some(index);
                    }
                });
            });
        if changed {
            self.save_settings();
        }
        let CatalogsTab { selection, sort, .. } = &mut self.catalogs;
        if let Some(col) = sort_by {
            *sort = if sort.0 == col { (col, !sort.1) } else { (col, true) };
            selection.clear();
        }
        if let Some(file) = open.and_then(|i| files.get(i)) {
            self.selected = Some(file.clone());
            self.open_folder(file, None, None);
        }
    }

    pub(super) fn catalogs_status(&mut self, ui: &mut egui::Ui) {
        let s = self.fmt.s;
        if let Some(view) = &self.catalogs.view {
            if let Some(Ok(r)) = &view.result {
                let text = fill(
                    s.diff_status,
                    &[
                        ("n", &self.fmt.int(r.diff.differing() as u64)),
                        ("folders", &self.fmt.int(r.diff.folders_with_differences() as u64)),
                        ("time", &format!("{:.2} s", r.elapsed.as_secs_f64())),
                    ],
                );
                ui.label(text);
            }
            return;
        }
        let cats = self.sorted_catalogs();
        let n = cats.len() as u64;
        let (selected, size) =
            selection_total(self.catalogs.selection.rows.iter().filter_map(|&i| cats.get(i)).map(|c| Some(c.bytes)));
        ui.horizontal(|ui| {
            ui.label(fill(s.catalogs_count, &[("n", &self.fmt.int(n))]));
            if selected > 0 {
                ui.label(fill(s.selection, &[("n", &selected.to_string()), ("size", &self.fmt.size(size))]));
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use egui::Modifiers;
    use egui::accesskit::Role;
    use egui_kittest::Harness;
    use egui_kittest::kittest::{NodeT, Queryable};

    use crate::catalog::query::tests::catalog_of;
    use crate::catalog::store::CatalogDir;
    use crate::gui::app::{OxycatApp, Tab};
    use crate::gui::tests::{harness, shows, step_until};

    /// Relative paths and sizes of a catalog's source (`None` = folder), as for `catalog_of`.
    type Files<'a> = &'a [(&'a str, Option<usize>)];

    /// A catalog directory holding one catalog per (name, files), as `<name>.db`.
    pub(super) fn catalogs(specs: &[(&str, Files<'_>)]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        for (name, files) in specs {
            let (_tmp, info) = catalog_of(name, files);
            std::fs::copy(&info.file, dir.path().join(format!("{name}.db"))).unwrap();
        }
        dir
    }

    /// The Catalogs tab of an interface on `dir`.
    pub(super) fn catalogs_tab(dir: &tempfile::TempDir) -> Harness<'static, OxycatApp> {
        let mut harness = harness(CatalogDir::new(dir.path().to_path_buf()));
        harness.run_steps(2);
        harness.state_mut().tab = Tab::Catalogs;
        harness.run_steps(2);
        harness
    }

    /// Clicks the table cell showing `text` (the last widget showing it: the sidebar lists catalog names too).
    pub(super) fn click_cell(harness: &mut Harness<'static, OxycatApp>, text: &str, modifiers: Modifiers) {
        harness.query_all_by(|n| n.value().is_some_and(|v| v == text)).last().unwrap().click_modifiers(modifiers);
        harness.run_steps(2);
    }

    pub(super) fn compare_enabled(harness: &Harness<'static, OxycatApp>) -> bool {
        !harness.get_by_role_and_label(Role::Button, "Compare").accesskit_node().is_disabled()
    }

    #[test]
    fn catalogs_table_lists_and_opens() {
        let dir = catalogs(&[("Disk A", &[("x.txt", Some(3))]), ("Disk B", &[("y.txt", Some(4))])]);
        let mut harness = catalogs_tab(&dir);
        assert!(shows(&harness, "Disk A") && shows(&harness, "Disk B"));
        assert!(shows(&harness, "2 catalogs"));
        harness.run_steps(30);
        for _ in 0..2 {
            click_cell(&mut harness, "Disk B", Modifiers::NONE);
        }
        assert_eq!(harness.state().tab, Tab::Folders);
        assert_eq!(harness.state().folders.catalog.as_ref().unwrap().volume.name, "Disk B");
    }

    #[test]
    fn tab_has_an_icon() {
        let dir = catalogs(&[]);
        let mut harness = harness(CatalogDir::new(dir.path().to_path_buf()));
        harness.run_steps(2);
        harness.get_by_role_and_label(Role::Button, "🖴 Catalogs").click();
        harness.run_steps(2);
        assert_eq!(harness.state().tab, Tab::Catalogs);
    }

    /// Right-clicks the header showing `title` and steps until its menu is open.
    pub(super) fn header_menu(harness: &mut Harness<'static, OxycatApp>, title: &str) {
        harness.query_all_by(|n| n.value().is_some_and(|v| v == title)).last().unwrap().click_secondary();
        harness.run_steps(3);
    }

    #[test]
    fn columns_are_chosen_ordered_and_saved() {
        use crate::core::listing::CatalogCol::{
            Capacity, CatalogedOn, Files, FilesSize, Folders, Free, Name, Serial, Source, Used,
        };
        let dir = catalogs(&[("Disk A", &[("x.txt", Some(3))])]);
        let mut harness = catalogs_tab(&dir);
        assert!(!shows(&harness, "Serial number"));
        header_menu(&mut harness, "Capacity");
        harness.get_by_role_and_label(Role::CheckBox, "Serial number").click();
        harness.run_steps(3);
        let shown = [Name, FilesSize, Capacity, Used, Free, Files, Folders, CatalogedOn, Source, Serial];
        assert_eq!(harness.state().settings.columns.catalogs, shown);
        // The last ⏴ moves the last column left.
        harness.get_all_by_label("⏴").last().unwrap().click();
        harness.run_steps(3);
        let moved = [Name, FilesSize, Capacity, Used, Free, Files, Folders, CatalogedOn, Serial, Source];
        assert_eq!(harness.state().settings.columns.catalogs, moved);
        let saved = crate::config::load_settings(dir.path()).0;
        assert_eq!(saved.columns.catalogs, moved);
        harness.get_by_label("Reset columns to default").click();
        harness.run_steps(3);
        assert_eq!(harness.state().settings.columns.catalogs, crate::core::listing::CatalogCol::DEFAULT);
    }

    #[test]
    fn compare_needs_two() {
        let dir = catalogs(&[("Disk A", &[("x.txt", Some(3))]), ("Disk B", &[("y.txt", Some(4))])]);
        let mut harness = catalogs_tab(&dir);
        assert!(!compare_enabled(&harness));
        click_cell(&mut harness, "Disk A", Modifiers::NONE);
        assert!(!compare_enabled(&harness));
        click_cell(&mut harness, "Disk B", Modifiers::COMMAND);
        assert!(compare_enabled(&harness));
        assert_eq!(harness.state().catalogs.selection.rows.len(), 2);
    }

    /// Selects every catalog of the table and starts comparing them, then waits for the result.
    fn compare_all(harness: &mut Harness<'static, OxycatApp>, names: &[&str]) {
        for (i, name) in names.iter().enumerate() {
            click_cell(harness, name, if i == 0 { Modifiers::NONE } else { Modifiers::COMMAND });
        }
        harness.get_by_role_and_label(Role::Button, "Compare").click();
        harness.step();
        wait_compared(harness);
    }

    fn wait_compared(harness: &mut Harness<'static, OxycatApp>) {
        step_until(harness, |app| app.catalogs.view.as_ref().is_some_and(|v| v.result.is_some()));
    }

    fn count(harness: &Harness<'static, OxycatApp>, text: &str) -> usize {
        harness.query_all_by(|n| n.value().is_some_and(|v| v == text)).count()
    }

    #[test]
    fn compare_shows_differences() {
        let dir = catalogs(&[("Disk A", &[("x.txt", Some(3)), ("Vide", None)]), ("Disk B", &[("x.txt", Some(4))])]);
        let mut harness = catalogs_tab(&dir);
        compare_all(&mut harness, &["Disk A", "Disk B"]);
        assert!(shows(&harness, "Vide"));
        assert!(shows(&harness, "x.txt"));
        assert_eq!(count(&harness, "⚠"), 2);
        assert!(harness.query_by_label_contains("2 differences · 1 folders with differences").is_some());

        harness.get_by_label("Ignore sizes").click();
        harness.step();
        wait_compared(&mut harness);
        assert!(!shows(&harness, "x.txt"));
        assert!(shows(&harness, "Vide"));
        assert!(!harness.state().settings.diff.sizes);

        harness.get_by_label("⬅ Catalogs").click();
        harness.run_steps(2);
        assert!(harness.state().catalogs.view.is_none());
    }

    #[test]
    fn compare_identical_says_so() {
        let files: Files<'_> = &[("a.txt", Some(3)), ("D/b.txt", Some(1))];
        let dir = catalogs(&[("Disk A", files), ("Disk B", files)]);
        let mut harness = catalogs_tab(&dir);
        compare_all(&mut harness, &["Disk A", "Disk B"]);
        assert!(shows(&harness, "No difference"));
    }

    #[test]
    fn stale_comparison_is_flagged() {
        let dir = catalogs(&[("Disk A", &[("x.txt", Some(3))]), ("Disk B", &[("x.txt", Some(4))])]);
        let mut harness = catalogs_tab(&dir);
        compare_all(&mut harness, &["Disk A", "Disk B"]);
        assert!(!shows(&harness, "A compared catalog changed since: compare again."));
        std::fs::remove_file(dir.path().join("Disk B.db")).unwrap();
        harness.state_mut().reload();
        harness.run_steps(2);
        assert!(shows(&harness, "A compared catalog changed since: compare again."));
        assert!(harness.get_by_role_and_label(Role::Button, "Compare again").accesskit_node().is_disabled());
    }

    #[test]
    fn unreadable_catalog_fails_cleanly() {
        let dir = catalogs(&[("Disk A", &[("x.txt", Some(3))]), ("Disk B", &[("x.txt", Some(4))])]);
        let mut harness = catalogs_tab(&dir);
        click_cell(&mut harness, "Disk A", Modifiers::NONE);
        click_cell(&mut harness, "Disk B", Modifiers::COMMAND);
        std::fs::write(dir.path().join("Disk B.db"), b"garbage, not a catalog").unwrap();
        harness.get_by_role_and_label(Role::Button, "Compare").click();
        harness.step();
        wait_compared(&mut harness);
        assert!(harness.query_by_label_contains("Comparison failed").is_some());
        assert!(harness.query_by_label_contains("Disk B.db").is_some());
        harness.get_by_label("⬅ Catalogs").click();
        harness.run_steps(2);
        assert!(harness.state().catalogs.view.is_none());
    }

    #[test]
    fn folder_keys_do_not_act_from_the_catalogs_tab() {
        let dir = catalogs(&[("Disk A", &[("D/x.txt", Some(3))])]);
        let mut harness = catalogs_tab(&dir);
        let file = dir.path().join("Disk A.db");
        let conn = crate::catalog::store::open_read(&file).unwrap();
        let d = crate::catalog::query::children(&conn, None).unwrap().remove(0);
        let x = crate::catalog::query::children(&conn, Some(d.id)).unwrap().remove(0);
        drop(conn);
        harness.state_mut().open_folder(&file, Some(d.id), Some(x.id));
        assert_eq!(harness.state().folders.selection.rows.len(), 1);
        harness.state_mut().tab = Tab::Catalogs;
        harness.run_steps(2);
        // The output of the step that handled the event says whether anything was copied.
        harness.event(egui::Event::Copy);
        harness.step();
        let commands = &harness.output().platform_output.commands;
        assert!(!commands.iter().any(|c| matches!(c, egui::OutputCommand::CopyText(_))));
        harness.key_press(egui::Key::Backspace);
        harness.run_steps(2);
        harness.state_mut().tab = Tab::Folders;
        harness.run_steps(2);
        assert!(shows(&harness, "x.txt"));
    }

    #[test]
    fn comparison_glyphs_are_in_the_fonts() {
        let harness = catalogs_tab(&catalogs(&[]));
        let font = egui::FontId::proportional(14.0);
        harness.ctx.fonts_mut(|f| {
            for c in ['✅', '⛔', '⚠', '🖴', '⏴', '⏵'] {
                assert!(f.has_glyph(&font, c), "{c}");
            }
        });
    }
}
