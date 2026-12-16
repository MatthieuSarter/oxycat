# Catalogs tab and catalog comparison — design

Date: 2026-12-16 · Status: approved · Extends [2026-11-11-oxycat-design.md](2026-11-11-oxycat-design.md)

Notation as in the main design: **(Claude's call)** = default chosen during brainstorming, the owner can override it;
**(builder's call)** = left open.

## 1. Intent

The owner keeps volumes that are meant to hold the same content (mirrors, backups). They want to check that this is
really the case by comparing the catalogs of those volumes, without plugging the media in. A new **Catalogs** tab,
next to Search and Folders, lists the catalogs as a table; from it, several catalogs are selected and compared.

**Success:** comparing two catalogs of identical volumes shows "no difference"; any missing file, missing folder or
file of another size shows up, located in the tree, with which catalog has it and which doesn't.

## 2. Goals, non-goals, anti-goals

**Goals**

- A third tab, *Catalogs*, with one sortable row per catalog and one column per main characteristic.
- Multi-selection of catalogs in that table and a *Compare* action for two or more of them.
- A comparison view laid out like the Folders tab: a folder tree on the left, the content of the selected folder on
  the right, both showing **only differences**.

**Non-goals (Claude's call, YAGNI):** copying or exporting the diff, opening a file or the Folders tab from a diff
row, editing catalogs from the table (the details card of the left panel stays the place for that), comparing two
sub-folders of the same or different catalogs, persisting a diff.

**Anti-goals**

- The interface freezes while comparing (big catalogs): the comparison runs off the UI thread, with progress and
  cancellation.
- A real difference goes unreported with the default options.
- Identical volumes show differences with the default options (false alarms make the check useless).

## 3. Catalogs tab

- Columns **(Claude's call)**: name, comment, Archive, Preserved, size of the cataloged files, used space, total
  space, free space, files, folders, serial number, filesystem, source path, cataloged at. All values come from the
  `CatalogInfo` / `Volume` already loaded by `CatalogDir::list` — no extra query.
- Sortable by any column (click on the header, same behavior as the other lists).
- Selection: click, Ctrl+click, Shift+click, as in the Search and Folders lists (`gui::list::Selection`). This
  selection is independent of the checkboxes of the left panel (those choose what is *searched*).
- Double-click a row: open the catalog at its root in the Folders tab (same as double-clicking it in the left panel).
- A *Compare* button above the table, enabled when two catalogs or more are selected.
- Status bar: number of catalogs, number selected and their total size.

## 4. Comparison

### 4.1 What is compared (owner's decisions)

- Entries are matched by their **path relative to each catalog's root**, so `E:\` can be compared with
  `F:\Backup`: only what lies under the cataloged source counts.
- An entry **differs** when it is missing from at least one compared catalog, or when its attributes differ between
  the catalogs that have it.
- Attributes compared, by default: **size**. Options: *compare dates too*, *ignore sizes*. So the four combinations
  are possible, including presence only.

### 4.2 Further rules (Claude's calls)

- Names are compared exactly, case included: a copy keeps names, so a case change is a rename worth reporting.
- Sizes and dates apply to files only. A folder's date changes with its content and when it is copied, so comparing
  it would only produce false alarms; a folder has no size of its own.
- Dates are equal within 2 seconds (FAT's resolution). A one-hour shift (FAT stores local time) is a difference.
- A name that is a file in one catalog and a folder in another differs.
- A folder missing from a catalog is reported once, as missing; its content is not listed entry by entry (all of it
  is missing too). If it is present in some catalogs only, its content is still compared among those that have it,
  so that a 3-way comparison still shows differences between the two copies that have it.
- Only entries reachable from the catalog root are compared (entries caught in a corrupt parent cycle are ignored,
  as in folder totals).
- Options are persisted in `oxycat.toml`, table `[diff]`: `sizes` (default `true`), `dates` (default `false`).

### 4.3 Comparison view

Replaces the table inside the Catalogs tab, with a *← Catalogs* button to come back (Claude's call: no tab that
appears and disappears).

```
[← Catalogs]  Comparing: Disk A · Disk B · Disk C   [ ] Compare dates  [ ] Ignore sizes   [Compare again]
┌ Tree ─────────────────┬ Name                    Disk A   Disk B   Disk C ┐
│ ▾ /                   │ 📁 Photos 2024           ✅       ⛔       ✅     │
│   ▾ Comics            │ 📄 notes.txt             ✅       ⚠️       ✅     │
│     ▸ Asterix         │ 📁 Comics                ✅       ✅       ✅     │
│                       │                                                  │
└───────────────────────┴──────────────────────────────────────────────────┘
 3 differences · 2 folders with differences · compared in 1.2 s
```

- **Left:** the tree of folders that differ themselves (missing from some catalogs, or a file elsewhere) or contain at
  least one difference below, same look and keyboard navigation as the Folders tab tree. A folder present in some
  catalogs only appears in the tree even when it is empty (owner's decision); selecting it shows an empty right pane
  when nothing differs inside it among the catalogs that have it. Starts at the root; a comparison without difference shows a "no difference"
  message instead of the panes.
- **Right:** the children of the selected folder that differ or contain a difference. Columns: name (with the usual
  folder / file icon), then one column per compared catalog, headed by its name, with:
  - ✅ present (and equal to the others),
  - ⛔ missing,
  - ⚠️ present but different (size, date, or file vs folder); the tooltip gives that catalog's size and date.
  A folder present everywhere that only *contains* differences shows ✅ everywhere; double-clicking it enters it.
- Sorted by name, folders first; sortable by name (builder's call whether catalog columns are sortable).
- Changing an option recomputes the comparison.
- If a compared catalog is refreshed, renamed or deleted while the view is shown, a notice says the comparison is out
  of date, with *Compare again* (disabled if a catalog is gone).
- Status bar: number of differing entries, of folders containing differences, comparison time.

### 4.4 Execution (owner's choice: approach 1)

- A background thread loads each selected catalog with a single query (`SELECT id, parent_id, name, is_dir, size,
  mtime FROM entries`), the catalogs in parallel on the search thread pool, each on its own connection opened and
  dropped for the operation (AGENTS.md rule).
- A pure function in `src/core/diff.rs` merges the trees by path, from the roots, and returns only the differences
  and the folders leading to them. No I/O, unit-tested without database.
- Progress (catalogs loaded) and *Cancel*, as for a scan. Only the diff tree is kept once done; the loaded entries
  are dropped.
- Memory is transient: the entries of all compared catalogs are in memory during the merge (a few hundred MB for
  catalogs of a million entries each).

## 5. Approaches considered

1. **Load everything, compare in memory** — one query per catalog, pure merge. Whole diff at once (needed to show
   only folders containing differences), testable, fast. Cost: transient memory. **Chosen by the owner.**
2. **Walk folder by folder** with the indexed `children()` query — low memory, but one query per folder and catalog
   (hundreds of thousands on a big disk), and the whole tree must be walked anyway. Rejected: slower, no gain.
3. **SQL with `ATTACH` and recursive CTEs** — excluded by the main design (10-database `ATTACH` limit), and hard to
   test. Rejected.

## 6. Constraints

- `src/core/` stays pure; every new string goes through `src/i18n.rs` (FR/EN/ES).
- Same theme handling as the rest of the interface; the emoji ✅ ⛔ ⚠️ must render with egui's bundled fonts
  (builder checks; fall back to painted icons otherwise).
- Docs: user guide (Catalogs tab, comparison) and the main design's feature list updated.
- Quality gate: `just lint`, `just test`, `just coverage` (90 % target).

## 7. Left to the builder

Data structures of the diff tree, how the Folders tab tree code is shared, iterative vs recursive merge (deep trees
must not overflow the stack), exact widget layout, sortability of catalog columns.
