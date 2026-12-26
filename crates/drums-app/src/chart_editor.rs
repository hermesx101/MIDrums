//! Save edits as new library entries. Only generated drafts reserve velocity 46.
mod imported;
use crate::{imports, track_library, DrumApp, LibraryEntry};
use drums_core::MidiFile;
use eframe::egui;
use midly::{Format, Header, MetaMessage, MidiMessage, Smf, Timing, TrackEvent, TrackEventKind};

/// Reserved by transcribe.py in generated charts only.
pub const OPTIONAL: u8 = 46;
const DRUMS: [(u8, &str); 9] = [
    (36, "Kick"),
    (38, "Snare"),
    (42, "Hi-hat"),
    (46, "Open hat"),
    (41, "Low tom"),
    (47, "Mid tom"),
    (50, "High tom"),
    (49, "Crash"),
    (51, "Ride"),
];

#[derive(Clone)]
struct Hit {
    seconds: f64,
    pitch: u8,
    velocity: u8,
}

pub struct Editor {
    original: LibraryEntry,
    imported: Option<imported::Imported>,
    hits: Vec<Hit>,
    bpm: f64,
    uncertain_only: bool,
    error: Option<String>,
}

impl Editor {
    pub fn open(row: &LibraryEntry) -> Result<Self, String> {
        let bytes = std::fs::read(&row.path).map_err(|e| e.to_string())?;
        let file = MidiFile::parse("source.mid", &bytes).map_err(|e| e.to_string())?;
        let imported = if row.draft {
            None
        } else {
            Some(imported::Imported::new(bytes, &file)?)
        };
        let hits = file
            .suggested_drum_track()
            .filter(|_| row.draft)
            .into_iter()
            .flat_map(|i| &file.tracks[i].notes)
            .map(|n| Hit {
                seconds: n.timestamp_seconds,
                pitch: n.midi_note,
                velocity: n.velocity,
            })
            .collect();
        Ok(Self {
            original: row.clone(),
            imported,
            hits,
            bpm: row.bpm.unwrap_or(120.),
            uncertain_only: false,
            error: None,
        })
    }

    fn save_copy(&self, app: &mut DrumApp) -> Result<(), String> {
        let folder = imports::data_dir().join("charts");
        std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
        let tmp = tempfile::Builder::new()
            .prefix("edit-")
            .suffix(".mid")
            .tempfile_in(folder)
            .map_err(|e| e.to_string())?;
        let data = if let Some(input) = &self.imported {
            input.encode()?
        } else {
            encode(
                &self.hits,
                self.bpm,
                self.original.duration_seconds.unwrap_or_default(),
            )?
        };
        let parsed = MidiFile::parse("edited.mid", &data).map_err(|e| e.to_string())?;
        std::fs::write(tmp.path(), data).map_err(|e| e.to_string())?;
        let mut row = self.original.clone();
        row.path = tmp.path().to_string_lossy().into_owned();
        row.display_name = format!(
            "{} (edited)",
            row.display_name.trim_end_matches(" (edited)")
        );
        row.added_at = track_library::now_seconds();
        row.last_accuracy = None;
        row.last_practiced_at = None;
        row.note_count = parsed.tracks.iter().map(|t| t.notes.len()).sum();
        row.likely_drums = parsed.tracks.iter().any(|t| t.likely_drum);
        row.duration_seconds = parsed.duration_seconds;
        row.bpm = parsed.tempo_events.first().map(|e| e.bpm());
        let (_, path) = tmp.keep().map_err(|e| e.to_string())?;
        app.track_library.push(row);
        app.library_index.invalidate();
        if let Err(e) = track_library::save(&app.track_library) {
            app.track_library.pop();
            let _ = std::fs::remove_file(path);
            return Err(e.to_string());
        }
        app.library_selected_path = Some(path.to_string_lossy().into_owned());
        app.imports.page = 0;
        app.status = "Saved edited chart as a new track.".into();
        Ok(())
    }

    fn controls(&mut self, ui: &mut egui::Ui) {
        if let Some(input) = &mut self.imported {
            return input.controls(ui);
        }
        let mut scroll = false;
        ui.horizontal(|ui| {
            ui.checkbox(&mut self.uncertain_only, "Uncertain only");
            ui.label("BPM");
            ui.add(
                egui::DragValue::new(&mut self.bpm)
                    .range(40.0..=300.)
                    .speed(0.1),
            )
            .on_hover_text("Move bar lines without changing hit times");
            if ui.button("+ Hit").clicked() {
                let seconds = self.hits.last().map_or(0., |h| h.seconds);
                self.hits.push(Hit {
                    seconds,
                    pitch: 36,
                    velocity: 90,
                });
                self.uncertain_only = false;
                scroll = true;
            }
        });
        ui.weak("Times in seconds. Unchecked hits appear in parentheses and can be skipped.");
        let visible: Vec<_> = self
            .hits
            .iter()
            .enumerate()
            .filter_map(|(i, h)| (!self.uncertain_only || h.velocity == OPTIONAL).then_some(i))
            .collect();
        let mut remove = None;
        let row_height = ui.spacing().interact_size.y;
        let area = egui::ScrollArea::vertical()
            .max_height(315.)
            .auto_shrink([false, false]);
        let area = if scroll {
            area.vertical_scroll_offset(
                visible.len() as f32 * (row_height + ui.spacing().item_spacing.y),
            )
        } else {
            area
        };
        area.show_rows(ui, row_height, visible.len(), |ui, range| {
            for &i in &visible[range] {
                let hit = &mut self.hits[i];
                ui.horizontal(|ui| {
                    ui.add(
                        egui::DragValue::new(&mut hit.seconds)
                            .speed(0.01)
                            .fixed_decimals(3)
                            .range(0.0..=self.original.duration_seconds.unwrap_or(86400.))
                            .suffix(" s"),
                    );
                    egui::ComboBox::from_id_salt(("instrument", i))
                        .width(100.)
                        .selected_text(
                            DRUMS
                                .iter()
                                .find(|(p, _)| *p == hit.pitch)
                                .map_or("Drum", |d| d.1),
                        )
                        .show_ui(ui, |ui| {
                            for (note, label) in DRUMS {
                                if ui.selectable_value(&mut hit.pitch, note, label).changed()
                                    && hit.velocity == OPTIONAL
                                {
                                    hit.velocity = 90;
                                }
                            }
                        });
                    let mut confirmed = hit.velocity != OPTIONAL;
                    if ui.checkbox(&mut confirmed, "Confirmed").changed() {
                        hit.velocity = if confirmed { 90 } else { OPTIONAL };
                    }
                    if ui.small_button("Remove").clicked() {
                        remove = Some(i);
                    }
                });
            }
        });
        if let Some(i) = remove {
            self.hits.remove(i);
        }
    }
}

pub fn show(app: &mut DrumApp, ctx: &egui::Context) {
    let Some(mut editor) = app.imports.editor.take() else {
        return;
    };
    let mut close = false;
    let mut open = true;
    egui::Window::new("Edit MIDI")
        .default_width(540.)
        .default_pos(ctx.screen_rect().center() - egui::vec2(270., 245.))
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .show(ctx, |ui| {
            ui.set_min_width(540.);
            editor.controls(ui);
            if let Some(error) = &editor.error {
                ui.colored_label(ui.visuals().error_fg_color, error);
            }
            ui.horizontal(|ui| {
                if ui.button("Save a copy").clicked() {
                    match editor.save_copy(app) {
                        Ok(()) => close = true,
                        Err(e) => editor.error = Some(e),
                    }
                }
                close |= ui.button("Cancel").clicked();
            });
        });
    if open && !close {
        app.imports.editor = Some(editor);
    }
}

fn encode(hits: &[Hit], bpm: f64, duration: f64) -> Result<Vec<u8>, String> {
    if hits.is_empty() {
        return Err("Keep at least one hit.".into());
    }
    let micros = (60_000_000. / bpm).round() as u32;
    let tick = |seconds: f64| (seconds * 480_000_000. / micros as f64).round() as u32;
    let mut smf = Smf::new(Header::new(
        Format::SingleTrack,
        Timing::Metrical(480.into()),
    ));
    let mut track = vec![];
    for meta in [
        MetaMessage::Tempo(micros.into()),
        MetaMessage::TimeSignature(4, 2, 24, 8),
    ] {
        track.push(TrackEvent {
            delta: 0.into(),
            kind: TrackEventKind::Meta(meta),
        });
    }
    let mut events = Vec::new();
    for h in hits {
        let key = h.pitch.into();
        let t = tick(h.seconds);
        events.push((
            t,
            MidiMessage::NoteOn {
                key,
                vel: h.velocity.into(),
            },
        ));
        events.push((t + 1, MidiMessage::NoteOff { key, vel: 0.into() }));
    }
    events.sort_by_key(|e| e.0);
    let mut last = 0;
    let mut group = std::collections::HashSet::new();
    for (t, message) in events {
        if t != last {
            group.clear();
        }
        if let MidiMessage::NoteOn { key, .. } = message {
            if !group.insert(key) {
                return Err("Two identical hits share the same time.".into());
            }
        }
        track.push(TrackEvent {
            delta: (t - last).into(),
            kind: TrackEventKind::Midi {
                channel: 9.into(),
                message,
            },
        });
        last = t;
    }
    track.push(TrackEvent {
        delta: tick(duration).saturating_sub(last).into(),
        kind: TrackEventKind::Meta(MetaMessage::EndOfTrack),
    });
    smf.tracks.push(track);
    let mut data = vec![];
    smf.write_std(&mut data).map_err(|e| e.to_string())?;
    Ok(data)
}

#[test]
fn edits_preserve_timing_chords_and_optional_hits() {
    let kick = Hit {
        seconds: 1.25,
        pitch: 36,
        velocity: OPTIONAL,
    };
    let ride = Hit {
        seconds: 1.25,
        pitch: 51,
        velocity: 90,
    };
    let bytes = encode(&[kick.clone(), ride], 97.3, 4.).unwrap();
    let parsed = MidiFile::parse("copy.mid", &bytes).unwrap();
    let notes = &parsed.tracks[0].notes;
    assert_eq!(notes.len(), 2);
    assert_eq!(notes[0].velocity, OPTIONAL);
    assert_eq!(notes[1].midi_note, 51);
    assert!((notes[1].timestamp_seconds - 1.25).abs() < 0.001);
    assert!(encode(&[kick.clone(), kick], 120., 4.).is_err());
    assert!(encode(&[], 120., 4.).is_err());
}
