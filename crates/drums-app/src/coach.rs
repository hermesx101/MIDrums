//! Volatile practice controls live separately from the saved daily plan.
use crate::{DrumApp, PracticeLoopMode, View};
use drums_core::{
    coach::Review, DrumComponent, MidiFile, MusicalTransport, PracticeResult, PracticeResultKind,
    TimingJudgment,
};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, sync::mpsc, time::Duration};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Plan {
    pub steps: Vec<Step>,
    pub limbs: BTreeMap<DrumComponent, Limb>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Step {
    pub path: String,
    pub minutes: u16,
    pub bpm: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Limb {
    LeftHand,
    RightHand,
    LeftFoot,
    RightFoot,
}

impl Limb {
    pub fn label(self) -> &'static str {
        match self {
            Self::LeftHand => "Left hand",
            Self::RightHand => "Right hand",
            Self::LeftFoot => "Left foot",
            Self::RightFoot => "Right foot",
        }
    }
}

pub struct Run {
    pub index: usize,
    pub remaining: Duration,
}

#[derive(Default)]
pub struct Coach {
    pub plan: Plan,
    pub run: Option<Run>,
    pub routine_open: bool,
    pub routine_error: String,
    pub search: String,
    pub ramp: Ramp,
    pub panel: Option<Panel>,
}

pub struct Panel {
    pub path: String,
    pub saved: bool,
    pub data: Review,
    pub selected: Option<u64>,
    pub suggestion: Option<u64>,
    pub reveal_selection: bool,
    pub error: String,
    pub loading: Option<mpsc::Receiver<Result<Review, String>>>,
}

impl Coach {
    pub fn new(plan: Plan) -> Self {
        Self {
            plan,
            ..Default::default()
        }
    }
    pub fn reset_track(&mut self) {
        self.run = None;
        self.ramp = Ramp::default();
        self.panel = None;
    }
}

pub struct Ramp {
    pub enabled: bool,
    pub step: u8,
    pub streak: u8,
}

impl Default for Ramp {
    fn default() -> Self {
        Self {
            enabled: false,
            step: 3,
            streak: 0,
        }
    }
}

impl Ramp {
    pub fn reset(&mut self) {
        self.streak = 0;
    }

    pub fn after_pass(
        &mut self,
        pass: &[PracticeResult],
        start: u64,
        end: u64,
        t: &mut MusicalTransport,
        wraps: u64,
    ) {
        if !self.enabled {
            return;
        }
        let mut total = 0;
        let mut good = 0;
        for hit in pass {
            if let Some(note) = &hit.expected {
                if note.drum_component.is_none() || !(start..end).contains(&note.tick) {
                    continue;
                }
                total += 1;
                if hit.kind == PracticeResultKind::CorrectHit
                    && hit.timing_judgment == Some(TimingJudgment::Good)
                {
                    good += 1;
                }
            } else if hit.actual.as_ref().is_some_and(|a| {
                a.drum_component.is_some() && (start..end).contains(&a.transport_tick)
            }) {
                total += 1;
            }
        }
        if let Some(bpm) = self.next_bpm(
            good,
            total,
            wraps,
            t.practice_starting_bpm(),
            t.original_starting_bpm(),
        ) {
            t.set_practice_bpm(bpm);
        }
    }

    fn next_bpm(
        &mut self,
        good: usize,
        total: usize,
        wraps: u64,
        current: f64,
        original: f64,
    ) -> Option<f64> {
        let goal = original.min(300.);
        if wraps != 1 || current >= goal || total == 0 || good * 10 < total * 9 {
            self.reset();
            return None;
        }
        self.streak += 1;
        if self.streak < 2 {
            return None;
        }
        self.reset();
        Some((current + self.step as f64).min(goal))
    }
}

impl DrumApp {
    pub fn pause_for_review(&mut self) {
        if let Some(t) = &mut self.transport {
            t.pause();
        }
        self.backing_audio.pause();
    }

    pub fn review_live(&mut self) {
        self.pause_for_review();
        let (Some(path), Some(t), Some(s)) = (
            &self.current_library_path,
            &self.transport,
            &self.practice_session,
        ) else {
            return;
        };
        let data = Review::live(t, s.results());
        self.coach.panel = Some(Panel {
            path: path.clone(),
            saved: false,
            selected: data.suggestion(),
            suggestion: data.suggestion(),
            reveal_selection: true,
            data,
            error: String::new(),
            loading: None,
        });
    }

    pub fn review_saved(&mut self, path: String, id: String, ctx: eframe::egui::Context) {
        self.pause_for_review();
        let store = self.session_store.clone();
        let (tx, rx) = mpsc::channel();
        self.coach.panel = Some(Panel {
            path: path.clone(),
            saved: true,
            selected: None,
            suggestion: None,
            reveal_selection: true,
            data: Review::default(),
            error: String::new(),
            loading: Some(rx),
        });
        // Load on demand so browsing reports never retains a copy of every hit.
        std::thread::spawn(move || {
            let load = || -> Result<Review, String> {
                let saved = store
                    .load_all()
                    .map_err(|e| e.to_string())?
                    .into_iter()
                    .find(|s| s.track_id == path && s.id == id)
                    .ok_or("Session no longer available.")?;
                let file = MidiFile::from_path(&path).map_err(|e| e.to_string())?;
                let mut t = MusicalTransport::from_midi_file(&file);
                t.set_practice_bpm(saved.practice_bpm);
                let mut review = Review::default();
                for h in saved.hits {
                    if let (Some(drum), Some(seconds)) = (h.expected_drum, h.expected_time_seconds)
                    {
                        let tick = h
                            .target_tick
                            .unwrap_or_else(|| t.effective_tick_at_seconds(seconds));
                        review.record(
                            &t,
                            tick,
                            drum,
                            h.result_kind,
                            h.timing_judgment,
                            h.timing_offset_ms,
                        );
                    }
                }
                Ok(review)
            };
            if tx.send(load()).is_ok() {
                ctx.request_repaint();
            }
        });
    }

    pub fn focus_bar(&mut self, path: &str, bar: u64, saved: bool) -> Result<(), String> {
        if self.current_library_path.as_deref() != Some(path) || saved {
            self.open_library_entry(path)?;
        }
        let t = self.transport.as_mut().ok_or("No track loaded.")?;
        let start = t.position_map().tick_at_measure(bar, t.final_tick());
        if start >= t.final_tick() {
            return Err("This bar is outside the current MIDI file.".into());
        }
        t.pause();
        t.seek(start as i64);
        self.metronome.sync_to_transport(t);
        self.configure_loop(PracticeLoopMode::CurrentBar);
        self.count_in_active = false;
        self.completion_saved = false;
        self.active_session_recording = None;
        if let Some(s) = &mut self.practice_session {
            s.start_at_bar(self.practice_loop_start_tick);
        }
        self.resync_backing_audio();
        self.view = View::Practice;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn progression_needs_two_consecutive_passes_and_caps_at_original_tempo() {
        let mut ramp = Ramp::default();
        for (good, total) in [(9, 10), (8, 10), (10, 10), (0, 0), (9, 10)] {
            assert_eq!(ramp.next_bpm(good, total, 1, 99., 100.), None);
        }
        assert_eq!(ramp.next_bpm(9, 10, 1, 99., 100.), Some(100.));
        assert_eq!(ramp.next_bpm(10, 10, 1, 100., 100.), None);
        assert_eq!(ramp.next_bpm(10, 10, 2, 70., 100.), None);
        assert_eq!(ramp.streak, 0);
    }

    #[test]
    fn two_clean_loops_raise_tempo_without_moving_the_cursor() {
        use drums_core::{ExpectedNote, MidiTiming};
        let mut transport = MusicalTransport::new(MidiTiming::TicksPerQuarter(480), &[], &[], 3840);
        transport.set_practice_bpm(75.);
        transport.seek(1920);
        let hit = PracticeResult {
            kind: PracticeResultKind::CorrectHit,
            expected: Some(ExpectedNote {
                tick: 1920,
                timestamp_seconds: 2.,
                midi_note: 36,
                velocity: 100,
                channel: 10,
                track: 0,
                drum_component: Some(DrumComponent::Kick),
                target_component: Some(DrumComponent::Kick),
            }),
            actual: None,
            timing_difference_ticks: Some(0),
            timing_difference_micros: Some(0),
            timing_judgment: Some(TimingJudgment::Good),
        };
        let mut ramp = Ramp::default();
        ramp.after_pass(std::slice::from_ref(&hit), 1920, 3840, &mut transport, 1);
        assert_eq!(ramp.streak, 0);
        ramp.enabled = true;
        for _ in 0..2 {
            ramp.after_pass(std::slice::from_ref(&hit), 1920, 3840, &mut transport, 1);
        }
        assert_eq!(transport.practice_starting_bpm(), 78.);
        assert_eq!(transport.current_tick(), 1920);
    }

    #[test]
    fn plan_round_trips_in_settings() {
        let mut settings = crate::practice_settings::PracticeSettings::default();
        settings.practice_plan.steps.push(Step {
            path: "kit.mid".into(),
            minutes: 3,
            bpm: 85,
        });
        settings
            .practice_plan
            .limbs
            .insert(DrumComponent::Kick, Limb::RightFoot);
        let text = toml::to_string(&settings).unwrap();
        assert_eq!(
            toml::from_str::<crate::practice_settings::PracticeSettings>(&text).unwrap(),
            settings
        );
    }
}
