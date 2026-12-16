# User guide

Oxycat keeps one catalog per storage medium (disk, USB key, folder, network share) and lets you search and browse
them while the media are unplugged. Settings and catalog location: see [configuration.md](configuration.md).

## Window

- **Top bar**: theme (light, dark, automatic) and language (French, English, Spanish, or the system's), settings,
  about.
- **Left panel**: the catalogs. Check the ones a search must cover (new catalogs start checked); filter the list by
  name or comment; *Check all* / *Uncheck all* apply to the filtered list. Click a catalog to see its card at the
  bottom: comment and ignore patterns (saved with Enter or when leaving the field; the patterns apply at the next
  refresh), *Archive* and *Preserved* flags, disk usage, counts, serial number, source and cataloging date.
  Double-click a catalog to browse it; in the Folders tab a single click switches to it. Right-click: *Browse*,
  *Refresh*, *Rename*, *Delete*. The ◀ button collapses the panel to the bare list of catalogs (as wide as the longest
  name); ▶ expands it again.
- **Search**, **Folders** and **Catalogs** tabs on the right, with a status bar at the bottom.
- **Columns**: right-click a table header to show or hide columns (the name always shows, first) and move them with
  ⏴ / ⏵; *Reset columns to default* restores the default set. The choice is remembered for each table (Search,
  Folders, Catalogs).

## Cataloging a medium

Click **+ Add** (or drop a drive or folder on the window), check the proposed name (the volume label, else the folder
name), add a comment, and click *Catalog*. A progress window shows the entries found; *Cancel* keeps the previous
catalog untouched.

- **Archive** marks catalogs used as the reference by the *Archived* / *Not archived* search modes; it is proposed
  for removable media.
- **Ignore** leaves files and folders out (an ignored folder with all its content). Patterns are `;`-separated and
  case-insensitive, and match the entry's path inside the cataloged folder, written with `/` on every system (a `\`
  in a pattern is read as `/` and stored that way):
  - a pattern matches the end of the path: `*.tmp` ignores `/BD/x.tmp` but not `/BD/x.tmpl`; `/Temp` ignores a
    `Temp` folder at any depth, not `/Temporary`; `Thumbs.db` also ignores `MyThumbs.db` (write `/Thumbs.db` for the
    exact name);
  - `^` anchors a pattern at the top of the cataloged folder: `^/sync.ffs_*` (or `^sync.ffs_*`) ignores
    `/sync.ffs_db`, not `/BD/sync.ffs_db`;
  - `*` matches any characters and `?` a single one, `/` included: `photos/*.jpg` also ignores
    `/photos/2024/a.jpg`.
- Using the name of a catalog made from **another medium or folder** asks before replacing it. A **preserved**
  catalog is never replaced nor refreshed.
- **Refresh** (right-click on a catalog) re-scans the medium, found by its serial number even if it changed drive
  letter; the name, comment, flags and ignore patterns are kept (the ignore patterns are stored in the catalog).
- Nothing is ever written to the cataloged medium. Unreadable folders are skipped and counted.

## Searching

Type part of a name and press Enter or *Search*. Ctrl+F, or a click on the *Search* tab (even when it is already
open), puts the cursor in the search field with its text selected, so that typing starts a new search. The search
covers the checked catalogs and ignores case and accents (`asterix` finds `Astérix`).

| Pattern | Finds |
|---|---|
| `doc` | names containing "doc" (`*doc` and `doc*` mean the same) |
| `.cbz\|` | names ending with ".cbz" |
| `\|s*doc\|` | names starting with "s" and ending with "doc" (`Solution.DOC`) |
| `\|s*doc` | names starting with "s" and containing "doc" later (`SolDOCument.txt`) |
| `s*doc` | names containing "s" then "doc" (`unSolDOCument.txt`) |

At most one `*` is allowed inside a pattern. An empty pattern matches everything.

Patterns can be combined with the uppercase words **`AND`** and **`OR`**, and grouped with parentheses: `AND` binds
tighter than `OR`, so `a OR b AND c` means `a OR (b AND c)`. Each operand keeps the pattern syntax above, spaces
included (there is no implicit `AND` between words).

| Expression | Finds |
|---|---|
| `asterix OR obelix` | names containing "asterix" or "obelix" |
| `asterix AND .cbz\|` | names containing "asterix" and ending with ".cbz" |
| `(asterix OR obelix) AND .cbz\|` | ".cbz" names containing "asterix" or "obelix" |
| `"Movie (2019)" OR "Tom AND Jerry"` | names containing "Movie (2019)" or "Tom AND Jerry" |

Lowercase `and` / `or` are plain text (`rock and roll` searches that text). Without `AND` or `OR`, the field is a single
pattern and parentheses are plain text (`Movie (2019)` works as is); in an expression, put text containing parentheses
or the words `AND` / `OR` between double quotes. The *Parents* and archive modes apply the whole expression.

**Options** (button *Options*):

- **Date**: modification date from / to (both included), as `YYYY-MM-DD`, `YYYY-MM` (first day of the month),
  `YYYY` (January 1st) or `-n` (n days ago), in local time.
- **Size**: minimum / maximum, with decimal units: `3M` = `3000K` = `3000000` bytes, `3G`, `2T`. A size filter
  excludes folders (the *Size* column shows the total size of a folder's files, at any depth).
- **Type**: all, files only, folders only.
- **Mode**:
  - *Standard*: every match;
  - *Duplicates*: files having the same name **and** size as another file, folders having the same name **and** the
    same entry names directly inside as another folder;
  - *Same names* / *Same sizes*: files sharing their name / size with another file;
  - *Singles*: files with no other file of the same name and size;
  - *Parent folder*: entries whose parent folder name matches the pattern (search an author to list their albums);
  - *Not archived*: files of the checked non-archive catalogs that no checked *Archive* catalog contains (same name
    and size) — what still needs a backup;
  - *Archived*: the opposite.

Results are capped by the *Maximum number of results* setting (10 000 by default); the status bar says when the limit
is reached. Click a column header to sort. **Double-click a result to open it** in the Folders tab: a folder is
opened, a file is shown selected in its folder.

**Group identical results** (in *Options*, checked by default): the same file or folder found on several media (backups,
copies of a disk) is shown as one row, whose *Volume* column lists the volumes (`Backup 1, Backup 2, NAS`). Files must
have the same name, size, modification date and path; folders the same name, path and entry names directly inside (their
date is ignored: copying a folder or changing its content changes it), the row showing the date of its first volume.
Double-clicking such a row asks which volume to open. The status bar counts rows, while the *Maximum number of results*
applies to the matches before grouping. Uncheck the box to get one row per volume; the choice is remembered. It has no
effect in the *Duplicates*, *Same names* and *Same sizes* modes, which are there to show those copies.

**Search within results**: once a search has results, check *Search within results* next to the *Search* button and
the next search only looks among them (in their catalogs that are still checked), with the filters and mode then
selected; the status bar shows "*n* results within *total*". Each refined search replaces the results, so searches
can be chained to narrow them step by step; uncheck the box to search the checked catalogs again. If the results being
refined were capped by the limit, the status bar warns that matches beyond them were not searched. Updating,
renaming or deleting a catalog of the results unchecks and disables the box (its entries are renumbered).

## Browsing folders

The Folders tab shows one folder of a catalog: click the breadcrumb or ⬆ (or press Backspace) to go up, double-click
a folder to enter it, or click it in the folder tree on the left (⏵ / ⏷ or a double-click expand and collapse a
branch: showing a folder never expands it), ◀ / ▶
(Ctrl+P / Ctrl+N) to show the previous / next catalog of the left list. The tree also works from the keyboard: ↑ / ↓
move to the folder above / below, ← collapses an open folder or else goes to the parent, → expands a closed folder or
else goes to its first sub-folder, and typing a letter goes to the next folder starting with it. Double-click a file to open it, when the
medium is plugged in. A folder's size is the total size of the files it holds, at any depth.

In both tabs, the *Share of volume* column shows each entry's size as a percentage of its catalog's total; its ↔ button
switches it to *Share of folder*, the percentage of its parent folder's total (the choice is remembered). The bars are
scaled to the largest entry listed, which fills its bar: they go from green through yellow to red as they fill. On Windows, files show the icon of their type. The status bar tells whether the medium is
plugged in, and where.

## Catalogs tab and comparison

The Catalogs tab lists the catalogs as a table: name, size of the cataloged files, capacity, used and free space,
file and folder counts, cataloging date and source; comment, *Archive*, *Preserved*, serial number and filesystem
columns can be added from the header's menu. Click a
header to sort by that column (again to reverse). Double-click a catalog to browse it in the Folders tab.

To check that volumes meant to hold the same content really do, select two catalogs or more (Ctrl+click,
Shift+click) and click **Compare**. Entries are matched by their path from each catalog's root, so a whole disk can
be compared with a backup folder; names are compared exactly, case included. An entry is a difference when it is
missing from a compared catalog or, for a file, when its size differs. Options above the result:

- *Compare dates too*: files whose modification times are more than 2 seconds apart differ too (FAT's resolution;
  a one-hour shift is reported). Folder dates are never compared: they change with their content.
- *Ignore sizes*: only presence counts (and dates, if checked).

Options are remembered; changing one compares again. The result shows only the differences: on the left, the
folders that differ or contain a difference (same keyboard navigation as the Folders tab tree); on the right, the
differing entries of the selected folder, with one column per catalog: ✅ present and identical, ⛔ missing, ⚠
present but different (size, date, or a file in one catalog and a folder in another; hover for its size and date).
A folder missing from a catalog is listed once, without its content; with three catalogs or more, the content of a
folder is still compared between the catalogs that have it (a blank cell: the folder is missing from that catalog).
Double-click a folder to enter it. If a compared catalog is refreshed, renamed or deleted meanwhile, a notice asks to
compare again. *⬅ Catalogs* goes back to the table.

## Actions on entries

Select rows (Ctrl+click, Shift+click) and right-click:

- **Open**, **Show in file manager**, **Properties** (Windows) work when the medium is plugged in — Oxycat finds it
  by serial number, whatever its drive letter.
- **Copy** › *Name* (Ctrl+Shift+C), *Full path* (Ctrl+C), *Parent path*, or *Whole row* (tab-separated name, size in
  bytes, date, path and volume, ready to paste into a spreadsheet), one line per selected entry. Paths are those of
  the plugged-in medium, or where it was cataloged from when it is unplugged.
- **Export folder tree** (on a folder) saves the list of its sub-folders, indented, to a `.txt` file.

On a search row grouping several volumes, *Open*, *Show in file manager*, *Properties* and *Export folder tree* first
ask which volume to use (unplugged ones are greyed out when the action needs the medium); *Copy* uses the row as shown,
its paths those of its first plugged-in volume.

## Keyboard shortcuts

| Keys | Action |
| --- | --- |
| Ctrl+F | Search field, its text selected (from either tab, even from a text field) |
| Enter | In a search field: run the search; in a catalog's comment or patterns: save; in the rename dialog: rename |
| Escape | Close the open dialog without doing anything |
| Ctrl+click / Shift+click | Add a row to the selection / select a range of rows |
| Ctrl+C | Copy the full path of the selected entries |
| Ctrl+Shift+C | Copy the name of the selected entries |
| Backspace | Folders tab: go up to the parent folder |
| Ctrl+P / Ctrl+N | Folders tab: show the previous / next catalog of the left list |
| ↑ / ↓ | Folder tree: move to the folder above / below |
| ← | Folder tree: collapse an open folder, or else go to the parent |
| → | Folder tree: expand a closed folder, or else go to its first sub-folder |
| A letter | Folder tree: go to the next folder starting with it |

The folder tree keys also work in the comparison tree of the Catalogs tab; copying works in the Search and Folders
tabs only.

Apart from Ctrl+F and Enter, shortcuts do nothing while a text field has the cursor.

## Command line

Without arguments, `oxycat` opens its window. The `catalog` command creates or refreshes a catalog without the
window, for scripts and scheduled tasks:

```bash
oxycat catalog E:\ --name B1 --comment "Blue USB disk" --archive --ignore "*.tmp; /Temp"
```

| Argument / option | Meaning |
|---|---|
| `<PATH>` | Drive or folder to catalog (a local path or a network share such as `\\nas\photos`) |
| `--name <NAME>` | Catalog name (required); it also gives the `.db` file name |
| `--comment <TEXT>` | Comment; on refresh, the existing comment is kept when omitted |
| `--archive` / `--no-archive` | Set or clear the *Archive* flag; when omitted, refresh keeps it and a new catalog gets it for removable media |
| `--ignore <PATTERNS>` | Ignore patterns, same syntax as in the window; when omitted, refresh reuses those stored in the catalog and a new catalog takes `default_ignore` from `oxycat.toml` |
| `--overwrite` | Allow replacing a catalog of the same name made from another medium or folder |
| `--catalogs <DIR>` | Catalog directory (also accepted without a command, for the window); see [configuration.md](configuration.md) |
| `-h`, `--help` / `-V`, `--version` | Help / version |

Behavior:

- Running it again on the **same medium and folder** refreshes the catalog: name, comment, flags and ignore patterns
  are kept unless given. The medium is recognized by its serial number, whatever its drive letter.
- A name already used by **another medium or folder** is refused unless `--overwrite` is given.
- A **preserved** catalog is never overwritten nor refreshed.
- The previous catalog is only replaced once the new scan has succeeded; if the catalog is open in another program,
  the command fails and leaves it untouched.
- A window of Oxycat open on the same catalog directory picks the change up within a couple of seconds.

Exit codes: `0` success (summary on stdout), `1` failure (reason on stderr), `2` invalid arguments.

**Scheduled task example** (Windows Task Scheduler, action *Start a program*): program
`C:\Tools\Oxycat\oxycat.exe`, arguments `catalog \\nas\photos --name Photos`. On Linux, a cron line such as
`0 3 * * * /opt/oxycat/oxycat catalog /media/backup --name Backup` does the same.

On Windows, Oxycat is a windowed application that borrows the terminal's console when given a command: in a
terminal, the prompt may come back before its message is printed.

## Catalog format

Each catalog is a standalone SQLite 3 database named `<name>.db` (characters invalid in file names are replaced by
`_`). It uses the classic rollback journal (never WAL), so a catalog is always a single file you can copy, back up or
open with any SQLite tool. `PRAGMA user_version` holds the schema version (currently `3`). Catalogs of version 1
(no ignore patterns) and 2 (no folder sizes) are upgraded in place when listed; Oxycat lists files with any other version as invalid and never
modifies them.

```sql
CREATE TABLE volume (id INTEGER PRIMARY KEY CHECK (id = 1), name TEXT NOT NULL, comment TEXT NOT NULL DEFAULT '',
  archive INTEGER NOT NULL, preserved INTEGER NOT NULL, serial TEXT, label TEXT, filesystem TEXT,
  source_path TEXT NOT NULL, volume_root TEXT, total_bytes INTEGER, free_bytes INTEGER, file_count INTEGER NOT NULL,
  dir_count INTEGER NOT NULL, skipped_count INTEGER NOT NULL, cataloged_at INTEGER NOT NULL,
  oxycat_version TEXT NOT NULL, ignore_patterns TEXT NOT NULL DEFAULT '');
CREATE TABLE entries (id INTEGER PRIMARY KEY, parent_id INTEGER REFERENCES entries(id), name TEXT NOT NULL,
  name_fold TEXT NOT NULL, is_dir INTEGER NOT NULL, size INTEGER, mtime INTEGER);
CREATE INDEX entries_parent ON entries(parent_id);
```

- `volume` has exactly one row describing the medium: catalog name, comment, *Archive* and *Preserved* flags (0/1),
  serial number (Windows `XXXX-XXXX`, filesystem UUID on Linux), label, filesystem, cataloged path and the root of
  its volume, capacity and free space in bytes, counts of files, folders and unreadable (skipped) entries, the
  cataloging time, the Oxycat version that made it, and the ignore patterns reused on refresh.
- `entries` holds one row per file or folder. Top-level entries of the cataloged path have `parent_id` NULL;
  folders have `is_dir = 1` and as `size` the total size of the files below them, at any depth; `name_fold` is the name lowercased without accents (used by searches);
  `mtime` is the last modification time.
- All times are UTC Unix seconds.

Example — the 10 biggest files of a catalog with their folder path:

```sql
WITH RECURSIVE dirs(id, path) AS (
  SELECT id, '/' || name FROM entries WHERE parent_id IS NULL AND is_dir = 1
  UNION ALL SELECT e.id, d.path || '/' || e.name FROM entries e JOIN dirs d ON e.parent_id = d.id WHERE e.is_dir = 1)
SELECT coalesce(d.path, '') || '/' || f.name AS file, f.size
FROM entries f LEFT JOIN dirs d ON d.id = f.parent_id
WHERE f.is_dir = 0 ORDER BY f.size DESC LIMIT 10;
```
