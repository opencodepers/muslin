//! User pattern library: a folder of reusable `.muslin` files.
//!
//! The library folder is `MUSLIN_LIBRARY` when set, otherwise `~/.muslin/patterns`
//! (`USERPROFILE` on Windows). Files are named by a slug of the pattern name, so the same
//! name always maps to the same file and the listing order is deterministic.

use crate::error::{MuslinError, Result};
use crate::pattern::Pattern;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

/// Environment variable that overrides the library folder.
pub const LIBRARY_ENV: &str = "MUSLIN_LIBRARY";

/// Default library folder: `MUSLIN_LIBRARY`, else `~/.muslin/patterns`.
pub fn default_library_dir() -> PathBuf {
    if let Ok(dir) = std::env::var(LIBRARY_ENV) {
        if !dir.trim().is_empty() {
            return PathBuf::from(dir);
        }
    }
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    home.join(".muslin").join("patterns")
}

/// One saved pattern in the library.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LibraryEntry {
    /// Pattern display name stored in the file.
    pub name: String,
    /// File stem (the slug used to address the entry).
    pub file: String,
    /// Full path to the `.muslin` file.
    pub path: String,
    /// File size in bytes.
    pub bytes: u64,
    /// Number of pieces in the pattern.
    pub piece_count: usize,
    /// Number of sewing relations in the pattern.
    pub sewing_count: usize,
}

/// Turn a pattern name into a safe file stem: lowercase ASCII letters, digits, and single `-`.
pub fn slugify(name: &str) -> String {
    let mut out = String::new();
    let mut last_dash = false;
    for ch in name.trim().chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            last_dash = false;
        } else if !last_dash && !out.is_empty() {
            out.push('-');
            last_dash = true;
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    if out.is_empty() {
        "pattern".to_owned()
    } else {
        out
    }
}

fn entry_for(path: &Path) -> Option<LibraryEntry> {
    let file = path.file_stem()?.to_string_lossy().to_string();
    let pattern = Pattern::load(path).ok()?;
    let bytes = fs::metadata(path).ok()?.len();
    Some(LibraryEntry {
        name: pattern.name.clone(),
        file,
        path: path.display().to_string(),
        bytes,
        piece_count: pattern.pieces.len(),
        sewing_count: pattern.sewing.len(),
    })
}

/// List valid `.muslin` files in the library folder, sorted by file stem.
pub fn list_library(dir: &Path) -> Result<Vec<LibraryEntry>> {
    if !dir.exists() {
        return Ok(Vec::new());
    }
    let mut entries = Vec::new();
    for item in fs::read_dir(dir)? {
        let path = item?.path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("muslin") {
            continue;
        }
        if let Some(entry) = entry_for(&path) {
            entries.push(entry);
        }
    }
    entries.sort_by(|a, b| a.file.cmp(&b.file));
    Ok(entries)
}

/// Resolve a library name to a file path. Accepts a slug, a file name, or a pattern name.
pub fn resolve_library_path(dir: &Path, name: &str) -> Result<PathBuf> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err(MuslinError::InvalidPattern(
            "library name must not be empty".to_owned(),
        ));
    }
    let direct = if trimmed.ends_with(".muslin") {
        dir.join(trimmed)
    } else {
        dir.join(format!("{}.muslin", slugify(trimmed)))
    };
    if direct.exists() {
        return Ok(direct);
    }
    for entry in list_library(dir)? {
        if entry.name.eq_ignore_ascii_case(trimmed) || entry.file.eq_ignore_ascii_case(trimmed) {
            return Ok(PathBuf::from(entry.path));
        }
    }
    Err(MuslinError::InvalidPattern(format!(
        "pattern '{trimmed}' is not in the library at {}",
        dir.display()
    )))
}

/// Save a pattern into the library folder. Uses `name` when given, else the pattern name.
/// Fails when the target file exists and `force` is false.
pub fn save_to_library(
    pattern: &Pattern,
    dir: &Path,
    name: Option<&str>,
    force: bool,
) -> Result<LibraryEntry> {
    let display_name = name
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or(pattern.name.as_str());
    let mut stored = pattern.clone();
    if name.is_some() {
        stored.name = display_name.to_owned();
    }
    let file = slugify(display_name);
    let path = dir.join(format!("{file}.muslin"));
    if path.exists() && !force {
        return Err(MuslinError::InvalidPattern(format!(
            "library pattern '{}' already exists at {} (use force to overwrite)",
            display_name,
            path.display()
        )));
    }
    stored.save(&path)?;
    entry_for(&path).ok_or_else(|| {
        MuslinError::InvalidPattern(format!(
            "could not read back saved library pattern {}",
            path.display()
        ))
    })
}

/// Load a pattern from the library folder by slug, file name, or pattern name.
pub fn load_from_library(dir: &Path, name: &str) -> Result<Pattern> {
    let path = resolve_library_path(dir, name)?;
    Pattern::load(&path)
}

/// Remove a pattern from the library folder and return its path.
pub fn remove_from_library(dir: &Path, name: &str) -> Result<PathBuf> {
    let path = resolve_library_path(dir, name)?;
    fs::remove_file(&path)?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::templates::{create_pattern, TemplateKind};

    fn temp_dir(tag: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "muslin-library-{tag}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn slugify_makes_safe_file_stems() {
        assert_eq!(slugify("My T-Shirt v2!"), "my-t-shirt-v2");
        assert_eq!(slugify("  "), "pattern");
        assert_eq!(slugify("A/B\\C"), "a-b-c");
    }

    #[test]
    fn save_list_load_and_remove_round_trip() {
        let dir = temp_dir("roundtrip");
        let pattern = create_pattern(TemplateKind::Tshirt, Some("My Tee"));
        let entry = save_to_library(&pattern, &dir, None, false).unwrap();
        assert_eq!(entry.file, "my-tee");
        assert_eq!(entry.name, "My Tee");
        assert_eq!(entry.piece_count, 4);
        assert!(save_to_library(&pattern, &dir, None, false).is_err());
        let overwritten = save_to_library(&pattern, &dir, Some("My Tee"), true).unwrap();
        assert_eq!(overwritten.file, "my-tee");
        let entries = list_library(&dir).unwrap();
        assert_eq!(entries.len(), 1);
        let loaded = load_from_library(&dir, "my-tee").unwrap();
        assert_eq!(loaded.name, "My Tee");
        let by_name = load_from_library(&dir, "my tee").unwrap();
        assert_eq!(by_name.pieces.len(), 4);
        let removed = remove_from_library(&dir, "my-tee").unwrap();
        assert!(!removed.exists());
        assert!(list_library(&dir).unwrap().is_empty());
        assert!(load_from_library(&dir, "my-tee").is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn missing_library_folder_lists_empty() {
        let dir = temp_dir("missing").join("not-created");
        assert!(list_library(&dir).unwrap().is_empty());
    }
}
