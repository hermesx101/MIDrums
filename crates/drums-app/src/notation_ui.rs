//! egui renderer for standalone and Practice-integrated drum Sheet Music.
//!
//! The notation model comes from `drums-core`; this module only lays it out,
//! paints feedback, and optionally follows the active transport system.

use crate::{DrumApp, View};
use drums_core::{
    DrumComponent, DrumNotationScore, PracticeResult, PracticeResultKind, RhythmicValue,
    TimingJudgment,
};
use eframe::egui;

const RESULT_CORRECT: egui::Color32 = egui::Color32::from_rgb(72, 214, 137);
const RESULT_EARLY: egui::Color32 = egui::Color32::from_rgb(244, 196, 70);
const RESULT_LATE: egui::Color32 = egui::Color32::from_rgb(246, 132, 68);
const RESULT_WRONG_DRUM: egui::Color32 = egui::Color32::from_rgb(244, 82, 118);
const RESULT_MISSED: egui::Color32 = egui::Color32::from_rgb(120, 124, 135);
const RESULT_EXTRA: egui::Color32 = egui::Color32::from_rgb(165, 105, 220);

/// Renders the standalone Sheet Music page and its transport/follow controls.
pub fn show(app: &mut DrumApp, ui: &mut egui::Ui) {
    if app.notation_score.is_none() {
        ui.heading("Sheet music");
        ui.label("No notation is loaded.");
        if ui.button("Your Tracks").clicked() {
            app.view = View::TrackLibrary;
        }
        return;
    };
    ui.horizontal_wrapped(|ui| {
        if ui.button("Back to Track Library").clicked() {
            if let Some(t) = app.transport.as_mut() {
                t.pause();
            }
            app.view = View::TrackLibrary;
        }
        if ui.button("Practice This").clicked() {
            if let Some(t) = app.transport.as_mut() {
                t.pause();
            }
            // Standalone notation shows every GM articulation. Practice follows the kit.
            app.rebuild_timeline();
            app.restart_practice(false);
            app.view = View::Practice;
        }
        ui.separator();
        if ui.button("−").clicked() {
            app.notation_zoom = (app.notation_zoom - 0.1).max(0.7);
        }
        ui.strong(format!("Zoom: {:.0}%", app.notation_zoom * 100.0));
        if ui.button("+").clicked() {
            app.notation_zoom = (app.notation_zoom + 0.1).min(2.0);
        }
        ui.checkbox(&mut app.notation_follow_playback, "Follow Playback");
        if app.transport.as_ref().is_some_and(|t| t.is_playing()) {
            if ui.button("Pause").clicked() {
                app.transport.as_mut().unwrap().pause();
            }
        } else if ui.button("Play").clicked() {
            if let Some(t) = app.transport.as_mut() {
                t.play();
            }
        }
    });
    ui.add_space(8.0);
    let Some(score) = app.notation_score.as_ref() else {
        return;
    };
    let title = app
        .track_library
        .iter()
        .find(|row| Some(&row.path) == app.current_library_path.as_ref())
        .map_or(score.title.as_str(), |row| row.display_name.as_str());
    ui.vertical_centered(|ui| ui.label(egui::RichText::new(title).strong().size(22.0)));
    let signature = score
        .measures
        .first()
        .map(|m| format!("{}/{}", m.numerator, m.denominator))
        .unwrap_or_else(|| "4/4".into());
    ui.horizontal_wrapped(|ui| {
        ui.label(format!("{:.1} BPM  ·  {signature}", score.initial_bpm()));
        if app.current_draft() {
            ui.weak("Parentheses mark optional hits");
        }
    });
    ui.add_space(10.0);
    let tick = app.transport.as_ref().map_or(0, |t| t.current_tick());
    let follow =
        app.notation_follow_playback && app.transport.as_ref().is_some_and(|t| t.is_playing());
    show_score(ui, score, tick, None, follow, app.notation_zoom);
}

/// Each row is one system of measures. Calculate its offset from the transport
/// so following a seek or a loop works even when that row is outside the viewport.
pub fn show_score(
    ui: &mut egui::Ui,
    score: &DrumNotationScore,
    tick: u64,
    results: Option<&[PracticeResult]>,
    follow: bool,
    zoom: f32,
) {
    if score.measures.is_empty()
        || score
            .measures
            .iter()
            .all(|m| m.slots.iter().all(|s| s.notes.is_empty()))
    {
        ui.label("No recognizable drum notation found.");
        return;
    }
    let per_row = ((ui.available_width() / (285. * zoom)).floor() as usize).clamp(1, 6);
    let rows = score.runs.len().div_ceil(per_row);
    let current = score
        .runs
        .partition_point(|run| score.measures[run.end - 1].end_tick <= tick)
        .min(score.runs.len() - 1)
        / per_row;
    let height = SYSTEM_HEIGHT * zoom;
    let mut scroll = egui::ScrollArea::vertical()
        .id_salt(("score", &score.title, results.is_some()))
        .auto_shrink([false, false]);
    if follow {
        let center = (ui.available_height() - height).max(0.0) * 0.5;
        scroll = scroll.vertical_scroll_offset(
            (current as f32 * (height + ui.spacing().item_spacing.y) - center).max(0.0),
        );
    }
    scroll.show_rows(ui, height, rows, |ui, range| {
        for row in range {
            render_system(ui, score, row, per_row, tick, zoom, results);
        }
    });
}

const SYSTEM_HEIGHT: f32 = 148.;

fn render_system(
    ui: &mut egui::Ui,
    score: &DrumNotationScore,
    row: usize,
    per_row: usize,
    tick: u64,
    zoom: f32,
    results: Option<&[PracticeResult]>,
) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(
        egui::vec2(width, SYSTEM_HEIGHT * zoom),
        egui::Sense::hover(),
    );
    let p = ui.painter_at(rect);
    let ink = ui.visuals().strong_text_color();
    let accent = ui.visuals().hyperlink_color;
    let top = rect.top() + 56. * zoom;
    let spacing = 11. * zoom;

    let left = rect.left() + 5. * zoom;
    let start = row * per_row;
    let end = (start + per_row).min(score.runs.len());
    let bar_width = (width - 10. * zoom) / per_row as f32;
    let right = left + (end - start) as f32 * bar_width;
    let line = egui::Stroke::new(zoom, ink.gamma_multiply(0.46));
    for i in 0..5 {
        p.hline(left..=right, top + spacing * i as f32, line);
    }
    for index in start..end {
        let run = &score.runs[index];
        let bars = &score.measures[run.clone()];
        let active = bars.partition_point(|m| m.end_tick <= tick);
        let pass = active.min(bars.len() - 1);
        let m = &bars[pass];
        let playing = tick >= m.start_tick && tick < m.end_tick;
        let x0 = left + bar_width * (index - start) as f32;
        let x1 = x0 + bar_width;
        let silence = run.len() > 1 && m.slots.iter().all(|s| s.is_rest());
        let repeat = run.len() > 1 && !silence;
        let header = rect.top() + 6. * zoom;
        let font = egui::FontId::proportional(12. * zoom);
        let color = if playing {
            accent
        } else {
            ui.visuals().text_color()
        };
        p.text(
            egui::pos2(x0 + 4. * zoom, header),
            egui::Align2::LEFT_TOP,
            bars[0].number,
            font.clone(),
            color,
        );
        p.vline(x0, top..=top + 4. * spacing, line);
        if index + 1 == end {
            p.vline(x1, top..=top + 4. * spacing, line);
        }
        if index + 1 == score.runs.len() && !repeat {
            p.vline(x1 - 5. * zoom, top..=top + 4. * spacing, line);
            p.vline(
                x1,
                top..=top + 4. * spacing,
                egui::Stroke::new(3. * zoom, ink),
            );
        }
        if repeat {
            let count = if playing {
                format!("{} / {}", pass + 1, run.len())
            } else {
                format!("×{}", run.len())
            };
            p.text(
                egui::pos2(x1 - 6. * zoom, header),
                egui::Align2::RIGHT_TOP,
                count,
                font.clone(),
                color,
            );
            for (edge, dir) in [(x0, 1.), (x1, -1.)] {
                p.vline(
                    edge + dir * 2. * zoom,
                    top..=top + 4. * spacing,
                    egui::Stroke::new(3. * zoom, ink),
                );
                p.vline(
                    edge + dir * 6. * zoom,
                    top..=top + 4. * spacing,
                    egui::Stroke::new(zoom, ink),
                );
                for y in [1.5, 2.5] {
                    p.circle_filled(
                        egui::pos2(edge + dir * 10. * zoom, top + y * spacing),
                        1.6 * zoom,
                        ink,
                    );
                }
            }
        }
        let tempo = score.tempos.partition_point(|t| t.tick < m.start_tick);
        if let Some(t) = score
            .tempos
            .get(tempo)
            .filter(|t| t.tick > 0 && t.tick < m.end_tick)
        {
            p.text(
                egui::pos2((x0 + x1) / 2., header),
                egui::Align2::CENTER_TOP,
                format!("{:.1} BPM", t.bpm),
                font,
                accent,
            );
        }
        let mut begin = x0 + if repeat { 25. } else { 14. } * zoom;
        if index == 0 || {
            let prev = &score.measures[run.start - 1];
            (prev.numerator, prev.denominator) != (m.numerator, m.denominator)
        } {
            for (y, n) in [(1., u32::from(m.numerator)), (3., m.denominator)] {
                p.text(
                    egui::pos2(begin + 3. * zoom, top + y * spacing),
                    egui::Align2::CENTER_CENTER,
                    n,
                    egui::FontId::proportional(22. * zoom),
                    ink,
                );
            }
            begin += 26. * zoom;
        }
        let span = x1 - begin - if repeat { 19. } else { 8. } * zoom;
        let x_at = |t: u64| {
            begin
                + span * t.saturating_sub(m.start_tick) as f32
                    / (m.end_tick - m.start_tick).max(1) as f32
        };
        let quarter = u64::from(score.ticks_per_quarter);
        let beat = if m.denominator == 8 && m.numerator >= 6 && m.numerator.is_multiple_of(3) {
            quarter * 3 / 2
        } else {
            quarter
        };
        if silence {
            let middle = top + spacing * 2.;
            let x = begin + span * 0.18;
            let y = begin + span * 0.82;
            p.hline(x..=y, middle, egui::Stroke::new(5. * zoom, ink));
            for edge in [x, y] {
                p.vline(
                    edge,
                    middle - spacing..=middle + spacing,
                    egui::Stroke::new(1.5 * zoom, ink),
                );
            }
            let text = if playing {
                format!("{} / {}", pass + 1, run.len())
            } else {
                run.len().to_string()
            };
            p.text(
                egui::pos2((x + y) / 2., top - 6. * zoom),
                egui::Align2::CENTER_BOTTOM,
                text,
                egui::FontId::proportional(16. * zoom),
                color,
            );
            continue;
        }
        for (i, slot) in m.slots.iter().enumerate() {
            let x = x_at(slot.tick);
            if slot.is_rest() {
                let x = if m.slots.len() == 1 {
                    begin + span / 2.
                } else {
                    x
                };
                draw_rest(&p, egui::pos2(x, top + 2. * spacing), slot.value, zoom, ink);
                continue;
            }
            let mut high = top + 6. * spacing;
            let mut low = top - 4. * spacing;
            for note in &slot.notes {
                let adjacent = slot.notes.iter().any(|other| {
                    let gap = staff_y(other.component, top, spacing)
                        - staff_y(note.component, top, spacing);
                    gap > 0. && gap < spacing * 0.85
                });
                let x = if adjacent { x - 10. * zoom } else { x };
                let y = staff_y(note.component, top, spacing);
                high = high.min(y);
                low = low.max(y);
                let color = results
                    .and_then(|r| note_feedback(r, slot.tick, score.grid_ticks, note.component))
                    .map(|c| crate::foreground(ui.visuals().dark_mode, c))
                    .unwrap_or(ink);
                draw_head(&p, egui::pos2(x, y), note.component, zoom, color);
                if note.velocity == 0 {
                    for (dx, glyph) in [(-8., "("), (8., ")")] {
                        p.text(
                            egui::pos2(x + dx * zoom, y),
                            egui::Align2::CENTER_CENTER,
                            glyph,
                            egui::FontId::proportional(14. * zoom),
                            color,
                        );
                    }
                }
            }
            let stem = x - 4.6 * zoom;
            let base = top + 6.6 * spacing;
            p.vline(stem, high..=base, egui::Stroke::new(1.15 * zoom, ink));
            if dotted(slot.value) {
                p.circle_filled(egui::pos2(x + 10. * zoom, low - 3. * zoom), 1.6 * zoom, ink);
            }
            let neighbor = |j: usize| {
                m.slots
                    .get(j)
                    .filter(|n| !n.is_rest() && n.offset_ticks / beat == slot.offset_ticks / beat)
            };
            let prev = i.checked_sub(1).and_then(neighbor);
            let next = neighbor(i + 1);
            for level in 0..flags(slot.value) {
                let y = base - level as f32 * 5. * zoom;
                if let Some(n) = next.filter(|n| flags(n.value) > level) {
                    p.hline(
                        stem..=x_at(n.tick) - 4.6 * zoom,
                        y,
                        egui::Stroke::new(3. * zoom, ink),
                    );
                } else if prev.is_none_or(|n| flags(n.value) <= level) {
                    let dir = if prev.is_some_and(|n| flags(n.value) > 0) {
                        -1.
                    } else {
                        1.
                    };
                    let rise = if level == 0 { 9. * zoom } else { 0. };
                    p.line_segment(
                        [
                            egui::pos2(stem, y),
                            egui::pos2(stem + dir * 8. * zoom, y - rise),
                        ],
                        egui::Stroke::new(2.4 * zoom, ink),
                    );
                }
            }
        }
        if let Some(results) = results {
            for r in results.iter().rev().take(256).filter(|r| {
                matches!(
                    r.kind,
                    PracticeResultKind::Ignored | PracticeResultKind::WrongDrum
                )
            }) {
                if let Some(hit) = r
                    .actual
                    .as_ref()
                    .filter(|h| (m.start_tick..m.end_tick).contains(&h.transport_tick))
                {
                    let y = hit
                        .drum_component
                        .map_or(top + 2. * spacing, |c| staff_y(c, top, spacing));
                    let color = if r.kind == PracticeResultKind::WrongDrum {
                        RESULT_WRONG_DRUM
                    } else {
                        RESULT_EXTRA
                    };
                    p.circle_stroke(
                        egui::pos2(x_at(hit.transport_tick), y),
                        7. * zoom,
                        egui::Stroke::new(2. * zoom, crate::readable(ui, color)),
                    );
                }
            }
        }
        if playing {
            let x = x_at(tick);
            p.vline(
                x,
                top - 2.4 * spacing..=top + 7. * spacing,
                egui::Stroke::new(1.8 * zoom, accent),
            );
        }
    }
}

fn flags(value: RhythmicValue) -> usize {
    match value {
        RhythmicValue::Eighth | RhythmicValue::DottedEighth => 1,
        RhythmicValue::Sixteenth => 2,
        RhythmicValue::ThirtySecond => 3,
        _ => 0,
    }
}
fn dotted(value: RhythmicValue) -> bool {
    matches!(
        value,
        RhythmicValue::DottedQuarter | RhythmicValue::DottedHalf | RhythmicValue::DottedEighth
    )
}
fn draw_head(p: &egui::Painter, pos: egui::Pos2, c: DrumComponent, z: f32, color: egui::Color32) {
    if matches!(
        c,
        DrumComponent::HiHat
            | DrumComponent::HiHatOpen
            | DrumComponent::HiHatPedal
            | DrumComponent::Crash2
            | DrumComponent::RideBell
            | DrumComponent::Crash
            | DrumComponent::Ride
    ) {
        let r = 5.0 * z;
        p.line_segment(
            [pos - egui::vec2(r, r), pos + egui::vec2(r, r)],
            egui::Stroke::new(1.8_f32, color),
        );
        p.line_segment(
            [pos + egui::vec2(-r, r), pos + egui::vec2(r, -r)],
            egui::Stroke::new(1.8_f32, color),
        );
        if c == DrumComponent::HiHatOpen {
            p.circle_stroke(
                pos - egui::vec2(0.0, 11.0 * z),
                3.5 * z,
                egui::Stroke::new(1.2_f32, color),
            );
        }
    } else {
        let points = (0..16)
            .map(|i| {
                let a = i as f32 * std::f32::consts::TAU / 16.;
                pos + egui::vec2(5.6 * a.cos(), 4.1 * a.sin() - 1.6 * a.cos()) * z
            })
            .collect();
        p.add(egui::Shape::convex_polygon(
            points,
            color,
            egui::Stroke::NONE,
        ));
    }
}
fn note_feedback(
    results: &[PracticeResult],
    tick: u64,
    grid: u64,
    component: DrumComponent,
) -> Option<egui::Color32> {
    results
        .iter()
        .rev()
        .find(|r| {
            r.expected.as_ref().is_some_and(|e| {
                e.drum_component == Some(component) && e.tick.abs_diff(tick) <= grid / 2
            })
        })
        .map(|r| match r.kind {
            PracticeResultKind::CorrectHit => match r.timing_judgment {
                Some(TimingJudgment::Early) => RESULT_EARLY,
                Some(TimingJudgment::Late) => RESULT_LATE,
                _ => RESULT_CORRECT,
            },
            PracticeResultKind::WrongDrum => RESULT_WRONG_DRUM,
            PracticeResultKind::Missed => RESULT_MISSED,
            PracticeResultKind::Ignored => RESULT_EXTRA,
        })
}
fn draw_rest(p: &egui::Painter, pos: egui::Pos2, value: RhythmicValue, z: f32, ink: egui::Color32) {
    let at = |x, y| pos + egui::vec2(x, y) * z;
    match value {
        RhythmicValue::Whole | RhythmicValue::Half | RhythmicValue::DottedHalf => {
            let y = if value == RhythmicValue::Whole {
                -9.
            } else {
                -2.
            };
            p.rect_filled(
                egui::Rect::from_center_size(at(0., y), egui::vec2(11., 4.) * z),
                0.,
                ink,
            );
        }
        RhythmicValue::Quarter | RhythmicValue::DottedQuarter => {
            p.add(egui::Shape::line(
                vec![
                    at(-3., -13.),
                    at(3., -6.),
                    at(-2., 0.),
                    at(3., 6.),
                    at(-2., 5.),
                    at(-4., 8.),
                    at(0., 13.),
                ],
                egui::Stroke::new(2.2 * z, ink),
            ));
        }
        _ => {
            let count = flags(value);
            let bottom = 8. + (count - 1) as f32 * 4.;
            p.line_segment(
                [at(4., -7.), at(-2., bottom)],
                egui::Stroke::new(1.6 * z, ink),
            );
            for i in 0..count {
                let y = i as f32 * 6. - 6.;
                let x = 4. - 6. * (y + 7.) / (bottom + 7.);
                p.circle_filled(at(x - 7., y - 1.), 2.4 * z, ink);
                p.line_segment(
                    [at(x - 7., y + 1.), at(x, y)],
                    egui::Stroke::new(1.7 * z, ink),
                );
            }
        }
    }
    if dotted(value) {
        p.circle_filled(at(8., -5.), 1.6 * z, ink);
    }
}
fn staff_y(c: DrumComponent, top: f32, s: f32) -> f32 {
    top + match c {
        DrumComponent::Crash2 => -2.5,
        DrumComponent::Crash => -2.0,
        DrumComponent::RideBell => -1.5,
        DrumComponent::Ride => -1.0,
        DrumComponent::HiHat | DrumComponent::HiHatOpen => -0.5,
        DrumComponent::HiTom => 0.5,
        DrumComponent::MidTom => 1.0,
        DrumComponent::Snare => 1.5,
        DrumComponent::LowTom => 3.0,
        DrumComponent::Kick => 3.5,
        DrumComponent::HiHatPedal | DrumComponent::HiHatPedalPosition => 4.5,
    } * s
}
