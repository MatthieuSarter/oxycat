//! Ignore patterns applied while cataloging, `;`-separated, matched case-insensitively against an entry's path relative
//! to the cataloged folder, written with `/` whatever the system (`/photos/a.jpg`); `\` in a pattern stands for `/`.
//!
//! - A pattern matches the end of the path, and may start anywhere: `*.tmp` ignores `/d/a.tmp` (not `/d/a.tmpl`),
//!   `/Temp` a `Temp` folder at any depth (not `/Temporary`), `Thumbs.db` also `MyThumbs.db`.
//! - `^` anchors a pattern at the root: `^/Temp` (or `^Temp`) ignores only `/Temp`.
//! - `*` matches any run of characters and `?` any one character, `/` included.
//! - An ignored folder is ignored with its content.

/// Parsed ignore patterns.
#[derive(Debug, Clone, Default)]
pub struct IgnoreRules {
    /// Lowercased patterns, with whether they are anchored at the root.
    patterns: Vec<(bool, Vec<char>)>,
}

/// The patterns of `spec` written with `/` only.
#[must_use]
pub fn normalize(spec: &str) -> String {
    spec.replace('\\', "/")
}

impl IgnoreRules {
    /// Parses a `;`-separated `spec`.
    #[must_use]
    pub fn parse(spec: &str) -> Self {
        let patterns = normalize(spec)
            .split(';')
            .map(str::trim)
            .filter(|p| !p.is_empty())
            .map(|p| match p.strip_prefix('^') {
                Some(rooted) => (true, format!("/{}", rooted.trim_start_matches('/')).to_lowercase().chars().collect()),
                None => (false, p.to_lowercase().chars().collect()),
            })
            .collect();
        IgnoreRules { patterns }
    }

    /// Whether the entry at `path` (relative to the cataloged folder, starting with `/`) is ignored.
    #[must_use]
    pub fn is_ignored(&self, path: &str) -> bool {
        if self.patterns.is_empty() {
            return false;
        }
        let path: Vec<char> = path.to_lowercase().chars().collect();
        self.patterns.iter().any(|(rooted, p)| {
            let starts = if *rooted { vec![0] } else { (0..=path.len()).collect() };
            // Ending at a `/` matches a folder holding the entry.
            ends(p, &path, starts).into_iter().any(|e| e == path.len() || (e > 0 && path[e] == '/'))
        })
    }
}

/// Positions of `path` where `pattern` can end when it starts at one of `starts`.
fn ends(pattern: &[char], path: &[char], starts: Vec<usize>) -> Vec<usize> {
    let mut at = starts;
    for &c in pattern {
        let mut next: Vec<usize> = match c {
            '*' => at.first().map_or_else(Vec::new, |&first| (first..=path.len()).collect()),
            '?' => at.iter().filter(|&&i| i < path.len()).map(|i| i + 1).collect(),
            _ => at.iter().filter(|&&i| path.get(i) == Some(&c)).map(|i| i + 1).collect(),
        };
        next.dedup();
        at = next;
    }
    at
}

#[cfg(test)]
mod tests {
    use super::{IgnoreRules, normalize};

    fn rules(spec: &str) -> IgnoreRules {
        IgnoreRules::parse(spec)
    }

    #[test]
    fn pattern_matches_the_end_of_the_path() {
        let r = rules("*.tmp");
        assert!(r.is_ignored("/a.tmp"));
        assert!(r.is_ignored("/d/e/b.TMP"));
        assert!(!r.is_ignored("/d/x.tmpl"));
        let r = rules("Thumbs.db");
        assert!(r.is_ignored("/d/Thumbs.db"));
        assert!(r.is_ignored("/d/MyThumbs.db"));
        assert!(!r.is_ignored("/d/Thumbs.db.bak"));
    }

    #[test]
    fn separator_is_an_ordinary_character() {
        let r = rules("/Temp");
        assert!(r.is_ignored("/Temp"));
        assert!(r.is_ignored("/a/b/temp"));
        assert!(!r.is_ignored("/Temporary"));
        assert!(!r.is_ignored("/MyTemp"));
        let r = rules("photos/*.jpg");
        assert!(r.is_ignored("/photos/a.jpg"));
        assert!(r.is_ignored("/photos/2024/a.jpg"));
        assert!(r.is_ignored("/old-photos/a.jpg"));
    }

    #[test]
    fn content_of_an_ignored_folder_is_ignored() {
        let r = rules("/Temp; *.tmp");
        assert!(r.is_ignored("/a/Temp/x.txt"));
        assert!(r.is_ignored("/a.tmp/x.txt"));
        assert!(!r.is_ignored("/Temporary/x.txt"));
    }

    #[test]
    fn caret_anchors_at_the_root() {
        for spec in ["^/sync.ffs_*", "^sync.ffs_*"] {
            let r = rules(spec);
            assert!(r.is_ignored("/sync.ffs_db"), "{spec}");
            assert!(r.is_ignored("/sync.ffs_lock/x"), "{spec}");
            assert!(!r.is_ignored("/d/sync.ffs_db"), "{spec}");
            assert!(!r.is_ignored("/xsync.ffs_db"), "{spec}");
        }
    }

    #[test]
    fn question_mark_is_one_character() {
        let r = rules("?.log");
        assert!(r.is_ignored("/a.log"));
        assert!(r.is_ignored("/ab.log"));
        let r = rules("^/?.log");
        assert!(r.is_ignored("/a.log"));
        assert!(!r.is_ignored("/ab.log"));
    }

    #[test]
    fn backslashes_become_slashes() {
        assert_eq!(normalize(r" *.tmp ; \Temp ;^\a\b"), " *.tmp ; /Temp ;^/a/b");
        let r = rules(r"\Temp; ^\Été*");
        assert!(r.is_ignored("/d/Temp"));
        assert!(r.is_ignored("/été 2020/x"));
        assert!(!r.is_ignored("/d/été"));
    }

    #[test]
    fn folder_patterns_with_and_without_trailing_star() {
        let r = rules("*.tmp;/TempGS;/$RECYCLE.BIN;/sync.ffs_*;/System Volume Information");
        for ignored in
            ["/$RECYCLE.BIN", "/$RECYCLE.BIN/S-1-5/x", "/System Volume Information", "/sync.ffs_db", "/TempGS"]
        {
            assert!(r.is_ignored(ignored), "{ignored}");
        }
        assert!(!r.is_ignored("/SX.pys"));
        // `/*` only ignores what the folder holds, not the folder itself.
        let r = rules("/$RECYCLE.BIN/*");
        assert!(r.is_ignored("/$RECYCLE.BIN/x"));
        assert!(!r.is_ignored("/$RECYCLE.BIN"));
    }

    #[test]
    fn empty_spec_ignores_nothing() {
        assert!(!rules(" ; ").is_ignored("/x"));
        assert!(!rules("").is_ignored("/x"));
    }
}
