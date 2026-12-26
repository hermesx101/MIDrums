//! Keep the heavy drum separator opt-in, including for batch transcription.
use crate::{practice_settings::Quality, stems, DrumApp, LibraryEntry};
use eframe::egui;
use std::path::PathBuf;

pub enum Request {
    Mix { source: PathBuf, target: PathBuf },
    Charts(Vec<LibraryEntry>),
}

pub const LIMIT: &str = "Drum removal is approximate. You may still hear percussion, and other instruments can sound softer.";

pub fn chart_info(ui: &mut egui::Ui) {
    ui.collapsing("How accurate are the charts?", |ui| {
        if crate::stems::has_pro_runtime() {
            ui.label("GPU Pro Pipeline active (Demucs + 6-stem DrumSep + ADTOF + Beat This)");
            ui.weak("Separates drumless backing and 6 kit stems (kick, snare, toms, hi-hat, ride, crash) with real hit velocities and a variable tempo map. Dense cymbals and ghost notes may still need quick ear checks.");
        } else {
            ui.label("Local ADTOF + Hybrid Demucs pipeline");
            ui.weak("AI estimates can miss subtle ghost notes or confuse open hi-hats, rides, and crashes. Use Edit chart to tweak hits.");
        }
    });
}

pub fn confirm(app: &mut DrumApp, ctx: &egui::Context) {
    let Some(request) = &app.imports.removal else {
        return;
    };
    let mut proceed = false;
    let mut cancel = false;
    let installed = stems::installed();
    let pro = stems::has_pro_runtime();
    let modal = egui::Modal::new("confirm_demucs".into()).show(ctx, |ui| {
        ui.set_width(405.);
        ui.heading("Create a drumless mix?");
        ui.label(LIMIT);
        ui.add_space(6.);
        if pro {
            ui.label(
                "GPU separation runtime is ready. Saves both drumless backing and isolated drums.",
            );
        } else if installed {
            ui.label("Demucs is installed. New mixes use additional disk space.");
        } else {
            ui.strong("Optional download · allow 2 GB for setup");
            ui.label("Demucs runs locally. Each mix uses additional disk space.");
        }
        ui.weak("The original recording stays unchanged.");
        if let Request::Charts(rows) = request {
            if rows.len() > 1 {
                ui.label(format!(
                    "This applies to all {} selected tracks.",
                    rows.len()
                ));
            }
            ui.weak("Choose Balanced in Settings to skip drum removal.");
            chart_info(ui);
        }
        ui.add_space(8.);
        let action = if installed {
            "Continue"
        } else {
            "Install and continue"
        };
        ui.horizontal(|ui| {
            cancel = ui.button("Cancel").clicked();
            proceed = ui.button(action).clicked();
        });
    });
    if cancel || modal.should_close() {
        app.imports.removal = None;
    } else if proceed {
        match app.imports.removal.take().unwrap() {
            Request::Mix { source, target } => {
                if app.backing_audio.path() == Some(source.as_path()) && app.separation.is_none() {
                    app.separation = Some(stems::Job::start(source, target));
                    app.backing_audio.error = None;
                }
            }
            Request::Charts(rows) => app.imports.queue_charts(rows, Quality::Enhanced, true),
        }
    }
}
