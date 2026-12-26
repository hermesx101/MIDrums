//! Common navigation and layout for the two views of a track's history.
use crate::reports::{Distribution, BIN_COUNT as N};
use crate::{performance_analysis_ui, progress_ui, DrumApp, View};
use eframe::egui::{self, Color32, RichText, Ui};

pub fn show(app: &mut DrumApp, ui: &mut Ui) {
    ui.set_width(ui.available_width());
    let track = app.analysis_track_path.as_deref();
    let mut coach = false;
    ui.horizontal_wrapped(|ui| {
        if ui.button("Back to Track Library").clicked() {
            app.view = View::TrackLibrary;
        }
        if track.is_some()
            && app.current_library_path.as_deref() == track
            && ui.button("Back to Practice").clicked()
        {
            app.view = View::Practice;
        }
        ui.separator();
        ui.selectable_value(
            &mut app.view,
            View::PerformanceAnalysis,
            "Performance Analysis",
        );
        ui.selectable_value(&mut app.view, View::Progress, "Progress");
        if track.and_then(|path| app.reports.track(path)).is_some() {
            coach = ui
                .button("Timing by bar")
                .on_hover_text("Timing map and suggested loops")
                .clicked();
        }
        if ui
            .add_enabled(
                !matches!(app.reports, crate::reports::Cache::Loading(_)),
                egui::Button::new("Refresh"),
            )
            .clicked()
        {
            app.reports = Default::default();
        }
    });
    let Some(track) = track else {
        ui.label("Select a track in the library.");
        return;
    };
    let name = app
        .track_library
        .iter()
        .find(|entry| entry.path == track)
        .map(|entry| entry.display_name.as_str())
        .unwrap_or(track);
    ui.add_space(8.0);
    ui.heading(if app.view == View::Progress {
        "Track progress"
    } else {
        "Performance analysis"
    });
    ui.label(
        RichText::new(name)
            .strong()
            .size(17.0)
            .color(ui.visuals().hyperlink_color),
    );
    ui.add_space(4.0);
    app.reports.poll(&app.session_store, ui.ctx());
    if let Some(error) = app.reports.error() {
        ui.colored_label(ui.visuals().error_fg_color, error);
    } else if !app.reports.ready() {
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label("Loading practice history…");
        });
    } else if let Some(report) = app.reports.track(track) {
        if coach {
            let selected = report
                .sessions
                .iter()
                .find(|s| {
                    app.view == View::PerformanceAnalysis
                        && Some(&s.id) == app.analysis_session_id.as_ref()
                })
                .unwrap_or(&report.sessions[0]);
            app.review_saved(track.to_owned(), selected.id.clone(), ui.ctx().clone());
            return;
        }
        match app.view {
            View::PerformanceAnalysis => {
                performance_analysis_ui::show(ui, &report.sessions, &mut app.analysis_session_id)
            }
            View::Progress => progress_ui::show(ui, report),
            _ => (),
        }
    } else {
        ui.label("Complete a practice session to see results for this track.");
    }
}

pub struct Metric<'a>(pub &'a str, pub String, pub String, pub Color32);

/// Equal columns and a fixed text baseline keep percentages and counts aligned.
/// Wrap whole rows at compact widths, keeping each metric together.
pub fn metrics(ui: &mut Ui, items: &[Metric<'_>]) {
    let count = items.len();
    let columns = (1..=count)
        .rev()
        .find(|n| count.is_multiple_of(*n) && ui.available_width() >= *n as f32 * 154.0)
        .unwrap_or(1);
    for row in items.chunks(columns) {
        ui.columns(columns, |cells| {
            for (cell, Metric(label, value, note, color)) in cells.iter_mut().zip(row) {
                egui::Frame::NONE.inner_margin(10.0).show(cell, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = 3.0;
                    ui.add(egui::Label::new(RichText::new(*label).size(14.0)).truncate());
                    let ink = if *color == ui.visuals().hyperlink_color {
                        *color
                    } else {
                        crate::readable(ui, *color)
                    };
                    let number = RichText::new(value).size(24.0).strong().color(ink);
                    ui.add(egui::Label::new(number).truncate())
                        .on_hover_text(value);
                    if !note.is_empty() {
                        ui.add(egui::Label::new(RichText::new(note).size(13.0)).truncate())
                            .on_hover_text(note);
                    }
                });
            }
        });
    }
}

pub fn heading(ui: &mut Ui, title: &str) {
    ui.add_space(10.0);
    ui.separator();
    ui.add_space(4.0);
    ui.label(RichText::new(title).strong().size(17.0));
    ui.add_space(2.0);
}

pub(crate) fn distribution(ui: &mut egui::Ui, title: &str, data: &Distribution) {
    ui.strong(title);
    if data.count < 3 {
        ui.label("Not enough data for a distribution.");
        return;
    }
    let Distribution { min, max, bins, .. } = data;
    let centered = *min < 0.0;
    let peak = *bins.iter().max().unwrap_or(&1);
    let (rect, _) = ui.allocate_exact_size(
        egui::vec2(ui.available_width().max(240.0), 120.0),
        egui::Sense::hover(),
    );
    if !ui.is_rect_visible(rect) {
        return;
    }
    let p = ui.painter_at(rect);
    let plot = rect.shrink2(egui::vec2(7.0, 21.0));
    if centered {
        p.line_segment(
            [
                egui::pos2(plot.center().x, plot.top()),
                egui::pos2(plot.center().x, plot.bottom()),
            ],
            egui::Stroke::new(2.0_f32, egui::Color32::from_gray(155)),
        );
    }
    for (i, c) in bins.iter().enumerate() {
        let x0 = plot.left() + i as f32 / N as f32 * plot.width();
        let x1 = plot.left() + (i + 1) as f32 / N as f32 * plot.width();
        let h = *c as f32 / peak.max(1) as f32 * plot.height();
        p.rect_filled(
            egui::Rect::from_min_max(
                egui::pos2(x0 + 1.0, plot.bottom() - h),
                egui::pos2(x1 - 1.0, plot.bottom()),
            ),
            1.0,
            if centered && i < N / 2 {
                crate::readable(ui, Color32::from_rgb(235, 180, 80))
            } else {
                ui.visuals().hyperlink_color
            },
        );
    }
    p.text(
        plot.left_bottom(),
        egui::Align2::LEFT_TOP,
        format!("{min:.0}"),
        egui::FontId::proportional(13.0),
        ui.visuals().text_color(),
    );
    if centered {
        p.text(
            plot.center_bottom(),
            egui::Align2::CENTER_TOP,
            "0 ms",
            egui::FontId::proportional(13.0),
            ui.visuals().text_color(),
        );
    }
    p.text(
        plot.right_bottom(),
        egui::Align2::RIGHT_TOP,
        format!("{max:.0}"),
        egui::FontId::proportional(13.0),
        ui.visuals().text_color(),
    );
}
