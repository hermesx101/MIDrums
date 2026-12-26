//! Detailed view of one persisted completed practice session.
//!
//! Statistics are read from `PracticeSessionStore`; this module formats and
//! visualizes them without maintaining a second authoritative result model.

use crate::report_ui::{distribution, heading, metrics, Metric};
use crate::reports::SessionReport;
use drums_core::{DrumComponent, DrumSessionStatistics};
use eframe::egui;

const GREEN: egui::Color32 = egui::Color32::from_rgb(72, 214, 137);
const ORANGE: egui::Color32 = egui::Color32::from_rgb(235, 180, 80);
const EARLY: egui::Color32 = egui::Color32::from_rgb(244, 196, 70);
const LATE: egui::Color32 = egui::Color32::from_rgb(246, 132, 68);
const RED: egui::Color32 = egui::Color32::from_rgb(225, 115, 105);
const WRONG_DRUM: egui::Color32 = egui::Color32::from_rgb(244, 82, 118);
const MISSED: egui::Color32 = egui::Color32::from_rgb(120, 124, 135);
const EXTRA: egui::Color32 = egui::Color32::from_rgb(165, 105, 220);

pub fn show(ui: &mut egui::Ui, sessions: &[SessionReport], selection: &mut Option<String>) {
    let Some(latest) = sessions.first() else {
        return;
    };
    let selected = selection
        .as_ref()
        .and_then(|id| sessions.iter().find(|s| &s.id == id))
        .unwrap_or(latest);
    let summary = ui.label(format!(
        "{} UTC  ·  {:.0} BPM  ·  {}  ·  {}",
        date_time(selected.completed_at_unix_ms),
        selected.practice_bpm,
        selected.time_signature,
        duration(selected.duration_seconds)
    ));
    ui.add_space(6.0);
    let st = &selected.statistics;
    let accent = ui.visuals().hyperlink_color;
    let total = st.correct_count + st.missed_count + st.wrong_drum_count;
    metrics(
        ui,
        &[
            Metric(
                "Accuracy",
                format!("{:.1}%", st.accuracy),
                format!("{} of {total} correct", st.correct_count),
                score_color(st.accuracy),
            ),
            Metric(
                "Consistency",
                pct(st.consistency),
                "Timing stability".into(),
                accent,
            ),
            Metric(
                "Timing",
                ms(st.average_timing_offset_ms),
                st.average_timing_offset_ms
                    .map(language)
                    .unwrap_or("Insufficient data")
                    .into(),
                timing_color(st.average_timing_offset_ms),
            ),
            Metric(
                "Dynamics",
                num(st.average_velocity),
                "Average MIDI velocity".into(),
                accent,
            ),
        ],
    );
    heading(ui, "Session results");
    metrics(
        ui,
        &[
            ("Correct", st.correct_count, GREEN),
            ("Early", st.early_count, EARLY),
            ("Late", st.late_count, LATE),
            ("Wrong drum", st.wrong_drum_count, WRONG_DRUM),
            ("Missed", st.missed_count, MISSED),
            ("Extra", st.extra_count, EXTRA),
        ]
        .map(|(label, count, color)| Metric(label, count.to_string(), String::new(), color)),
    );
    heading(ui, "Timing");
    timing(ui, selected);
    heading(ui, "Dynamics");
    dynamics(ui, selected);
    heading(ui, "Drum breakdown");
    drums(ui, selected);
    heading(ui, "Performance insights");
    insights(ui, selected);
    heading(ui, "Practice history");
    if let Some(id) = history(ui, sessions, selected) {
        *selection = Some(id);
        summary.scroll_to_me(Some(egui::Align::Min));
    }
}

fn timing(ui: &mut egui::Ui, s: &SessionReport) {
    if ui.available_width() < 720.0 {
        timing_summary(ui, s, s.timing.count);
        ui.add_space(5.0);
        distribution(ui, "Timing distribution", &s.timing);
    } else {
        ui.columns(2, |c| {
            timing_summary(&mut c[0], s, s.timing.count);
            distribution(&mut c[1], "Timing distribution", &s.timing);
        });
    }
}
fn timing_summary(ui: &mut egui::Ui, s: &SessionReport, count: usize) {
    let x = &s.statistics;
    ui.strong("Timing summary");
    ui.add_space(4.0);
    if count < 3 {
        ui.weak("Not enough timed hits for a reliable summary.");
        return;
    }
    row(ui, "Average timing", &ms(x.average_timing_offset_ms));
    row(
        ui,
        "Tendency",
        x.average_timing_offset_ms.map(language).unwrap_or("—"),
    );
    row(
        ui,
        "Early / Late",
        &format!("{} / {}", x.early_count, x.late_count),
    );
    row(
        ui,
        "Timing spread",
        &x.timing_spread_ms
            .map(|v| format!("{v:.1} ms"))
            .unwrap_or_else(|| "—".into()),
    );
    row(ui, "Consistency", &pct(x.consistency));
    if let Some(v) = x.timing_spread_ms {
        ui.weak(format!(
            "Your recorded hits have a timing spread of approximately {v:.0} ms."
        ));
    }
}
fn row(ui: &mut egui::Ui, l: &str, v: &str) {
    ui.horizontal(|ui| {
        ui.label(l);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.strong(v);
        });
    });
}

fn dynamics(ui: &mut egui::Ui, s: &SessionReport) {
    let st = &s.statistics;
    if s.velocity.count == 0 {
        ui.label("Velocity data unavailable.");
        return;
    }
    let range = match (st.minimum_velocity, st.maximum_velocity) {
        (Some(a), Some(b)) => format!("{a}–{b}"),
        _ => "—".into(),
    };
    let accent = ui.visuals().hyperlink_color;
    metrics(
        ui,
        &[
            Metric(
                "Average velocity",
                num(st.average_velocity),
                "MIDI hit intensity".into(),
                accent,
            ),
            Metric("Range", range, "Minimum to maximum".into(), accent),
            Metric(
                "Velocity spread",
                num(st.velocity_spread),
                "Variation between hits".into(),
                accent,
            ),
        ],
    );
    ui.add_space(5.0);
    distribution(ui, "Velocity distribution", &s.velocity);
}

fn drums(ui: &mut egui::Ui, s: &SessionReport) {
    let list = ordered(s);
    if list.is_empty() {
        ui.weak("No mapped drum performance is available.");
        return;
    }
    if let Some((c, x)) = weakest(&list) {
        ui.label(
            egui::RichText::new(format!(
                "AREA TO WORK ON  •  {} — {:.1}% accuracy",
                c.label(),
                x.accuracy
            ))
            .strong()
            .color(crate::readable(ui, ORANGE)),
        );
        ui.add_space(5.0);
    }
    egui::ScrollArea::horizontal()
        .id_salt("drum_table_scroll")
        .show(ui, |ui| {
            egui::Grid::new("drum_table")
                .striped(true)
                .min_col_width(90.0)
                .show(ui, |ui| {
                    for h in [
                        "DRUM",
                        "HITS",
                        "ACCURACY",
                        "TIMING",
                        "CONSISTENCY",
                        "VELOCITY",
                        "TENDENCY",
                    ] {
                        ui.strong(h);
                    }
                    ui.end_row();
                    for (c, x) in list {
                        ui.strong(c.label());
                        ui.label(x.finalized_count.to_string());
                        ui.label(if x.finalized_count > 0 {
                            format!("{:.1}%", x.accuracy)
                        } else {
                            "—".into()
                        });
                        ui.label(ms(x.average_timing_offset_ms));
                        ui.label(pct(x.consistency));
                        ui.label(num(x.average_velocity));
                        ui.label(x.average_timing_offset_ms.map(language).unwrap_or("—"));
                        ui.end_row();
                    }
                });
        });
}
fn ordered(s: &SessionReport) -> Vec<(DrumComponent, &DrumSessionStatistics)> {
    [
        DrumComponent::Kick,
        DrumComponent::Snare,
        DrumComponent::HiHat,
        DrumComponent::HiHatOpen,
        DrumComponent::HiHatPedal,
        DrumComponent::Ride,
        DrumComponent::RideBell,
        DrumComponent::Crash,
        DrumComponent::Crash2,
        DrumComponent::HiTom,
        DrumComponent::MidTom,
        DrumComponent::LowTom,
    ]
    .into_iter()
    .filter_map(|c| s.statistics.per_drum.get(&c).map(|x| (c, x)))
    .collect()
}
fn weakest<'a>(
    x: &'a [(DrumComponent, &'a DrumSessionStatistics)],
) -> Option<(DrumComponent, &'a DrumSessionStatistics)> {
    x.iter()
        .copied()
        .filter(|(_, s)| s.finalized_count >= 3)
        .min_by(|a, b| a.1.accuracy.total_cmp(&b.1.accuracy))
}

fn insights(ui: &mut egui::Ui, s: &SessionReport) {
    let mut any = false;
    let n = s.timing.count;
    if n >= 10 {
        if let Some(v) = s.statistics.average_timing_offset_ms {
            ui.label(format!(
                "Timing  •  Your recorded hits are {} on average ({v:+.1} ms).",
                language(v).to_lowercase()
            ));
            any = true;
        }
    }
    let d = ordered(s);
    if let Some((c, x)) = weakest(&d) {
        ui.label(format!(
            "Area to work on  •  {} currently has the lowest supported accuracy ({:.1}%).",
            c.label(),
            x.accuracy
        ));
        any = true;
    }
    if !any {
        ui.weak("Not enough data for supported session insights.");
    }
}
fn history(
    ui: &mut egui::Ui,
    sessions: &[SessionReport],
    selected: &SessionReport,
) -> Option<String> {
    let mut selection = None;
    ui.columns(4, |columns| {
        for (cell, label) in
            columns
                .iter_mut()
                .zip(["Date (UTC)", "BPM", "Accuracy", "Consistency"])
        {
            cell.strong(label);
        }
    });
    let height = ui.spacing().interact_size.y;
    egui::ScrollArea::vertical()
        .id_salt("session_history")
        .max_height(320.0)
        .show_rows(ui, height, sessions.len(), |ui, rows| {
            for s in &sessions[rows] {
                ui.columns(4, |cells| {
                    let time = date_time(s.completed_at_unix_ms);
                    cells[0].style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
                    if cells[0]
                        .add(egui::SelectableLabel::new(s.id == selected.id, &time))
                        .on_hover_text(&time)
                        .clicked()
                    {
                        selection = Some(s.id.clone());
                    }
                    cells[1].label(format!("{:.0}", s.practice_bpm));
                    cells[2].label(format!("{:.1}%", s.statistics.accuracy));
                    cells[3].label(pct(s.statistics.consistency));
                });
            }
        });
    selection
}

fn score_color(v: f64) -> egui::Color32 {
    if v >= 85.0 {
        GREEN
    } else if v >= 60.0 {
        ORANGE
    } else {
        RED
    }
}
fn timing_color(v: Option<f64>) -> egui::Color32 {
    match v {
        Some(x) if x.abs() <= 10.0 => GREEN,
        Some(x) if x.abs() <= 30.0 => ORANGE,
        Some(_) => RED,
        None => egui::Color32::GRAY,
    }
}
fn language(v: f64) -> &'static str {
    if v < -30.0 {
        "Early"
    } else if v < -10.0 {
        "Slightly early"
    } else if v <= 10.0 {
        "Centered"
    } else if v <= 30.0 {
        "Slightly late"
    } else {
        "Late"
    }
}
fn pct(v: Option<f64>) -> String {
    v.map(|x| format!("{x:.1}%")).unwrap_or_else(|| "—".into())
}
fn num(v: Option<f64>) -> String {
    v.map(|x| format!("{x:.1}")).unwrap_or_else(|| "—".into())
}
fn ms(v: Option<f64>) -> String {
    v.map(|x| format!("{x:+.1} ms"))
        .unwrap_or_else(|| "—".into())
}
fn duration(s: f64) -> String {
    let seconds = s.round() as u64;
    format!("{}:{:02}", seconds / 60, seconds % 60)
}
fn date_time(ms: u64) -> String {
    let (y, m, d, h, n) = parts(ms);
    format!("{y:04}-{m:02}-{d:02} {h:02}:{n:02}")
}
fn parts(ms: u64) -> (i64, u64, u64, u64, u64) {
    let s = ms / 1000;
    let days = (s / 86400) as i64;
    let ds = s % 86400;
    let z = days + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let mut y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = mp + if mp < 10 { 3 } else { -9 };
    y += if m <= 2 { 1 } else { 0 };
    (y, m as u64, d as u64, ds / 3600, ds % 3600 / 60)
}
