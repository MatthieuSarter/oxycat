# Catalogs tab and catalog comparison — implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or
> superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A third *Catalogs* tab listing the catalogs as a sortable table, from which two or more catalogs are
compared, the differences shown as a tree like the Folders tab with one ✅ / ⛔ / ⚠️ column per catalog.

**Architecture:** A pure merge in `src/core/diff.rs` turns the entries of N catalogs into a pruned tree of
differences; `src/compare.rs` loads the catalogs in parallel (search pool) and calls it; `src/gui/catalogs_tab.rs`
draws the table and the comparison view, reusing the Folders tab tree, extracted to `src/gui/tree.rs`.

**Tech Stack:** Rust 2024, egui / egui_extras (`TableBuilder`), rusqlite, rayon, egui_kittest for GUI tests.

**Spec:** [docs/superpowers/specs/2026-12-16-catalogs-tab-diff-design.md](../specs/2026-12-16-catalogs-tab-diff-design.md)
(§x below refers to it); main design: [2026-11-11-oxycat-design.md](../specs/2026-11-11-oxycat-design.md).

## Global Constraints

- `src/core/` is pure: no filesystem, database, clock, environment or locale access.
- Never keep a SQLite connection open between operations (open, query, drop).
- Every user-visible string is a field of `i18n::Strings`, set in the FR, EN and ES statics; reuse an existing field
  when its wording fits (`archive`, `preserved`, `comment`, `files`, `folders`, `serial`, `source`, `cancel`…).
- Comparison never runs on the UI thread; catalogs load on `search::pool()` (`max(1, cores - 1)` threads).
- Matching by path relative to each catalog root; names compared exactly (case included).
- Defaults: compare sizes **on**, compare dates **off**; settings keys `diff_sizes` (default `true`) and
  `diff_dates` (default `false`) in `oxycat.toml`.
- Sizes and dates apply to files only; dates equal when they differ by **at most 2 seconds**.
- Max line length 120; `just lint` clean (clippy pedantic, `-D warnings`).
- Coverage ≥ 80 %, target 90 % over the crate outside `src/gui/`, `src/platform/`, `main.rs`.
- Commits: Conventional Commits with gitmoji and a scope; signed; **only when the owner asks** — each task ends with
  the suggested message, not with a commit.

## Review Focus

1. A compared catalog is refreshed, renamed or deleted (e.g. by a scheduled CLI run) while the comparison view is
   open: the view stays, an "out of date" notice appears, *Compare again* is disabled if a catalog is gone; the
   table selection is cleared on reload (row indices moved). Test in Task 6.
2. A selected catalog cannot be read (corrupt, locked, wrong version): the comparison ends with an error naming that
   catalog, and *← Catalogs* still works. Tests in Tasks 2 and 6.
3. *Cancel* during loading: no result is applied, the table comes back. `compare` returns `Ok(None)` when cancelled
   (Task 2 test); the GUI drops the receiver.
4. Leaving the view or starting another comparison while one runs: the older result is dropped (the receiver is
   replaced or dropped, as for searches). Covered by the same code path as 3.
5. Shortcuts in the Catalogs tab must not act on the other tabs: Ctrl+C / Backspace / Ctrl+N / Ctrl+P act only in
   Search / Folders; tree keys act on the diff tree when it is shown. Test in Task 6.

---

### Task 1: Pure merge of catalog trees

**Files:**
- Create: `src/core/diff.rs` (with its `#[cfg(test)] mod tests`)
- Modify: `src/core/mod.rs` (add `pub mod diff;`)

**Interfaces:**
- Produces (all `pub`, in `crate::core::diff`):

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DiffOptions { pub sizes: bool, pub dates: bool }

/// What one catalog has at a node's path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Attrs { pub is_dir: bool, pub size: Option<u64>, pub mtime: Option<i64> }

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cell {
    /// The parent folder is missing from this catalog: nothing to say (shown blank).
    NoParent,
    /// Missing from this catalog (⛔).
    Missing,
    /// Present and equal to the other catalogs that have it (✅).
    Same(Attrs),
    /// Present, but the catalogs that have it disagree (⚠️).
    Different(Attrs),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffNode {
    pub name: String,
    /// A folder in at least one catalog.
    pub is_dir: bool,
    /// The node itself differs (missing somewhere or attributes differ); `false` for a folder kept only because it
    /// contains differences.
    pub differs: bool,
    /// One cell per compared catalog, in input order.
    pub cells: Vec<Cell>,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Diff {
    /// Node ids are indices into `nodes`, as `i64` (to share `DirTree` and the tree widgets).
    pub nodes: Vec<DiffNode>,
    /// Kept children of each node (`None` = root): folders first, then by folded name, then exact name.
    pub children: HashMap<Option<i64>, Vec<i64>>,
}

impl Diff {
    pub fn is_empty(&self) -> bool;                 // no node at all
    pub fn dir_tree(&self) -> DirTree;              // folder nodes only, same order as `children`
    pub fn differing(&self) -> usize;               // nodes with `differs`
    pub fn folders_with_differences(&self) -> usize; // folder nodes (kept for any reason) — status bar count
}

pub fn diff(catalogs: &[Vec<Entry>], opts: DiffOptions) -> Diff;
```

**Rules** (§4.1, §4.2): walk from the roots (`parent_id == None`) of every catalog at once. At a folder, the
catalogs *having* it are those where it is a folder; children are grouped by exact name. For a child:
cells of catalogs not having the folder are `NoParent`; of those having the folder but not the child, `Missing`;
the others are `Same` if their attributes are all equal, else every one of them is `Different`. Attributes are
equal when all have the same `is_dir` and, if all are files, the sizes are equal (when `opts.sizes`) and
`max(mtime) - min(mtime) <= 2` (when `opts.dates`; `None` equals only `None`). `differs` = any `Missing` or
`Different`. Recurse into a child that is a folder in **two catalogs or more** (only those have it). Keep a node
if it differs or a kept node lies below it; so a folder present in some catalogs only is kept even when empty,
and its content is not listed when fewer than two catalogs have it. Entries not reachable from a root (corrupt
parent cycle) are ignored. Use an explicit stack, no recursion (deep trees); create nodes parent-first, then
decide keeping bottom-up in reverse creation order and compact.

- [ ] **Step 1: Write the failing tests** in `src/core/diff.rs`, with a helper building `Vec<Entry>` from paths
  (`tree(&[("BD/a.cbz", Some(3)), ("BD/Vide", None)])`, `None` = folder, ids assigned in order, mtime 0 unless
  given) and `const SIZES: DiffOptions = DiffOptions { sizes: true, dates: false }`:
  - `identical_catalogs_have_no_difference`: same tree twice → `diff(..).is_empty()`.
  - `missing_file`: `a.txt` only in the first → one node `a.txt`, `differs`, cells `[Same(_), Missing]`.
  - `size_difference`: `a.txt` sizes 3 / 4 → cells `[Different(_), Different(_)]`; with
    `DiffOptions { sizes: false, dates: false }` → empty.
  - `dates_within_two_seconds_are_equal`: mtimes 100 / 102 with `dates: true` → empty; 100 / 3700 → differs;
    100 / 3700 with `dates: false` → empty.
  - `folder_dates_are_ignored`: folder `D` mtimes 0 / 9999, `dates: true` → empty.
  - `missing_folder_reported_once`: `D/x`, `D/y` only in the first → a single node `D` (no child in `children`).
  - `empty_folder_present_in_one_catalog_is_in_the_tree`: `Vide` folder only in the first → node `Vide` in
    `dir_tree()[&None]`, `children.get(&Some(id))` empty or absent.
  - `nested_difference_keeps_the_path`: `A/B/c.txt` missing from the second → nodes `A` and `B` with
    `differs == false`, `c.txt` differs; `dir_tree()` = `{None: [A], A: [B]}`; `folders_with_differences() == 2`,
    `differing() == 1`.
  - `three_way_compares_among_those_having_the_folder`: `X/f` size 1 in A, 2 in B, `X` absent from C → `X` cells
    `[Same, Same, Missing]`; `f` cells `[Different, Different, NoParent]`.
  - `file_versus_folder_differs`: `n` file in A, folder in B → node `n` with `is_dir`, cells
    `[Different, Different]`.
  - `names_are_case_sensitive`: `a.txt` vs `A.txt` → two nodes, each `Missing` once.
  - `children_sorted_folders_first`: order of `children[&None]` for `b.txt`, `Zed/`, `a.txt`, `éa/` missing in one
    catalog → `Zed`, `éa`, `a.txt`, `b.txt` (folders first; `fold` order).
  - `unreachable_entries_are_ignored`: entries 1 ↔ 2 parent of each other in A only → empty.
  - `deep_tree_does_not_overflow`: a 20 000-level chain ending in a file missing from B → `differing() == 1`.
- [ ] **Step 2: Run** `cargo test core::diff` — expected: compile error (module missing).
- [ ] **Step 3: Implement** the types and `diff` in `src/core/diff.rs`; sort keys with `crate::core::fold::fold`.
- [ ] **Step 4: Run** `cargo test core::diff` — expected: all pass; `just check` clean.
- Suggested commit: `feat(core): ✨ compare catalog trees by path`

### Task 2: Loading catalogs and comparison settings

**Files:**
- Modify: `src/catalog/query.rs` (add `all_entries`), `src/search.rs` (`pool` → `pub(crate)`), `src/config.rs`
  (two settings), `src/lib.rs` (`pub mod compare;`)
- Create: `src/compare.rs` (with tests)

**Interfaces:**
- Consumes: `core::diff::{diff, Diff, DiffOptions}` (Task 1), `catalog::store::open_read`.
- Produces:
  - `pub fn all_entries(conn: &Connection) -> rusqlite::Result<Vec<Entry>>` — `SELECT {ENTRY_COLUMNS} FROM
    entries` (no order needed).
  - `Settings { pub diff_sizes: bool /* default true */, pub diff_dates: bool /* default false */, .. }`.
  - In `crate::compare`:

```rust
pub struct CompareResult { pub diff: Diff, pub elapsed: Duration }
/// Loads each catalog (own connection, dropped after reading) in parallel on `search::pool()`, adding 1 to
/// `loaded` per catalog read, then merges. `Ok(None)` when `cancel` is set (checked after each load and before the
/// merge).
/// # Errors
/// The first catalog that cannot be read, with its file name in the context.
pub fn compare(files: &[PathBuf], opts: DiffOptions, cancel: &AtomicBool, loaded: &AtomicUsize)
    -> anyhow::Result<Option<CompareResult>>;
```

- [ ] **Step 1: Write the failing tests:**
  - `src/compare.rs`, using `catalog::query::tests::catalog_of`:
    `compares_two_catalogs` (`catalog_of("A", &[("x.txt", Some(3)), ("y.txt", Some(1))])` vs
    `catalog_of("B", &[("x.txt", Some(4))])` → `differing() == 2`, `loaded == 2`);
    `cancelled_returns_none` (cancel set before the call → `Ok(None)`);
    `unreadable_catalog_is_an_error` (a file with garbage bytes as second catalog → `Err` whose `{:#}` contains
    its file name).
  - `src/config.rs`: `diff_settings_default` — `Settings::default()` has `diff_sizes` and not `diff_dates`; a
    `oxycat.toml` without those keys loads with the same values.
- [ ] **Step 2: Run** `cargo test compare config` — expected: compile errors.
- [ ] **Step 3: Implement** `all_entries`, the settings fields, and `compare` (`pool().install(|| files.par_iter()
  .map(..).collect::<anyhow::Result<Vec<_>>>())`).
- [ ] **Step 4: Run** `cargo test` — expected: all pass; `just check` clean.
- Suggested commit: `feat(catalog): ✨ load and compare catalogs in parallel`

### Task 3: Catalog table sorting

**Files:**
- Modify: `src/core/listing.rs` (type + function + tests)

**Interfaces:**
- Produces:

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CatalogCol { Name, Comment, Archive, Preserved, Bytes, Used, Total, Free, Files, Folders, Serial,
    Filesystem, Source, CatalogedAt }
/// Used space of a volume: total − free, when both are known.
pub fn used_bytes(v: &Volume) -> Option<u64>;
/// Sorts catalogs by a column (text columns by folded text, `None` values first ascending), ties by folded name.
pub fn sort_catalogs(cats: &mut [&CatalogInfo], col: CatalogCol, ascending: bool);
```

- [ ] **Step 1: Write the failing tests** `sort_catalogs_by_column` (three `sample_volume`s with different
  `file_count`, `comment` "b"/"A"/"é", one with `total_bytes: None`: by `Files` ascending and descending, by
  `Comment` → `A`, `b`, `é`, by `Total` ascending → the `None` one first) and `used_bytes_needs_both`
  (`Some(10)`/`Some(4)` → `Some(6)`; a `None` → `None`).
- [ ] **Step 2: Run** `cargo test core::listing` — expected: compile error.
- [ ] **Step 3: Implement**; use `used_bytes` in the sidebar details card where it computes `total - free`.
- [ ] **Step 4: Run** `cargo test` — expected: pass.
- Suggested commit: `feat(core): ✨ sort catalogs by any column`

### Task 4: Extract the folder tree widget

No behavior change: the Folders tab keeps working exactly as before; existing GUI tests are the check.

**Files:**
- Create: `src/gui/tree.rs`
- Modify: `src/gui/folders_tab.rs` (move `TREE_INDENT`, `toggle_folder`, `tree_key_pressed`, `paint_connectors`
  and the row-drawing body of `tree_ui` out), `src/gui/mod.rs` (`mod tree;`)

**Interfaces:**
- Produces (`pub(super)` in `gui::tree`):

```rust
/// What the user did in the tree this frame.
#[derive(Default)]
pub(super) struct TreeEvents { pub go: Option<Option<i64>>, pub toggle: Option<Option<i64>> }
/// Draws `rows` (from `visible_tree`) in a scroll area named `salt`, highlighting `current`; scrolls it into view
/// when `*scroll` is set (and clears it); keeps the scroll offset in `*offset`.
pub(super) fn tree_view(ui: &mut egui::Ui, salt: &str, rows: &[TreeRow<'_>], expanded: &HashSet<Option<i64>>,
    current: Option<i64>, scroll: &mut bool, offset: &mut f32) -> TreeEvents;
pub(super) fn toggle_folder(expanded: &mut HashSet<Option<i64>>, id: Option<i64>);
pub(super) fn tree_key_pressed(ctx: &egui::Context) -> Option<TreeKey>;
```

- [ ] **Step 1: Move the code**; `FoldersTab::tree_ui` calls `tree_view` and maps `go` to `Nav::Dir`, `toggle` to
  `toggle_folder`.
- [ ] **Step 2: Run** `just test` and `just check` — expected: all existing tests pass, no warning.
- Suggested commit: `refactor(gui): ♻️ share the folder tree widget`

### Task 5: Catalogs tab with the table

**Files:**
- Create: `src/gui/catalogs_tab.rs` (with kittest tests at the bottom, as in `search_tab.rs`)
- Modify: `src/gui/app.rs` (`Tab::Catalogs`, tab button after Folders, dispatch in central panel and status bar,
  `catalogs: CatalogsTab` field, clear its selection in `reload`), `src/gui/mod.rs`, `src/gui/list.rs`
  (`Selection::click` → `pub(super)`), `src/gui/folders_tab.rs` (`handle_keys`: Copy only in Search / Folders),
  `src/i18n.rs`

**Interfaces:**
- Consumes: `sort_catalogs`, `CatalogCol`, `used_bytes` (Task 3); `Selection` (`gui::list`);
  `OxycatApp::open_folder(file, None, None)` and `self.tab = Tab::Folders` for double-click.
- Produces: `pub(super) struct CatalogsTab { pub selection: Selection, sort: (CatalogCol, bool), pub view:
  Option<DiffView> }` (`DiffView` is Task 6; until then the field is absent), `OxycatApp::catalogs_ui(&mut self, ui)`,
  `OxycatApp::catalogs_status(&mut self, ui)`, `fn selected_files(&self) -> Vec<PathBuf>` (rows in displayed order).
- New strings (FR / EN / ES): `tab_catalogs` "Catalogues" / "Catalogs" / "Catálogos"; column titles for the size of
  the files, used, total, free space, filesystem, cataloged at (reuse existing fields for the others); `compare`
  "Comparer" / "Compare" / "Comparar"; `compare_hint` (disabled button) "Sélectionnez au moins deux catalogues" /
  "Select at least two catalogs" / "Seleccione al menos dos catálogos"; `catalogs_count` "{n} catalogues" /
  "{n} catalogs" / "{n} catálogos".

Table (§3): `egui_extras::TableBuilder`, columns in `CatalogCol` order, sortable headers (arrow as in
`list::header_cell`), Archive / Preserved as ✔ or blank, sizes with `fmt.size`, counts with `fmt.int`, date with
`fmt.date(Some(cataloged_at))`, a missing value as "—". Click / Ctrl / Shift through `Selection::click`;
double-click opens the catalog root in the Folders tab. *Compare* above the table, enabled with ≥ 2 selected (in
Task 5 it does nothing yet). Status bar: `catalogs_count`, plus `selection` with the total `bytes` of the selected.

- [ ] **Step 1: Write the failing kittest tests:** `catalogs_table_lists_and_opens` (two catalogs in one directory —
  copy the `.db` of two `catalog_of` results into one tempdir; click the *Catalogs* tab → both names shown;
  double-click one → `tab == Tab::Folders` and `folders.catalog` is that one) and `compare_needs_two`
  (click one row → *Compare* disabled; Ctrl+click the other → enabled).
- [ ] **Step 2: Run** `cargo test gui::catalogs_tab` — expected: compile error.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** `just test` and `just check` — expected: pass.
- Suggested commit: `feat(gui): ✨ list catalogs in a sortable table tab`

### Task 6: Comparison view

**Files:**
- Modify: `src/gui/catalogs_tab.rs`, `src/gui/app.rs` (poll the job each frame), `src/gui/folders_tab.rs`
  (`handle_keys`: tree keys go to the diff tree when `tab == Catalogs` and a diff is shown; Backspace / Ctrl+N /
  Ctrl+P stay Folders-only), `src/i18n.rs`

**Interfaces:**
- Consumes: `compare::{compare, CompareResult}` (Task 2), `core::diff::{Diff, Cell, Attrs, DiffOptions}` (Task 1),
  `gui::tree::{tree_view, toggle_folder}` and `core::listing::{visible_tree, tree_key}` (Task 4),
  `Settings::{diff_sizes, diff_dates}`.
- Produces:

```rust
pub(super) struct DiffView {
    /// Compared catalogs: file, name and modification time when compared (to detect changes).
    catalogs: Vec<(PathBuf, String, SystemTime)>,
    job: Option<CompareJob>,
    result: Option<anyhow::Result<CompareResult>>,
    tree: DirTree, expanded: HashSet<Option<i64>>, current: Option<i64>, tree_scroll: bool, tree_offset: f32,
}
struct CompareJob { cancel: Arc<AtomicBool>, loaded: Arc<AtomicUsize>,
    rx: Receiver<anyhow::Result<Option<CompareResult>>> }
```

- New strings (FR / EN / ES): `back_to_catalogs` "← Catalogues"; `comparing` "Comparaison : {names}";
  `diff_dates` "Comparer aussi les dates"; `diff_ignore_sizes` "Ignorer les tailles"; `compare_again`
  "Comparer à nouveau"; `diff_none` "Aucune différence"; `diff_stale` "Un catalogue comparé a changé depuis :
  comparez à nouveau."; `diff_loading` "Chargement des catalogues… {n}/{total}"; `diff_status`
  "{n} différences · {folders} dossiers avec des différences · comparé en {time}"; `diff_failed`
  "Comparaison impossible : {error}" — with the EN and ES translations.

Behavior (§4.3): *Compare* builds the `DiffView` from the selected catalogs (table order) and starts the job on an
`oxycat-compare` thread with `DiffOptions { sizes: settings.diff_sizes, dates: settings.diff_dates }`. While running:
`diff_loading` with a spinner and *Cancel* (sets `cancel`, drops the view → table). Done: on error, `diff_failed`;
on an empty diff, `diff_none`; else a left `egui::Panel` with `tree_view` over `visible_tree(root, &tree, ..)`
(root label: "/"), and a right `TableBuilder`: name column (folder icon via `list::paint_folder`, else the usual file
icon), then one column per catalog headed by its name, cell ✅ (`Same`), ⛔ (`Missing`), ⚠️ (`Different`), blank
(`NoParent`); hovering a ✅ / ⚠️ file cell shows `fmt.size(size) · fmt.date(mtime)`. Rows = `children[current]` (already folders first, by name); clicking the
name header reverses that order (catalog columns are not sortable).
Double-click on a folder row sets `current` to it (expanding its parents). Toolbar: *← Catalogs* (drops the view),
`comparing` with the names, the two option checkboxes (`diff_dates`, `diff_ignore_sizes` = `!diff_sizes`; a change
saves the settings and restarts the comparison), *Compare again*. Stale: if any compared file is no longer in
`listing.catalogs` or its `modified` changed, show `diff_stale`; disable *Compare again* when one is gone. Status:
`diff_status`, or nothing while loading. Leaving the tab keeps the view.

- [ ] **Step 1: Write the failing kittest tests:**
  - `compare_shows_differences`: catalogs A (`x.txt` 3, `Vide/`), B (`x.txt` 4) in one directory; select both,
    *Compare* → `step_until` result present; `Vide` shown in the tree; `x.txt` shown with two ⚠️; tick "Ignore
    sizes" → after recompute, `x.txt` no longer shown, `Vide` still is; `settings.diff_sizes == false`.
  - `compare_identical_says_so`: two catalogs of the same files → "No difference" shown.
  - `stale_comparison_is_flagged`: after a comparison, delete one `.db` and step past the 2 s poll → stale notice
    shown, *Compare again* disabled.
  - `unreadable_catalog_fails_cleanly`: replace one `.db` by garbage *after* selecting (before *Compare*) → the
    failure message with its name; *← Catalogs* brings the table back.
  - `backspace_in_catalogs_tab_leaves_folders`: open a sub-folder in the Folders tab, switch to Catalogs, press
    Backspace → `folders` still on that sub-folder.
- [ ] **Step 2: Run** `cargo test gui::catalogs_tab` — expected: the new tests fail.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** `just test`, `just check` — expected: pass. Then `just run` with real catalogs: check that
  ✅ ⛔ ⚠️ render in light and dark themes (fallback if not: painted colored glyphs) and that comparing the two
  biggest catalogs keeps the UI responsive.
- Suggested commit: `feat(gui): ✨ compare catalogs and show their differences`

### Task 7: Documentation and quality gate

**Files:**
- Modify: `docs/user-guide.md` (Catalogs tab, comparison rules and options), `docs/architecture.md` (`core::diff`,
  `compare`, `gui::catalogs_tab`, `gui::tree`), `docs/configuration.md` (`diff_sizes`, `diff_dates`),
  `docs/superpowers/specs/2026-11-11-oxycat-design.md` (§5: a "5.7 Catalogs tab" line pointing to the new spec)

- [ ] **Step 1: Update the docs** (no duplication: the user guide describes, the spec stays the reference).
- [ ] **Step 2: Run** `just lint --slow`, `just test`, `just coverage` — expected: clean, all pass, coverage ≥ 80 %
  (aim ≥ 90 %; `core/diff.rs` and `compare.rs` near 100 %).
- Suggested commit: `docs: 📝 document the catalogs tab and catalog comparison`
