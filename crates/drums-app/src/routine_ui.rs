//! An ordered daily practice list. Only time spent playing advances the timer.
use crate::{
    coach::{Run, Step},
    DrumApp, PracticeLoopMode, View,
};
use eframe::egui;
use std::time::Duration;

impl Run {
    fn tick(&mut self, elapsed: Duration) -> bool {
        self.remaining = self.remaining.saturating_sub(elapsed);
        self.remaining.is_zero()
    }
}

impl DrumApp {
    pub fn open_routine(&mut self) {
        self.pause_for_review();
        self.coach.routine_open = true;
        self.coach.routine_error.clear();
        self.coach.search.clear();
    }

    fn start_step(&mut self, index: usize) -> Result<(), String> {
        let step = self.coach.plan.steps[index].clone();
        self.open_library_entry(&step.path)?;
        if self.practice_session.is_none() {
            return Err("No drum track found.".into());
        }
        let t = self.transport.as_mut().unwrap();
        t.set_practice_bpm(step.bpm.into());
        self.configure_loop(PracticeLoopMode::FullTrack);
        self.coach.run = Some(Run {
            index,
            remaining: Duration::from_secs(u64::from(step.minutes.max(1)) * 60),
        });
        self.view = View::Practice;
        self.coach.routine_open = false;
        Ok(())
    }

    pub fn advance_routine(&mut self, elapsed: Duration, ended: bool) {
        let Some(run) = self.coach.run.as_mut() else {
            return;
        };
        if !run.remaining.is_zero() && (run.tick(elapsed) || ended) {
            self.open_routine();
        }
    }
}

pub fn show(app: &mut DrumApp, ctx: &egui::Context) {
    if !app.coach.routine_open {
        return;
    }
    let mut close = false;
    let mut start = None;
    let mut changed = false;
    let dialog = egui::Modal::new("routine_editor".into()).show(ctx, |ui| {
        editor(ui, app, &mut close, &mut start, &mut changed);
    });
    if changed {
        app.coach.routine_error = app
            .save_practice_settings()
            .err()
            .map(|e| e.to_string())
            .unwrap_or_default();
    }
    if let Some(index) = start {
        if let Err(e) = app.start_step(index) {
            app.coach.routine_error = e;
        }
    } else if close || dialog.should_close() {
        if app
            .coach
            .run
            .as_ref()
            .is_some_and(|run| run.remaining.is_zero())
        {
            app.coach.run = None;
            app.configure_loop(PracticeLoopMode::Off);
        }
        app.coach.routine_open = false;
    }
}

fn editor(
    ui: &mut egui::Ui,
    app: &mut DrumApp,
    close: &mut bool,
    start: &mut Option<usize>,
    changed: &mut bool,
) {
    ui.set_width((ui.ctx().screen_rect().width() - 64.).clamp(270., 620.));
    ui.horizontal(|ui| {
        ui.heading("Daily routine");
        let minutes: u64 = app
            .coach
            .plan
            .steps
            .iter()
            .map(|s| u64::from(s.minutes))
            .sum();
        ui.weak(format!("{minutes} min"));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            *close = ui.button("Done").clicked();
        });
    });
    if !app.coach.routine_error.is_empty() {
        ui.colored_label(ui.visuals().error_fg_color, &app.coach.routine_error);
    }
    if let Some(run) = &app.coach.run {
        let finished = run.remaining.is_zero();
        let next = run.index + 1;
        let last = next == app.coach.plan.steps.len();
        if run.remaining.is_zero() {
            ui.strong(if last {
                "Routine complete"
            } else {
                "Exercise complete"
            });
        } else {
            ui.label(format!(
                "Exercise {next} paused. Close this window and press Play to continue."
            ));
        }
        ui.horizontal(|ui| {
            if !last && ui.button("Next exercise").clicked() {
                *start = Some(next);
            }
            if ui
                .button(if last && finished {
                    "Finish"
                } else {
                    "End routine"
                })
                .clicked()
            {
                app.coach.run = None;
                app.configure_loop(PracticeLoopMode::Off);
                *close = true;
            }
        });
    } else {
        ui.label("Add tracks in playing order. Only playing time counts.");
    }
    ui.add_space(6.);
    let editing = app.coach.run.is_none();
    let mut remove = None;
    let mut swap = None;

    let height = ui.ctx().screen_rect().height() * 0.44;
    egui::ScrollArea::vertical()
        .min_scrolled_height(height)
        .max_height(height)
        .show(ui, |ui| {
            let count = app.coach.plan.steps.len();
            for (i, step) in app.coach.plan.steps.iter_mut().enumerate() {
                let entry = app.track_library.iter().find(|e| e.path == step.path);
                ui.separator();
                ui.push_id(i, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        let name = entry.map_or("Missing track", |e| e.display_name.as_str());
                        let text = egui::RichText::new(format!("{}. {name}", i + 1)).strong();
                        if app.coach.run.as_ref().is_some_and(|run| run.index == i) {
                            ui.colored_label(ui.visuals().hyperlink_color, text);
                        } else {
                            ui.label(text).on_hover_text(&step.path);
                        }
                    });
                    ui.horizontal_wrapped(|ui| {
                        ui.add_enabled_ui(editing, |ui| {
                            *changed |= ui
                                .add(
                                    egui::DragValue::new(&mut step.minutes)
                                        .range(1..=120)
                                        .suffix(" min"),
                                )
                                .changed();
                            *changed |= ui
                                .add(
                                    egui::DragValue::new(&mut step.bpm)
                                        .range(20..=300)
                                        .suffix(" BPM"),
                                )
                                .changed();
                        });
                        if editing {
                            if ui.add_enabled(i > 0, egui::Button::new("Up")).clicked() {
                                swap = Some((i, i - 1));
                            }
                            if ui
                                .add_enabled(i + 1 < count, egui::Button::new("Down"))
                                .clicked()
                            {
                                swap = Some((i, i + 1));
                            }
                            if ui.button("Remove").clicked() {
                                remove = Some(i);
                            }
                        }
                    });
                });
            }
        });

    let steps = &mut app.coach.plan.steps;
    if let Some(i) = remove {
        steps.remove(i);
        *changed = true;
    }
    if let Some((a, b)) = swap {
        steps.swap(a, b);
        *changed = true;
    }
    if editing {
        ui.add_space(6.);
        if app
            .track_library
            .iter()
            .all(|row| crate::imports::is_audio(std::path::Path::new(&row.path)))
        {
            ui.weak("Import a MIDI file in Track Library to begin.");
        } else {
            ui.horizontal_wrapped(|ui| {
                egui::ComboBox::from_id_salt("routine_track")
                    .selected_text("+ Add track")
                    .width(210.)
                    .show_ui(ui, |ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut app.coach.search)
                                .hint_text("Search tracks")
                                .desired_width(230.),
                        );
                        let query = app.coach.search.trim().to_lowercase();
                        let mut found = false;
                        for entry in &app.track_library {
                            if crate::imports::is_audio(std::path::Path::new(&entry.path)) {
                                continue;
                            }
                            if !entry.display_name.to_lowercase().contains(&query) {
                                continue;
                            }
                            found = true;
                            if ui
                                .selectable_label(false, &entry.display_name)
                                .on_hover_text(&entry.path)
                                .clicked()
                            {
                                steps.push(Step {
                                    path: entry.path.clone(),
                                    minutes: 5,
                                    bpm: entry.bpm.unwrap_or(90.).round().clamp(20., 300.) as u16,
                                });
                                app.coach.search.clear();
                                *changed = true;
                            }
                        }
                        if !found {
                            ui.weak("No tracks found");
                        }
                    });
                if !steps.is_empty() && ui.button("Start routine").clicked() {
                    *start = Some(0);
                }
            });
            ui.weak("Saved automatically. Starting replaces any unsaved attempt. Press Play when ready.");
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exercise_finishes_even_if_frame_overshoots_deadline() {
        let mut run = Run {
            index: 0,
            remaining: Duration::from_secs(60),
        };
        assert!(!run.tick(Duration::from_secs(59)));
        assert!(run.tick(Duration::from_millis(1050)));
        assert!(run.remaining.is_zero());
    }
}
