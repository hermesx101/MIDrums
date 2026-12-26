//! Multi-session progress charts derived from completed-session history.

use crate::report_ui::{heading, metrics, Metric};
use crate::reports::TrackReport;
use eframe::egui;

pub fn show(ui: &mut egui::Ui, report: &TrackReport) {
    let progress = &report.progress;
    let (Some(latest), Some(best)) = (progress.latest(), progress.best()) else {
        return;
    };
    let accent = ui.visuals().hyperlink_color;
    let change = progress
        .improvement()
        .map(|v| format!("  ·  {v:+.1} percentage points since the first session"))
        .unwrap_or_default();
    if progress.sessions.len() == 1 {
        ui.label("1 completed session");
    } else {
        ui.label(format!(
            "{} completed sessions{change}",
            progress.sessions.len()
        ));
    }
    ui.add_space(6.0);
    let percent = |v: Option<f64>| v.map(|n| format!("{n:.1}%")).unwrap_or_else(|| "—".into());
    metrics(
        ui,
        &[
            Metric(
                "Latest accuracy",
                percent(Some(latest.accuracy)),
                format!("{:.0} BPM", latest.bpm),
                accent,
            ),
            Metric(
                "Best accuracy",
                percent(Some(best.accuracy)),
                format!("{:.0} BPM", best.bpm),
                accent,
            ),
            Metric(
                "Average accuracy",
                percent(progress.average_accuracy),
                "All sessions".into(),
                accent,
            ),
            Metric(
                "Consistency",
                percent(progress.average_consistency),
                "Average timing stability".into(),
                accent,
            ),
        ],
    );
    heading(ui, "Accuracy and consistency");
    line_chart(
        ui,
        "Accuracy over time",
        "Session",
        "Accuracy %",
        &report.accuracy,
        Some((0.0, 100.0)),
    );
    line_chart(
        ui,
        "Consistency over time",
        "Session",
        "Consistency %",
        &report.consistency,
        Some((0.0, 100.0)),
    );
    scatter_chart(
        ui,
        "Accuracy vs BPM",
        "BPM",
        "Accuracy %",
        &report.bpm_accuracy,
        Some((0.0, 100.0)),
    );
    scatter_chart(
        ui,
        "Consistency vs BPM",
        "BPM",
        "Consistency %",
        &report.bpm_consistency,
        Some((0.0, 100.0)),
    );

    heading(ui, "Timing tendency");
    if report.timing.count < 10 {
        ui.label("Not enough timing data yet.");
    } else {
        let average = report.timing.mean;
        timing_gauge(ui, average);
        ui.label(if average < -10.0 {
            "Your recorded hits tend to be early."
        } else if average > 10.0 {
            "Your recorded hits tend to be late."
        } else {
            "Your recorded timing is centered."
        });
        crate::report_ui::distribution(ui, "Timing distribution", &report.timing);
    }

    if !report.velocity.is_empty() {
        heading(ui, "Dynamics");
        line_chart(
            ui,
            "Average MIDI velocity over sessions",
            "Session",
            "Velocity",
            &report.velocity,
            Some((0.0, 127.0)),
        );
        line_chart(
            ui,
            "Velocity consistency (spread)",
            "Session",
            "Spread",
            &report.spread,
            None,
        );
        ui.weak("Lower velocity spread means more even MIDI velocity; higher velocity is not inherently better.");
    }

    heading(ui, "Per-drum progress");
    if report.drums.is_empty() {
        ui.label("No mapped drum history is available.");
    }
    for drum in &report.drums {
        line_chart(
            ui,
            drum.component.label(),
            "Session",
            "Accuracy %",
            &drum.accuracy,
            Some((0.0, 100.0)),
        );
        if let Some(mean) = drum.mean_timing {
            ui.label(format!("Average timing {mean:+.1} ms"));
        }
    }
    heading(ui, "Insights");
    if let Some(weakest) = &progress.weakest_drum {
        ui.strong(format!(
            "Current weakness: {} — {:.1}% weighted historical accuracy",
            weakest.component.label(),
            weakest.average_accuracy
        ));
    } else {
        ui.label("Not enough data to identify a weakness yet.");
    }
    if progress.insights.is_empty() {
        ui.label("More sessions are needed for measurable trend insights.");
    }
    for insight in &progress.insights {
        ui.label(format!("• {insight}"));
    }
}

fn line_chart(
    ui: &mut egui::Ui,
    title: &str,
    x_label: &str,
    y_label: &str,
    points: &[(f64, f64)],
    y_bounds: Option<(f64, f64)>,
) {
    chart(ui, title, x_label, y_label, points, y_bounds, true);
}
fn scatter_chart(
    ui: &mut egui::Ui,
    title: &str,
    x_label: &str,
    y_label: &str,
    points: &[(f64, f64)],
    y_bounds: Option<(f64, f64)>,
) {
    chart(ui, title, x_label, y_label, points, y_bounds, false);
}
fn chart(
    ui: &mut egui::Ui,
    title: &str,
    x_label: &str,
    y_label: &str,
    points: &[(f64, f64)],
    y_bounds: Option<(f64, f64)>,
    connect: bool,
) {
    ui.add_space(8.0);
    ui.label(egui::RichText::new(title).strong().size(16.0));
    if points.is_empty() {
        ui.label("Not enough data yet.");
        return;
    }
    let width = ui.available_width().max(300.0);
    let height = 195.0;
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let painter = ui.painter_at(rect);
    let plot = rect.shrink2(egui::vec2(42.0, 28.0));
    let font = egui::FontId::proportional(14.0);
    painter.text(
        plot.left_top() - egui::vec2(0.0, 6.0),
        egui::Align2::LEFT_BOTTOM,
        y_label,
        font.clone(),
        ui.visuals().text_color(),
    );
    painter.text(
        plot.center_bottom() + egui::vec2(0.0, 6.0),
        egui::Align2::CENTER_TOP,
        x_label,
        font,
        ui.visuals().text_color(),
    );
    painter.rect_stroke(
        plot,
        0.0,
        egui::Stroke::new(1.0_f32, ui.visuals().widgets.noninteractive.bg_stroke.color),
        egui::StrokeKind::Inside,
    );
    let mut min_x = points.iter().map(|p| p.0).fold(f64::INFINITY, f64::min);
    let mut max_x = points.iter().map(|p| p.0).fold(f64::NEG_INFINITY, f64::max);
    let (mut min_y, mut max_y) = y_bounds.unwrap_or_else(|| {
        (
            points.iter().map(|p| p.1).fold(f64::INFINITY, f64::min),
            points.iter().map(|p| p.1).fold(f64::NEG_INFINITY, f64::max),
        )
    });
    if min_x == max_x {
        min_x -= 1.0;
        max_x += 1.0;
    }
    if min_y == max_y {
        min_y -= 1.0;
        max_y += 1.0;
    }
    let map = |(x, y): (f64, f64)| {
        egui::pos2(
            plot.left() + ((x - min_x) / (max_x - min_x)) as f32 * plot.width(),
            plot.bottom() - ((y - min_y) / (max_y - min_y)) as f32 * plot.height(),
        )
    };
    let screen = points.iter().copied().map(map).collect::<Vec<_>>();
    let accent = ui.visuals().hyperlink_color;
    for &point in &screen {
        painter.circle_filled(point, 4.0, accent);
    }
    if connect && screen.len() > 1 {
        painter.add(egui::Shape::line(
            screen,
            egui::Stroke::new(2.0_f32, ui.visuals().hyperlink_color),
        ));
    }

    painter.text(
        egui::pos2(plot.left(), rect.bottom() - 18.0),
        egui::Align2::LEFT_CENTER,
        format!("{min_x:.0}"),
        egui::FontId::proportional(14.0),
        ui.visuals().text_color(),
    );
    painter.text(
        egui::pos2(plot.right(), rect.bottom() - 18.0),
        egui::Align2::RIGHT_CENTER,
        format!("{max_x:.0}"),
        egui::FontId::proportional(14.0),
        ui.visuals().text_color(),
    );
    painter.text(
        egui::pos2(rect.left() + 2.0, plot.top()),
        egui::Align2::LEFT_TOP,
        format!("{max_y:.0}"),
        egui::FontId::proportional(14.0),
        ui.visuals().text_color(),
    );
    painter.text(
        egui::pos2(rect.left() + 2.0, plot.bottom()),
        egui::Align2::LEFT_BOTTOM,
        format!("{min_y:.0}"),
        egui::FontId::proportional(14.0),
        ui.visuals().text_color(),
    );
}

fn timing_gauge(ui: &mut egui::Ui, average: f64) {
    let width = ui.available_width().max(300.0);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 65.0), egui::Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let painter = ui.painter_at(rect);
    let line = rect.shrink2(egui::vec2(20.0, 20.0));
    let y = line.center().y;
    painter.line_segment(
        [egui::pos2(line.left(), y), egui::pos2(line.right(), y)],
        egui::Stroke::new(2.0_f32, egui::Color32::GRAY),
    );
    let clamped = average.clamp(-100.0, 100.0);
    let x = line.center().x + (clamped as f32 / 100.0) * line.width() / 2.0;
    painter.circle_filled(egui::pos2(x, y), 7.0, ui.visuals().hyperlink_color);
    painter.text(
        egui::pos2(line.left(), line.bottom() + 4.0),
        egui::Align2::LEFT_TOP,
        "Early -100",
        egui::FontId::proportional(14.0),
        ui.visuals().text_color(),
    );
    painter.text(
        egui::pos2(line.center().x, line.bottom() + 4.0),
        egui::Align2::CENTER_TOP,
        format!("{average:+.1} ms"),
        egui::FontId::proportional(14.0),
        ui.visuals().text_color(),
    );
    painter.text(
        egui::pos2(line.right(), line.bottom() + 4.0),
        egui::Align2::RIGHT_TOP,
        "Late +100 ms",
        egui::FontId::proportional(14.0),
        ui.visuals().text_color(),
    );
}
