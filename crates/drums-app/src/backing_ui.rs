//! Shared audio controls for Practice and the live MIDI Monitor.
use crate::{DrumApp, View};
use eframe::egui;

pub(crate) fn settings(app: &mut DrumApp, ui: &mut egui::Ui) {
    if app.backing_audio.preparing() {
        ui.label("Preparing backing track…");
        return;
    }
    let mut choose_audio = false;
    let mut remove_audio = false;
    let mut seek = app.backing_audio.position();
    let duration = app.backing_audio.duration();
    let mut seek_changed = false;
    ui.horizontal_wrapped(|ui| {
        ui.strong("AUDIO BACKING TRACK");
        ui.label(
            app.backing_audio
                .path()
                .and_then(|p| p.file_name())
                .and_then(|p| p.to_str())
                .unwrap_or("Audio"),
        );
        if ui.small_button("Play").clicked() {
            app.backing_audio.play();
        }
        if ui.small_button("Pause").clicked() {
            app.backing_audio.pause();
        }
        if ui.small_button("Stop").clicked() {
            app.backing_audio.stop();
            seek = 0.0;
        }
        ui.monospace(format!("{} / {}", time_text(seek), time_text(duration)));
        seek_changed = ui
            .add_sized(
                [220.0, 20.0],
                egui::Slider::new(&mut seek, 0.0..=duration.max(0.001))
                    .show_value(false)
                    .text("Seek"),
            )
            .changed();
        let mut volume = app.backing_audio.volume();
        if ui
            .add_sized(
                [135.0, 20.0],
                egui::Slider::new(&mut volume, 0.0..=1.0).text("Volume"),
            )
            .changed()
        {
            app.backing_audio.set_volume(volume);
        }
        let mut muted = app.backing_audio.muted();
        if ui.checkbox(&mut muted, "Mute").changed() {
            app.backing_audio.set_muted(muted);
        }
        if ui
            .checkbox(
                &mut app.start_audio_with_practice,
                "Start audio with practice",
            )
            .changed()
        {
            let _ = app.save_practice_settings();
        }
        choose_audio = ui.small_button("Replace Audio").clicked();
        remove_audio = ui.small_button("Remove Audio").clicked();
    });
    if seek_changed {
        seek_audio(app, seek);
    }
    if remove_audio {
        unlink_audio(app);
    }
    if choose_audio {
        choose(app);
    }
}

pub(crate) fn choose(app: &mut DrumApp) {
    let Some(path) = rfd::FileDialog::new()
        .add_filter("Audio", crate::imports::AUDIO_TYPES)
        .set_title("Choose backing track")
        .pick_file()
    else {
        return;
    };
    match app.backing_audio.load(&path) {
        Ok(()) if app.view == View::Practice => {
            remember_audio(app, Some(path));
            if !app.backing_audio.preparing()
                && app.start_audio_with_practice
                && !app.count_in_active
            {
                app.resync_backing_audio();
                if app.transport.as_ref().is_some_and(|t| t.is_playing()) {
                    app.backing_audio.play();
                }
            }
        }
        Ok(()) => {}
        Err(error) => app.backing_audio.error = Some(error),
    }
}

fn remember_audio(app: &mut DrumApp, path: Option<std::path::PathBuf>) {
    if app.view != View::Practice {
        return;
    }
    if let Some(entry) = app
        .track_library
        .iter_mut()
        .find(|e| Some(&e.path) == app.current_library_path.as_ref())
    {
        entry.backing_path = path;
        if !app.save_track_library() {
            app.backing_audio.error = Some(app.status.clone());
        }
    }
}

fn unlink_audio(app: &mut DrumApp) {
    app.backing_audio.unload();
    remember_audio(app, None);
}

fn drum_removal(app: &mut DrumApp, ui: &mut egui::Ui) {
    if app.backing_audio.mix_ready {
        let mut enabled = app.backing_audio.drumless();
        if ui
            .checkbox(&mut enabled, "No drums")
            .on_hover_text(
                "Switch mixes. Some percussion may remain and other instruments may sound softer.",
            )
            .changed()
        {
            app.backing_audio.switch_mix();
        }
    } else if let Some(job) = &app.separation {
        ui.spinner();
        if Some(&job.target) == app.backing_audio.mix.as_ref() {
            ui.weak(&job.status);
        } else {
            ui.weak("Processing another track");
        }
    } else if let (Some(source), Some(target)) =
        (app.backing_audio.path(), app.backing_audio.mix.clone())
    {
        if ui
            .button("Remove drums…")
            .on_hover_text(crate::removal_ui::LIMIT)
            .clicked()
        {
            app.imports.removal = Some(crate::removal_ui::Request::Mix {
                source: source.to_owned(),
                target,
            });
        }
    }
}

pub(crate) fn strip(app: &mut DrumApp, ui: &mut egui::Ui) {
    let mut seek = None;
    let monitor = app.view == View::Monitor;
    if app.backing_audio.is_loaded() {
        ui.horizontal_wrapped(|ui| {
            let audio = &mut app.backing_audio;
            let path = audio.path().unwrap();
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            ui.add_sized(
                [160., 24.],
                egui::Label::new(egui::RichText::new(name).strong()).truncate(),
            )
            .on_hover_text(path.display().to_string());
            if audio.preparing() {
                ui.spinner();
                ui.label("Preparing backing track…");
                if ui.button("Cancel").clicked() {
                    unlink_audio(app);
                }
                return;
            }
            let playing = audio.is_playing();
            if monitor || !app.start_audio_with_practice {
                if ui
                    .button(if playing { "Pause audio" } else { "Play audio" })
                    .clicked()
                {
                    if playing {
                        audio.pause()
                    } else {
                        audio.play()
                    }
                }
                if ui.button("Stop audio").clicked() {
                    audio.stop();
                }
            } else {
                ui.label(if playing {
                    "Playing"
                } else if app.count_in_active {
                    "Count-in"
                } else {
                    "Ready"
                });
            }
            let pos = audio.position();
            let duration = audio.duration();
            ui.monospace(format!("{} / {}", time_text(pos), time_text(duration)));
            let width = (ui.max_rect().width() - 750.).clamp(100., 380.);
            let (rect, response) =
                ui.allocate_exact_size(egui::vec2(width, 24.), egui::Sense::click());
            let response = response.on_hover_text("Seek backing track");
            if response.clicked() {
                if let Some(pointer) = response.interact_pointer_pos() {
                    let seconds =
                        duration * ((pointer.x - rect.left()) / width).clamp(0., 1.) as f64;
                    seek = Some(seconds);
                }
            }
            let fraction = (pos / duration.max(0.001)).clamp(0., 1.) as f32;
            let cursor = rect.left() + fraction * width;
            let accent = ui.visuals().hyperlink_color;
            let dim = ui.visuals().weak_text_color();
            let bars = (width / 3.) as usize;
            for i in 0..bars {
                let x = rect.left() + 3. * i as f32;
                // Preserve narrow transients when many peaks share a pixel column.
                let start = i * audio.peaks.len() / bars;
                let end = ((i + 1) * audio.peaks.len()).div_ceil(bars);
                let peak = audio.peaks[start..end].iter().copied().fold(0f32, f32::max);
                let height = peak * 10. + 1.;
                ui.painter().vline(
                    x,
                    rect.center().y - height..=rect.center().y + height,
                    (1.6, if x <= cursor { accent } else { dim }),
                );
            }
            ui.painter().vline(cursor, rect.y_range(), (2., accent));
            let mut mute = audio.muted();
            if ui.checkbox(&mut mute, "Mute").changed() {
                audio.set_muted(mute);
            }
            let mut volume = audio.volume();
            ui.spacing_mut().slider_width = 84.;
            if ui
                .add(egui::Slider::new(&mut volume, 0.0..=1.).show_value(false))
                .on_hover_text("Backing volume")
                .changed()
            {
                audio.set_volume(volume);
            }
            drum_removal(app, ui);
            ui.menu_button("Track", |ui| {
                if ui.button("Replace audio").clicked() {
                    ui.close_menu();
                    choose(app);
                }
                if ui.button("Remove audio").clicked() {
                    ui.close_menu();
                    unlink_audio(app);
                }
            });
        });
    } else if monitor && ui.button("+ Backing track").clicked() {
        choose(app);
    }
    if let Some(seconds) = seek {
        seek_audio(app, seconds);
    }
    if let Some(message) = app.backing_audio.error.clone() {
        ui.horizontal_wrapped(|ui| {
            ui.colored_label(ui.visuals().error_fg_color, message);
            if ui.button("Dismiss").clicked() {
                app.backing_audio.error = None;
            }
            if !monitor && !app.backing_audio.is_loaded() && ui.button("Clear link").clicked() {
                unlink_audio(app);
            }
        });
    }
}

fn time_text(seconds: f64) -> String {
    format!(
        "{:02}:{:05.2}",
        (seconds / 60.0).floor() as u64,
        seconds % 60.0
    )
}

fn seek_audio(app: &mut DrumApp, seek: f64) {
    if let Err(error) = app.backing_audio.seek(seek) {
        app.backing_audio.error = Some(error);
        return;
    }
    if app.view != View::Practice || !app.start_audio_with_practice {
        return;
    }
    if let Some(transport) = app.transport.as_mut() {
        app.count_in_active = false;
        let midi_seconds = (seek - app.audio_sync_offset_ms / 1_000.0).max(0.0);
        transport.seek(
            transport
                .effective_tick_at_seconds(midi_seconds)
                .min(i64::MAX as u64) as i64,
        );
        app.metronome.sync_to_transport(transport);
        if transport.is_playing() {
            app.backing_audio.play();
        }
        if let Some(session) = app.practice_session.as_mut() {
            session.on_seek_to_tick(transport.current_tick(), transport);
        }
    }
}
