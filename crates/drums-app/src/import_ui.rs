//! Import dialog, queue and library updates. Workers never mutate app state.
use crate::{
    imports::{self, Event},
    practice_settings::Quality,
    removal_ui::Request,
    DrumApp, LibraryEntry, View,
};
use eframe::egui;
use std::{
    collections::VecDeque,
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver, TryRecvError},
};

enum Task {
    Files(Vec<PathBuf>),
    Chart {
        audio: LibraryEntry,
        quality: Quality,
        allow_removal: bool,
    },
}

#[derive(Default, Clone, Copy, PartialEq)]
enum AddPage {
    #[default]
    Find,
    Import,
    Generate,
}

#[derive(Default)]
pub struct ImportUi {
    pub editor: Option<crate::chart_editor::Editor>,
    open: bool,
    finder: crate::track_sources::Finder,
    add_page: AddPage,
    audio: Option<PathBuf>,
    mode: Option<Quality>,
    pub removal: Option<Request>,
    pub page: usize,
    queue: VecDeque<Task>,
    events: Option<Receiver<Event>>,
    status: String,
    errors: Vec<String>,
    active_chart: Option<String>,
    single_lesson: Option<String>,
    count: usize,
    complete: bool,
}

impl ImportUi {
    pub fn open(&mut self) {
        self.open = true;
        self.add_page = AddPage::Find;
        self.finder.focus_on_open = true;
    }

    fn push(&mut self, task: Task) {
        if self.events.is_none() && self.queue.is_empty() {
            self.errors.clear();
            self.count = 0;
            self.complete = false;
        }
        self.queue.push_back(task);
    }

    fn request_charts(&mut self, rows: Vec<LibraryEntry>, quality: Quality) {
        if quality == Quality::Enhanced
            && !crate::stems::has_pro_runtime()
            && rows.iter().any(|row| {
                !crate::stems::mix_path(Path::new(&row.path)).is_some_and(|p| p.is_file())
                    || !crate::stems::drums_path(Path::new(&row.path)).is_some_and(|p| p.is_file())
            })
        {
            self.removal = Some(Request::Charts(rows));
        } else {
            self.queue_charts(rows, quality, crate::stems::has_pro_runtime());
        }
    }

    pub fn queue_charts(&mut self, rows: Vec<LibraryEntry>, quality: Quality, allow_removal: bool) {
        for row in rows {
            self.push(Task::Chart {
                audio: row,
                quality,
                allow_removal,
            });
        }
    }

    pub fn reprocess(&mut self, entry: &LibraryEntry, quality: Quality) {
        if let Some(source) = &entry.backing_path {
            let mut audio = entry.clone();
            audio.path = source.to_string_lossy().into_owned();
            if !self.queued(&audio.path) {
                self.request_charts(vec![audio], quality);
            }
        }
    }

    fn queued(&self, path: &str) -> bool {
        self.active_chart.as_deref() == Some(path)
            || self
                .queue
                .iter()
                .any(|t| matches!(t, Task::Chart { audio, .. } if audio.path == path))
    }

    fn start(&mut self, task: Task) {
        let (tx, rx) = mpsc::channel();
        self.events = Some(rx);
        self.single_lesson = None;
        self.status = "Preparing…".into();
        self.active_chart = match &task {
            Task::Chart { audio, .. } => Some(audio.path.clone()),
            _ => None,
        };
        std::thread::spawn(move || match task {
            Task::Files(paths) => imports::scan(paths, tx),
            Task::Chart {
                audio,
                quality,
                allow_removal,
            } => {
                let name = audio.display_name.clone();
                if let Err(e) = imports::chart(audio, quality, allow_removal, &tx) {
                    let _ = tx.send(Event::Error(format!("{name} · {e}")));
                }
            }
        });
    }
}

fn enqueue(app: &mut DrumApp, files: Vec<PathBuf>) {
    if files.is_empty() {
        return;
    }
    app.imports.open = false;
    app.imports.page = 0;
    app.navigate_away_from_practice(View::TrackLibrary);
    app.library_search.clear();
    app.midi_import_error = None;
    app.imports.push(Task::Files(files));
}

fn merge(library: &mut Vec<LibraryEntry>, mut row: LibraryEntry) {
    // A completed draft replaces only its own audio placeholder.
    if row.draft {
        if let Some(index) = library
            .iter()
            .position(|old| Some(Path::new(&old.path)) == row.backing_path.as_deref())
        {
            row.display_name = library.remove(index).display_name;
        }
    }
    if let Some(old) = library.iter_mut().find(|e| e.path == row.path) {
        if old.backing_path.is_none() {
            old.backing_path = row.backing_path;
        }
    } else if !library
        .iter()
        .any(|e| e.backing_path.as_deref() == Some(Path::new(&row.path)))
    {
        library.push(row);
    }
}

pub fn update(app: &mut DrumApp, ctx: &egui::Context) {
    let dropped = ctx.input(|i| {
        i.raw
            .dropped_files
            .iter()
            .filter_map(|f| f.path.clone())
            .collect::<Vec<_>>()
    });
    enqueue(app, dropped);
    let state = &mut app.imports;
    if state.events.is_none() && app.separation.is_none() {
        if let Some(task) = state.queue.pop_front() {
            state.start(task);
        }
    }
    let mut save = false;
    if let Some(rx) = &state.events {
        ctx.request_repaint_after(std::time::Duration::from_millis(100));
        for _ in 0..128 {
            match rx.try_recv() {
                Ok(Event::Status(text)) => state.status = text,
                Ok(Event::Error(error)) => state.errors.push(error),
                Ok(Event::Entry(row)) => {
                    if !row.draft
                        || app.track_library.iter().any(|e| {
                            Some(Path::new(&e.path)) == row.backing_path.as_deref()
                                || (e.backing_path.is_some() && e.backing_path == row.backing_path)
                        })
                    {
                        if state.count == 0
                            && !row.draft
                            && !imports::is_audio(Path::new(&row.path))
                            && row.likely_drums
                        {
                            state.single_lesson = Some(row.path.clone());
                        }
                        app.library_selected_path = Some(row.path.clone());
                        merge(&mut app.track_library, row);
                        state.count += 1;
                        save = true;
                    }
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    state.events = None;
                    state.active_chart = None;
                    state.complete = state.queue.is_empty();
                    state.status.clear();
                    break;
                }
            }
        }
    }
    let open = if state.complete {
        state.single_lesson.take().filter(|_| {
            state.count == 1 && state.errors.is_empty() && app.view == View::TrackLibrary
        })
    } else {
        None
    };
    if save && !app.save_track_library() {
        app.midi_import_error = Some(app.status.clone());
    } else if let Some(path) = open {
        match app.open_library_entry(&path) {
            Ok(()) => app.view = View::Practice,
            Err(e) => app.midi_import_error = Some(e),
        }
    }
}

pub fn feedback(app: &mut DrumApp, ui: &mut egui::Ui) {
    let state = &mut app.imports;
    if state.events.is_some() || !state.queue.is_empty() {
        ui.horizontal_wrapped(|ui| {
            ui.spinner();
            ui.label(if state.status.is_empty() {
                "Waiting for audio processing"
            } else {
                &state.status
            });
            if !state.queue.is_empty() {
                ui.weak(format!("{} queued", state.queue.len()));
            }
        });
    } else if state.complete {
        ui.horizontal(|ui| {
            ui.weak(if state.count == 1 {
                "1 track processed".into()
            } else {
                format!("{} tracks processed", state.count)
            });
            if ui.small_button("Dismiss").clicked() {
                state.complete = false;
                state.errors.clear();
            }
        });
    }
    for error in state.errors.iter().take(3) {
        ui.colored_label(ui.visuals().error_fg_color, error);
    }
    if state.errors.len() > 3 {
        ui.weak(format!("{} more errors", state.errors.len() - 3));
    }
    if let Some(e) = &app.midi_import_error {
        ui.colored_label(ui.visuals().error_fg_color, e);
    }
}

pub fn dialog(app: &mut DrumApp, ctx: &egui::Context) {
    if !app.imports.open {
        return;
    }
    let mut files = None;
    let mut close = false;
    let mut generate = false;
    let modal = egui::Modal::new("import_tracks".into()).show(ctx, |ui| {
        ui.set_width((ctx.screen_rect().width() - 64.).clamp(260., 510.));
        ui.horizontal(|ui| {
            ui.heading("Add track");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                close = ui.button("Close").clicked();
            });
        });
        ui.add_space(6.);
        ui.horizontal_wrapped(|ui| {
            for (view, label) in [
                (AddPage::Find, "Find tracks"),
                (AddPage::Import, "Import files"),
                (AddPage::Generate, "Generate MIDI"),
            ] {
                let selected = app.imports.add_page == view;
                let response = ui.add(
                    egui::Button::new(egui::RichText::new(label).color(if selected {
                        ui.visuals().hyperlink_color
                    } else {
                        ui.visuals().text_color()
                    }))
                    .frame(false),
                );
                if selected {
                    ui.painter().hline(
                        response.rect.x_range(),
                        response.rect.bottom(),
                        egui::Stroke::new(2.0_f32, ui.visuals().hyperlink_color),
                    );
                }
                if response.clicked() {
                    app.imports.add_page = view;
                    app.imports.finder.focus_on_open = view == AddPage::Find;
                }
            }
        });
        ui.add_space(8.);
        egui::ScrollArea::vertical()
            .id_salt(app.imports.add_page as u8)
            .max_height((ctx.screen_rect().height() - 210.).max(135.))
            .auto_shrink([false, true])
            .show(ui, |ui| match app.imports.add_page {
                AddPage::Find => app.imports.finder.show(ui),
                AddPage::Import => {
                    ui.strong("Drop files or folders here");
                    ui.weak("MIDI, MP3, WAV, FLAC, OGG, M4A, AAC, Opus, WebM, WMA and ZIP packs");
                    ui.add_space(8.);
                    ui.label(
                        "Choose matching MIDI and audio files together to link them automatically.",
                    );
                }
                AddPage::Generate => {
                    generate_options(app, ui);
                }
            });
        ui.add_space(6.);
        if app.imports.add_page != AddPage::Find {
            ui.horizontal_wrapped(|ui| {
                if app.imports.add_page == AddPage::Generate {
                    generate = ui
                        .add_enabled(
                            app.imports.audio.is_some(),
                            egui::Button::new("Generate MIDI"),
                        )
                        .clicked();
                } else {
                    if ui.button("Choose files…").clicked() {
                        files = rfd::FileDialog::new()
                            .add_filter("Music and packs", imports::TYPES)
                            .pick_files();
                    }
                    if ui.button("Choose folder…").clicked() {
                        files = rfd::FileDialog::new().pick_folder().map(|path| vec![path]);
                    }
                }
            });
        }
    });
    if generate {
        if let Some(path) = app.imports.audio.clone() {
            match imports::audio_entry(path) {
                Ok(row) => {
                    app.midi_import_error = None;
                    merge(&mut app.track_library, row.clone());
                    app.save_track_library();
                    app.library_search.clear();
                    app.imports.page = 0;
                    if !app.imports.queued(&row.path) {
                        app.imports
                            .request_charts(vec![row], app.imports.mode.unwrap_or(app.quality));
                    }
                }
                Err(e) => app.midi_import_error = Some(e),
            }
            app.navigate_away_from_practice(View::TrackLibrary);
        }
    }
    if let Some(paths) = files {
        enqueue(app, paths);
    } else if close || generate || modal.should_close() {
        app.imports.open = false;
    }
    if !app.imports.open {
        app.imports.mode = None;
    }
}

fn generate_options(app: &mut DrumApp, ui: &mut egui::Ui) {
    ui.strong("Audio recording");
    ui.add_space(5.);
    ui.horizontal_wrapped(|ui| {
        if ui.button("Choose audio…").clicked() {
            if let Some(path) = rfd::FileDialog::new()
                .add_filter("Audio", imports::AUDIO_TYPES)
                .pick_file()
            {
                app.imports.audio = Some(path);
            }
        }
        if !app.track_library.is_empty() {
            egui::ComboBox::from_id_salt("audio_library")
                .selected_text("From library")
                .show_ui(ui, |ui| {
                    let mut library = std::collections::BTreeSet::new();
                    for row in &app.track_library {
                        if imports::is_audio(Path::new(&row.path)) {
                            library.insert(PathBuf::from(&row.path));
                        }
                        if let Some(path) = &row.backing_path {
                            library.insert(path.clone());
                        }
                    }
                    if library.is_empty() {
                        ui.weak("No audio in your library yet.");
                    }
                    for path in library {
                        let label = path
                            .file_name()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .into_owned();
                        ui.selectable_value(&mut app.imports.audio, Some(path.clone()), label)
                            .on_hover_text(path.display().to_string());
                    }
                });
        }
    });
    if let Some(path) = &app.imports.audio {
        ui.label(path.file_name().unwrap_or_default().to_string_lossy());
    }
    ui.horizontal_wrapped(|ui| {
        ui.label("Quality");
        let choice = app.imports.mode.get_or_insert(app.quality);
        for mode in [Quality::Fast, Quality::Balanced, Quality::Enhanced] {
            ui.selectable_value(choice, mode, mode.label());
        }
    });
    disclaimer(ui, app.imports.mode.unwrap_or(app.quality));
}

fn disclaimer(ui: &mut egui::Ui, quality: Quality) {
    ui.label("AI estimates can miss hits or choose the wrong drum. Review the MIDI before using it for scoring.");
    ui.weak(if crate::stems::has_pro_runtime() {
        if quality == Quality::Enhanced {
            "GPU Pro mode: creates drumless backing, 6 kit stems, real velocities, and variable tempo map."
        } else {
            "Fast and Balanced skip drum removal. Choose Enhanced for drumless backing + 6-stem transcription."
        }
    } else if quality == Quality::Enhanced {
        "Uses isolated drums. Creating a new mix needs the optional Demucs setup (about 2 GB)."
    } else {
        "Fast and Balanced share a local setup of about 151 MB."
    });
    ui.hyperlink_to(
        "ADTOF Frame_RNN · noncommercial use only",
        "https://huggingface.co/thebluescreen/adtof-drums-onnx",
    );
    crate::removal_ui::chart_info(ui);
}

pub fn audio_actions(app: &mut DrumApp, ui: &mut egui::Ui, entry: &LibraryEntry) {
    ui.horizontal_wrapped(|ui| {
        ui.weak("Audio");
        if let Some(seconds) = entry.duration_seconds {
            ui.weak(format!(
                "{}:{:02}",
                seconds as u64 / 60,
                seconds as u64 % 60
            ));
        }
        if ui
            .button("Free play")
            .on_hover_text("Play along or remove drums in MIDI Monitor")
            .clicked()
        {
            app.navigate_away_from_practice(View::Monitor);
            app.backing_audio.unload();
            if let Err(e) = app.backing_audio.load(&entry.path) {
                app.backing_audio.error = Some(e);
            }
        }
        if app.imports.queued(&entry.path) {
            ui.label("Chart queued");
        } else {
            ui.menu_button("Generate MIDI", |ui| chart_menu(app, ui, entry));
        }
    });
}

fn chart_menu(app: &mut DrumApp, ui: &mut egui::Ui, entry: &LibraryEntry) {
    ui.set_width(305.);
    ui.strong("Transcribe audio on this computer");
    ui.label(format!(
        "{} · Draft MIDI and sheet music",
        app.quality.label()
    ));
    disclaimer(ui, app.quality);
    if ui.button("Create chart").clicked() {
        app.imports.request_charts(vec![entry.clone()], app.quality);
        ui.close_menu();
    }
    let available: Vec<_> = app
        .track_library
        .iter()
        .filter(|e| imports::is_audio(Path::new(&e.path)) && !app.imports.queued(&e.path))
        .collect();
    if available.len() > 1
        && ui
            .button(format!("Queue all {} audio tracks", available.len()))
            .clicked()
    {
        app.imports
            .request_charts(available.into_iter().cloned().collect(), app.quality);
        ui.close_menu();
    }
}

#[test]
fn enhanced_batch_waits_for_consent_before_queueing() {
    let audio: LibraryEntry = toml::from_str(
        r#"
        path = "absent-test-source.wav"
        display_name = "Test audio"
        note_count = 0
        likely_drums = false
        added_at = 1
    "#,
    )
    .unwrap();
    let mut ui = ImportUi::default();
    ui.request_charts(vec![audio.clone(), audio.clone()], Quality::Enhanced);
    if crate::stems::has_pro_runtime() {
        assert!(ui.removal.is_none());
        assert_eq!(ui.queue.len(), 2);
    } else {
        assert!(ui.queue.is_empty());
        assert!(matches!(ui.removal.take(), Some(Request::Charts(rows)) if rows.len() == 2));
    }
    let mut ui2 = ImportUi::default();
    ui2.request_charts(vec![audio], Quality::Balanced);
    assert!(ui2.removal.is_none());
    assert!(matches!(ui2.queue.front(), Some(Task::Chart { .. })));
}
