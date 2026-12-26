//! Keep original event positions for simultaneous notes, controllers and tempo changes.
use super::*;
use drums_core::TempoMap;
use std::collections::{BTreeMap, HashMap, VecDeque};

struct Note {
    seconds: f64,
    key: u8,
    velocity: u8,
    ticks: u64,
    on: Option<usize>,
    off: Option<usize>,
}

struct Part {
    track: usize,
    channel: u8,
    label: String,
    notes: Vec<Note>,
}

pub(super) struct Imported {
    source: Vec<u8>,
    map: TempoMap,
    replaced: Vec<Vec<bool>>,
    parts: Vec<Part>,
    selected: usize,
}

impl Imported {
    pub(super) fn new(source: Vec<u8>, file: &MidiFile) -> Result<Self, String> {
        let smf = Smf::parse(&source).map_err(|e| e.to_string())?;
        let map = TempoMap::new(file.timing, &file.tempo_events);
        let mut parts = Vec::new();
        let mut replaced = Vec::new();
        for (track, events) in smf.tracks.iter().enumerate() {
            let mut channels = BTreeMap::<u8, Part>::new();
            let mut active = HashMap::<(u8, u8), VecDeque<(usize, u64)>>::new();
            let mut mask = vec![false; events.len()];
            let mut tick = 0u64;
            for (i, event) in events.iter().enumerate() {
                tick += event.delta.as_int() as u64;
                let TrackEventKind::Midi { channel, message } = event.kind else {
                    continue;
                };
                let ch = channel.as_int();
                match message {
                    MidiMessage::NoteOn { key, vel } if vel.as_int() > 0 => {
                        let part = channels.entry(ch).or_insert_with(|| Part {
                            track,
                            channel: ch,
                            label: format!(
                                "Track {} / Ch {}  {}",
                                track + 1,
                                ch + 1,
                                file.tracks[track].name.as_deref().unwrap_or("")
                            ),
                            notes: Vec::new(),
                        });
                        active
                            .entry((ch, key.as_int()))
                            .or_default()
                            .push_back((part.notes.len(), tick));
                        part.notes.push(Note {
                            seconds: map.seconds_at_tick(tick as f64),
                            key: key.as_int(),
                            velocity: vel.as_int(),
                            ticks: 0,
                            on: Some(i),
                            off: None,
                        });
                        mask[i] = true;
                    }
                    MidiMessage::NoteOn { key, .. } | MidiMessage::NoteOff { key, .. } => {
                        if let Some((index, start)) = active
                            .get_mut(&(ch, key.as_int()))
                            .and_then(VecDeque::pop_front)
                        {
                            let note = &mut channels.get_mut(&ch).unwrap().notes[index];
                            note.off = Some(i);
                            note.ticks = tick - start;
                            mask[i] = true;
                        }
                    }
                    _ => {}
                }
            }
            replaced.push(mask);
            parts.extend(channels.into_values());
        }
        if parts.is_empty() {
            return Err("No notes to edit.".into());
        }
        let selected = parts
            .iter()
            .position(|p| p.channel == 9)
            .or_else(|| {
                parts
                    .iter()
                    .position(|p| Some(p.track) == file.suggested_drum_track())
            })
            .unwrap_or(0);
        Ok(Self {
            source,
            map,
            replaced,
            parts,
            selected,
        })
    }

    pub(super) fn controls(&mut self, ui: &mut egui::Ui) {
        let mut added = false;
        ui.horizontal(|ui| {
            egui::ComboBox::from_id_salt("midi_parts")
                .width(310.)
                .truncate()
                .selected_text(&self.parts[self.selected].label)
                .show_ui(ui, |ui| {
                    for (i, part) in self.parts.iter().enumerate() {
                        ui.selectable_value(&mut self.selected, i, &part.label);
                    }
                });
            if ui.button("+ Note").clicked() {
                let notes = &mut self.parts[self.selected].notes;
                let seconds = notes.last().map_or(0., |n| n.seconds);
                notes.push(Note {
                    seconds,
                    key: 36,
                    velocity: 90,
                    ticks: 60,
                    on: None,
                    off: None,
                });
                added = true;
            }
        });
        ui.weak("Start time, MIDI key, drum shortcut, velocity and length in ticks");
        let notes = &mut self.parts[self.selected].notes;
        let mut remove = None;
        let height = ui.spacing().interact_size.y;
        let mut area = egui::ScrollArea::vertical()
            .id_salt(self.selected)
            .max_height(315.)
            .auto_shrink([false, false]);
        if added {
            area = area.vertical_scroll_offset(
                notes.len() as f32 * (height + ui.spacing().item_spacing.y),
            );
        }
        area.show_rows(ui, height, notes.len(), |ui, range| {
            for i in range {
                let n = &mut notes[i];
                ui.horizontal(|ui| {
                    ui.add(
                        egui::DragValue::new(&mut n.seconds)
                            .range(0.0..=f64::MAX)
                            .speed(0.005)
                            .fixed_decimals(3)
                            .suffix(" s"),
                    );
                    ui.add(egui::DragValue::new(&mut n.key).range(0..=127));
                    egui::ComboBox::from_id_salt(("key", i))
                        .width(92.)
                        .selected_text(DRUMS.iter().find(|d| d.0 == n.key).map_or("Other", |d| d.1))
                        .show_ui(ui, |ui| {
                            for (key, name) in DRUMS {
                                ui.selectable_value(&mut n.key, key, name);
                            }
                        });
                    ui.add(
                        egui::DragValue::new(&mut n.velocity)
                            .range(1..=127)
                            .prefix("v "),
                    );
                    ui.add(
                        egui::DragValue::new(&mut n.ticks)
                            .range(0..=u32::MAX)
                            .suffix(" ticks"),
                    );
                    if ui.small_button("Remove").clicked() {
                        remove = Some(i);
                    }
                });
            }
        });
        if let Some(i) = remove {
            notes.remove(i);
        }
    }

    pub(super) fn encode(&self) -> Result<Vec<u8>, String> {
        if self.parts.iter().all(|p| p.notes.is_empty()) {
            return Err("Keep at least one note.".into());
        }
        let mut smf = Smf::parse(&self.source).map_err(|e| e.to_string())?;
        for (track, events) in smf.tracks.iter_mut().enumerate() {
            let mut end = 0u64;
            let mut out = Vec::new();
            for (i, e) in events.iter().enumerate() {
                end += e.delta.as_int() as u64;
                if !self.replaced[track][i]
                    && !matches!(e.kind, TrackEventKind::Meta(MetaMessage::EndOfTrack))
                {
                    out.push((end, i, e.kind));
                }
            }
            for part in self.parts.iter().filter(|p| p.track == track) {
                let midi = |message| TrackEventKind::Midi {
                    channel: part.channel.into(),
                    message,
                };
                for n in &part.notes {
                    let start = self.map.tick_at_seconds(n.seconds).round() as u64;
                    let key = n.key.into();
                    out.push((
                        start,
                        n.on.unwrap_or(usize::MAX),
                        midi(MidiMessage::NoteOn {
                            key,
                            vel: n.velocity.into(),
                        }),
                    ));
                    let release = match n.off.map(|i| events[i].kind) {
                        Some(TrackEventKind::Midi {
                            message: MidiMessage::NoteOff { vel, .. },
                            ..
                        }) => MidiMessage::NoteOff { key, vel },
                        Some(_) => MidiMessage::NoteOn { key, vel: 0.into() },
                        None if n.on.is_some() && n.ticks == 0 => continue,
                        None => MidiMessage::NoteOff { key, vel: 0.into() },
                    };
                    out.push((
                        start.checked_add(n.ticks).ok_or("Note too long")?,
                        n.off.unwrap_or(usize::MAX),
                        midi(release),
                    ));
                }
            }
            out.sort_by_key(|&(time, index, _)| (time, index));
            end = end.max(out.last().map_or(0, |e| e.0));
            out.push((
                end,
                usize::MAX,
                TrackEventKind::Meta(MetaMessage::EndOfTrack),
            ));
            events.clear();
            let mut previous = 0;
            for (time, _, kind) in out {
                let gap = time - previous;
                if gap > 0x0fff_ffff {
                    return Err("Gap between events exceeds the MIDI limit.".into());
                }
                events.push(TrackEvent {
                    delta: (gap as u32).into(),
                    kind,
                });
                previous = time;
            }
        }
        let mut bytes = Vec::new();
        smf.write_std(&mut bytes).map_err(|e| e.to_string())?;
        Ok(bytes)
    }
}

#[test]
fn edit_one_part_preserves_tempo_pedal_and_other_channels() {
    // Two tempo events, CC4, two simultaneous notes, both forms of note release.
    let mut bytes = b"MThd\0\0\0\x06\0\x01\0\x02\0\x60".to_vec();
    for data in [
        &[
            0, 255, 81, 3, 7, 161, 32, 96, 255, 81, 3, 15, 66, 64, 0, 255, 47, 0,
        ][..],
        &[
            0, 185, 4, 64, 96, 144, 60, 46, 0, 153, 36, 46, 24, 137, 36, 55, 0, 144, 60, 0, 0, 255,
            47, 0,
        ],
    ] {
        bytes.extend(b"MTrk");
        bytes.extend((data.len() as u32).to_be_bytes());
        bytes.extend(data);
    }
    let file = MidiFile::parse("test.mid", &bytes).unwrap();
    let mut input = Imported::new(bytes.clone(), &file).unwrap();
    let original = Smf::parse(&bytes).unwrap();
    let copy = input.encode().unwrap();
    assert_eq!(Smf::parse(&copy).unwrap().tracks, original.tracks);
    let part = &mut input.parts[input.selected];
    assert_eq!(part.channel, 9);
    part.notes[0].key = 38;
    part.notes[0].seconds = 0.75;
    let edited = input.encode().unwrap();
    let output = Smf::parse(&edited).unwrap();
    assert_eq!(output.tracks[0], original.tracks[0]);
    let track = &output.tracks[1];
    assert_eq!(track[..2], original.tracks[1][..2]);
    assert_eq!(track[3], original.tracks[1][4]);
    assert_eq!(track[2].delta.as_int(), 24);
    assert_eq!(track[3].delta.as_int(), 0);
    assert_eq!(track[4].delta.as_int(), 24);
    assert!(
        matches!(track[4].kind,TrackEventKind::Midi{message:MidiMessage::NoteOff{key,vel},..} if key==38 && vel==55)
    );
    input.parts[input.selected].notes.clear();
    input.parts[0].notes.push(Note {
        seconds: 1.,
        key: 44,
        velocity: 98,
        ticks: 8,
        on: None,
        off: None,
    });
    let copy = input.encode().unwrap();
    let result = MidiFile::parse("copy.mid", &copy).unwrap();
    let notes = &result.tracks[1].notes;
    assert_eq!(notes.len(), 2);
    assert_eq!(notes[0].velocity, 46);
    assert_eq!(notes[1].midi_note, 44);
    assert_eq!(notes[1].tick, 144);
}
