//! Practice feedback from scored targets. Ignored notes carry no evidence.
use crate::{DrumComponent, MusicalTransport, PracticeResult, PracticeResultKind, TimingJudgment};
use std::collections::BTreeMap;

#[derive(Default, Clone, Copy, Debug)]
pub struct Counts {
    pub total: usize,
    pub good: usize,
    pub early: usize,
    pub late: usize,
    pub missed: usize,
    pub wrong: usize,
    pub offset_ms: f64,
}

impl Counts {
    pub fn percent(self) -> f64 {
        100.0 * self.good as f64 / self.total.max(1) as f64
    }

    pub fn mean(self) -> Option<f64> {
        let played = self.good + self.early + self.late;
        crate::performance::mean_timing_ms(self.offset_ms, played)
    }

    pub fn merge(&mut self, other: Self) {
        self.total += other.total;
        self.good += other.good;
        self.early += other.early;
        self.late += other.late;
        self.wrong += other.wrong;
        self.missed += other.missed;
        self.offset_ms += other.offset_ms;
    }
}

#[derive(Default)]
pub struct Review {
    pub bars: BTreeMap<u64, Counts>,
    pub drums: BTreeMap<DrumComponent, Counts>,
    pub subdivisions: BTreeMap<&'static str, Counts>,
}

// Use the local beat length, including changes of meter. Leave unusual rhythms unclassified.
fn subdivision(into: u64, beat: u64) -> &'static str {
    let phase = into as f64 / beat.max(1) as f64;
    for (division, name) in [
        (1., "On beat"),
        (2., "Half beat"),
        (3., "Triplet"),
        (4., "Quarter beat"),
    ] {
        let steps = phase * division;
        if (steps - steps.round()).abs() <= division / 32.0 {
            return name;
        }
    }
    "Other"
}

impl Review {
    pub fn record(
        &mut self,
        transport: &MusicalTransport,
        tick: u64,
        drum: DrumComponent,
        kind: PracticeResultKind,
        judgment: Option<TimingJudgment>,
        offset: Option<f64>,
    ) {
        let mut score = Counts {
            total: 1,
            ..Default::default()
        };
        match kind {
            PracticeResultKind::Ignored => return,
            PracticeResultKind::Missed => score.missed = 1,
            PracticeResultKind::WrongDrum => score.wrong = 1,
            PracticeResultKind::CorrectHit => {
                let (Some(judgment), Some(ms)) = (judgment, offset) else {
                    return;
                };
                score.offset_ms = ms;
                match judgment {
                    TimingJudgment::Good => score.good = 1,
                    TimingJudgment::Early => score.early = 1,
                    TimingJudgment::Late => score.late = 1,
                }
            }
        }
        let p = transport.position_map().position_at_tick(tick);
        self.bars.entry(p.measure).or_default().merge(score);
        self.drums.entry(drum).or_default().merge(score);
        self.subdivisions
            .entry(subdivision(p.ticks_into_beat, p.ticks_per_beat))
            .or_default()
            .merge(score);
    }

    pub fn live(transport: &MusicalTransport, results: &[PracticeResult]) -> Self {
        let mut review = Self::default();
        for result in results {
            if let Some(note) = &result.expected {
                if let Some(drum) = note.drum_component {
                    review.record(
                        transport,
                        note.tick,
                        drum,
                        result.kind,
                        result.timing_judgment,
                        result.timing_difference_micros.map(|v| v as f64 / 1000.0),
                    );
                }
            }
        }
        review
    }

    /// Prefer repeated mistakes over a single miss on a sparsely populated bar.
    pub fn suggestion(&self) -> Option<u64> {
        self.bars
            .iter()
            .filter(|(_, c)| c.good < c.total)
            .max_by_key(|(bar, c)| {
                (
                    c.total - c.good,
                    c.missed + c.wrong,
                    std::cmp::Reverse(**bar),
                )
            })
            .map(|(bar, _)| *bar)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::MidiTiming;

    #[test]
    fn bar_suggestions_use_target_errors_and_signed_offsets() {
        let t = MusicalTransport::new(MidiTiming::TicksPerQuarter(480), &[], &[], 5000);
        let mut r = Review::default();
        for (tick, kind) in [
            (0, PracticeResultKind::CorrectHit),
            (1920, PracticeResultKind::Missed),
            (2160, PracticeResultKind::WrongDrum),
            (3840, PracticeResultKind::Ignored),
        ] {
            r.record(
                &t,
                tick,
                DrumComponent::Kick,
                kind,
                Some(TimingJudgment::Early),
                Some(-65.0),
            );
        }
        assert_eq!(r.suggestion(), Some(2));
        assert_eq!(r.bars[&1].mean(), Some(-65.0));
        assert_eq!(r.bars[&2].mean(), None);
        assert_eq!(r.subdivisions["Half beat"].wrong, 1);
        assert_eq!(r.drums[&DrumComponent::Kick].total, 3);
    }

    #[test]
    fn subdivision_tracks_local_meter() {
        assert_eq!(subdivision(80, 240), "Triplet");
        assert_eq!(subdivision(360, 480), "Quarter beat");
        assert_eq!(subdivision(4, 480), "On beat");
        assert_eq!(subdivision(60, 480), "Other");
    }
}
