//! Catalog database schema (documented in `docs/user-guide.md`).

use std::collections::HashMap;

use rusqlite::{Connection, params};

use crate::core::listing::folder_totals;
use crate::core::model::Volume;

/// Value of `PRAGMA user_version` for the current schema.
pub const SCHEMA_VERSION: i32 = 3;

const SCHEMA_SQL: &str = "
CREATE TABLE volume (id INTEGER PRIMARY KEY CHECK (id = 1), name TEXT NOT NULL, comment TEXT NOT NULL DEFAULT '',
  archive INTEGER NOT NULL, preserved INTEGER NOT NULL, serial TEXT, label TEXT, filesystem TEXT,
  source_path TEXT NOT NULL, volume_root TEXT, total_bytes INTEGER, free_bytes INTEGER, file_count INTEGER NOT NULL,
  dir_count INTEGER NOT NULL, skipped_count INTEGER NOT NULL, cataloged_at INTEGER NOT NULL,
  oxycat_version TEXT NOT NULL, ignore_patterns TEXT NOT NULL DEFAULT '');
CREATE TABLE entries (id INTEGER PRIMARY KEY, parent_id INTEGER REFERENCES entries(id), name TEXT NOT NULL,
  name_fold TEXT NOT NULL, is_dir INTEGER NOT NULL, size INTEGER, mtime INTEGER);
CREATE INDEX entries_parent ON entries(parent_id);
";

/// Creates the tables in an empty database, in rollback-journal mode, and stamps the schema version.
///
/// # Errors
/// Any SQLite error.
pub fn create(conn: &Connection) -> rusqlite::Result<()> {
    conn.pragma_update(None, "journal_mode", "DELETE")?;
    conn.execute_batch(SCHEMA_SQL)?;
    conn.pragma_update(None, "user_version", SCHEMA_VERSION)
}

/// Brings a catalog of an older schema version up to date (version 1 had no ignore patterns, version 2 no folder
/// sizes). Other versions are left alone.
///
/// # Errors
/// Any SQLite error.
pub fn upgrade(conn: &Connection) -> rusqlite::Result<()> {
    let version: i32 = conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
    if version == 1 {
        conn.execute_batch(
            "BEGIN; ALTER TABLE volume ADD COLUMN ignore_patterns TEXT NOT NULL DEFAULT ''; PRAGMA user_version = 2;
             COMMIT;",
        )?;
    }
    if (1..=2).contains(&version) {
        let tx = conn.unchecked_transaction()?;
        fill_dir_sizes(&tx)?;
        tx.pragma_update(None, "user_version", 3)?;
        tx.commit()?;
    }
    Ok(())
}

/// Total size of the catalog's files: the top-level files and folders (which hold their own totals).
///
/// # Errors
/// Any SQLite error.
pub fn total_size(conn: &Connection) -> rusqlite::Result<u64> {
    conn.query_row("SELECT coalesce(sum(size), 0) FROM entries WHERE parent_id IS NULL", [], |r| r.get(0))
}

/// Stores in the `size` of every folder the total size of the files below it, at any depth.
///
/// # Errors
/// Any SQLite error.
pub fn fill_dir_sizes(conn: &Connection) -> rusqlite::Result<()> {
    let dirs: HashMap<i64, Option<i64>> = conn
        .prepare("SELECT id, parent_id FROM entries WHERE is_dir = 1")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let direct: HashMap<i64, u64> = conn
        .prepare(
            "SELECT parent_id, sum(size) FROM entries WHERE is_dir = 0 AND parent_id IS NOT NULL GROUP BY parent_id",
        )?
        .query_map([], |r| Ok((r.get(0)?, r.get::<_, Option<u64>>(1)?.unwrap_or(0))))?
        .collect::<rusqlite::Result<_>>()?;
    let mut update = conn.prepare("UPDATE entries SET size = ?2 WHERE id = ?1")?;
    for (id, total) in folder_totals(&dirs, &direct) {
        update.execute(params![id, total])?;
    }
    Ok(())
}

/// Reads the volume row.
///
/// # Errors
/// Any SQLite error, including a missing table or row.
pub fn read_volume(conn: &Connection) -> rusqlite::Result<Volume> {
    conn.query_row(
        "SELECT name, comment, archive, preserved, serial, label, filesystem, source_path, volume_root, total_bytes,
           free_bytes, file_count, dir_count, skipped_count, cataloged_at, oxycat_version, ignore_patterns
         FROM volume WHERE id = 1",
        [],
        |r| {
            Ok(Volume {
                name: r.get(0)?,
                comment: r.get(1)?,
                archive: r.get(2)?,
                preserved: r.get(3)?,
                serial: r.get(4)?,
                label: r.get(5)?,
                filesystem: r.get(6)?,
                source_path: r.get(7)?,
                volume_root: r.get(8)?,
                total_bytes: r.get(9)?,
                free_bytes: r.get(10)?,
                file_count: r.get(11)?,
                dir_count: r.get(12)?,
                skipped_count: r.get(13)?,
                cataloged_at: r.get(14)?,
                oxycat_version: r.get(15)?,
                ignore: r.get(16)?,
            })
        },
    )
}

/// Writes (inserts or replaces) the volume row.
///
/// # Errors
/// Any SQLite error.
pub fn write_volume(conn: &Connection, v: &Volume) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT OR REPLACE INTO volume (id, name, comment, archive, preserved, serial, label, filesystem, source_path,
           volume_root, total_bytes, free_bytes, file_count, dir_count, skipped_count, cataloged_at, oxycat_version,
           ignore_patterns)
         VALUES (1, ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17)",
        params![
            v.name,
            v.comment,
            v.archive,
            v.preserved,
            v.serial,
            v.label,
            v.filesystem,
            v.source_path,
            v.volume_root,
            v.total_bytes,
            v.free_bytes,
            v.file_count,
            v.dir_count,
            v.skipped_count,
            v.cataloged_at,
            v.oxycat_version,
            v.ignore,
        ],
    )
    .map(|_| ())
}
