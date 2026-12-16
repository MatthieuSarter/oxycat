//! Comparison of catalogs: which entries are missing from some of them or differ between them.
//!
//! Entries are matched by their path from each catalog's root, names compared exactly. The result keeps only the
//! entries that differ and the folders leading to them.

use std::collections::{BTreeMap, HashMap};

use serde::{Deserialize, Serialize};

use super::fold::fold;
use super::listing::DirTree;
use super::model::Entry;

/// What the comparison looks at besides presence (files only: a folder has no size and its date follows its content).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct DiffOptions {
    /// Files of different sizes differ.
    pub sizes: bool,
    /// Files whose modification times are more than [`DATE_TOLERANCE`] apart differ.
    pub dates: bool,
}

impl Default for DiffOptions {
    /// Sizes compared, dates not: copies do not always keep dates, and FAT shifts them by an hour with daylight saving
    /// time.
    fn default() -> Self {
        DiffOptions { sizes: true, dates: false }
    }
}

/// Dates closer than this (seconds) are equal: FAT stores them with a 2 s resolution.
pub const DATE_TOLERANCE: i64 = 2;

/// What one catalog has at a node's path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Attrs {
    /// Whether it is a folder there.
    pub is_dir: bool,
    /// Its size (`None` for a folder).
    pub size: Option<u64>,
    /// Its modification time, UTC Unix seconds.
    pub mtime: Option<i64>,
}

impl Attrs {
    fn of(e: &Entry) -> Attrs {
        Attrs { is_dir: e.is_dir, size: e.size, mtime: e.mtime }
    }
}

/// What one catalog has at a node's path, compared with the others.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cell {
    /// The parent folder is missing from this catalog: nothing to say.
    NoParent,
    /// Missing from this catalog.
    Missing,
    /// Present and equal in every catalog that has it.
    Same(Attrs),
    /// Present, but the catalogs that have it disagree.
    Different(Attrs),
}

/// An entry of the comparison.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffNode {
    /// Its name.
    pub name: String,
    /// Whether it is a folder in at least one catalog.
    pub is_dir: bool,
    /// Whether it differs itself; `false` for a folder kept only because it contains differences.
    pub differs: bool,
    /// One cell per compared catalog, in input order.
    pub cells: Vec<Cell>,
}

/// Outcome of a comparison: the differing entries and the folders leading to them.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Diff {
    /// The nodes; a node id is its index, as `i64` to share [`DirTree`] and the tree widgets.
    pub nodes: Vec<DiffNode>,
    /// Children of each node (`None` = root): folders first, then by folded name, then by exact name.
    pub children: HashMap<Option<i64>, Vec<i64>>,
}

impl Diff {
    /// Whether the catalogs have no difference.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    /// The folder nodes as a folder tree, in the order of [`Diff::children`].
    #[must_use]
    pub fn dir_tree(&self) -> DirTree {
        self.children
            .iter()
            .map(|(&parent, kids)| {
                let dirs: Vec<(i64, String)> = kids
                    .iter()
                    .map(|&i| (i, self.node(i)))
                    .filter(|(_, n)| n.is_dir)
                    .map(|(i, n)| (i, n.name.clone()))
                    .collect();
                (parent, dirs)
            })
            .filter(|(_, dirs)| !dirs.is_empty())
            .collect()
    }

    /// Number of nodes that differ themselves.
    #[must_use]
    pub fn differing(&self) -> usize {
        self.nodes.iter().filter(|n| n.differs).count()
    }

    /// Number of folder nodes (differing or containing differences).
    #[must_use]
    pub fn folders_with_differences(&self) -> usize {
        self.nodes.iter().filter(|n| n.is_dir).count()
    }

    /// The node with id `id`.
    ///
    /// # Panics
    /// When `id` is not a node id of this comparison.
    #[must_use]
    pub fn node(&self, id: i64) -> &DiffNode {
        &self.nodes[usize::try_from(id).expect("node ids are indices")]
    }
}

/// Whether the catalogs that have an entry agree on it.
fn agree(attrs: &[Attrs], opts: DiffOptions) -> bool {
    let Some(first) = attrs.first() else {
        return true;
    };
    if attrs.iter().any(|a| a.is_dir != first.is_dir) {
        return false;
    }
    if first.is_dir {
        return true;
    }
    let sizes = !opts.sizes || attrs.iter().all(|a| a.size == first.size);
    let dates = !opts.dates || {
        let times: Option<Vec<i64>> = attrs.iter().map(|a| a.mtime).collect();
        match times {
            Some(t) => t.iter().max().zip(t.iter().min()).is_some_and(|(max, min)| max - min <= DATE_TOLERANCE),
            None => attrs.iter().all(|a| a.mtime.is_none()),
        }
    };
    sizes && dates
}

/// A folder in each catalog: outer `None` when the catalog does not have it, inner `None` for the root.
type Folders = Vec<Option<Option<i64>>>;

/// A node before pruning, with its parent's index.
struct Candidate {
    node: DiffNode,
    parent: Option<usize>,
}

/// Compares the entries of several catalogs (one `Vec` each, in any order).
///
/// Entries are matched by name from the roots down. In a folder, catalogs that do not have the folder get
/// [`Cell::NoParent`]; the others get [`Cell::Missing`], or [`Cell::Same`] when every catalog having the entry agrees
/// on it (same kind and, for files, same size and close dates as `opts` asks), else [`Cell::Different`]. Folders are
/// entered when at least two catalogs have them, so a folder present in a single catalog is reported once, without
/// its content. Entries not reachable from a root (corrupt parent cycle) are ignored.
#[must_use]
pub fn diff(catalogs: &[Vec<Entry>], opts: DiffOptions) -> Diff {
    let n = catalogs.len();
    let kids: Vec<HashMap<Option<i64>, Vec<&Entry>>> = catalogs
        .iter()
        .map(|entries| {
            let mut map: HashMap<Option<i64>, Vec<&Entry>> = HashMap::new();
            for e in entries {
                map.entry(e.parent_id).or_default().push(e);
            }
            map
        })
        .collect();
    // Candidates are created parent first, so a child always has a larger index than its parent.
    let mut candidates: Vec<Candidate> = Vec::new();
    // Explicit stack (no recursion depth limit) of folders to compare.
    let mut stack: Vec<(Option<usize>, Folders)> = vec![(None, vec![Some(None); n])];
    while let Some((parent, here)) = stack.pop() {
        let mut by_name: BTreeMap<&str, Vec<Option<&Entry>>> = BTreeMap::new();
        for (c, folder) in here.iter().enumerate() {
            for e in folder.and_then(|f| kids[c].get(&f)).into_iter().flatten() {
                by_name.entry(e.name.as_str()).or_insert_with(|| vec![None; n])[c] = Some(e);
            }
        }
        for (name, found) in by_name {
            let attrs: Vec<Attrs> = found.iter().flatten().map(|e| Attrs::of(e)).collect();
            let agree = agree(&attrs, opts);
            let cells: Vec<Cell> = here
                .iter()
                .zip(&found)
                .map(|(folder, entry)| match (folder, entry) {
                    (None, _) => Cell::NoParent,
                    (Some(_), None) => Cell::Missing,
                    (Some(_), Some(e)) if agree => Cell::Same(Attrs::of(e)),
                    (Some(_), Some(e)) => Cell::Different(Attrs::of(e)),
                })
                .collect();
            let differs = !agree || cells.contains(&Cell::Missing);
            let dirs: Folders = found.iter().map(|e| e.filter(|e| e.is_dir).map(|e| Some(e.id))).collect();
            let is_dir = dirs.iter().any(Option::is_some);
            if !differs && !is_dir {
                continue;
            }
            let id = candidates.len();
            candidates.push(Candidate { node: DiffNode { name: name.to_owned(), is_dir, differs, cells }, parent });
            if dirs.iter().flatten().count() >= 2 {
                stack.push((Some(id), dirs));
            }
        }
    }
    prune(candidates)
}

/// Keeps the candidates that differ or lead to one that does, renumbered, with sorted children.
fn prune(candidates: Vec<Candidate>) -> Diff {
    let mut keep: Vec<bool> = candidates.iter().map(|c| c.node.differs).collect();
    for i in (0..candidates.len()).rev() {
        if keep[i]
            && let Some(p) = candidates[i].parent
        {
            keep[p] = true;
        }
    }
    let mut ids: Vec<Option<i64>> = vec![None; candidates.len()];
    let mut out = Diff::default();
    for (i, c) in candidates.into_iter().enumerate() {
        if !keep[i] {
            continue;
        }
        let id = i64::try_from(out.nodes.len()).expect("fewer nodes than i64::MAX");
        ids[i] = Some(id);
        out.children.entry(c.parent.and_then(|p| ids[p])).or_default().push(id);
        out.nodes.push(c.node);
    }
    let nodes = &out.nodes;
    for kids in out.children.values_mut() {
        kids.sort_by_cached_key(|&i| {
            let n = &nodes[usize::try_from(i).expect("node ids are indices")];
            (!n.is_dir, fold(&n.name), n.name.clone())
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{Cell, Diff, DiffOptions, diff};
    use crate::core::model::Entry;

    const SIZES: DiffOptions = DiffOptions { sizes: true, dates: false };
    const DATES: DiffOptions = DiffOptions { sizes: true, dates: true };
    const NOTHING: DiffOptions = DiffOptions { sizes: false, dates: false };

    /// A catalog from (path, size, mtime); `None` size = folder. Missing parent folders are created (mtime 0).
    fn tree_at(items: &[(&str, Option<u64>, i64)]) -> Vec<Entry> {
        let mut out: Vec<Entry> = Vec::new();
        let find = |out: &mut Vec<Entry>, parent: Option<i64>, name: &str, size: Option<u64>, mtime: i64| {
            if let Some(e) = out.iter().find(|e| e.parent_id == parent && e.name == name) {
                return e.id;
            }
            let id = i64::try_from(out.len()).unwrap() + 1;
            let is_dir = size.is_none();
            out.push(Entry { id, parent_id: parent, name: name.to_owned(), is_dir, size, mtime: Some(mtime) });
            id
        };
        for (path, size, mtime) in items {
            let parts: Vec<&str> = path.split('/').collect();
            let mut parent = None;
            for (i, part) in parts.iter().enumerate() {
                let last = i + 1 == parts.len();
                let id = if last {
                    find(&mut out, parent, part, *size, *mtime)
                } else {
                    find(&mut out, parent, part, None, 0)
                };
                parent = Some(id);
            }
        }
        out
    }

    fn tree(items: &[(&str, Option<u64>)]) -> Vec<Entry> {
        tree_at(&items.iter().map(|(p, s)| (*p, *s, 0)).collect::<Vec<_>>())
    }

    /// Names of the children of `parent`, in order.
    fn names(d: &Diff, parent: Option<i64>) -> Vec<&str> {
        d.children
            .get(&parent)
            .into_iter()
            .flatten()
            .map(|&i| d.nodes[usize::try_from(i).unwrap()].name.as_str())
            .collect()
    }

    /// Id of the node named `name`.
    fn id(d: &Diff, name: &str) -> i64 {
        i64::try_from(d.nodes.iter().position(|n| n.name == name).unwrap()).unwrap()
    }

    fn node<'a>(d: &'a Diff, name: &str) -> &'a super::DiffNode {
        d.nodes.iter().find(|n| n.name == name).unwrap()
    }

    fn kinds(cells: &[Cell]) -> Vec<&'static str> {
        cells
            .iter()
            .map(|c| match c {
                Cell::NoParent => "-",
                Cell::Missing => "missing",
                Cell::Same(_) => "same",
                Cell::Different(_) => "different",
            })
            .collect()
    }

    #[test]
    fn identical_catalogs_have_no_difference() {
        let t = tree(&[("BD/a.cbz", Some(3)), ("BD/Vide", None), ("b.txt", Some(1))]);
        let d = diff(&[t.clone(), t], SIZES);
        assert!(d.is_empty());
        assert_eq!((d.differing(), d.folders_with_differences()), (0, 0));
    }

    #[test]
    fn missing_file() {
        let d = diff(&[tree(&[("a.txt", Some(1)), ("b.txt", Some(1))]), tree(&[("b.txt", Some(1))])], SIZES);
        assert_eq!(names(&d, None), ["a.txt"]);
        assert!(node(&d, "a.txt").differs);
        assert_eq!(kinds(&node(&d, "a.txt").cells), ["same", "missing"]);
    }

    #[test]
    fn size_difference() {
        let (a, b) = (tree(&[("a.txt", Some(3))]), tree(&[("a.txt", Some(4))]));
        let d = diff(&[a.clone(), b.clone()], SIZES);
        assert_eq!(kinds(&node(&d, "a.txt").cells), ["different", "different"]);
        assert!(diff(&[a, b], NOTHING).is_empty());
    }

    #[test]
    fn dates_within_two_seconds_are_equal() {
        let at = |t| tree_at(&[("a.txt", Some(1), t)]);
        assert!(diff(&[at(100), at(102)], DATES).is_empty());
        assert_eq!(diff(&[at(100), at(3700)], DATES).differing(), 1);
        assert!(diff(&[at(100), at(3700)], SIZES).is_empty());
    }

    #[test]
    fn folder_dates_are_ignored() {
        let d = diff(&[tree_at(&[("D", None, 0)]), tree_at(&[("D", None, 9999)])], DATES);
        assert!(d.is_empty());
    }

    #[test]
    fn missing_folder_reported_once() {
        let d = diff(&[tree(&[("D/x", Some(1)), ("D/y", Some(1))]), tree(&[])], SIZES);
        assert_eq!(names(&d, None), ["D"]);
        assert_eq!(kinds(&node(&d, "D").cells), ["same", "missing"]);
        assert!(names(&d, Some(id(&d, "D"))).is_empty());
        assert_eq!(d.nodes.len(), 1);
    }

    #[test]
    fn empty_folder_present_in_one_catalog_is_in_the_tree() {
        let d = diff(&[tree(&[("Vide", None), ("a", Some(1))]), tree(&[("a", Some(1))])], SIZES);
        let tree = d.dir_tree();
        let top: Vec<&str> = tree[&None].iter().map(|(_, n)| n.as_str()).collect();
        assert_eq!(top, ["Vide"]);
        assert!(names(&d, Some(id(&d, "Vide"))).is_empty());
    }

    #[test]
    fn nested_difference_keeps_the_path() {
        let d =
            diff(&[tree(&[("A/B/c.txt", Some(1)), ("A/B/d.txt", Some(1))]), tree(&[("A/B/d.txt", Some(1))])], SIZES);
        assert!(!node(&d, "A").differs && !node(&d, "B").differs && node(&d, "c.txt").differs);
        assert_eq!(names(&d, None), ["A"]);
        assert_eq!(names(&d, Some(id(&d, "A"))), ["B"]);
        assert_eq!(names(&d, Some(id(&d, "B"))), ["c.txt"]);
        let tree = d.dir_tree();
        assert_eq!(tree[&None], [(id(&d, "A"), "A".to_owned())]);
        assert_eq!(tree[&Some(id(&d, "A"))], [(id(&d, "B"), "B".to_owned())]);
        assert!(!tree.contains_key(&Some(id(&d, "B"))));
        assert_eq!((d.differing(), d.folders_with_differences()), (1, 2));
    }

    #[test]
    fn three_way_compares_among_those_having_the_folder() {
        let d = diff(&[tree(&[("X/f", Some(1))]), tree(&[("X/f", Some(2))]), tree(&[("y", Some(1))])], SIZES);
        assert_eq!(kinds(&node(&d, "X").cells), ["same", "same", "missing"]);
        assert_eq!(kinds(&node(&d, "f").cells), ["different", "different", "-"]);
        assert_eq!(kinds(&node(&d, "y").cells), ["missing", "missing", "same"]);
    }

    #[test]
    fn file_versus_folder_differs() {
        let d = diff(&[tree(&[("n", Some(1))]), tree(&[("n", None)])], SIZES);
        assert!(node(&d, "n").is_dir);
        assert_eq!(kinds(&node(&d, "n").cells), ["different", "different"]);
    }

    #[test]
    fn names_are_case_sensitive() {
        let d = diff(&[tree(&[("a.txt", Some(1))]), tree(&[("A.txt", Some(1))])], SIZES);
        assert_eq!(kinds(&node(&d, "a.txt").cells), ["same", "missing"]);
        assert_eq!(kinds(&node(&d, "A.txt").cells), ["missing", "same"]);
    }

    #[test]
    fn children_sorted_folders_first() {
        let a = tree(&[("b.txt", Some(1)), ("Zed", None), ("a.txt", Some(1)), ("éa", None)]);
        let d = diff(&[a, tree(&[])], SIZES);
        assert_eq!(names(&d, None), ["éa", "Zed", "a.txt", "b.txt"]);
    }

    #[test]
    fn unreachable_entries_are_ignored() {
        let cycle = |a: i64, b: i64| Entry {
            id: a,
            parent_id: Some(b),
            name: format!("n{a}"),
            is_dir: true,
            size: None,
            mtime: None,
        };
        assert!(diff(&[vec![cycle(1, 2), cycle(2, 1)], Vec::new()], SIZES).is_empty());
    }

    #[test]
    fn deep_tree_does_not_overflow() {
        let path = vec!["d"; 20_000].join("/") + "/f.txt";
        let a = tree(&[(path.as_str(), Some(1))]);
        let b: Vec<Entry> = a.iter().filter(|e| e.is_dir).cloned().collect();
        let d = diff(&[a, b], SIZES);
        assert_eq!(d.differing(), 1);
    }
}
