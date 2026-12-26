//! Track Library metadata and local TOML persistence.
//!
//! Entries reference source MIDI paths; this module never copies, moves, or
//! deletes those files.

use std::{
    fs,
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};

/// Persisted metadata for one referenced MIDI lesson.
///
/// `path` is the source-file identity and `display_name` is independently
/// editable. Practice history summaries are cached for library sorting/display
/// but completed sessions remain authoritative.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LibraryEntry {
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backing_path: Option<PathBuf>,
    #[serde(default)]
    pub draft: bool,
    pub display_name: String,
    pub bpm: Option<f64>,
    pub time_signature: Option<String>,
    pub duration_seconds: Option<f64>,
    pub note_count: usize,
    pub likely_drums: bool,
    pub added_at: u64,
    pub last_practiced_at: Option<u64>,
    pub last_accuracy: Option<f64>,
}

/// User-selectable ordering for the in-memory Track Library view.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LibrarySort {
    RecentlyPlayed,
    RecentlyAdded,
    Name,
    Bpm,
    Accuracy,
}

impl LibrarySort {
    pub fn label(self) -> &'static str {
        match self {
            Self::RecentlyPlayed => "Recently Played",
            Self::RecentlyAdded => "Recently Added",
            Self::Name => "Name",
            Self::Bpm => "BPM",
            Self::Accuracy => "Accuracy",
        }
    }
}

/// Indices into the live library. Searches and sorting run only after an edit
/// or a filter change. Invalidate on mutations, including failed save attempts.
#[derive(Default)]
pub struct LibraryIndex {
    order: Option<LibrarySort>,
    query: String,
    len: usize,
    rows: Vec<usize>,
}

impl LibraryIndex {
    pub fn invalidate(&mut self) {
        self.order = None;
    }

    pub fn rows(&mut self, entries: &[LibraryEntry], query: &str, order: LibrarySort) -> &[usize] {
        let query = query.trim();
        if self.order == Some(order) && self.query == query && self.len == entries.len() {
            return &self.rows;
        }
        self.order = Some(order);
        self.query = query.to_owned();
        self.len = entries.len();
        let needle = query.to_lowercase();
        self.rows.clear();
        self.rows
            .extend(entries.iter().enumerate().filter_map(|(i, e)| {
                (needle.is_empty()
                    || e.display_name.to_lowercase().contains(&needle)
                    || e.path.to_lowercase().contains(&needle))
                .then_some(i)
            }));
        match order {
            LibrarySort::Name => self
                .rows
                .sort_by_cached_key(|&i| entries[i].display_name.to_lowercase()),
            LibrarySort::RecentlyAdded => self
                .rows
                .sort_by_key(|&i| std::cmp::Reverse(entries[i].added_at)),
            LibrarySort::RecentlyPlayed => self
                .rows
                .sort_by_key(|&i| std::cmp::Reverse(entries[i].last_practiced_at)),
            LibrarySort::Bpm => self.rows.sort_by(|&i, &j| {
                entries[i]
                    .bpm
                    .partial_cmp(&entries[j].bpm)
                    .unwrap_or(std::cmp::Ordering::Equal)
            }),
            LibrarySort::Accuracy => self.rows.sort_by(|&i, &j| {
                entries[j]
                    .last_accuracy
                    .partial_cmp(&entries[i].last_accuracy)
                    .unwrap_or(std::cmp::Ordering::Equal)
            }),
        }
        &self.rows
    }
}

#[derive(Default, Serialize, Deserialize)]
struct LibraryFile {
    entries: Vec<LibraryEntry>,
}

pub fn now_seconds() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

pub(crate) fn storage_path() -> PathBuf {
    if let Ok(value) = std::env::var("APPDATA") {
        return PathBuf::from(value)
            .join("drums")
            .join("track-library.toml");
    }
    if let Ok(value) = std::env::var("USERPROFILE") {
        return PathBuf::from(value)
            .join("AppData")
            .join("Roaming")
            .join("drums")
            .join("track-library.toml");
    }
    PathBuf::from("track-library.toml")
}

/// Loads library records, returning an empty library when storage is absent,
/// unreadable, or malformed.
pub fn load() -> Vec<LibraryEntry> {
    fs::read_to_string(storage_path())
        .ok()
        .and_then(|text| toml::from_str::<LibraryFile>(&text).ok())
        .map(|file| file.entries)
        .unwrap_or_default()
}

/// Persists all Track Library metadata without touching referenced MIDI files.
pub fn save(entries: &[LibraryEntry]) -> std::io::Result<()> {
    save_to(&storage_path(), entries)
}

/// Rename one entry, or remove its library reference when no name is given.
/// Roll back a failed write so a retry operates on the same row.
pub fn edit_entry(
    entries: &mut Vec<LibraryEntry>,
    path: &str,
    name: Option<&str>,
    persist: impl FnOnce(&[LibraryEntry]) -> std::io::Result<()>,
) -> std::io::Result<()> {
    let Some(index) = entries.iter().position(|row| row.path == path) else {
        return Err(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "Track no longer listed",
        ));
    };
    let original = if let Some(name) = name {
        let mut renamed = entries[index].clone();
        renamed.display_name = name.to_owned();
        std::mem::replace(&mut entries[index], renamed)
    } else {
        entries.remove(index)
    };
    if let Err(error) = persist(entries) {
        if name.is_some() {
            entries[index] = original;
        } else {
            entries.insert(index, original);
        }
        return Err(error);
    }
    Ok(())
}

fn save_to(path: &std::path::Path, entries: &[LibraryEntry]) -> std::io::Result<()> {
    use std::io::Write;
    #[derive(Serialize)]
    struct Snapshot<'a> {
        entries: &'a [LibraryEntry],
    }
    let parent = path.parent().unwrap_or(std::path::Path::new("."));
    fs::create_dir_all(parent)?;
    let text = toml::to_string_pretty(&Snapshot { entries }).map_err(std::io::Error::other)?;
    // Keep the last complete library if a write fails or the disk fills up.
    let mut temp = tempfile::NamedTempFile::new_in(parent)?;
    temp.write_all(text.as_bytes())?;
    temp.as_file().sync_all()?;
    temp.persist(path).map_err(|e| e.error)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn library_file_round_trip_preserves_display_identity() {
        let file = LibraryFile {
            entries: vec![LibraryEntry {
                path: "original.mid".into(),
                backing_path: Some("music.wav".into()),
                draft: false,
                display_name: "My Lesson".into(),
                bpm: Some(60.0),
                time_signature: Some("4/4".into()),
                duration_seconds: Some(12.0),
                note_count: 20,
                likely_drums: true,
                added_at: 1,
                last_practiced_at: None,
                last_accuracy: None,
            }],
        };
        let encoded = toml::to_string(&file).unwrap();
        let decoded: LibraryFile = toml::from_str(&encoded).unwrap();
        assert_eq!(decoded.entries[0].display_name, "My Lesson");
        assert_eq!(decoded.entries[0].path, "original.mid");
        assert_eq!(decoded.entries[0].backing_path, Some("music.wav".into()));
        let legacy = encoded
            .lines()
            .filter(|line| !line.starts_with("backing_path"))
            .collect::<Vec<_>>()
            .join("\n");
        assert!(toml::from_str::<LibraryFile>(&legacy).unwrap().entries[0]
            .backing_path
            .is_none());
    }

    fn sample(path: &str, added_at: u64) -> LibraryEntry {
        LibraryEntry {
            path: path.to_string(),
            display_name: path.to_string(),
            added_at,
            last_practiced_at: None,
            last_accuracy: None,
            duration_seconds: None,
            note_count: 0,
            bpm: None,
            time_signature: None,
            likely_drums: true,
            backing_path: None,
            draft: false,
        }
    }

    #[test]
    fn filter_sort_rename_and_remove_refresh_the_index() {
        let mut items = vec![sample("Beta.mid", 1), sample("alpha.mid", 2)];
        let mut index = LibraryIndex::default();
        assert_eq!(index.rows(&items, "", LibrarySort::Name), [1, 0]);
        assert_eq!(index.rows(&items, " BETA ", LibrarySort::Name), [0]);
        items[0].display_name = "Aardvark".into();
        index.invalidate();
        assert_eq!(index.rows(&items, "", LibrarySort::Name), [0, 1]);
        assert_eq!(index.rows(&items, "", LibrarySort::RecentlyAdded), [1, 0]);
        items.remove(0);
        assert_eq!(index.rows(&items, "", LibrarySort::RecentlyAdded), [0]);
    }

    #[test]
    fn replacing_the_library_round_trips_without_duplicate_entries() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tracks.toml");
        save_to(&path, &[sample("one.mid", 1)]).unwrap();
        save_to(&path, &[sample("two.mid", 2)]).unwrap();
        let file: LibraryFile = toml::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(file.entries.len(), 1);
        assert_eq!(file.entries[0].path, "two.mid");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn edits_persist_by_path_and_leave_files_intact() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tracks.toml");
        let source = dir.path().join("song.mid");
        fs::write(&source, b"original").unwrap();
        let key = source.to_str().unwrap();
        let mut rows = vec![sample(key, 1), sample("other.mid", 2)];
        let persist = |rows: &[LibraryEntry]| save_to(&path, rows);
        edit_entry(&mut rows, key, Some("other.mid"), persist).unwrap();
        let read = || {
            toml::from_str::<LibraryFile>(&fs::read_to_string(&path).unwrap())
                .unwrap()
                .entries
        };
        assert_eq!(read()[0].display_name, "other.mid");
        for name in [None, Some("new name")] {
            assert!(
                edit_entry(&mut rows, key, name, |_| Err(std::io::Error::other("full"))).is_err()
            );
            assert_eq!(rows.len(), 2);
            assert_eq!(rows[0].display_name, "other.mid");
        }
        edit_entry(&mut rows, key, None, persist).unwrap();
        assert_eq!(read().len(), 1);
        assert_eq!(read()[0].path, "other.mid");
        edit_entry(&mut rows, "other.mid", None, persist).unwrap();
        assert!(read().is_empty());
        assert_eq!(fs::read(source).unwrap(), b"original");
    }

    #[test]
    fn large_library_reuses_the_filtered_order() {
        let items: Vec<_> = (0..10000)
            .rev()
            .map(|i| sample(&format!("Track {i:05}.mid"), i))
            .collect();
        let mut index = LibraryIndex::default();
        let sorted = index.rows(&items, "track", LibrarySort::Name);
        assert_eq!(sorted.len(), 10000);
        assert_eq!(sorted[0], 9999);
        for _ in 0..1000 {
            assert_eq!(index.rows(&items, "track", LibrarySort::Name)[9999], 0);
        }
    }
}
