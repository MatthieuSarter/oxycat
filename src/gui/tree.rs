//! The folder tree widget of the Folders tab and of the comparison view.

use std::collections::HashSet;

use super::list::paint_folder;
use crate::core::listing::{TreeKey, TreeMove, TreeRow};

/// Draws the visible `rows` of a tree (see [`crate::core::listing::visible_tree`]) in a scroll area named `salt`,
/// highlighting `current`. When `*scroll` is set, it is cleared and `current` is scrolled into view if it is out of
/// it; `*offset` keeps the scroll offset between frames. Returns what the user did: a folder other than the current
/// one clicked ([`TreeMove::Go`]), or a folder's arrow clicked or the folder double-clicked ([`TreeMove::Toggle`]).
#[allow(clippy::cast_precision_loss, reason = "row counts and depths are far below f32 precision limits")]
pub(super) fn tree_view(
    ui: &mut egui::Ui,
    salt: &str,
    rows: &[TreeRow<'_>],
    expanded: &HashSet<Option<i64>>,
    current: Option<i64>,
    scroll: &mut bool,
    offset: &mut f32,
) -> Option<TreeMove> {
    let row_height = ui.spacing().interact_size.y;
    let mut area = egui::ScrollArea::both().id_salt(salt).auto_shrink(false);
    if std::mem::take(scroll)
        && let Some(i) = rows.iter().position(|r| r.id == current)
    {
        // Only scroll when the current folder is out of view (e.g. reached from a search result):
        // a folder clicked in the tree is already visible, and recentering on it is jarring.
        let row_step = row_height + ui.spacing().item_spacing.y;
        let (top, view) = (i as f32 * row_step, ui.available_height());
        if top < *offset || top + row_height > *offset + view {
            area = area.vertical_scroll_offset((top - view / 2.0).max(0.0));
        }
    }
    let mut event = None;
    let output = area.show_rows(ui, row_height, rows.len(), |ui, range| {
        for row in &rows[range] {
            let open = expanded.contains(&row.id);
            let inner = ui.horizontal(|ui| {
                ui.set_height(row_height);
                ui.add_space(row.follows.len() as f32 * TREE_INDENT);
                let arrow = [row_height * 0.8, row_height];
                let arrow_rect = if row.has_children {
                    let icon = if open { "⏷" } else { "⏵" };
                    let response = ui.add_sized(arrow, egui::Button::new(icon).frame(false));
                    if response.clicked() {
                        event = Some(TreeMove::Toggle(row.id));
                    }
                    response.rect
                } else {
                    ui.allocate_exact_size(arrow.into(), egui::Sense::hover()).0
                };
                let is_current = row.id == current;
                let (icon_rect, icon) = ui.allocate_exact_size(egui::vec2(16.0, row_height), egui::Sense::click());
                paint_folder(ui.painter(), icon_rect, is_current || (open && row.has_children));
                let label = ui.selectable_label(is_current, row.name);
                if (label.clicked() || icon.clicked()) && !is_current {
                    event = Some(TreeMove::Go(row.id));
                }
                if (label.double_clicked() || icon.double_clicked()) && row.has_children {
                    event = Some(TreeMove::Toggle(row.id));
                }
                arrow_rect
            });
            paint_connectors(ui, row, open, inner.response.rect, inner.inner);
        }
    });
    *offset = output.state.clamped_offset().y;
    event
}

/// Expands a collapsed folder of the tree, or collapses an expanded one.
pub(super) fn toggle_folder(expanded: &mut HashSet<Option<i64>>, id: Option<i64>) {
    if !expanded.remove(&id) {
        expanded.insert(id);
    }
}

/// Folder tree key of this frame: an arrow, or a character typed without Ctrl / Alt.
pub(super) fn tree_key_pressed(ctx: &egui::Context) -> Option<TreeKey> {
    ctx.input(|i| {
        if i.modifiers.command || i.modifiers.alt {
            return None;
        }
        let arrows = [
            (egui::Key::ArrowUp, TreeKey::Up),
            (egui::Key::ArrowDown, TreeKey::Down),
            (egui::Key::ArrowLeft, TreeKey::Left),
            (egui::Key::ArrowRight, TreeKey::Right),
        ];
        arrows.into_iter().find(|&(k, _)| i.key_pressed(k)).map(|(_, key)| key).or_else(|| {
            i.events.iter().find_map(|e| match e {
                egui::Event::Text(t) => t.chars().find(|c| !c.is_whitespace()).map(TreeKey::Char),
                _ => None,
            })
        })
    })
}

/// Horizontal step between two levels of the folder tree.
const TREE_INDENT: f32 = 16.0;

/// Draws the dotted lines tying a tree row to its parent and siblings, like the classic Windows tree view.
#[allow(clippy::cast_precision_loss, reason = "depths are far below f32 precision limits")]
fn paint_connectors(ui: &egui::Ui, row: &TreeRow<'_>, open: bool, row_rect: egui::Rect, arrow: egui::Rect) {
    let half_gap = ui.spacing().item_spacing.y / 2.0;
    let (top, bottom, mid) = (row_rect.top() - half_gap, row_rect.bottom() + half_gap, arrow.center().y);
    // A dot spacing that divides the row step, so the dots line up from one row to the next.
    let step = bottom - top;
    let spacing = step / (step / 3.0).round().max(1.0);
    let depth = row.follows.len();
    let column = |level: usize| arrow.center().x - (depth - level) as f32 * TREE_INDENT;
    let vertical = |x: f32, from: f32, to: f32| [egui::pos2(x, from), egui::pos2(x, to)];
    let glyph = arrow.width() / 3.0;
    let mut lines = Vec::new();
    if let Some((&more_below, outer)) = row.follows.split_last() {
        // Lines of the ancestors that still have siblings further down, passing by.
        for (level, _) in outer.iter().enumerate().filter(|&(_, &follows)| follows) {
            lines.push(vertical(column(level), top, bottom));
        }
        // This folder's own branch, continuing down when a sibling follows.
        let x = column(depth - 1);
        lines.push(vertical(x, top, if more_below { bottom } else { mid }));
        let end = if row.has_children { arrow.center().x - glyph } else { arrow.right() };
        lines.push([egui::pos2(x, mid), egui::pos2(end, mid)]);
    }
    if open && row.has_children {
        lines.push(vertical(arrow.center().x, mid + glyph, bottom));
    }
    let color = ui.visuals().weak_text_color();
    for line in lines {
        ui.painter().extend(egui::Shape::dotted_line(&line, color, spacing, 0.8));
    }
}
