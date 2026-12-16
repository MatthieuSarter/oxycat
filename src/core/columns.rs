//! Which columns a table shows, and in which order: the first column of a view (the name) always comes first.

use serde::{Deserialize, Serialize};

/// A column of the Search and Folders tables.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FileCol {
    Name,
    Size,
    /// Share of the size in the catalog's or the parent folder's total.
    Share,
    Date,
    /// Parent folder path.
    Path,
    /// Catalog(s) the entry was found in.
    Volume,
}

impl FileCol {
    /// Columns of the Search table, in their default order.
    pub const SEARCH: [FileCol; 6] =
        [FileCol::Name, FileCol::Size, FileCol::Share, FileCol::Date, FileCol::Path, FileCol::Volume];
    /// Columns of the Folders table, in their default order.
    pub const FOLDERS: [FileCol; 4] = [FileCol::Name, FileCol::Size, FileCol::Share, FileCol::Date];
}

/// The saved columns of a view, made valid: only columns of `all`, each once, with `all[0]` first.
#[must_use]
pub fn normalize<T: Copy + PartialEq>(cols: &[T], all: &[T]) -> Vec<T> {
    let mut out: Vec<T> = all.first().copied().into_iter().collect();
    for &c in cols {
        if all.contains(&c) && !out.contains(&c) {
            out.push(c);
        }
    }
    out
}

/// Shows (at the end) or hides a column; the first column of `all` and columns not in `all` are left alone.
pub fn set_shown<T: Copy + PartialEq>(cols: &mut Vec<T>, col: T, shown: bool, all: &[T]) {
    if all.first() == Some(&col) || !all.contains(&col) {
        return;
    }
    if !shown {
        cols.retain(|&c| c != col);
    } else if !cols.contains(&col) {
        cols.push(col);
    }
}

/// Moves a shown column `step` places (negative = left), never before the first column nor moving it.
pub fn move_column<T: Copy + PartialEq>(cols: &mut [T], col: T, step: isize) {
    let Some(from) = cols.iter().position(|&c| c == col).filter(|&i| i > 0) else {
        return;
    };
    if let Some(to) = from.checked_add_signed(step).filter(|&i| i > 0 && i < cols.len()) {
        if to < from {
            cols[to..=from].rotate_right(1);
        } else {
            cols[from..=to].rotate_left(1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::FileCol::{Date, Name, Path, Share, Size, Volume};
    use super::{FileCol, move_column, normalize, set_shown};

    #[test]
    fn normalize_puts_name_first_and_drops_unknown_and_duplicates() {
        assert_eq!(normalize(&[Size, Name, Size, Path], &FileCol::FOLDERS), [Name, Size]);
        assert_eq!(normalize(&[], &FileCol::SEARCH), [Name]);
        assert_eq!(normalize(&FileCol::SEARCH, &FileCol::SEARCH), FileCol::SEARCH);
    }

    #[test]
    fn show_appends_and_hide_removes() {
        let mut cols = vec![Name, Size];
        set_shown(&mut cols, Path, true, &FileCol::SEARCH);
        assert_eq!(cols, [Name, Size, Path]);
        set_shown(&mut cols, Path, true, &FileCol::SEARCH);
        assert_eq!(cols, [Name, Size, Path]);
        set_shown(&mut cols, Size, false, &FileCol::SEARCH);
        assert_eq!(cols, [Name, Path]);
        set_shown(&mut cols, Name, false, &FileCol::SEARCH);
        assert_eq!(cols, [Name, Path]);
        set_shown(&mut cols, Volume, true, &FileCol::FOLDERS);
        assert_eq!(cols, [Name, Path]);
    }

    #[test]
    fn move_stays_after_the_first_column() {
        let mut cols = vec![Name, Size, Share, Date];
        move_column(&mut cols, Date, -1);
        assert_eq!(cols, [Name, Size, Date, Share]);
        move_column(&mut cols, Size, -1);
        assert_eq!(cols, [Name, Size, Date, Share]);
        move_column(&mut cols, Name, 1);
        assert_eq!(cols, [Name, Size, Date, Share]);
        move_column(&mut cols, Share, 1);
        assert_eq!(cols, [Name, Size, Date, Share]);
        move_column(&mut cols, Size, 1);
        assert_eq!(cols, [Name, Date, Size, Share]);
        move_column(&mut cols, Path, 1);
        assert_eq!(cols, [Name, Date, Size, Share]);
    }
}
