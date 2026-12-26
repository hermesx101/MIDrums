//! Read the history file once, off the UI thread. Library, analysis and progress
//! share the same snapshot. Dropping the cache also disconnects any stale worker.
use drums_core::{
    CompletedPracticeSession, DrumComponent, PracticeSessionStore, SessionStatistics, TrackProgress,
};
use eframe::egui;
use std::{
    collections::HashMap,
    sync::mpsc::{self, Receiver, TryRecvError},
};

type Tracks = HashMap<String, TrackReport>;
type LoadResult = Result<Tracks, String>;

#[derive(Default)]
pub(crate) enum Cache {
    #[default]
    Empty,
    Loading(Receiver<LoadResult>),
    Loaded(LoadResult),
}

impl Cache {
    pub fn poll(&mut self, store: &PracticeSessionStore, ctx: &egui::Context) {
        match self {
            Self::Empty => {
                let (tx, rx) = mpsc::channel();
                let store = store.clone();
                let ctx = ctx.clone();
                *self = Self::Loading(rx);
                std::thread::spawn(move || {
                    let data = store
                        .load_all()
                        .map(build_tracks)
                        .map_err(|e| format!("Could not load practice history: {e}"));
                    if tx.send(data).is_ok() {
                        ctx.request_repaint();
                    }
                });
            }
            Self::Loading(rx) => match rx.try_recv() {
                Ok(data) => *self = Self::Loaded(data),
                Err(TryRecvError::Empty) => (),
                Err(TryRecvError::Disconnected) => {
                    *self = Self::Loaded(Err("History loading stopped unexpectedly.".into()))
                }
            },
            Self::Loaded(_) => (),
        }
    }

    pub fn track(&self, path: &str) -> Option<&TrackReport> {
        match self {
            Self::Loaded(Ok(tracks)) => tracks.get(path),
            _ => None,
        }
    }
    pub fn error(&self) -> Option<&str> {
        match self {
            Self::Loaded(Err(e)) => Some(e),
            _ => None,
        }
    }
    pub fn ready(&self) -> bool {
        matches!(self, Self::Loaded(Ok(_)))
    }
}

pub struct SessionReport {
    pub id: String,
    pub completed_at_unix_ms: u64,
    pub practice_bpm: f64,
    pub duration_seconds: f64,
    pub time_signature: String,
    pub statistics: SessionStatistics,
    pub timing: Distribution,
    pub velocity: Distribution,
}

pub type Points = Vec<(f64, f64)>;
pub struct DrumTrend {
    pub component: DrumComponent,
    pub accuracy: Points,
    pub mean_timing: Option<f64>,
}

pub struct TrackReport {
    /// Newest first. A report exists only for tracks with completed sessions.
    pub sessions: Vec<SessionReport>,
    pub best_accuracy: f64,
    pub progress: TrackProgress,
    pub timing: Distribution,
    pub accuracy: Points,
    pub consistency: Points,
    pub bpm_accuracy: Points,
    pub bpm_consistency: Points,
    pub velocity: Points,
    pub spread: Points,
    pub drums: Vec<DrumTrend>,
}

pub const BIN_COUNT: usize = 18;
pub struct Distribution {
    pub count: usize,
    pub mean: f64,
    pub min: f64,
    pub max: f64,
    pub bins: [usize; BIN_COUNT],
}

impl Distribution {
    fn timing(values: &[f64]) -> Self {
        let extent = values.iter().map(|v| v.abs()).fold(50.0, f64::max).ceil();
        Self::new(values, -extent, extent)
    }
    fn new(values: &[f64], min: f64, max: f64) -> Self {
        let mut bins = [0; BIN_COUNT];
        for value in values {
            let index = ((value - min) / (max - min) * BIN_COUNT as f64) as usize;
            bins[index.min(BIN_COUNT - 1)] += 1;
        }
        Self {
            count: values.len(),
            mean: values.iter().sum::<f64>() / values.len().max(1) as f64,
            min,
            max,
            bins,
        }
    }
}

impl From<CompletedPracticeSession> for SessionReport {
    fn from(session: CompletedPracticeSession) -> Self {
        let timing = session
            .hits
            .iter()
            .filter_map(|hit| hit.timing_offset_ms)
            .collect::<Vec<_>>();
        let velocity = session
            .hits
            .iter()
            .filter_map(|hit| hit.velocity.map(f64::from))
            .collect::<Vec<_>>();
        Self {
            id: session.id,
            completed_at_unix_ms: session.completed_at_unix_ms,
            practice_bpm: session.practice_bpm,
            duration_seconds: session.duration_seconds,
            time_signature: session.time_signature,
            statistics: session.statistics,
            timing: Distribution::timing(&timing),
            velocity: Distribution::new(&velocity, 0.0, 127.0),
        }
    }
}

fn build_tracks(sessions: Vec<CompletedPracticeSession>) -> Tracks {
    let mut groups = HashMap::<String, Vec<_>>::new();
    for session in sessions {
        groups
            .entry(session.track_id.clone())
            .or_default()
            .push(session);
    }
    groups
        .into_iter()
        .map(|(path, mut sessions)| {
            sessions.sort_by_key(|s| std::cmp::Reverse(s.completed_at_unix_ms));
            (path, TrackReport::new(sessions))
        })
        .collect()
}

impl TrackReport {
    fn new(sessions: Vec<CompletedPracticeSession>) -> Self {
        let mut progress = TrackProgress::from_sessions(&sessions);
        // Keep the histogram in the cache and release the per-hit samples.
        let timing = Distribution::timing(&std::mem::take(&mut progress.timing_offsets_ms));
        let mut report = Self {
            best_accuracy: progress.best().map_or(0.0, |s| s.accuracy),
            sessions: sessions.into_iter().map(SessionReport::from).collect(),
            progress,
            timing,
            accuracy: vec![],
            consistency: vec![],
            bpm_accuracy: vec![],
            bpm_consistency: vec![],
            velocity: vec![],
            spread: vec![],
            drums: vec![],
        };
        for (i, point) in report.progress.sessions.iter().enumerate() {
            let x = (i + 1) as f64;
            report.accuracy.push((x, point.accuracy));
            report.bpm_accuracy.push((point.bpm, point.accuracy));
            if let Some(v) = point.consistency {
                report.consistency.push((x, v));
                report.bpm_consistency.push((point.bpm, v));
            }
            if let Some(v) = point.average_velocity {
                report.velocity.push((x, v));
            }
            if let Some(v) = point.velocity_spread {
                report.spread.push((x, v));
            }
        }
        for (&component, points) in &report.progress.per_drum {
            let accuracy = points
                .iter()
                .enumerate()
                .map(|(i, p)| ((i + 1) as f64, p.accuracy))
                .collect();
            let offsets = points
                .iter()
                .filter_map(|p| p.average_timing_offset_ms)
                .collect::<Vec<_>>();
            let mean_timing =
                (offsets.len() >= 2).then(|| offsets.iter().sum::<f64>() / offsets.len() as f64);
            report.drums.push(DrumTrend {
                component,
                accuracy,
                mean_timing,
            });
        }
        report
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use drums_core::Subdivision;

    fn session(track: &str, timestamp: u64, accuracy: f64) -> CompletedPracticeSession {
        CompletedPracticeSession {
            id: format!("{track}-{timestamp}"),
            track_id: track.to_owned(),
            started_at_unix_ms: 0,
            completed_at_unix_ms: timestamp,
            duration_seconds: 30.0,
            practice_bpm: 100.0,
            time_signature: "4/4".into(),
            subdivision: Subdivision::Eighth,
            statistics: SessionStatistics {
                accuracy,
                ..Default::default()
            },
            hits: vec![],
        }
    }

    #[test]
    fn analysis_is_newest_first_and_progress_is_chronological_for_each_track() {
        let tracks = build_tracks(vec![
            session("A", 1, 90.0),
            session("B", 2, 100.0),
            session("A", 3, 65.0),
        ]);
        let a = &tracks["A"];
        assert_eq!(a.sessions[0].completed_at_unix_ms, 3);
        assert_eq!(a.accuracy, vec![(1.0, 90.0), (2.0, 65.0)]);
        assert_eq!(a.best_accuracy, 90.0);
        assert!(a.consistency.is_empty());
        assert_eq!(tracks["B"].sessions.len(), 1);
    }

    #[test]
    fn distribution_counts_boundary_hits_once_and_ignores_missing_history() {
        let d = Distribution::timing(&[-75.0, 0.0, 75.0]);
        assert_eq!(d.bins.iter().sum::<usize>(), 3);
        assert_eq!(d.bins[0], 1);
        assert_eq!(d.bins[BIN_COUNT - 1], 1);
        assert_eq!(d.mean, 0.0);
        assert_eq!(Distribution::timing(&[]).count, 0);
    }

    #[test]
    fn finished_loads_are_reused_until_refresh() {
        let (tx, rx) = mpsc::channel();
        let mut cache = Cache::Loading(rx);
        let store = PracticeSessionStore::new("unused");
        let ctx = egui::Context::default();
        cache.poll(&store, &ctx);
        assert!(!cache.ready());
        tx.send(Ok(build_tracks(vec![session("A", 1, 70.0)])))
            .unwrap();
        cache.poll(&store, &ctx);
        drop(tx);
        cache.poll(&store, &ctx);
        assert_eq!(cache.track("A").unwrap().best_accuracy, 70.0);
        assert!(cache.error().is_none());
    }
}
