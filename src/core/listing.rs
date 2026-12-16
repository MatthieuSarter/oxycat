//! Pure helpers behind the interface lists: filtering, sorting, totals, clipboard and tree export, date display.

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::fmt::Write;
use std::path::PathBuf;

use jiff::Timestamp;
use jiff::fmt::strtime;
use jiff::tz::TimeZone;
use serde::{Deserialize, Serialize};

use super::fold::fold;
use super::model::{Entry, Hit, Volume};
use crate::catalog::store::CatalogInfo;

/// Line ending of exported text: the platform's own, so pasted or saved text looks native.
pub const NEWLINE: &str = if cfg!(windows) { "\r\n" } else { "\n" };

/// Catalogs whose name or comment contains `filter` (case- and accent-insensitive); all when it is blank.
#[must_use]
pub fn filter_catalogs<'a>(cats: &'a [CatalogInfo], filter: &str) -> Vec<&'a CatalogInfo> {
    let needle = fold(filter.trim());
    cats.iter()
        .filter(|c| fold(&c.volume.name).contains(&needle) || fold(&c.volume.comment).contains(&needle))
        .collect()
}

/// Columns of the catalog table.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CatalogCol {
    Name,
    Comment,
    Archive,
    Preserved,
    /// Total size of the cataloged files.
    FilesSize,
    Used,
    /// Volume capacity.
    Capacity,
    Free,
    Files,
    Folders,
    Serial,
    Filesystem,
    Source,
    CatalogedOn,
}

impl CatalogCol {
    /// Columns shown by default, in their default order.
    pub const DEFAULT: [CatalogCol; 9] = [
        CatalogCol::Name,
        CatalogCol::FilesSize,
        CatalogCol::Capacity,
        CatalogCol::Used,
        CatalogCol::Free,
        CatalogCol::Files,
        CatalogCol::Folders,
        CatalogCol::CatalogedOn,
        CatalogCol::Source,
    ];

    /// Every column, in the order the column menu lists hidden ones.
    pub const ALL: [CatalogCol; 14] = [
        CatalogCol::Name,
        CatalogCol::Comment,
        CatalogCol::Archive,
        CatalogCol::Preserved,
        CatalogCol::FilesSize,
        CatalogCol::Used,
        CatalogCol::Capacity,
        CatalogCol::Free,
        CatalogCol::Files,
        CatalogCol::Folders,
        CatalogCol::Serial,
        CatalogCol::Filesystem,
        CatalogCol::Source,
        CatalogCol::CatalogedOn,
    ];
}

/// Used space of a volume: total minus free, when both are known.
#[must_use]
pub fn used_bytes(v: &Volume) -> Option<u64> {
    v.total_bytes.zip(v.free_bytes).map(|(total, free)| total.saturating_sub(free))
}

/// Sorts catalogs by a column: text by folded text, unknown values first; equal values by folded name.
pub fn sort_catalogs(cats: &mut [&CatalogInfo], col: CatalogCol, ascending: bool) {
    let text = |s: Option<&str>| s.map(fold);
    let by = |a: &CatalogInfo, b: &CatalogInfo| {
        let (x, y) = (&a.volume, &b.volume);
        match col {
            CatalogCol::Name => Ordering::Equal,
            CatalogCol::Comment => fold(&x.comment).cmp(&fold(&y.comment)),
            CatalogCol::Archive => x.archive.cmp(&y.archive),
            CatalogCol::Preserved => x.preserved.cmp(&y.preserved),
            CatalogCol::FilesSize => a.bytes.cmp(&b.bytes),
            CatalogCol::Used => used_bytes(x).cmp(&used_bytes(y)),
            CatalogCol::Capacity => x.total_bytes.cmp(&y.total_bytes),
            CatalogCol::Free => x.free_bytes.cmp(&y.free_bytes),
            CatalogCol::Files => x.file_count.cmp(&y.file_count),
            CatalogCol::Folders => x.dir_count.cmp(&y.dir_count),
            CatalogCol::Serial => text(x.serial.as_deref()).cmp(&text(y.serial.as_deref())),
            CatalogCol::Filesystem => text(x.filesystem.as_deref()).cmp(&text(y.filesystem.as_deref())),
            CatalogCol::Source => fold(&x.source_path).cmp(&fold(&y.source_path)),
            CatalogCol::CatalogedOn => x.cataloged_at.cmp(&y.cataloged_at),
        }
    };
    cats.sort_by(|a, b| {
        let order = by(a, b).then_with(|| fold(&a.volume.name).cmp(&fold(&b.volume.name)));
        if ascending { order } else { order.reverse() }
    });
}

/// Columns a list can be sorted by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum SortKey {
    /// Entry name.
    #[default]
    Name,
    /// Size (a folder's is the total size of its files, at any depth).
    Size,
    /// Share of the size in its catalog's total.
    Share,
    /// Share of the size in its parent folder's total.
    ParentShare,
    /// Modification date.
    Date,
    /// Parent folder path.
    Path,
    /// Catalog name.
    Catalog,
}

/// One row of the search results: hits identical but for their volume, sorted by catalog name; never empty.
pub type HitRow = Vec<Hit>;

/// Rows of the search results, in the order of `hits`: one per hit, or with `group`, one per set of hits that are the
/// same entry found on several volumes: same name and parent folder path, plus same size and modification date for a
/// file, same children names for a folder (a folder's date changes as soon as its content does, or when it is copied).
#[must_use]
pub fn hit_rows(hits: impl IntoIterator<Item = Hit>, group: bool) -> Vec<HitRow> {
    let mut rows: Vec<HitRow> = Vec::new();
    let mut index = HashMap::new();
    for hit in hits {
        if !group {
            rows.push(vec![hit]);
            continue;
        }
        let mtime = if hit.entry.is_dir { None } else { hit.entry.mtime };
        // A folder's total size is left out, like its date: its children names already identify it.
        let size = if hit.entry.is_dir { None } else { hit.entry.size };
        let key = (hit.entry.name.clone(), size, mtime, hit.children, hit.path.clone());
        let next = rows.len();
        let i = *index.entry(key).or_insert(next);
        if i == next {
            rows.push(Vec::new());
        }
        rows[i].push(hit);
    }
    for row in &mut rows {
        row.sort_by_cached_key(|h| h.catalog_name.to_lowercase());
    }
    rows
}

/// The volumes of a row, as shown in its *Volume* column: `Backup 1, Backup 2`.
#[must_use]
pub fn volume_names(row: &[Hit]) -> String {
    row.iter().map(|h| h.catalog_name.as_str()).collect::<Vec<_>>().join(", ")
}

/// Sorts search rows by a column of their first hit (so by their first volume for the *Volume* column); ties are
/// broken by name.
pub fn sort_rows(rows: &mut [HitRow], key: SortKey, ascending: bool) {
    rows.sort_by(|a, b| {
        let (a, b) = (&a[0], &b[0]);
        let primary = match key {
            SortKey::Name => Ordering::Equal,
            SortKey::Size => a.entry.size.cmp(&b.entry.size),
            SortKey::Share => cmp_share(a, b, |h| h.catalog_bytes),
            SortKey::ParentShare => cmp_share(a, b, |h| h.parent_bytes),
            SortKey::Date => a.entry.mtime.cmp(&b.entry.mtime),
            SortKey::Path => a.path.to_lowercase().cmp(&b.path.to_lowercase()),
            SortKey::Catalog => a.catalog_name.to_lowercase().cmp(&b.catalog_name.to_lowercase()),
        };
        let by_name = a.name_fold.cmp(&b.name_fold).then_with(|| a.entry.name.cmp(&b.entry.name));
        directed(primary.then(if key == SortKey::Name { by_name } else { Ordering::Equal }), ascending).then(by_name)
    });
}

/// Compares the shares `a.size / total(a)` and `b.size / total(b)` exactly.
fn cmp_share(a: &Hit, b: &Hit, total: impl Fn(&Hit) -> u64) -> Ordering {
    let size = |h: &Hit| u128::from(h.entry.size.unwrap_or(0));
    (size(a) * u128::from(total(b))).cmp(&(size(b) * u128::from(total(a))))
}

/// Sorts folder entries by a column, folders always first; ties are broken by name.
pub fn sort_entries(entries: &mut [Entry], key: SortKey, ascending: bool) {
    entries.sort_by_cached_key(|e| (!e.is_dir, fold(&e.name)));
    entries.sort_by(|a, b| {
        let primary = match key {
            // Entries of one catalog: the share follows the size.
            SortKey::Size | SortKey::Share | SortKey::ParentShare => a.size.cmp(&b.size),
            SortKey::Date => a.mtime.cmp(&b.mtime),
            SortKey::Name | SortKey::Path | SortKey::Catalog => Ordering::Equal,
        };
        let by_name =
            if key == SortKey::Name { directed(fold(&a.name).cmp(&fold(&b.name)), ascending) } else { Ordering::Equal };
        b.is_dir.cmp(&a.is_dir).then(directed(primary, ascending)).then(by_name)
    });
}

/// Reverses an ordering for a descending sort.
fn directed(ordering: Ordering, ascending: bool) -> Ordering {
    if ascending { ordering } else { ordering.reverse() }
}

/// Entry ids of the hits, by catalog file: the restriction of a "search within results" (ids are per catalog file).
#[must_use]
pub fn ids_by_catalog<'a>(hits: impl IntoIterator<Item = &'a Hit>) -> HashMap<PathBuf, Vec<i64>> {
    let mut ids: HashMap<PathBuf, Vec<i64>> = HashMap::new();
    for hit in hits {
        ids.entry(hit.catalog_file.clone()).or_default().push(hit.entry.id);
    }
    ids
}

/// Total size of each folder: the files directly inside it (`direct`, by folder id) plus those of its sub-folders, at
/// any depth. `dirs` maps every folder to its parent; a folder without files totals 0. A parent cycle (corrupt catalog)
/// is walked at most once around instead of forever.
#[must_use]
pub fn folder_totals<S: std::hash::BuildHasher>(
    dirs: &HashMap<i64, Option<i64>, S>,
    direct: &HashMap<i64, u64, S>,
) -> HashMap<i64, u64> {
    let mut totals: HashMap<i64, u64> = dirs.keys().map(|&id| (id, 0)).collect();
    for (&dir, &bytes) in direct {
        let mut at = Some(dir);
        for _ in 0..dirs.len() {
            let Some(total) = at.and_then(|id| totals.get_mut(&id)) else { break };
            *total = total.saturating_add(bytes);
            at = at.and_then(|id| dirs[&id]);
        }
    }
    totals
}

/// 100 % in [`share_ppb`] units.
pub const SHARE_FULL: u64 = 1_000_000_000;

/// Share of `size` in `total`, in parts per billion (0 to [`SHARE_FULL`]); 0 for an empty total. Fine enough to scale
/// a gauge to the largest of many tiny shares.
#[must_use]
pub fn share_ppb(size: Option<u64>, total: u64) -> u64 {
    if total == 0 {
        return 0;
    }
    let ppb = u128::from(size.unwrap_or(0)) * u128::from(SHARE_FULL) / u128::from(total);
    u64::try_from(ppb).unwrap_or(SHARE_FULL).min(SHARE_FULL)
}

/// `part` of `whole` in tenths of a percent (0 to 1000), rounded half up; 0 for an empty whole. Gives the label of a
/// share (`whole` = [`SHARE_FULL`]) and the fill of a gauge scaled to the largest share (`whole` = that share).
#[must_use]
pub fn permille(part: u64, whole: u64) -> u16 {
    if whole == 0 {
        return 0;
    }
    let p = (u128::from(part) * 1000 + u128::from(whole) / 2) / u128::from(whole);
    u16::try_from(p.min(1000)).unwrap_or(1000)
}

/// Color of a share bar: green at 0, yellow at 50 %, red at 100 %, blended in between.
#[must_use]
pub fn share_rgb(permille: u16) -> [u8; 3] {
    const GREEN: [u8; 3] = [46, 160, 67];
    const YELLOW: [u8; 3] = [230, 180, 0];
    const RED: [u8; 3] = [210, 50, 40];
    let p = permille.min(1000);
    let (from, to, t) = if p <= 500 { (GREEN, YELLOW, p) } else { (YELLOW, RED, p - 500) };
    std::array::from_fn(|i| {
        let (a, b) = (i32::from(from[i]), i32::from(to[i]));
        u8::try_from(a + (b - a) * i32::from(t) / 500).unwrap_or(0)
    })
}

/// Number of selected rows and their total size (a folder counts with the total size of its files).
#[must_use]
pub fn selection_total(sizes: impl Iterator<Item = Option<u64>>) -> (usize, u64) {
    sizes.fold((0, 0), |(n, total), size| (n + 1, total + size.unwrap_or(0)))
}

/// Tab-separated rows, one per line, ready to paste into a spreadsheet. Tabs and line breaks inside cells become
/// spaces.
#[must_use]
pub fn rows_to_tsv(rows: &[Vec<String>]) -> String {
    let clean = |cell: &str| cell.replace(['\t', '\r', '\n'], " ");
    rows.iter().map(|row| row.iter().map(|c| clean(c)).collect::<Vec<_>>().join("\t")).collect::<Vec<_>>().join(NEWLINE)
}

/// Text tree of folders: the root on the first line, then one folder per line indented by two spaces per level.
#[must_use]
pub fn tree_text(root: &str, dirs: &[(usize, String)]) -> String {
    let mut out = format!("{root}{NEWLINE}");
    for (depth, name) in dirs {
        let _ = write!(out, "{}{name}{NEWLINE}", "  ".repeat(depth + 1));
    }
    out
}

/// Sub-folders of every folder (`None` = top of the source), each list sorted by name: (id, name).
pub type DirTree = HashMap<Option<i64>, Vec<(i64, String)>>;

/// One visible line of a folder tree.
#[derive(Debug, PartialEq, Eq)]
pub struct TreeRow<'a> {
    /// For each folder from the top level down to this one (empty for the root): whether a sibling follows it below,
    /// i.e. whether the tree's connector line continues past this row at that level. Its length is the nesting level.
    pub follows: Vec<bool>,
    /// Folder id, `None` for the root.
    pub id: Option<i64>,
    /// Displayed name.
    pub name: &'a str,
    /// Whether the folder has sub-folders (and so can be expanded).
    pub has_children: bool,
}

/// Visible lines of a folder tree, depth first: the root (named `root`), then the sub-folders of every expanded one.
#[must_use]
pub fn visible_tree<'a>(root: &'a str, tree: &'a DirTree, expanded: &HashSet<Option<i64>>) -> Vec<TreeRow<'a>> {
    let has_children = |id: Option<i64>| tree.get(&id).is_some_and(|k| !k.is_empty());
    let mut out = Vec::new();
    // Explicit stack (children pushed in reverse) keeps the name order without recursion depth limits.
    let mut stack = vec![(Vec::new(), None, root)];
    while let Some((follows, id, name)) = stack.pop() {
        if expanded.contains(&id) {
            let kids = tree.get(&id).map_or(&[][..], Vec::as_slice);
            stack.extend(kids.iter().enumerate().rev().map(|(i, (c, n))| {
                let mut chain = follows.clone();
                chain.push(i + 1 < kids.len());
                (chain, Some(*c), n.as_str())
            }));
        }
        out.push(TreeRow { follows, id, name, has_children: has_children(id) });
    }
    out
}

/// A key pressed in the folder tree.
#[derive(Debug, Clone, Copy)]
pub enum TreeKey {
    Up,
    Down,
    Left,
    Right,
    /// A typed character: jumps to the next folder whose name starts with it.
    Char(char),
}

/// What a key does in the folder tree.
#[derive(Debug, PartialEq, Eq)]
pub enum TreeMove {
    /// Shows this folder.
    Go(Option<i64>),
    /// Expands or collapses this folder.
    Toggle(Option<i64>),
}

/// Effect of `key` in the visible `rows` of a tree whose `current` folder is highlighted, like a classic tree view:
/// up / down move by one row, left collapses an open folder or else goes to the parent, right expands a closed folder
/// or else goes to its first sub-folder, and a character goes to the next folder starting with it (case- and
/// accent-insensitive, wrapping around). `None` when the key does nothing.
#[must_use]
pub fn tree_key(
    rows: &[TreeRow<'_>],
    expanded: &HashSet<Option<i64>>,
    current: Option<i64>,
    key: TreeKey,
) -> Option<TreeMove> {
    let i = rows.iter().position(|r| r.id == current)?;
    let row = &rows[i];
    let open = row.has_children && expanded.contains(&row.id);
    let go = |j: usize| rows.get(j).map(|r| TreeMove::Go(r.id));
    match key {
        TreeKey::Up => go(i.checked_sub(1)?),
        TreeKey::Down => go(i + 1),
        TreeKey::Left if open => Some(TreeMove::Toggle(row.id)),
        // The parent is the closest row above that is one level up.
        TreeKey::Left => {
            let depth = row.follows.len().checked_sub(1)?;
            rows[..i].iter().rposition(|r| r.follows.len() == depth).and_then(go)
        }
        // An open folder's first sub-folder is the next row.
        TreeKey::Right if open => go(i + 1),
        TreeKey::Right => row.has_children.then_some(TreeMove::Toggle(row.id)),
        TreeKey::Char(c) => {
            let prefix = fold(&c.to_string());
            (i + 1..rows.len()).chain(0..i).find(|&j| fold(rows[j].name).starts_with(&prefix)).and_then(go)
        }
    }
}

/// Formats a UTC Unix timestamp in a time zone with a `strftime`-style format; empty when out of range or when the format is
/// invalid (it may come from the settings file).
#[must_use]
pub fn format_timestamp(ts: i64, fmt: &str, tz: &TimeZone) -> String {
    Timestamp::from_second(ts)
        .ok()
        .and_then(|t| strtime::format(fmt, &t.to_zoned_datetime(tz.clone())).ok())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use jiff::tz::{Offset, TimeZone};

    use std::collections::{HashMap, HashSet};

    use super::{
        CatalogCol, DirTree, HitRow, NEWLINE, SHARE_FULL, SortKey, TreeKey, TreeMove, TreeRow, filter_catalogs,
        folder_totals, format_timestamp, hit_rows, ids_by_catalog, permille, rows_to_tsv, selection_total, share_ppb,
        share_rgb, sort_catalogs, sort_entries, sort_rows, tree_key, tree_text, used_bytes, visible_tree, volume_names,
    };
    use crate::catalog::store::CatalogInfo;
    use crate::catalog::store::tests::sample_volume;
    use crate::core::model::{Entry, Hit};
    use crate::core::modes::children_fingerprint;
    use crate::core::modes::tests::hit;

    fn cat(name: &str, comment: &str) -> CatalogInfo {
        let mut volume = sample_volume(name);
        volume.comment = comment.to_owned();
        CatalogInfo { file: format!("{name}.db").into(), volume, bytes: 0, modified: std::time::SystemTime::UNIX_EPOCH }
    }

    #[test]
    fn sort_catalogs_by_column() {
        let mut cats = [cat("C", "b"), cat("A", "A"), cat("B", "é")];
        for (c, files) in cats.iter_mut().zip([5, 1, 3]) {
            c.volume.file_count = files;
        }
        cats[2].volume.total_bytes = None;
        let order = |col, ascending| {
            let mut refs: Vec<&CatalogInfo> = cats.iter().collect();
            sort_catalogs(&mut refs, col, ascending);
            refs.iter().map(|c| c.volume.name.as_str()).collect::<Vec<_>>()
        };
        assert_eq!(order(CatalogCol::Files, true), ["A", "B", "C"]);
        assert_eq!(order(CatalogCol::Files, false), ["C", "B", "A"]);
        assert_eq!(order(CatalogCol::Comment, true), ["A", "C", "B"]);
        // Unknown values first; equal values by name.
        assert_eq!(order(CatalogCol::Capacity, true), ["B", "A", "C"]);
        assert_eq!(order(CatalogCol::Name, false), ["C", "B", "A"]);
    }

    #[test]
    fn used_bytes_needs_both() {
        let mut v = sample_volume("V");
        (v.total_bytes, v.free_bytes) = (Some(10), Some(4));
        assert_eq!(used_bytes(&v), Some(6));
        v.free_bytes = None;
        assert_eq!(used_bytes(&v), None);
    }

    #[test]
    fn filter_by_name_or_comment() {
        let cats = [cat("B1", "Bandes dessinées"), cat("B2", "Films"), cat("sarterm", "")];
        let names = |f: &str| filter_catalogs(&cats, f).iter().map(|c| c.volume.name.clone()).collect::<Vec<_>>();
        assert_eq!(names("b"), ["B1", "B2"]);
        assert_eq!(names("DESSINEE"), ["B1"]);
        assert_eq!(names("film"), ["B2"]);
        assert_eq!(names("  "), ["B1", "B2", "sarterm"]);
    }

    #[test]
    fn folder_totals_add_up_at_any_depth() {
        // 1 ─ 2 ─ 3, plus 4 (empty) under 1.
        let dirs = HashMap::from([(1, None), (2, Some(1)), (3, Some(2)), (4, Some(1))]);
        let direct = HashMap::from([(1, 5), (3, 7)]);
        assert_eq!(folder_totals(&dirs, &direct), HashMap::from([(1, 12), (2, 7), (3, 7), (4, 0)]));
        // A corrupt catalog with a parent cycle still ends.
        let cycle = HashMap::from([(1, Some(2)), (2, Some(1))]);
        assert_eq!(folder_totals(&cycle, &HashMap::from([(1, 3)])), HashMap::from([(1, 3), (2, 3)]));
    }

    #[test]
    fn share_rounded_and_colored() {
        assert_eq!(share_ppb(Some(1), 3), 333_333_333);
        assert_eq!(share_ppb(None, 3), 0);
        assert_eq!(share_ppb(Some(5), 0), 0);
        assert_eq!(share_ppb(Some(u64::MAX), u64::MAX), SHARE_FULL);
        assert_eq!(permille(share_ppb(Some(2), 3), SHARE_FULL), 667);
        // A gauge scaled to the largest share: 5 % fills it, 2,5 % half fills it.
        assert_eq!(permille(share_ppb(Some(5), 100), share_ppb(Some(5), 100)), 1000);
        assert_eq!(permille(share_ppb(Some(25), 1000), share_ppb(Some(5), 100)), 500);
        assert_eq!(permille(7, 0), 0);
        assert_eq!(share_rgb(0), [46, 160, 67]);
        assert_eq!(share_rgb(500), [230, 180, 0]);
        assert_eq!(share_rgb(1000), [210, 50, 40]);
        assert_eq!(share_rgb(250), [138, 170, 34]);
    }

    #[test]
    fn rows_sorted_by_share_of_their_catalog() {
        let mut big = hit("A", false, "big", Some(50));
        big.catalog_bytes = 1000;
        let mut small = hit("B", false, "small", Some(10));
        small.catalog_bytes = 20;
        let mut rows = vec![vec![big], vec![small]];
        sort_rows(&mut rows, SortKey::Share, false);
        assert_eq!(rows[0][0].entry.name, "small");
        // Against its parent folder, the big one weighs more.
        rows[0][0].parent_bytes = 100;
        rows[1][0].parent_bytes = 60;
        sort_rows(&mut rows, SortKey::ParentShare, false);
        assert_eq!(rows[0][0].entry.name, "big");
    }

    #[test]
    fn ids_grouped_by_catalog() {
        let mut hits = hits();
        hits[0].entry.id = 7;
        hits.push(hit("Z", false, "gamma.txt", Some(1)));
        let ids = ids_by_catalog(&hits);
        assert_eq!(ids.len(), 3);
        // The same id in two catalogs stays apart.
        assert_eq!(ids[&std::path::PathBuf::from("Z.db")], [7, 1]);
        assert_eq!(ids[&std::path::PathBuf::from("A.db")], [1]);
        assert!(ids_by_catalog(&[] as &[Hit]).is_empty());
    }

    fn hits() -> Vec<Hit> {
        let mut a = hit("Z", false, "beta.txt", Some(5));
        a.path = "\\b".to_owned();
        a.entry.mtime = Some(30);
        let mut b = hit("A", false, "Alpha.txt", Some(50));
        b.path = "\\c".to_owned();
        b.entry.mtime = Some(10);
        let mut c = hit("M", false, "dir", None);
        c.path = "\\a".to_owned();
        c.entry.mtime = Some(20);
        vec![a, b, c]
    }

    fn order(rows: &[HitRow]) -> Vec<&str> {
        rows.iter().map(|r| r[0].entry.name.as_str()).collect()
    }

    #[test]
    fn sort_rows_each_key() {
        let mut h = hit_rows(hits(), false);
        sort_rows(&mut h, SortKey::Name, true);
        assert_eq!(order(&h), ["Alpha.txt", "beta.txt", "dir"]);
        sort_rows(&mut h, SortKey::Name, false);
        assert_eq!(order(&h), ["dir", "beta.txt", "Alpha.txt"]);
        sort_rows(&mut h, SortKey::Size, true);
        assert_eq!(order(&h), ["dir", "beta.txt", "Alpha.txt"]);
        sort_rows(&mut h, SortKey::Date, true);
        assert_eq!(order(&h), ["Alpha.txt", "dir", "beta.txt"]);
        sort_rows(&mut h, SortKey::Path, true);
        assert_eq!(order(&h), ["dir", "beta.txt", "Alpha.txt"]);
        sort_rows(&mut h, SortKey::Catalog, false);
        assert_eq!(order(&h), ["beta.txt", "dir", "Alpha.txt"]);
    }

    #[test]
    fn identical_hits_grouped() {
        let at = |catalog: &str, name: &str, size: Option<u64>, mtime: i64, path: &str| {
            let mut h = hit(catalog, false, name, size);
            h.entry.mtime = Some(mtime);
            h.path = path.to_owned();
            h
        };
        let hits = vec![
            at("NAS", "a.txt", Some(1), 10, "/x"),
            at("Backup 2", "a.txt", Some(1), 10, "/x"),
            at("Backup 1", "a.txt", Some(1), 10, "/x"),
            // Each differs from the a.txt above in one field only.
            at("Backup 1", "A.txt", Some(1), 10, "/x"),
            at("Backup 1", "a.txt", Some(2), 10, "/x"),
            at("Backup 1", "a.txt", Some(1), 11, "/x"),
            at("Backup 1", "a.txt", Some(1), 10, "/y"),
            // Folders: their date does not count, their children names do.
            at("NAS", "dir", None, 5, "/"),
            at("Backup 1", "dir", None, 6, "/"),
            {
                let mut other = at("Backup 2", "dir", None, 5, "/");
                other.children = Some(children_fingerprint(["x"]));
                other
            },
        ];
        let rows = hit_rows(hits.clone(), true);
        let shown: Vec<(&str, String)> = rows.iter().map(|r| (r[0].entry.name.as_str(), volume_names(r))).collect();
        assert_eq!(
            shown,
            [
                ("a.txt", "Backup 1, Backup 2, NAS".to_owned()),
                ("A.txt", "Backup 1".to_owned()),
                ("a.txt", "Backup 1".to_owned()),
                ("a.txt", "Backup 1".to_owned()),
                ("a.txt", "Backup 1".to_owned()),
                ("dir", "Backup 1, NAS".to_owned()),
                ("dir", "Backup 2".to_owned()),
            ]
        );
        // Not grouped: one row per hit, unchanged.
        let single = hit_rows(hits.clone(), false);
        assert_eq!(single.into_iter().flatten().collect::<Vec<_>>(), hits);
    }

    #[test]
    fn sort_entries_folders_first() {
        let e = |name: &str, size: Option<u64>| Entry {
            id: 0,
            parent_id: None,
            name: name.to_owned(),
            is_dir: size.is_none(),
            size,
            mtime: None,
        };
        let mut entries = vec![e("b.txt", Some(1)), e("Z", None), e("a.txt", Some(9)), e("A", None)];
        sort_entries(&mut entries, SortKey::Size, false);
        let names: Vec<&str> = entries.iter().map(|x| x.name.as_str()).collect();
        assert_eq!(names, ["A", "Z", "a.txt", "b.txt"]);
        sort_entries(&mut entries, SortKey::Name, false);
        let names: Vec<&str> = entries.iter().map(|x| x.name.as_str()).collect();
        assert_eq!(names, ["Z", "A", "b.txt", "a.txt"]);
    }

    #[test]
    fn selection_totals() {
        assert_eq!(selection_total([Some(3), None, Some(4)].into_iter()), (3, 7));
        assert_eq!(selection_total(std::iter::empty()), (0, 0));
    }

    #[test]
    fn tsv_rows() {
        let rows = vec![vec!["a\tb".to_owned(), "1".to_owned()], vec!["line\nbreak".to_owned(), "2".to_owned()]];
        assert_eq!(rows_to_tsv(&rows), format!("a b\t1{NEWLINE}line break\t2"));
    }

    #[test]
    fn tree_indentation() {
        let dirs = vec![(0, "A".to_owned()), (1, "B".to_owned()), (0, "C".to_owned())];
        assert_eq!(tree_text("B1:\\BD", &dirs), format!("B1:\\BD{NEWLINE}  A{NEWLINE}    B{NEWLINE}  C{NEWLINE}"));
    }

    #[test]
    fn tree_rows_follow_expansion() {
        let tree: DirTree = [
            (None, vec![(1, "A".to_owned()), (2, "Z".to_owned())]),
            (Some(1), vec![(3, "B".to_owned())]),
            (Some(3), vec![(4, "C".to_owned())]),
        ]
        .into_iter()
        .collect();
        let row =
            |follows: &[bool], id, name, has_children| TreeRow { follows: follows.to_vec(), id, name, has_children };
        assert_eq!(visible_tree("B1", &tree, &HashSet::new()), [row(&[], None, "B1", true)]);
        // A collapsed folder hides its sub-folders even when they are expanded themselves.
        let expanded = HashSet::from([None, Some(3)]);
        assert_eq!(
            visible_tree("B1", &tree, &expanded),
            [row(&[], None, "B1", true), row(&[true], Some(1), "A", true), row(&[false], Some(2), "Z", false)]
        );
        // The line of A continues down to Z, past B and C; B and C are the last of their siblings.
        let expanded = HashSet::from([None, Some(1), Some(3)]);
        let rows: Vec<(Vec<bool>, &str)> =
            visible_tree("B1", &tree, &expanded).into_iter().map(|r| (r.follows, r.name)).collect();
        let expected: Vec<(Vec<bool>, &str)> = vec![
            (vec![], "B1"),
            (vec![true], "A"),
            (vec![true, false], "B"),
            (vec![true, false, false], "C"),
            (vec![false], "Z"),
        ];
        assert_eq!(rows, expected);
    }

    #[test]
    fn tree_keys_move_like_a_tree_view() {
        // B1 > [Astérix > [Album], Bob], with Astérix expanded.
        let tree: DirTree = [
            (None, vec![(1, "Astérix".to_owned()), (2, "Bob".to_owned()), (4, "alpha".to_owned())]),
            (Some(1), vec![(3, "Album".to_owned())]),
        ]
        .into_iter()
        .collect();
        let expanded = HashSet::from([None, Some(1)]);
        let rows = visible_tree("B1", &tree, &expanded);
        let key = |current, key| tree_key(&rows, &expanded, current, key);
        let (go, toggle) = (|id| Some(TreeMove::Go(id)), |id| Some(TreeMove::Toggle(id)));
        assert_eq!(key(None, TreeKey::Up), None);
        assert_eq!(key(None, TreeKey::Down), go(Some(1)));
        assert_eq!(key(Some(3), TreeKey::Up), go(Some(1)));
        assert_eq!(key(Some(4), TreeKey::Down), None);
        // Left: collapses an open folder, else goes to the parent; nothing above the root.
        assert_eq!(key(Some(1), TreeKey::Left), toggle(Some(1)));
        assert_eq!(key(Some(3), TreeKey::Left), go(Some(1)));
        assert_eq!(key(Some(2), TreeKey::Left), go(None));
        assert_eq!(key(None, TreeKey::Left), toggle(None));
        // Right: first sub-folder of an open folder, expands a closed one, nothing on a leaf.
        assert_eq!(key(Some(1), TreeKey::Right), go(Some(3)));
        assert_eq!(key(Some(3), TreeKey::Right), None);
        let collapsed = HashSet::from([None]);
        assert_eq!(tree_key(&rows, &collapsed, Some(1), TreeKey::Right), toggle(Some(1)));
        assert_eq!(tree_key(&rows, &collapsed, Some(1), TreeKey::Left), go(None));
        // A character: the next match below, wrapping around, case- and accent-insensitive.
        assert_eq!(key(Some(1), TreeKey::Char('A')), go(Some(3)));
        assert_eq!(key(Some(3), TreeKey::Char('a')), go(Some(4)));
        assert_eq!(key(Some(4), TreeKey::Char('a')), go(Some(1)));
        assert_eq!(key(None, TreeKey::Char('À')), go(Some(1)));
        assert_eq!(key(None, TreeKey::Char('z')), None);
        // A current folder hidden in a collapsed branch: nothing.
        assert_eq!(key(Some(99), TreeKey::Down), None);
    }

    #[test]
    fn timestamps() {
        assert_eq!(format_timestamp(0, "%Y-%m-%d %H:%M", &TimeZone::UTC), "1970-01-01 00:00");
        let paris = TimeZone::fixed(Offset::constant(1));
        assert_eq!(format_timestamp(0, "%d/%m/%Y %H:%M", &paris), "01/01/1970 01:00");
        assert_eq!(format_timestamp(i64::MAX, "%Y", &TimeZone::UTC), "");
        assert_eq!(format_timestamp(0, "bad %", &TimeZone::UTC), "");
    }
}
