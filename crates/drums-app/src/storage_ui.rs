//! Show the paths actually used by this session, including profile overrides.
use crate::{imports, practice_settings, stems, track_library, DrumApp};
use eframe::egui;
use std::{io, path::Path, process::Command};

pub(crate) fn open_folder(path: &Path) -> io::Result<()> {
    let path = std::path::absolute(path)?;
    if !path.is_dir() {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            "Folder unavailable. Some folders appear only after first use.",
        ));
    }
    let program = match std::env::consts::OS {
        "windows" => "explorer",
        "macos" => "open",
        _ => "xdg-open",
    };
    Command::new(program).arg(path).spawn().map(|_| ())
}

fn location(ui: &mut egui::Ui, name: &str, path: &Path, folder: &Path) {
    ui.push_id(name, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.strong(name);
            if ui.small_button("Open folder").clicked() {
                let error = open_folder(folder).err().map(|e| e.to_string());
                ui.data_mut(|data| data.insert_temp(ui.id(), error));
            }
            if ui.small_button("Copy path").clicked() {
                ui.ctx().copy_text(path.display().to_string());
            }
            if let Some(Some(error)) = ui.data(|data| data.get_temp::<Option<String>>(ui.id())) {
                ui.colored_label(ui.visuals().error_fg_color, error);
            }
        });
        ui.add(
            egui::Label::new(path.display().to_string())
                .wrap()
                .selectable(true),
        );
        ui.add_space(6.);
    });
}

fn file(ui: &mut egui::Ui, label: &str, path: &Path) {
    location(ui, label, path, path.parent().unwrap_or(path));
}

pub(crate) fn show(app: &DrumApp, ui: &mut egui::Ui) {
    ui.heading("Storage locations");
    ui.weak("Original MIDI and audio files stay in place. In Track Library, use the track menu > Show File Location.");
    ui.add_space(10.);
    if let Some(path) = &app.current_library_path {
        file(ui, "Loaded chart", Path::new(path));
    }
    if let Some(audio) = app.backing_audio.path() {
        file(ui, "Backing track", audio);
    }
    file(ui, "Track library index", &track_library::storage_path());
    let imports = imports::data_dir();
    for (label, folder) in [
        ("Generated MIDI and edited copies", "charts"),
        ("Extracted ZIP tracks", "packs"),
    ] {
        let path = imports.join(folder);
        location(ui, label, &path, &path);
    }
    ui.separator();
    if let Ok(exe) = std::env::current_exe() {
        file(ui, "Application", &exe);
    }
    file(ui, "Preferences and routines", &practice_settings::path());
    location(ui, "Kit mappings", app.store.dir(), app.store.dir());
    file(ui, "Practice history", app.session_store.path());
    ui.separator();
    let cache = stems::cache_home();
    location(ui, "Audio tools, models and saved mixes", &cache, &cache);
    ui.weak("This folder includes drumless mixes and isolated drums.");
    let temp = std::env::temp_dir();
    location(ui, "Temporary files (system folder)", &temp, &temp);
    ui.add_space(8.);
    if let Some(root) = stems::pro_runtime_dir() {
        location(ui, "Pro runtime (MI_DRUMS_HOME)", &root, &root);
        let packages = root.join("venv");
        location(ui, "Pro Python and CUDA packages", &packages, &packages);
        if !stems::has_pro_runtime() {
            ui.colored_label(
                ui.visuals().warn_fg_color,
                "Python was not found in this runtime.",
            );
        }
        ui.weak("Model caches use models, torch and hf in the Pro folder. These paths do not confirm GPU availability.");
    } else {
        ui.strong("Pro runtime and CUDA");
        ui.weak("No absolute MI_DRUMS_HOME path set. Standard setup downloads CPU tools only. For CUDA, install Pro separately and set MI_DRUMS_HOME to its trusted folder before launch.");
    }
}
