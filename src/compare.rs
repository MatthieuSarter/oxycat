//! Comparing catalogs: loading their entries in parallel, then merging them with [`crate::core::diff`].

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use anyhow::Context;
use rayon::prelude::*;

use crate::catalog::query::all_entries;
use crate::catalog::store::open_read;
use crate::core::diff::{Diff, DiffOptions, diff};
use crate::core::model::Entry;
use crate::search::pool;

/// Outcome of a comparison.
#[derive(Debug)]
pub struct CompareResult {
    /// The differences.
    pub diff: Diff,
    /// Time spent.
    pub elapsed: Duration,
}

/// Compares the catalogs `files`, in that order.
///
/// Each catalog is read on its own connection, dropped right after, on the search thread pool; `loaded` counts the
/// catalogs read so far. Returns `Ok(None)` when `cancel` is set (checked after each catalog and before merging).
///
/// # Errors
/// The first catalog that cannot be read, named in the error.
pub fn compare(
    files: &[PathBuf],
    opts: DiffOptions,
    cancel: &AtomicBool,
    loaded: &AtomicUsize,
) -> anyhow::Result<Option<CompareResult>> {
    let started = Instant::now();
    let catalogs = pool().install(|| {
        files
            .par_iter()
            .map(|file| {
                if cancel.load(Ordering::Relaxed) {
                    return Ok(Vec::new());
                }
                let entries = load(file).with_context(|| format!("{}", file.display()))?;
                loaded.fetch_add(1, Ordering::Relaxed);
                Ok(entries)
            })
            .collect::<anyhow::Result<Vec<_>>>()
    })?;
    if cancel.load(Ordering::Relaxed) {
        return Ok(None);
    }
    Ok(Some(CompareResult { diff: diff(&catalogs, opts), elapsed: started.elapsed() }))
}

/// Every entry of a catalog.
fn load(file: &Path) -> anyhow::Result<Vec<Entry>> {
    Ok(all_entries(&open_read(file)?)?)
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    use super::compare;
    use crate::catalog::query::tests::catalog_of;
    use crate::core::diff::DiffOptions;

    const SIZES: DiffOptions = DiffOptions { sizes: true, dates: false };

    #[test]
    fn compares_two_catalogs() {
        let (_a, a) = catalog_of("A", &[("x.txt", Some(3)), ("y.txt", Some(1))]);
        let (_b, b) = catalog_of("B", &[("x.txt", Some(4))]);
        let loaded = AtomicUsize::new(0);
        let result = compare(&[a.file, b.file], SIZES, &AtomicBool::new(false), &loaded).unwrap().unwrap();
        assert_eq!(result.diff.differing(), 2);
        assert_eq!(loaded.load(Ordering::Relaxed), 2);
    }

    #[test]
    fn cancelled_returns_none() {
        let (_a, a) = catalog_of("A", &[("x.txt", Some(3))]);
        let (_b, b) = catalog_of("B", &[("x.txt", Some(4))]);
        let result = compare(&[a.file, b.file], SIZES, &AtomicBool::new(true), &AtomicUsize::new(0)).unwrap();
        assert!(result.is_none());
    }

    #[test]
    fn unreadable_catalog_is_an_error() {
        let (tmp, a) = catalog_of("A", &[("x.txt", Some(3))]);
        let broken = tmp.path().join("broken.db");
        std::fs::write(&broken, b"not a database at all").unwrap();
        let error = compare(&[a.file, broken], SIZES, &AtomicBool::new(false), &AtomicUsize::new(0)).unwrap_err();
        assert!(format!("{error:#}").contains("broken.db"), "{error:#}");
    }
}
