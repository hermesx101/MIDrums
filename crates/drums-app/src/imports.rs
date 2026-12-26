//! Local file discovery, archive extraction and lesson creation. Runs off the UI thread.
use crate::{
    stems,
    track_library::{self, LibraryEntry},
};
use drums_core::MidiFile;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
    sync::mpsc::Sender,
};

pub const AUDIO_TYPES: &[&str] = &[
    "wav", "mp3", "flac", "ogg", "m4a", "aac", "opus", "webm", "wma",
];
pub const TYPES: &[&str] = &[
    "mid", "midi", "wav", "mp3", "flac", "ogg", "m4a", "aac", "opus", "webm", "wma", "zip",
];
const LIMIT: usize = 4096;

pub enum Event {
    Status(String),
    Entry(LibraryEntry),
    Error(String),
}

fn ext(path: &Path) -> String {
    path.extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_lowercase()
}

pub fn is_audio(path: &Path) -> bool {
    AUDIO_TYPES.contains(&ext(path).as_str())
}

pub fn find_ffmpeg() -> Option<PathBuf> {
    let probe = |name: &str| -> Option<PathBuf> {
        let mut cmd = std::process::Command::new(name);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x08000000);
        }
        cmd.arg("-version")
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .ok()
            .filter(|s| s.success())
            .map(|_| PathBuf::from(name))
    };
    if let Some(p) = probe("ffmpeg") {
        return Some(p);
    }
    #[cfg(windows)]
    {
        for var in ["LOCALAPPDATA", "ProgramFiles"] {
            if let Some(root) = std::env::var_os(var) {
                let pkgs = PathBuf::from(root).join("Microsoft/WinGet/Packages");
                if let Ok(entries) = fs::read_dir(pkgs) {
                    for e in entries.flatten() {
                        let name = e.file_name().to_string_lossy().to_lowercase();
                        if !name.contains("ffmpeg") {
                            continue;
                        }
                        if let Ok(sub) = fs::read_dir(e.path()) {
                            for s in sub.flatten() {
                                let bin = s.path().join("bin").join("ffmpeg.exe");
                                if bin.is_file() {
                                    return Some(bin);
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    None
}

pub fn decode_with_ffmpeg(path: &Path) -> Result<tempfile::NamedTempFile, String> {
    let ffmpeg = find_ffmpeg().ok_or_else(|| {
        format!(
            "Could not decode {}. Install FFmpeg or convert to MP3/FLAC/WAV.",
            path.file_name().unwrap_or_default().to_string_lossy()
        )
    })?;
    let file = tempfile::Builder::new()
        .suffix(".wav")
        .tempfile()
        .map_err(|e| e.to_string())?;
    let mut cmd = std::process::Command::new(ffmpeg);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    let out = cmd
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-y",
            "-protocol_whitelist",
            "file",
            "-i",
        ])
        .arg(path)
        .args(["-vn", "-ac", "2", "-ar", "44100", "-c:a", "pcm_s16le"])
        .arg(file.path())
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(err
            .lines()
            .last()
            .unwrap_or("FFmpeg could not decode this audio file.")
            .into());
    }
    Ok(file)
}

fn ffprobe_duration(path: &Path) -> Option<f64> {
    let ffmpeg = find_ffmpeg()?;
    let ffprobe = if ffmpeg.is_absolute() {
        let p = ffmpeg.with_file_name(if cfg!(windows) {
            "ffprobe.exe"
        } else {
            "ffprobe"
        });
        if p.is_file() {
            p
        } else {
            PathBuf::from("ffprobe")
        }
    } else {
        PathBuf::from("ffprobe")
    };
    let mut cmd = std::process::Command::new(ffprobe);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    let out = cmd
        .args([
            "-v",
            "error",
            "-protocol_whitelist",
            "file",
            "-show_entries",
            "format=duration",
            "-of",
            "default=noprint_wrappers=1:nokey=1",
        ])
        .arg("-i")
        .arg(path)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    String::from_utf8_lossy(&out.stdout)
        .trim()
        .parse::<f64>()
        .ok()
        .filter(|d| d.is_finite() && *d > 0.0)
}

pub(crate) fn data_dir() -> PathBuf {
    track_library::storage_path().with_file_name("imports")
}

// Archive names are metadata only. Never let a member choose a filesystem path.
#[derive(Clone, Debug)]
struct Item {
    path: PathBuf,
    name: PathBuf,
}

impl Item {
    fn title(&self) -> String {
        self.name
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned()
    }
    fn group(&self) -> (Option<PathBuf>, Option<PathBuf>) {
        (
            self.path.parent().map(Path::to_owned),
            self.name.parent().map(Path::to_owned),
        )
    }
    fn key(&self) -> String {
        self.name
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .to_lowercase()
    }
}

fn unpack(path: &Path, root: &Path, limit: usize) -> io::Result<Vec<Item>> {
    use sha2::{Digest, Sha256};
    let mut file = fs::File::open(path)?;
    let mut digest = Sha256::new();
    io::copy(&mut file, &mut digest)?;
    let dest = root.join(format!("{:x}", digest.finalize()));
    io::Seek::rewind(&mut file)?;
    let mut archive = zip::ZipArchive::new(file)?;
    if archive.len() > LIMIT {
        return Err(io::Error::other("Too many archive entries"));
    }
    fs::create_dir_all(&dest)?;
    let mut items = Vec::new();
    let mut budget = 1024 * 1024 * 1024u64;
    for i in 0..archive.len() {
        let mut member = archive.by_index(i)?;
        let Some(name) = member.enclosed_name() else {
            continue;
        };
        let suffix = ext(&name);
        if !member.is_file()
            || member.is_symlink()
            || (!TYPES.contains(&suffix.as_str()) || suffix == "zip")
            || name.components().any(|c| c.as_os_str() == "__MACOSX")
        {
            continue;
        }
        if items.len() >= limit || member.size() > budget || member.size() > 512 * 1024 * 1024 {
            return Err(io::Error::other("Archive exceeds import limits"));
        }
        budget -= member.size();
        let path = dest.join(format!("{i}.{suffix}"));
        if !path.is_file() {
            let mut tmp = tempfile::NamedTempFile::new_in(&dest)?;
            let size = member.size();
            if io::copy(&mut member.by_ref().take(size + 1), &mut tmp)? != size {
                return Err(io::Error::other("Invalid ZIP entry size"));
            }
            tmp.persist_noclobber(&path).map_err(|e| e.error)?;
        }
        items.push(Item { path, name });
    }
    Ok(items)
}

fn collect(paths: Vec<PathBuf>, tx: &Sender<Event>) -> Vec<Item> {
    let mut seen = BTreeSet::new();
    let mut todo = paths;
    let mut items = Vec::new();
    while let Some(path) = todo.pop() {
        if !seen.insert(path.clone()) || path.is_symlink() {
            continue;
        }
        if items.len() >= LIMIT || seen.len() > 50000 {
            let _ = tx.send(Event::Error(
                "Import limit reached. Choose a smaller folder.".into(),
            ));
            break;
        }
        if path.is_dir() {
            let _ = tx.send(Event::Status(format!("Scanning {}", path.display())));
            match fs::read_dir(&path) {
                Ok(entries) => todo.extend(entries.flatten().take(50000).map(|e| e.path())),
                Err(e) => {
                    let _ = tx.send(Event::Error(e.to_string()));
                }
            }
        } else if ext(&path) == "zip" {
            let _ = tx.send(Event::Status(format!("Opening {}", path.display())));
            match unpack(&path, &data_dir().join("packs"), LIMIT - items.len()) {
                Ok(files) => items.extend(files),
                Err(e) => {
                    let _ = tx.send(Event::Error(format!("{} · {e}", path.display())));
                }
            }
        } else if TYPES.contains(&ext(&path).as_str()) {
            items.push(Item {
                name: path.clone(),
                path,
            });
        }
    }
    items.sort_by(|a, b| a.path.cmp(&b.path));
    items.dedup_by(|a, b| a.path == b.path);
    items
}

// Prefer a sibling file. If the selection is ambiguous keep the audio separate.
fn pair(items: Vec<Item>) -> Vec<(Item, Option<PathBuf>)> {
    let mut groups = BTreeMap::<String, (Vec<Item>, Vec<Item>)>::new();
    for item in items {
        let (midi, audio) = groups.entry(item.key()).or_default();
        if is_audio(&item.name) {
            audio.push(item)
        } else {
            midi.push(item)
        }
    }
    let mut rows = Vec::new();
    for (midi, mut audio) in groups.into_values() {
        let unique = midi.len() == 1 && audio.len() == 1;
        let mut per_dir = BTreeMap::new();
        for f in &midi {
            *per_dir.entry(f.group()).or_insert(0) += 1;
        }
        for file in midi {
            let group = file.group();
            let mut matches = audio
                .iter()
                .enumerate()
                .filter(|(_, a)| unique || (per_dir[&group] == 1 && a.group() == group));
            let first = matches.next().map(|(i, _)| i);
            let selected = first.filter(|_| matches.next().is_none());
            rows.push((file, selected.map(|i| audio.remove(i).path)));
        }
        rows.extend(audio.into_iter().map(|a| (a, None)));
    }
    rows
}

pub fn audio_entry(path: PathBuf) -> Result<LibraryEntry, String> {
    if !is_audio(&path) {
        return Err("Choose a supported audio file.".into());
    }
    entry(
        &Item {
            name: path.clone(),
            path,
        },
        None,
    )
}

fn entry(item: &Item, backing: Option<PathBuf>) -> Result<LibraryEntry, String> {
    let mut row = LibraryEntry {
        path: item.path.to_string_lossy().into_owned(),
        display_name: item.title(),
        backing_path: backing,
        draft: false,
        bpm: None,
        time_signature: None,
        duration_seconds: None,
        note_count: 0,
        likely_drums: false,
        added_at: track_library::now_seconds(),
        last_practiced_at: None,
        last_accuracy: None,
    };
    if is_audio(&item.path) {
        use rodio::Source;
        let native = fs::File::open(&item.path)
            .ok()
            .and_then(|file| rodio::Decoder::new(io::BufReader::new(file)).ok())
            .and_then(|audio| audio.total_duration().map(|d| d.as_secs_f64()));
        row.duration_seconds = native.or_else(|| ffprobe_duration(&item.path));
        if row.duration_seconds.is_none() && find_ffmpeg().is_none() {
            return Err(
                "Could not read audio format. Install FFmpeg or use MP3/FLAC/WAV/OGG.".into(),
            );
        }
    } else {
        let file = MidiFile::from_path(&item.path).map_err(|e| e.to_string())?;
        row.bpm = file.tempo_events.first().map(|tempo| tempo.bpm());
        row.time_signature = file
            .time_signature_events
            .first()
            .map(|t| format!("{}/{}", t.numerator, t.denominator()));
        row.duration_seconds = file.duration_seconds;
        row.note_count = file.tracks.iter().map(|t| t.note_event_count).sum();
        row.likely_drums = file.tracks.iter().any(|t| t.likely_drum);
    }
    Ok(row)
}

pub fn scan(paths: Vec<PathBuf>, tx: Sender<Event>) {
    let rows = pair(collect(paths, &tx));
    if rows.is_empty() {
        let _ = tx.send(Event::Error(
            "No supported MIDI or audio files found.".into(),
        ));
    }
    let total = rows.len();
    for (i, (item, backing)) in rows.into_iter().enumerate() {
        if tx
            .send(Event::Status(format!(
                "{} / {total}   {}",
                i + 1,
                item.title()
            )))
            .is_err()
        {
            break;
        }
        let result = match entry(&item, backing) {
            Ok(row) => Event::Entry(row),
            Err(e) => Event::Error(format!("{} · {e}", item.title())),
        };
        if tx.send(result).is_err() {
            break;
        }
    }
}

/// Increment when a detector change should allow regenerating older drafts.
pub fn chart_suffix(quality: crate::practice_settings::Quality) -> String {
    format!(".v5.{}.mid", quality.label())
}

pub fn chart(
    audio: LibraryEntry,
    quality: crate::practice_settings::Quality,
    allow_removal: bool,
    tx: &Sender<Event>,
) -> Result<(), String> {
    let source = PathBuf::from(&audio.path);
    let mix = stems::mix_path(&source).ok_or("The recording is unavailable")?;
    let drums = stems::drums_path(&source).ok_or("The recording is unavailable")?;
    let folder = data_dir().join("charts");
    fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let mut name = mix
        .file_stem()
        .ok_or("Missing recording identifier")?
        .to_os_string();
    name.push(chart_suffix(quality));
    let path = folder.join(name);
    let report = |status: String| {
        let _ = tx.send(Event::Status(format!("{} · {status}", audio.display_name)));
    };
    if !path.is_file() {
        let needs_stems = quality == crate::practice_settings::Quality::Enhanced
            && (!mix.is_file() || !drums.is_file());
        if needs_stems {
            // A cached mix may disappear while the chart waits in the queue.
            if !allow_removal && !stems::has_pro_runtime() {
                return Err("Backing mix unavailable. Retry to confirm drum removal.".into());
            }
            stems::process(&source, &mix, None, report)?;
        }
        stems::process(&source, &path, Some(quality), report)?;
    }
    let mut row = entry(
        &Item {
            path,
            name: audio.display_name.clone().into(),
        },
        Some(source.clone()),
    )?;
    row.draft = true;
    let _ = tx.send(Event::Entry(row));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn zip_import_is_confined_repeatable_and_pairs_files() {
        use std::io::Write;
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("pack.zip");
        let mut zip = zip::ZipWriter::new(fs::File::create(&input).unwrap());
        for name in [
            "a/Beat.MID",
            "a/beat.WAV",
            "../bad.mid",
            "ignored.txt",
            "b/beat.mid",
            "b/beat.mp3",
        ] {
            zip.start_file(name, zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(b"fixture").unwrap();
        }
        zip.finish().unwrap();
        let dest = dir.path().join("packs");
        let rows = pair(unpack(&input, &dest, 10).unwrap());
        assert_eq!(rows.len(), 2);
        assert_eq!(ext(rows[0].1.as_ref().unwrap()), "wav");
        assert_eq!(ext(rows[1].1.as_ref().unwrap()), "mp3");
        assert!(rows[0].0.path.starts_with(&dest));
        assert_eq!(rows[0].0.path, unpack(&input, &dest, 10).unwrap()[0].path);
        assert!(unpack(&input, &dest, 1).is_err());
    }

    #[test]
    fn ambiguous_pairs_remain_separate() {
        for names in [["A.mid", "a.wav", "A.mp3"], ["A.mid", "a.midi", "a.wav"]] {
            let rows = pair(
                names
                    .iter()
                    .map(|name| Item {
                        path: name.into(),
                        name: name.into(),
                    })
                    .collect(),
            );
            assert_eq!(rows.len(), 3);
            assert!(rows.iter().all(|(_, b)| b.is_none()));
        }
    }

    #[test]
    fn folder_scan_deduplicates_and_reports_invalid_files() {
        let dir = tempfile::tempdir().unwrap();
        let nested = dir.path().join("nested");
        fs::create_dir(&nested).unwrap();
        let path = nested.join("broken.mid");
        fs::write(&path, b"not midi").unwrap();
        fs::write(nested.join("skip.txt"), b"ignore").unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        scan(vec![path, dir.path().into()], tx);
        assert_eq!(
            rx.into_iter()
                .filter(|e| matches!(e, Event::Error(_)))
                .count(),
            1
        );
    }

    #[test]
    #[ignore = "Requires an isolated profile and MIDRUMS_TEST_AUDIO with drum hits"]
    fn audio_chart_round_trip() {
        let source = PathBuf::from(std::env::var_os("MIDRUMS_TEST_AUDIO").unwrap());
        let audio = entry(
            &Item {
                path: source.clone(),
                name: source.clone(),
            },
            None,
        )
        .unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        chart(
            audio,
            crate::practice_settings::Quality::Enhanced,
            true,
            &tx,
        )
        .unwrap();
        drop(tx);
        let mut found = false;
        for event in rx {
            match event {
                Event::Error(e) => panic!("{e}"),
                Event::Status(text) => println!("{text}"),
                Event::Entry(row) => {
                    let file = MidiFile::from_path(&row.path).unwrap();
                    let track = file.suggested_drum_track().unwrap();
                    assert!(drums_core::DrumNotationScore::from_midi(&file, track).is_some());
                    assert!(row.draft && row.note_count > 0);
                    assert_eq!(row.backing_path.as_ref(), Some(&source));
                    let mix = stems::mix_path(&source).unwrap();
                    let mut decoder =
                        rodio::Decoder::new(io::BufReader::new(fs::File::open(mix).unwrap()))
                            .unwrap();

                    assert!(decoder.next().is_some());
                    found = true;
                }
            }
        }
        assert!(found);
    }
}

#[test]
#[ignore = "Downloads optional transcription tools and needs MIDRUMS_TEST_AUDIO"]
fn lightweight_chart() {
    let source = PathBuf::from(std::env::var_os("MIDRUMS_TEST_AUDIO").unwrap());
    let tmp = tempfile::tempdir().unwrap();
    for mode in [
        crate::practice_settings::Quality::Fast,
        crate::practice_settings::Quality::Balanced,
    ] {
        let target = tmp.path().join(format!("{}.mid", mode.label()));
        stems::process(&source, &target, Some(mode), |msg| println!("{msg}")).unwrap();
        assert!(MidiFile::from_path(target)
            .unwrap()
            .suggested_drum_track()
            .is_some());
    }
}
