//! Reusable MIDI-to-drum-notation intermediate representation.

use crate::{DrumComponent, ExpectedNote, MidiFile, MidiTiming, MusicalPositionMap};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RhythmicValue {
    Whole,
    DottedHalf,
    Half,
    DottedQuarter,
    Quarter,
    DottedEighth,
    Eighth,
    Sixteenth,
    ThirtySecond,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NotationDrumNote {
    pub component: DrumComponent,
    pub velocity: u8,
}

#[derive(Clone, Debug, PartialEq)]
pub struct NotationSlot {
    pub tick: u64,
    pub offset_ticks: u64,
    pub value: RhythmicValue,
    pub notes: Vec<NotationDrumNote>,
}
impl NotationSlot {
    pub fn is_rest(&self) -> bool {
        self.notes.is_empty()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct NotationMeasure {
    pub number: u64,
    pub start_tick: u64,
    pub end_tick: u64,
    pub numerator: u8,
    pub denominator: u32,
    pub slots: Vec<NotationSlot>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct NotationTempo {
    pub tick: u64,
    pub bpm: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DrumNotationScore {
    pub title: String,
    pub ticks_per_quarter: u16,
    pub grid_ticks: u64,
    pub measures: Vec<NotationMeasure>,
    pub tempos: Vec<NotationTempo>,
    /// Ranges of interchangeable written bars. The transport always uses the full score.
    pub runs: Vec<std::ops::Range<usize>>,
}

impl DrumNotationScore {
    pub fn from_midi(file: &MidiFile, track_index: usize) -> Option<Self> {
        Self::from_track(file, track_index, false)
    }
    pub fn from_track(file: &MidiFile, track_index: usize, draft: bool) -> Option<Self> {
        let MidiTiming::TicksPerQuarter(_) = file.timing else {
            return None;
        };
        let track = file.tracks.get(track_index)?;
        let expected = track
            .notes
            .iter()
            .filter_map(|note| {
                notation_component(note.midi_note).map(|component| ExpectedNote {
                    tick: note.tick,
                    timestamp_seconds: note.timestamp_seconds,
                    midi_note: note.midi_note,
                    velocity: note.velocity,
                    channel: note.channel,
                    track: note.track,
                    drum_component: Some(component),
                    target_component: Some(component),
                })
            })
            .collect::<Vec<_>>();
        Self::build(file, &expected, draft)
    }
    /// Builds notation from the same normalized events consumed by Practice.
    /// Hardware MIDI mapping and source parsing remain outside the notation layer.
    pub fn from_expected_notes(file: &MidiFile, expected: &[ExpectedNote]) -> Option<Self> {
        Self::build(file, expected, false)
    }

    pub fn build(file: &MidiFile, expected: &[ExpectedNote], draft: bool) -> Option<Self> {
        let MidiTiming::TicksPerQuarter(tpq) = file.timing else {
            return None;
        };
        let mut notes = expected
            .iter()
            .filter_map(|note| {
                note.drum_component.map(|component| {
                    (
                        note.tick,
                        NotationDrumNote {
                            component,
                            velocity: if draft && note.velocity == 46 {
                                0
                            } else {
                                note.velocity
                            },
                        },
                    )
                })
            })
            .collect::<Vec<_>>();
        notes.sort_by_key(|(tick, _)| *tick);
        // An audio file can start before its first downbeat. Only offset the
        // written grid when the rest of a generated part supports that pickup.
        let quarter = u64::from(tpq);
        let origin = if draft && notes.len() >= 12 && file.time_signature_events.len() <= 1 {
            pickup_ticks(&notes, quarter)
        } else {
            0
        };
        let ticks = notes
            .iter()
            .map(|(tick, _)| tick - origin)
            .collect::<Vec<_>>();
        let grid_ticks = if draft && origin > 0 {
            // A handful of late strikes should not force thirty-second rests throughout a draft.
            let eighth = (quarter / 2).max(1);
            let aligned = ticks
                .iter()
                .filter(|&&t| t.abs_diff(quantize(t, eighth)) <= quarter / 10)
                .count();
            let fast = ticks.windows(2).any(|w| {
                let gap = w[1] - w[0];
                gap > quarter / 12 && gap < quarter * 3 / 8
            });
            if !fast && aligned * 100 >= ticks.len() * 97 {
                eighth
            } else {
                choose_grid(quarter, &ticks).max((quarter / 4).max(1))
            }
        } else {
            choose_grid(quarter, &ticks)
        };
        let duration = file.duration_ticks.saturating_sub(origin);
        let position_map = MusicalPositionMap::new(file.timing, &file.time_signature_events);
        let final_measure = position_map
            .position_at_tick(duration.saturating_sub(1))
            .measure
            .max(1);
        let mut measures = Vec::new();
        // Quantization preserves tick order, so each note is visited once across all bars.
        let mut notes = notes.into_iter().peekable();
        for number in 1..=final_measure {
            let start = position_map.tick_at_measure(number, duration);
            let mut end = position_map.tick_at_measure(number + 1, duration);
            if end <= start {
                end = duration.max(start + grid_ticks);
            }
            let (numerator, denominator) = position_map.time_signature_at_tick(start);
            let start = start + origin;
            let end = end + origin;
            let mut slots = Vec::new();
            let mut tick = start;
            while tick < end {
                let next = (tick + grid_ticks).min(end);
                let mut chord = Vec::new();
                // Round locally so a meter change cannot drop off-grid notes.
                // Keep the final attack even if its rounded time is past EOF.
                while let Some((_, note)) = notes.next_if(|(onset, _)| {
                    *onset < end
                        && (quantize(onset.saturating_sub(start), grid_ticks) <= tick - start
                            || (next == end && number == final_measure))
                }) {
                    chord.push(note);
                }
                chord.sort_by_key(|note| (note.component, note.velocity == 0));
                chord.dedup_by_key(|note| note.component);
                slots.push(NotationSlot {
                    tick,
                    offset_ticks: tick - start,
                    value: value_for_ticks(next - tick, tpq as u64),
                    notes: chord,
                });
                tick = next;
            }
            let slots = compress_rests(slots, tpq as u64, end);
            measures.push(NotationMeasure {
                number,
                start_tick: start,
                end_tick: end,
                numerator,
                denominator,
                slots,
            });
        }
        let mut score = Self {
            runs: Vec::new(),
            title: file.filename.clone(),
            ticks_per_quarter: tpq,
            grid_ticks,
            measures,
            tempos: file
                .tempo_events
                .iter()
                .map(|t| NotationTempo {
                    tick: t.tick,
                    bpm: t.bpm(),
                })
                .collect(),
        };
        score.runs = score.written_runs();
        Some(score)
    }

    fn written_runs(&self) -> Vec<std::ops::Range<usize>> {
        let mut runs: Vec<std::ops::Range<usize>> = Vec::new();
        for (i, m) in self.measures.iter().enumerate() {
            if let Some(run) = runs.last_mut() {
                let prev = &self.measures[i - 1];
                let start = self.tempos.partition_point(|t| t.tick <= prev.start_tick);
                let changes = self.tempos.get(start).is_some_and(|t| t.tick < m.end_tick);
                if !changes && same_bar(prev, m) {
                    run.end += 1;
                    continue;
                }
            }
            runs.push(i..i + 1);
        }
        runs
    }

    pub fn initial_bpm(&self) -> f64 {
        self.tempos.first().map(|t| t.bpm).unwrap_or(120.0)
    }
}

/// Find a consistent eighth-note phase even when the drums start after a long intro.
fn pickup_ticks(notes: &[(u64, NotationDrumNote)], quarter: u64) -> u64 {
    let eighth = (quarter / 2).max(1);
    let first = notes[0].0;
    if first < quarter
        && notes[0].1.component == DrumComponent::Kick
        && notes
            .iter()
            .filter(|(t, _)| (t - first).abs_diff(quantize(t - first, eighth)) <= quarter / 16)
            .count()
            * 5
            >= notes.len() * 4
    {
        return first;
    }
    let unit = std::f64::consts::TAU / eighth as f64;
    let (mut sin, mut cos) = (0., 0.);
    for (tick, _) in notes {
        let angle = (tick % eighth) as f64 * unit;
        sin += angle.sin();
        cos += angle.cos();
    }
    if sin.hypot(cos) < 0.80 * notes.len() as f64 {
        return 0;
    }
    let phase = (sin.atan2(cos).rem_euclid(std::f64::consts::TAU) / unit).round() as u64;
    if phase > first || phase.min(eighth.saturating_sub(phase)) < quarter / 24 {
        0
    } else {
        phase
    }
}

fn same_bar(a: &NotationMeasure, b: &NotationMeasure) -> bool {
    (a.numerator, a.denominator, a.end_tick - a.start_tick)
        == (b.numerator, b.denominator, b.end_tick - b.start_tick)
        && a.slots.len() == b.slots.len()
        && a.slots.iter().zip(&b.slots).all(|(x, y)| {
            x.offset_ticks == y.offset_ticks
                && x.value == y.value
                && x.notes.len() == y.notes.len()
                && x.notes.iter().zip(&y.notes).all(|(left, right)| {
                    left.component == right.component
                        && (left.velocity == 0) == (right.velocity == 0)
                })
        })
}

fn notation_component(note: u8) -> Option<DrumComponent> {
    match note {
        35 | 36 => Some(DrumComponent::Kick),
        37 | 38 | 40 => Some(DrumComponent::Snare),
        41 | 43 => Some(DrumComponent::LowTom),
        45 | 47 => Some(DrumComponent::MidTom),
        48 | 50 => Some(DrumComponent::HiTom),
        42 => Some(DrumComponent::HiHat),
        44 => Some(DrumComponent::HiHatPedal),
        46 => Some(DrumComponent::HiHatOpen),
        49 | 52 | 55 => Some(DrumComponent::Crash),
        57 => Some(DrumComponent::Crash2),
        51 | 56 | 59 => Some(DrumComponent::Ride),
        53 => Some(DrumComponent::RideBell),
        _ => None,
    }
}
fn quantize(tick: u64, grid: u64) -> u64 {
    ((tick as f64 / grid as f64).round() as u64) * grid
}
fn choose_grid(tpq: u64, ticks: &[u64]) -> u64 {
    for division in [1, 2, 4, 8] {
        let grid = (tpq / division).max(1);
        let tolerance = (grid / 8).max((tpq / 48).max(1));
        if ticks
            .iter()
            .all(|tick| tick.abs_diff(quantize(*tick, grid)) <= tolerance)
        {
            return grid;
        }
    }
    (tpq / 8).max(1)
}
fn value_for_ticks(ticks: u64, tpq: u64) -> RhythmicValue {
    let ratio = ticks as f64 / tpq as f64;
    let values = [
        (4.0, RhythmicValue::Whole),
        (3.0, RhythmicValue::DottedHalf),
        (2.0, RhythmicValue::Half),
        (1.5, RhythmicValue::DottedQuarter),
        (1.0, RhythmicValue::Quarter),
        (0.75, RhythmicValue::DottedEighth),
        (0.5, RhythmicValue::Eighth),
        (0.25, RhythmicValue::Sixteenth),
        (0.125, RhythmicValue::ThirtySecond),
    ];
    values
        .into_iter()
        .min_by(|a, b| (a.0 - ratio).abs().total_cmp(&(b.0 - ratio).abs()))
        .unwrap()
        .1
}
fn compress_rests(slots: Vec<NotationSlot>, tpq: u64, measure_end: u64) -> Vec<NotationSlot> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < slots.len() {
        if !slots[i].is_rest() {
            // Sustain a percussion chord to the next division of this beat.
            // This avoids printing a string of tiny rests after every attack.
            let start = i;
            let offset = slots[i].offset_ticks;
            let beat_end = slots[i].tick + tpq - offset % tpq;
            i += 1;
            while i < slots.len() && slots[i].is_rest() && slots[i].tick < beat_end {
                i += 1;
            }
            // A beat can span eight grid cells. Leave any unrepresentable
            // remainder as a rest instead of rounding the written duration.
            while i > start + 1 {
                let gap = slots.get(i).map_or(measure_end, |s| s.tick) - slots[start].tick;
                if matches!(gap * 8 / tpq, 1 | 2 | 4 | 6 | 8) {
                    break;
                }
                i -= 1;
            }
            let mut slot = slots[start].clone();
            let end = slots.get(i).map_or(measure_end, |s| s.tick);
            slot.value = value_for_ticks(end - slot.tick, tpq);
            out.push(slot);
            continue;
        }
        let start = i;
        while i < slots.len() && slots[i].is_rest() {
            i += 1;
        }
        let run_start = slots[start].tick;
        let run_end = if i < slots.len() {
            slots[i].tick
        } else {
            measure_end
        };
        let mut tick = run_start;
        while tick < run_end {
            let remaining = run_end - tick;
            let choices = [
                tpq * 4,
                tpq * 3,
                tpq * 2,
                tpq * 3 / 2,
                tpq,
                tpq * 3 / 4,
                tpq / 2,
                tpq / 4,
                (tpq / 8).max(1),
            ];
            let duration = choices
                .into_iter()
                .find(|v| *v > 0 && *v <= remaining)
                .unwrap_or(remaining);
            out.push(NotationSlot {
                tick,
                offset_ticks: slots[start].offset_ticks + (tick - run_start),
                value: value_for_ticks(duration, tpq),
                notes: Vec::new(),
            });
            tick += duration;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::midi::{MidiTrack, ParsedNote, SmfFormat, TempoEvent, TimeSignatureEvent};
    fn file(notes: &[(u64, u8)]) -> MidiFile {
        MidiFile {
            filename: "lesson.mid".into(),
            format: SmfFormat::Format1,
            timing: MidiTiming::TicksPerQuarter(480),
            tracks: vec![MidiTrack {
                index: 0,
                name: Some("Drums".into()),
                event_count: notes.len(),
                note_event_count: notes.len(),
                channels: vec![9],
                likely_drum: true,
                drum_score: 8,
                notes: notes
                    .iter()
                    .map(|(tick, note)| ParsedNote {
                        tick: *tick,
                        timestamp_seconds: 0.0,
                        midi_note: *note,
                        velocity: 90,
                        channel: 9,
                        track: 0,
                    })
                    .collect(),
            }],
            tempo_events: vec![TempoEvent {
                tick: 0,
                micros_per_quarter: 1_000_000,
            }],
            time_signature_events: vec![TimeSignatureEvent {
                tick: 0,
                numerator: 4,
                denominator_exponent: 2,
                clocks_per_click: 24,
                thirty_seconds_per_quarter: 8,
            }],
            duration_ticks: 1920,
            duration_seconds: Some(4.0),
        }
    }
    #[test]
    fn standalone_sheet_preserves_distinct_cymbals_in_a_chord() {
        let midi = file(&[(0, 49), (0, 57), (0, 51), (0, 53)]);
        let score = DrumNotationScore::from_midi(&midi, 0).unwrap();
        let chord = &score.measures[0].slots[0].notes;
        assert_eq!(chord.len(), 4);
        assert!(chord.iter().any(|n| n.component == DrumComponent::Crash2));
        assert!(chord.iter().any(|n| n.component == DrumComponent::RideBell));
    }

    #[test]
    fn simultaneous_drums_form_one_chord() {
        let s = DrumNotationScore::from_midi(&file(&[(0, 36), (0, 42), (480, 38)]), 0).unwrap();
        assert_eq!(s.measures[0].slots[0].notes.len(), 2);
        assert_eq!(
            s.measures[0].slots[1].notes[0].component,
            DrumComponent::Snare
        );
    }
    #[test]
    fn open_hat_pedal_crash_and_toms_are_distinct() {
        let s =
            DrumNotationScore::from_midi(&file(&[(0, 46), (480, 44), (960, 49), (1440, 45)]), 0)
                .unwrap();
        let c = s.measures[0]
            .slots
            .iter()
            .flat_map(|x| x.notes.iter().map(|n| n.component))
            .collect::<Vec<_>>();
        assert_eq!(
            c,
            [
                DrumComponent::HiHatOpen,
                DrumComponent::HiHatPedal,
                DrumComponent::Crash,
                DrumComponent::MidTom
            ]
        );
    }
    #[test]
    fn humanized_eighths_quantize_without_changing_source() {
        let f = file(&[(3, 42), (237, 42), (482, 42)]);
        let before = f.tracks[0].notes.clone();
        let s = DrumNotationScore::from_midi(&f, 0).unwrap();
        assert_eq!(s.grid_ticks, 240);
        assert_eq!(f.tracks[0].notes, before);
    }
    #[test]
    fn empty_and_unrecognized_tracks_are_safe() {
        let s = DrumNotationScore::from_midi(&file(&[(0, 1)]), 0).unwrap();
        assert!(s
            .measures
            .iter()
            .all(|m| m.slots.iter().all(NotationSlot::is_rest)));
    }
    #[test]
    fn tempo_and_signature_are_preserved() {
        let s = DrumNotationScore::from_midi(&file(&[(0, 36)]), 0).unwrap();
        assert_eq!(s.initial_bpm(), 60.0);
        assert_eq!((s.measures[0].numerator, s.measures[0].denominator), (4, 4));
    }
    #[test]
    fn sixteenth_note_patterns_choose_a_sixteenth_grid() {
        let s = DrumNotationScore::from_midi(&file(&[(0, 42), (120, 42), (240, 42), (360, 42)]), 0)
            .unwrap();
        assert_eq!(s.grid_ticks, 120);
    }
    #[test]
    fn non_four_four_measures_are_respected() {
        let mut f = file(&[(0, 36), (480, 38), (960, 42)]);
        f.time_signature_events[0].numerator = 3;
        f.duration_ticks = 1440;
        let s = DrumNotationScore::from_midi(&f, 0).unwrap();
        assert_eq!(s.measures.len(), 1);
        assert_eq!((s.measures[0].numerator, s.measures[0].denominator), (3, 4));
    }
    #[test]
    fn practice_notation_uses_normalized_component_not_raw_note_number() {
        let f = file(&[(0, 42)]);
        let mut expected = f.expected_notes_for_track(0, None);
        expected[0].drum_component = Some(DrumComponent::Kick);
        let score = DrumNotationScore::from_expected_notes(&f, &expected).unwrap();
        assert_eq!(
            score.measures[0].slots[0].notes[0].component,
            DrumComponent::Kick
        );
    }

    #[test]
    fn repeat_ranges_preserve_playback_and_stop_at_changes() {
        let mut f = file(&[(0, 36), (1920, 36), (3840, 36), (5760, 38)]);
        f.duration_ticks = 7680;
        let score = DrumNotationScore::from_midi(&f, 0).unwrap();
        assert_eq!(score.runs, [0..3, 3..4]);
        assert_eq!(score.measures.len(), 4);
        let mut change = f.tempo_events[0].clone();
        change.tick = 3840;
        f.tempo_events.push(change);
        assert_eq!(
            DrumNotationScore::from_midi(&f, 0).unwrap().runs,
            [0..2, 2..3, 3..4]
        );
    }

    #[test]
    fn generated_pickup_and_optional_velocity_are_display_only() {
        let mut f = file(&(0..12).map(|n| (155 + n * 480, 36)).collect::<Vec<_>>());
        f.duration_ticks = 5915;
        f.tracks[0].notes[0].velocity = 46;
        let score = DrumNotationScore::from_track(&f, 0, true).unwrap();
        assert_eq!(score.measures[0].start_tick, 155);
        assert_eq!(score.measures[0].slots[0].notes[0].velocity, 0);
        assert_eq!(score.runs, [0..1, 1..3]);
        let original = DrumNotationScore::from_midi(&f, 0).unwrap();
        assert_eq!(original.measures[0].start_tick, 0);
        assert_eq!(
            original.measures[0]
                .slots
                .iter()
                .find(|s| !s.is_rest())
                .unwrap()
                .notes[0]
                .velocity,
            46
        );
    }

    #[test]
    fn sparse_eighths_have_readable_quarters_and_keep_the_final_attack() {
        let f = file(&[(0, 36), (480, 38), (720, 36), (1919, 49)]);
        let score = DrumNotationScore::from_midi(&f, 0).unwrap();
        let slots = &score.measures[0].slots;
        assert_eq!(slots[0].value, RhythmicValue::Quarter);
        assert_eq!(slots[1].value, RhythmicValue::Eighth);
        assert_eq!(
            slots.last().unwrap().notes[0].component,
            DrumComponent::Crash
        );
    }
}
