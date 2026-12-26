//! One optional review surface shared by Practice and saved sessions.
use crate::{
    coach::{Limb, Panel},
    DrumApp,
};
use drums_core::{coach::Counts, DrumComponent};
use eframe::egui::{self, Color32, RichText, Ui};
use std::{collections::BTreeMap, sync::mpsc::TryRecvError};

pub fn show(app: &mut DrumApp, ctx: &egui::Context) {
    let Some(mut panel) = app.coach.panel.take() else {
        return;
    };
    if let Some(rx) = &panel.loading {
        match rx.try_recv() {
            Ok(Ok(review)) => {
                panel.suggestion = review.suggestion();
                panel.selected = panel.suggestion;
                panel.data = review;
                panel.loading = None;
            }
            Ok(Err(e)) => {
                panel.error = e;
                panel.loading = None;
            }
            Err(TryRecvError::Disconnected) => {
                panel.error = "Could not load session.".into();
                panel.loading = None;
            }
            Err(TryRecvError::Empty) => {}
        }
    }
    let mut close = false;
    let dialog = egui::Modal::new("practice_review".into()).show(ctx, |ui| {
        header(ui, &mut close, panel.saved);
        let height = ctx.screen_rect().height() * 0.72;
        egui::ScrollArea::vertical()
            .min_scrolled_height(height)
            .max_height(height)
            .show(ui, |ui| contents(ui, app, &mut panel, &mut close));
    });
    if !close && !dialog.should_close() {
        app.coach.panel = Some(panel);
    }
}

fn header(ui: &mut Ui, close: &mut bool, saved: bool) {
    ui.set_width((ui.ctx().screen_rect().width() - 64.).clamp(260., 610.));
    ui.horizontal(|ui| {
        ui.heading("Timing by bar");
        ui.weak(if saved {
            "Saved session"
        } else {
            "Current session"
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            *close = ui.button("Done").clicked();
        });
    });
    ui.add_space(6.);
}

fn contents(ui: &mut Ui, app: &mut DrumApp, panel: &mut Panel, close: &mut bool) {
    if !panel.error.is_empty() {
        ui.colored_label(ui.visuals().error_fg_color, &panel.error);
    }
    if panel.loading.is_some() {
        ui.spinner();
        return;
    }
    if panel.data.bars.is_empty() {
        if panel.error.is_empty() {
            ui.label("Play a few bars with your kit to see timing and suggested loops.");
        }
        return;
    }
    ui.horizontal_wrapped(|ui| {
        if let Some(bar) = panel.suggestion {
            let c = panel.data.bars[&bar];
            ui.strong(format!("Try bar {bar} again"));
            ui.weak(format!(
                "{} of {} targets need work",
                c.total - c.good,
                c.total
            ));
            if panel.selected != Some(bar) && ui.link("Select").clicked() {
                panel.selected = Some(bar);
                panel.reveal_selection = true;
            }
        } else {
            ui.strong("All scored targets were on time.");
        }
    });
    ui.add_space(5.);
    heatmap(ui, panel);
    if let Some(bar) = panel.selected {
        let score = panel.data.bars[&bar];
        ui.horizontal_wrapped(|ui| {
            if ui
                .button(format!("Loop bar {bar}"))
                .on_hover_text("Start a new attempt at this bar. Press Play when ready.")
                .clicked()
            {
                match app.focus_bar(&panel.path, bar, panel.saved) {
                    Ok(()) => *close = true,
                    Err(e) => panel.error = e,
                }
            }
            ui.label(summary(score));
        });
        ui.weak("Looping starts a new attempt and clears any unsaved results.");
    }
    ui.add_space(8.);
    ui.separator();
    ui.add_space(5.);
    ui.strong("Where to focus");
    ui.weak("Lowest on-time rate in each group. Timing is averaged over correct hits.");
    let mut limbs = BTreeMap::<Limb, Counts>::new();
    for (drum, counts) in &panel.data.drums {
        if let Some(limb) = app.coach.plan.limbs.get(drum) {
            limbs.entry(*limb).or_default().merge(*counts);
        }
    }
    egui::Grid::new("focus_rows")
        .num_columns(4)
        .spacing([16., 5.])
        .show(ui, |ui| {
            for title in ["Group", "Focus", "On time", "Timing"] {
                ui.weak(title);
            }
            ui.end_row();
            weakest(
                ui,
                "Instrument",
                panel.data.drums.iter().map(|(k, v)| (k.as_str(), *v)),
            );
            weakest(
                ui,
                "Subdivision",
                panel.data.subdivisions.iter().map(|(k, v)| (*k, *v)),
            );
            weakest(ui, "Limb", limbs.iter().map(|(k, v)| (k.label(), *v)));
        });
    if limbs.is_empty() {
        ui.weak("Assign limbs below to include hand and foot feedback.");
    }
    ui.add_space(4.);
    ui.collapsing("Drum details and limb assignments",|ui|{
                ui.label("MIDI identifies pads only. Leave alternating hands unassigned. Assignments apply across tracks.");
                if assignments(ui,&panel.data.drums,&mut app.coach.plan.limbs) {
                    if let Err(e)=app.save_practice_settings(){panel.error=e.to_string();}
                }
            });
    ui.collapsing("All subdivisions", |ui| {
        for (name, c) in &panel.data.subdivisions {
            ui.label(format!(
                "{name}   ·   {:.0}% on time   ·   {}",
                c.percent(),
                summary(*c)
            ));
        }
    });
}

pub fn tempo(ui: &mut Ui, app: &mut DrumApp) {
    let ramp = &mut app.coach.ramp;
    let loaded = app.backing_audio.is_loaded();
    if ui
        .add_enabled(
            !loaded,
            egui::Checkbox::new(&mut ramp.enabled, "Increase tempo automatically"),
        )
        .changed()
    {
        ramp.reset();
    }
    if loaded {
        ui.weak("Unload backing audio to enable automatic tempo changes.");
    } else if ramp.enabled {
        ui.horizontal(|ui| {
            ui.label("Raise by");
            ui.add(
                egui::DragValue::new(&mut ramp.step)
                    .range(1..=10)
                    .suffix(" BPM"),
            );
        });
        ui.label("Start below the original tempo and loop a section. Two passes at 90% on time raise the tempo by one step.");
    }
}

fn summary(c: Counts) -> String {
    format!(
        "{} early   {} late   {} missed   {} wrong",
        c.early, c.late, c.missed, c.wrong
    )
}

fn timing(c: Counts) -> String {
    match c.mean() {
        None => "No hits".into(),
        Some(v) if v.abs() < 0.5 => "Centered".into(),
        Some(v) => format!(
            "{:.0} ms {}",
            v.abs(),
            if v < 0. { "early" } else { "late" }
        ),
    }
}

fn weakest<'a>(ui: &mut Ui, group: &str, rows: impl Iterator<Item = (&'a str, Counts)>) {
    if let Some((name, c)) = rows.min_by(|a, b| {
        a.1.percent()
            .total_cmp(&b.1.percent())
            .then(b.1.total.cmp(&a.1.total))
    }) {
        ui.label(group);
        ui.strong(name);
        ui.label(format!("{}/{}", c.good, c.total))
            .on_hover_text(summary(c));
        ui.label(timing(c));
        ui.end_row();
    }
}

fn assignments(
    ui: &mut Ui,
    drums: &BTreeMap<DrumComponent, Counts>,
    map: &mut BTreeMap<DrumComponent, Limb>,
) -> bool {
    let mut changed = false;
    for (&drum, c) in drums {
        ui.horizontal_wrapped(|ui| {
            let old = map.get(&drum).copied();
            let mut choice = old;
            egui::ComboBox::from_id_salt(("limb", drum))
                .selected_text(choice.map_or("Unassigned", Limb::label))
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut choice, None, "Unassigned");
                    for limb in [
                        Limb::LeftHand,
                        Limb::RightHand,
                        Limb::LeftFoot,
                        Limb::RightFoot,
                    ] {
                        ui.selectable_value(&mut choice, Some(limb), limb.label());
                    }
                });
            if choice != old {
                changed = true;
                if let Some(limb) = choice {
                    map.insert(drum, limb);
                } else {
                    map.remove(&drum);
                }
            }
            ui.strong(drum.as_str());
            ui.label(format!(
                "{}/{} on time   ·   {}",
                c.good,
                c.total,
                timing(*c)
            ))
            .on_hover_text(summary(*c));
        });
    }
    changed
}

fn heatmap(ui: &mut Ui, p: &mut Panel) {
    let early = crate::readable(ui, Color32::from_rgb(92, 175, 247));
    let late = crate::readable(ui, Color32::from_rgb(247, 163, 77));
    let neutral = ui.visuals().text_color();
    ui.horizontal_wrapped(|ui| {
        ui.strong("Average timing");
        ui.colored_label(early, "Early");
        ui.colored_label(late, "Late");
        ui.weak("— No correct hits");
    });
    let cols = ((ui.available_width() - 12.) / 62.).floor().max(1.) as usize;
    let last = *p.data.bars.last_key_value().unwrap().0;
    let rows = (last as usize).div_ceil(cols);
    let mut area = egui::ScrollArea::vertical()
        .id_salt("timing_map")
        .min_scrolled_height(158.)
        .max_height(158.);
    if std::mem::take(&mut p.reveal_selection) {
        let row = (p.selected.unwrap_or(1) as usize - 1) / cols;
        area = area.vertical_scroll_offset(
            row.saturating_sub(1) as f32 * (46. + ui.spacing().item_spacing.y),
        );
    }
    area.show_rows(ui, 46., rows, |ui, range| {
        for row in range {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 3.;
                for bar in (row * cols + 1)..=((row + 1) * cols).min(last as usize) {
                    let bar = bar as u64;
                    let Some(&score) = p.data.bars.get(&bar) else {
                        ui.add_sized(
                            [59., 46.],
                            egui::Label::new(RichText::new(bar.to_string()).weak()),
                        );
                        continue;
                    };
                    let mean = score.mean().unwrap_or_default();
                    let color = if mean.abs() < 0.5 {
                        neutral
                    } else if mean < 0. {
                        early
                    } else {
                        late
                    };
                    let text = score
                        .mean()
                        .map_or_else(|| "—".into(), |ms| format!("{ms:+.0} ms"));
                    let fill =
                        color.gamma_multiply(0.07 + 0.30 * (mean.abs() / 80.).min(1.) as f32);
                    let mut button = egui::Button::new(
                        RichText::new(format!("{bar}\n{text}"))
                            .color(neutral)
                            .size(13.),
                    )
                    .fill(fill);
                    if p.selected == Some(bar) {
                        button =
                            button.stroke(egui::Stroke::new(1.5_f32, ui.visuals().hyperlink_color));
                    }
                    if ui
                        .add_sized([59., 46.], button)
                        .on_hover_text(format!(
                            "Bar {bar}   ·   {}\n{}",
                            timing(score),
                            summary(score)
                        ))
                        .clicked()
                    {
                        p.selected = Some(bar);
                    }
                }
            });
        }
    });
    ui.add_space(6.);
}
