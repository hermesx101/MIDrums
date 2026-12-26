//! Track library browsing and actions. Keep the visible page independent of practice rendering.
use crate::{midi_file_ui::duration_text, DrumApp, LibrarySort, View};
use drums_core::{MidiFile, MidiTiming};
use eframe::egui;

#[derive(Default)]
struct LibraryCardActions {
    practice_path: Option<String>,
    analysis_path: Option<String>,
    sheet_path: Option<String>,
}

pub fn show(app: &mut DrumApp, ui: &mut egui::Ui) {
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        ui.heading("Your tracks");
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button("Daily routine").clicked() {
                app.open_routine();
            }
        });
    });
    if !app.track_library.is_empty() {
        app.reports.poll(&app.session_store, ui.ctx());
        if let Some(message) = app.reports.error() {
            ui.colored_label(ui.visuals().error_fg_color, message);
            if ui.button("Retry loading history").clicked() {
                app.reports = Default::default();
            }
        }
    }
    let previous_sort = app.library_sort;
    ui.horizontal_wrapped(|ui| {
        if !app.track_library.is_empty() && ui.button("+ Add track").clicked() {
            app.imports.open();
        }
        if app.transport.is_some()
            && app.practice_session.is_some()
            && ui.button("Open Practice").clicked()
        {
            app.view = View::Practice;
        }
        if ui
            .add(
                egui::TextEdit::singleline(&mut app.library_search)
                    .hint_text("Search tracks...")
                    .desired_width(260.0),
            )
            .changed()
        {
            app.imports.page = 0;
        }
        ui.label("Sort by:");
        egui::ComboBox::from_id_salt("library_sort")
            .selected_text(app.library_sort.label())
            .show_ui(ui, |ui| {
                for value in [
                    LibrarySort::RecentlyPlayed,
                    LibrarySort::RecentlyAdded,
                    LibrarySort::Name,
                    LibrarySort::Bpm,
                    LibrarySort::Accuracy,
                ] {
                    ui.selectable_value(&mut app.library_sort, value, value.label());
                }
            });
    });
    if previous_sort != app.library_sort {
        app.imports.page = 0;
    }
    crate::import_ui::feedback(app, ui);
    if app.track_library.is_empty() {
        ui.add_space(30.0);
        ui.vertical_centered(|ui| {
            ui.heading("Drop files or folders here");
            ui.label("MIDI, MP3, WAV, FLAC, OGG, M4A, AAC, Opus, WebM, WMA or ZIP");
            if ui.button("+ Add track").clicked() {
                app.imports.open();
            }
        });
        return;
    }

    let entries = app
        .library_index
        .rows(&app.track_library, &app.library_search, app.library_sort);
    const PAGE: usize = 32;
    let pages = entries.len().div_ceil(PAGE);
    let page = &mut app.imports.page;
    *page = (*page).min(pages.saturating_sub(1));
    if pages > 1 {
        ui.horizontal(|ui| {
            if ui
                .add_enabled(*page > 0, egui::Button::new("Previous"))
                .clicked()
            {
                *page -= 1;
            }
            ui.label(format!("Page {} of {pages}", *page + 1));
            if ui
                .add_enabled(*page + 1 < pages, egui::Button::new("Next"))
                .clicked()
            {
                *page += 1;
            }
        });
    }
    let mut actions = LibraryCardActions::default();
    let visible: Vec<_> = entries
        .iter()
        .skip(*page * PAGE)
        .take(PAGE)
        .map(|&index| app.track_library[index].clone())
        .collect();
    for entry in &visible {
        ui.push_id(("track_row", &entry.path), |ui| {
            // Bound only the horizontal dimension. Height remains entirely
            // content-driven, and the page-level ScrollArea handles overflow.
            ui.set_width(ui.available_width());
            library_card(app, ui, entry, &mut actions);
        });
        ui.add_space(8.0);
    }

    track_dialog(app, ui.ctx(), &mut actions);
    if let Some(path) = actions.practice_path {
        match app.open_library_entry(&path) {
            Ok(()) => app.view = View::Practice,
            Err(error) => app.midi_import_error = Some(error),
        }
    }
    if let Some(path) = actions.analysis_path {
        app.analysis_track_path = Some(path);
        app.analysis_session_id = None;
        app.view = View::PerformanceAnalysis;
    }
    if let Some(path) = actions.sheet_path {
        if let Err(error) = app.open_sheet_music(&path) {
            app.midi_import_error = Some(error);
        }
    }
    crate::chart_editor::show(app, ui.ctx());
}

fn library_card(
    app: &mut DrumApp,
    ui: &mut egui::Ui,
    entry: &crate::track_library::LibraryEntry,
    actions: &mut LibraryCardActions,
) {
    let selected = app.library_selected_path.as_deref() == Some(entry.path.as_str());
    let active = app.current_library_path.as_deref() == Some(entry.path.as_str());
    let card_fill = if selected {
        ui.visuals().faint_bg_color.linear_multiply(0.65)
    } else {
        ui.visuals().faint_bg_color
    };
    egui::Frame::group(ui.style())
        .fill(card_fill)
        .stroke(egui::Stroke::new(
            if selected { 2.0_f32 } else { 1.0_f32 },
            if selected {
                app.accent_color()
            } else {
                ui.visuals().widgets.noninteractive.bg_stroke.color
            },
        ))
        .inner_margin(12.0)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());

            ui.horizontal(|ui| {
                let title_width = (ui.available_width() - 42.0).max(80.0);
                let title = ui.add_sized(
                    [title_width, 24.0],
                    egui::Label::new(egui::RichText::new(&entry.display_name).strong().size(18.0))
                        .truncate()
                        .sense(egui::Sense::click()),
                );
                if title.clicked() {
                    app.library_selected_path = Some(entry.path.clone());
                }
                title.on_hover_text("Select track");
                if ui.button("…").on_hover_text("Track options").clicked() {
                    app.library_dialog = Some(TrackDialog {
                        path: entry.path.clone(),
                        page: Page::Options,
                        error: None,
                    });
                }
            });

            ui.add_space(6.0);
            if crate::imports::is_audio(std::path::Path::new(&entry.path)) {
                crate::import_ui::audio_actions(app, ui, entry);
                return;
            }
            ui.horizontal_wrapped(|ui| {
                if entry.draft {
                    let label = entry
                        .path
                        .strip_suffix(".mid")
                        .and_then(|path| path.rsplit_once('.'))
                        .map(|(_, mode)| mode)
                        .filter(|mode| matches!(*mode, "Balanced" | "Enhanced" | "Fast"));
                    ui.strong(
                        label.map_or_else(|| "Draft".to_string(), |mode| format!("{mode} draft")),
                    )
                    .on_hover_text(
                        "Estimated drum hits and tempo in 4/4. Check against the original.",
                    );
                }
                if let Some(audio) = &entry.backing_path {
                    ui.weak("Backing linked")
                        .on_hover_text(audio.display().to_string());
                }
                ui.weak(
                    entry
                        .bpm
                        .map(|value| {
                            if entry.draft {
                                format!("{value:.1} BPM")
                            } else {
                                format!("{value:.0} BPM")
                            }
                        })
                        .unwrap_or_else(|| "N/A BPM".into()),
                );
                ui.separator();
                ui.weak(entry.time_signature.as_deref().unwrap_or("N/A"));
                ui.separator();
                ui.weak(
                    entry
                        .duration_seconds
                        .map(duration_text)
                        .unwrap_or_else(|| "N/A".into()),
                );
                ui.separator();
                ui.weak(format!("{} notes", entry.note_count));
                if entry.likely_drums {
                    ui.colored_label(ui.visuals().hyperlink_color, "LIKELY DRUMS");
                }
                if let Some(history) = app.reports.track(&entry.path) {
                    ui.strong(format!(
                        "Last {:.1}%",
                        history.sessions[0].statistics.accuracy
                    ));
                    ui.weak(format!(
                        "Best {:.1}%  ·  {} sessions",
                        history.best_accuracy,
                        history.sessions.len()
                    ));
                } else if app.reports.ready() {
                    ui.weak("Not practiced yet");
                }
                if active {
                    ui.colored_label(ui.visuals().hyperlink_color, "Active");
                }
            });

            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                if ui.button("Practice").clicked() {
                    actions.practice_path = Some(entry.path.clone());
                }
                if ui.button("Performance Analysis").clicked() {
                    actions.analysis_path = Some(entry.path.clone());
                }
                if ui.button("Sheet Music").clicked() {
                    actions.sheet_path = Some(entry.path.clone());
                }
                if ui.button("Edit MIDI").clicked() {
                    match crate::chart_editor::Editor::open(entry) {
                        Ok(editor) => app.imports.editor = Some(editor),
                        Err(e) => app.midi_import_error = Some(e),
                    }
                }
                if ui.button("Save MIDI…").clicked() {
                    let stem = std::path::Path::new(&entry.display_name)
                        .file_stem()
                        .unwrap_or_default()
                        .to_string_lossy();
                    if let Some(path) = rfd::FileDialog::new()
                        .add_filter("MIDI", &["mid"])
                        .set_file_name(format!("{stem} drums.mid"))
                        .save_file()
                    {
                        if path != std::path::Path::new(&entry.path) {
                            if let Err(e) = std::fs::copy(&entry.path, path) {
                                app.midi_import_error = Some(e.to_string());
                            }
                        }
                    }
                }
                egui::CollapsingHeader::new("Details")
                    .default_open(false)
                    .show(ui, |ui| {
                        ui.monospace(format!(
                            "Filename: {}",
                            std::path::Path::new(&entry.path)
                                .file_name()
                                .and_then(|value| value.to_str())
                                .unwrap_or("Unknown")
                        ));
                        ui.monospace(format!("Path: {}", entry.path));
                        show_details(ui, &entry.path);
                    });
            });
        });
}

pub(super) struct TrackDialog {
    path: String,
    page: Page,
    error: Option<String>,
}

enum Page {
    Options,
    Rename(String),
    Remove,
}

fn track_dialog(app: &mut DrumApp, ctx: &egui::Context, actions: &mut LibraryCardActions) {
    let Some(mut dialog) = app.library_dialog.take() else {
        return;
    };
    // Imports and sorting can change row positions while the dialog is open.
    let Some(entry) = app.track_library.iter().find(|e| e.path == dialog.path) else {
        return;
    };
    let mut close = false;
    let mut save = false;
    let modal = egui::Modal::new("track_options".into()).show(ctx, |ui| {
        ui.set_width((ctx.screen_rect().width() - 64.).clamp(160., 400.));
        let title = egui::RichText::new(&entry.display_name).heading().strong();
        ui.add(egui::Label::new(title).truncate()).on_hover_text(&entry.display_name);
        let path = egui::RichText::new(&entry.path).weak();
        ui.add(egui::Label::new(path).truncate()).on_hover_text(&entry.path);
        ui.separator();
        match &mut dialog.page {
            Page::Options => {
                if !crate::imports::is_audio(std::path::Path::new(&entry.path)) {
                    ui.horizontal_wrapped(|ui| {
                        for (label, target) in [
                            ("Practice", &mut actions.practice_path),
                            ("Performance Analysis", &mut actions.analysis_path),
                            ("Sheet Music", &mut actions.sheet_path),
                        ] {
                            if ui.button(label).clicked() {
                                *target = Some(entry.path.clone());
                                close = true;
                            }
                        }
                    });
                }
                if entry.draft && entry.backing_path.is_some() {
                    ui.collapsing("Create another version", |ui| {
                        use crate::practice_settings::Quality;
                        ui.weak("ADTOF · Noncommercial use only");
                        for quality in [Quality::Fast, Quality::Balanced, Quality::Enhanced] {
                            if entry.path.ends_with(&crate::imports::chart_suffix(quality)) {
                                continue;
                            }
                            let label = match quality {
                                Quality::Enhanced if crate::stems::has_pro_runtime() => "Enhanced · drumless + kit separation",
                                Quality::Enhanced => "Enhanced · includes drum removal (2 GB setup)",
                                _ => quality.label(),
                            };
                            if ui.button(label).clicked() {
                                app.imports.reprocess(entry, quality);
                                close = true;
                            }
                        }
                    });
                }
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Rename").clicked() {
                        dialog.page = Page::Rename(entry.display_name.clone());
                    }
                    if ui.button("Show File Location").clicked() {
                        if let Some(parent) = std::path::Path::new(&entry.path).parent() {
                            let program = match std::env::consts::OS {
                                "windows" => "explorer",
                                "macos" => "open",
                                _ => "xdg-open",
                            };
                            match std::process::Command::new(program).arg(parent).spawn() {
                                Ok(_) => close = true,
                                Err(e) => dialog.error = Some(e.to_string()),
                            }
                        }
                    }
                });
                ui.separator();
                ui.horizontal_wrapped(|ui| {
                    close |= ui.button("Cancel").clicked();
                    if ui.button("Remove from Library").clicked() {
                        dialog.page = Page::Remove;
                    }
                });
            }
            Page::Rename(name) => {
                ui.label("Display name");
                ui.text_edit_singleline(name);
                ui.horizontal(|ui| {
                    close = ui.button("Cancel").clicked();
                    save = ui.add_enabled(!name.trim().is_empty(), egui::Button::new("Save Rename")).clicked();
                });
            }
            Page::Remove => {
                ui.label("Remove this track from your library? Your files and practice history will be kept.");
                ui.horizontal(|ui| {
                    close = ui.button("Cancel").clicked();
                    save = ui.button("Remove").clicked();
                });
            }
        }
        if let Some(message) = &dialog.error {
            ui.colored_label(ui.visuals().error_fg_color, message);
        }
    });
    if close || modal.should_close() {
        return;
    }
    if save {
        let name = match &dialog.page {
            Page::Rename(name) => Some(name.trim()),
            Page::Remove => None,
            Page::Options => unreachable!(),
        };
        match crate::track_library::edit_entry(
            &mut app.track_library,
            &dialog.path,
            name,
            crate::track_library::save,
        ) {
            Ok(()) => {
                app.library_index.invalidate();
                if name.is_none() && app.library_selected_path.as_deref() == Some(&dialog.path) {
                    app.library_selected_path = None;
                }
                ctx.request_repaint();
                return;
            }
            Err(e) => dialog.error = Some(format!("Could not save the library. {e}")),
        }
    }
    app.library_dialog = Some(dialog);
}

// Store only the displayed strings, never a second copy of the MIDI notes.
// The enclosing row ID already includes the source path.
type Details = Vec<(&'static str, String)>;

fn show_details(ui: &mut egui::Ui, path: &str) {
    use std::sync::Arc;
    let id = ui.make_persistent_id("details");
    let cached = ui.data(|data| data.get_temp::<Arc<Result<Details, String>>>(id));
    let details = cached.unwrap_or_else(|| {
        let result = Arc::new(
            MidiFile::from_path(path)
                .map(|file| describe(&file))
                .map_err(|e| e.to_string()),
        );
        ui.data_mut(|data| data.insert_temp(id, result.clone()));
        result
    });
    match details.as_ref() {
        Ok(rows) => {
            egui::Grid::new("midi_file_metadata")
                .num_columns(2)
                .spacing([24., 4.])
                .show(ui, |ui| {
                    for (label, value) in rows {
                        ui.label(*label);
                        ui.monospace(value);
                        ui.end_row();
                    }
                });
        }
        Err(message) => {
            ui.colored_label(ui.visuals().error_fg_color, message);
        }
    }
    if ui.small_button("Refresh details").clicked() {
        ui.data_mut(|data| data.remove::<Arc<Result<Details, String>>>(id));
    }
}

fn describe(file: &MidiFile) -> Details {
    let mut tempo = file
        .tempo_events
        .first()
        .map(|t| format!("{:.1} BPM", t.bpm()))
        .unwrap_or_else(|| "Not specified".into());
    if file.tempo_events.len() > 1 {
        tempo.push_str(" (tempo changes present)");
    }
    let mut meter = file
        .time_signature_events
        .first()
        .map(|s| format!("{}/{}", s.numerator, s.denominator()))
        .unwrap_or_else(|| "Not specified".into());
    if file.time_signature_events.len() > 1 {
        meter.push_str(" (changes present)");
    }
    vec![
        ("Format", file.format.label().into()),
        ("Tracks", file.tracks.len().to_string()),
        ("Timing", timing_text(file.timing)),
        ("Tempo", tempo),
        ("Time signature", meter),
        (
            "Duration",
            file.duration_seconds
                .map(duration_text)
                .unwrap_or_else(|| "Not available".into()),
        ),
    ]
}

fn timing_text(timing: MidiTiming) -> String {
    match timing {
        MidiTiming::TicksPerQuarter(ticks) => format!("{ticks} ticks per quarter note"),
        MidiTiming::Timecode {
            frames_per_second,
            ticks_per_frame,
        } => format!("SMPTE: {frames_per_second} fps, {ticks_per_frame} ticks/frame"),
    }
}

#[cfg(test)]
mod tests;
