//! The shared file table of the Search and Folders tabs: virtualized rows, sortable headers, multi-selection,
//! double-click and context menu.

use std::collections::{BTreeSet, HashMap};
use std::path::Path;

use egui::{Align, Layout, RichText, Sense};
use egui_extras::{Column, TableBuilder};

use super::app::Fmt;
use crate::core::columns::{FileCol, move_column, set_shown};
use crate::core::listing::{SortKey, share_rgb};
use crate::i18n::Strings;

/// Selected rows (indices into the displayed list).
#[derive(Debug, Default)]
pub(super) struct Selection {
    pub rows: BTreeSet<usize>,
    anchor: Option<usize>,
}

impl Selection {
    pub fn only(&mut self, row: usize) {
        self.rows = BTreeSet::from([row]);
        self.anchor = Some(row);
    }

    pub fn clear(&mut self) {
        self.rows.clear();
        self.anchor = None;
    }

    /// Click with Ctrl (toggle) or Shift (range from the last clicked row) like a file manager.
    pub fn click(&mut self, row: usize, modifiers: egui::Modifiers) {
        match self.anchor {
            Some(anchor) if modifiers.shift => self.rows = (anchor.min(row)..=anchor.max(row)).collect(),
            _ if modifiers.command => {
                if !self.rows.remove(&row) {
                    self.rows.insert(row);
                }
                self.anchor = Some(row);
            }
            _ => self.only(row),
        }
    }
}

/// An action chosen in the context menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum FileAction {
    Open,
    Reveal,
    Properties,
    Copy(CopyWhat),
    ExportTree,
}

/// What "Copy" puts in the clipboard, one line per selected entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum CopyWhat {
    Name,
    FullPath,
    ParentPath,
    Row,
}

/// A column of the table.
pub(super) struct Col {
    pub title: &'static str,
    pub key: SortKey,
    pub width: f32,
    pub right: bool,
}

impl Col {
    /// A column of the Search and Folders tables; `share` is the share column's current title and sort key.
    pub fn file(s: &Strings, col: FileCol, share: (&'static str, SortKey)) -> Col {
        let (title, key, width, right) = match col {
            FileCol::Name => (s.col_name, SortKey::Name, 360.0, false),
            FileCol::Size => (s.col_size, SortKey::Size, 95.0, true),
            FileCol::Share => (share.0, share.1, 160.0, false),
            FileCol::Date => (s.col_date, SortKey::Date, 135.0, false),
            FileCol::Path => (s.col_path, SortKey::Path, 260.0, false),
            FileCol::Volume => (s.col_catalog, SortKey::Catalog, 90.0, false),
        };
        Col { title, key, width, right }
    }
}

/// Opens `add` as the context menu of a header `response`, kept open while columns are ticked and moved (until a click
/// outside it). The table's id changes with its columns, and so does the header's: the menu gets its own id, `key`
/// (the table and the column), so that it stays open.
pub(super) fn column_menu_popup(
    response: &egui::Response,
    key: impl std::hash::Hash + std::fmt::Debug,
    add: impl FnOnce(&mut egui::Ui),
) {
    egui::Popup::context_menu(response)
        .id(egui::Id::unique(("column_menu", key)))
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(add);
}

/// Header context menu choosing a table's columns: a box per column to show or hide it (the first column of `all`
/// always shows), ⏴ / ⏵ to move a shown one, and a reset to `defaults`. Returns whether `cols` changed.
pub(super) fn columns_menu<T: Copy + PartialEq>(
    ui: &mut egui::Ui,
    s: &Strings,
    cols: &mut Vec<T>,
    all: &[T],
    defaults: &[T],
    title: impl Fn(T) -> &'static str,
) -> bool {
    let before = cols.clone();
    let shown = cols.clone();
    // One line per column: shown ones in their order (with their position), then hidden ones.
    let mut line = |ui: &mut egui::Ui, col: T, pos: Option<usize>| {
        ui.horizontal(|ui| {
            let mut on = pos.is_some();
            if ui.add_enabled(pos != Some(0), egui::Checkbox::new(&mut on, title(col))).changed() {
                set_shown(cols, col, on, all);
            }
            let Some(i) = pos else {
                return;
            };
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let right = ui.add_enabled(i > 0 && i + 1 < shown.len(), egui::Button::new("⏵").small());
                if right.on_hover_text(s.move_right).clicked() {
                    move_column(cols, col, 1);
                }
                let left = ui.add_enabled(i > 1, egui::Button::new("⏴").small());
                if left.on_hover_text(s.move_left).clicked() {
                    move_column(cols, col, -1);
                }
            });
        });
    };
    for (i, &col) in shown.iter().enumerate() {
        line(ui, col, Some(i));
    }
    for &col in all.iter().filter(|c| !shown.contains(c)) {
        line(ui, col, None);
    }
    ui.separator();
    if ui.button(s.reset_columns).clicked() {
        *cols = defaults.to_vec();
    }
    *cols != before
}

/// What happened in the table this frame.
#[derive(Debug, Default)]
pub(super) struct TableOutput {
    pub double_clicked: Option<usize>,
    pub sort_changed: bool,
    /// The share column's switch was clicked.
    pub share_switched: bool,
    pub action: Option<FileAction>,
}

/// Draws the table. `cell(row, col)` gives a cell's text, the first column being the name, drawn after a folder or
/// file icon, and a share column ([`SortKey::Share`] or [`SortKey::ParentShare`], with a switch between both in its
/// header) the label of a bar filled to `share(row)` (in tenths of a percent); `is_dir(row)` picks that icon and, with `medium(row)`, drives the context menu.
/// Right-clicking a header shows `header_menu` (the column chooser).
#[allow(clippy::too_many_arguments, reason = "plain drawing helper shared by two tabs")]
pub(super) fn file_table(
    ui: &mut egui::Ui,
    id: &str,
    fmt: &Fmt,
    cols: &[Col],
    sort: &mut (SortKey, bool),
    rows: usize,
    selection: &mut Selection,
    scroll_to: Option<usize>,
    cell: impl Fn(usize, usize) -> String,
    share: impl Fn(usize) -> u16,
    is_dir: impl Fn(usize) -> bool,
    medium: impl Fn(usize) -> bool,
    header_menu: &mut dyn FnMut(&mut egui::Ui),
) -> TableOutput {
    let s = fmt.s;
    let mut out = TableOutput::default();
    let modifiers = ui.input(|i| i.modifiers);
    let mut table = TableBuilder::new(ui)
        // Column widths are kept by position: a new column layout starts afresh.
        .id_salt((id, cols.iter().map(|c| if is_share(c.key) { SortKey::Share } else { c.key }).collect::<Vec<_>>()))
        .striped(true)
        .resizable(true)
        .sense(Sense::click())
        .auto_shrink([false, false])
        .cell_layout(Layout::left_to_right(Align::Center));
    for (i, col) in cols.iter().enumerate() {
        let column = if i + 1 == cols.len() { Column::remainder() } else { Column::initial(col.width) };
        table = table.column(column.at_least(40.0).clip(true));
    }
    if let Some(row) = scroll_to {
        table = table.scroll_to_row(row, Some(Align::Center));
    }
    table
        .header(22.0, |mut header| {
            for col in cols {
                header.col(|ui| header_cell(ui, id, s, col, sort, &mut out, header_menu));
            }
        })
        .body(|body| {
            body.rows(20.0, rows, |mut row| {
                let index = row.index();
                row.set_selected(selection.rows.contains(&index));
                for (c, col) in cols.iter().enumerate() {
                    row.col(|ui| {
                        let text = cell(index, c);
                        if c == 0 {
                            entry_icon(ui, is_dir(index), &text);
                        }
                        if is_share(col.key) {
                            share_bar(ui, share(index), text);
                        } else if col.right {
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.add(egui::Label::new(text).selectable(false))
                            });
                        } else {
                            ui.add(egui::Label::new(text).truncate().selectable(false));
                        }
                    });
                }
                let response = row.response();
                if response.clicked() {
                    selection.click(index, modifiers);
                }
                if response.double_clicked() {
                    out.double_clicked = Some(index);
                }
                if response.secondary_clicked() && !selection.rows.contains(&index) {
                    selection.only(index);
                }
                response.context_menu(|ui| {
                    let available = medium(index);
                    let mut item = |ui: &mut egui::Ui, label: &str, action: FileAction, enabled: bool| {
                        let button = ui.add_enabled(enabled, egui::Button::new(label));
                        let button = if enabled { button } else { button.on_disabled_hover_text(s.needs_medium) };
                        if button.clicked() {
                            out.action = Some(action);
                            ui.close();
                        }
                    };
                    item(ui, s.open, FileAction::Open, available);
                    item(ui, s.show_in_explorer, FileAction::Reveal, available);
                    if crate::platform::HAS_PROPERTIES {
                        item(ui, s.properties, FileAction::Properties, available);
                    }
                    ui.separator();
                    ui.menu_button(s.copy, |ui| {
                        for (label, what) in [
                            (s.copy_name, CopyWhat::Name),
                            (s.copy_full_path, CopyWhat::FullPath),
                            (s.copy_parent_path, CopyWhat::ParentPath),
                            (s.copy_row, CopyWhat::Row),
                        ] {
                            item(ui, label, FileAction::Copy(what), true);
                        }
                    });
                    if is_dir(index) {
                        item(ui, s.export_tree, FileAction::ExportTree, true);
                    }
                });
            });
        });
    out
}

/// A column header: its title, which sorts by the column when clicked, and the share column's switch.
fn header_cell(
    ui: &mut egui::Ui,
    id: &str,
    s: &Strings,
    col: &Col,
    sort: &mut (SortKey, bool),
    out: &mut TableOutput,
    header_menu: &mut dyn FnMut(&mut egui::Ui),
) {
    let arrow = match *sort {
        (key, true) if key == col.key => " ⏶",
        (key, false) if key == col.key => " ⏷",
        _ => "",
    };
    let label = egui::Label::new(RichText::new(format!("{}{arrow}", col.title)).strong()).sense(Sense::click());
    let response = ui.add(label).on_hover_text(s.columns_hint);
    if response.clicked() {
        *sort = if sort.0 == col.key { (col.key, !sort.1) } else { (col.key, true) };
        out.sort_changed = true;
    }
    let key = if is_share(col.key) { SortKey::Share } else { col.key };
    column_menu_popup(&response, (id, key), |ui| header_menu(ui));
    if is_share(col.key) && ui.small_button("↔").on_hover_text(s.share_switch).clicked() {
        out.share_switched = true;
    }
}

/// Whether a column is the share column.
fn is_share(key: SortKey) -> bool {
    matches!(key, SortKey::Share | SortKey::ParentShare)
}

/// A share bar, green to red through yellow as it fills, followed by its percentage.
fn share_bar(ui: &mut egui::Ui, permille: u16, label: String) {
    const LABEL_WIDTH: f32 = 52.0;
    let [r, g, b] = share_rgb(permille);
    let bar = egui::ProgressBar::new(f32::from(permille) / 1000.0)
        .fill(egui::Color32::from_rgb(r, g, b))
        .desired_width((ui.available_width() - LABEL_WIDTH).max(8.0))
        .desired_height(10.0);
    ui.add(bar);
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| ui.add(egui::Label::new(label).selectable(false)));
}

/// Folder or file icon in front of an entry name: the OS icon of the file type when there is one.
pub(super) fn entry_icon(ui: &mut egui::Ui, is_dir: bool, name: &str) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(16.0, 16.0), Sense::hover());
    if is_dir {
        paint_folder(ui.painter(), rect, false);
        return;
    }
    let ext = Path::new(name).extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    if let Some(texture) = file_type_icon(ui.ctx(), &ext) {
        let uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
        ui.painter().image(texture.id(), rect, uv, egui::Color32::WHITE);
    } else {
        let color = ui.visuals().text_color();
        let font = egui::TextStyle::Body.resolve(ui.style());
        ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, "📄", font, color);
    }
}

/// OS icons already loaded, by lowercase extension (`None`: the OS has none).
type IconCache = HashMap<String, Option<egui::TextureHandle>>;

/// The OS icon of files with extension `ext`, asked for once per extension and kept in egui's memory.
fn file_type_icon(ctx: &egui::Context, ext: &str) -> Option<egui::TextureHandle> {
    let id = egui::Id::unique("file_type_icons");
    if let Some(cached) = ctx.data_mut(|d| d.get_temp_mut_or_default::<IconCache>(id).get(ext).cloned()) {
        return cached;
    }
    let name = if ext.is_empty() { "file".to_owned() } else { format!("file.{ext}") };
    // The 32 px icon stays sharp on high-DPI screens; the 16 px one is drawn pixel for pixel otherwise.
    let large = ctx.pixels_per_point() > 1.25;
    let texture = crate::platform::file_icon(&name, large).map(|icon| {
        let image = egui::ColorImage::from_rgba_unmultiplied(icon.size, &icon.rgba);
        ctx.load_texture(format!("file-icon-{ext}"), image, egui::TextureOptions::LINEAR)
    });
    ctx.data_mut(|d| d.get_temp_mut_or_default::<IconCache>(id).insert(ext.to_owned(), texture.clone()));
    texture
}

/// Folder icon colors, the classic manila yellow (readable on light and dark backgrounds): body, the
/// darker back of an open folder, and the outline.
const FOLDER_COLOR: egui::Color32 = egui::Color32::from_rgb(0xF2, 0xC2, 0x4E);
const FOLDER_BACK: egui::Color32 = egui::Color32::from_rgb(0xC9, 0x93, 0x2A);
const FOLDER_EDGE: egui::Color32 = egui::Color32::from_rgb(0x8A, 0x62, 0x14);

/// Paints a small folder icon centered in `rect`, open (front flap tilted down) or closed.
pub(super) fn paint_folder(painter: &egui::Painter, rect: egui::Rect, open: bool) {
    let c = rect.center();
    let p = |x: f32, y: f32| egui::pos2(c.x + x, c.y + y);
    let edge = egui::Stroke::new(1.0, FOLDER_EDGE);
    let tab = egui::Rect::from_min_max(p(-7.0, -6.0), p(-1.5, -3.5));
    let body = egui::Rect::from_min_max(p(-7.0, -4.0), p(7.0, 5.5));
    painter.rect(tab, 1.0, if open { FOLDER_BACK } else { FOLDER_COLOR }, edge, egui::StrokeKind::Middle);
    painter.rect(body, 1.0, if open { FOLDER_BACK } else { FOLDER_COLOR }, edge, egui::StrokeKind::Middle);
    if open {
        let flap = vec![p(-4.5, -1.0), p(8.5, -1.0), p(6.5, 5.5), p(-7.0, 5.5)];
        painter.add(egui::Shape::convex_polygon(flap, FOLDER_COLOR, edge));
    }
}
