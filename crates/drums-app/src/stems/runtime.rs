//! Discover private installs without executing Python found on arbitrary drives.
use super::{cache_home, setup};
use eframe::egui;
use std::{
    path::{Path, PathBuf},
    process::Stdio,
    sync::{Arc, Mutex, OnceLock},
    time::{Duration, Instant},
};

fn python(root: &Path) -> PathBuf {
    #[cfg(windows)]
    let relative = "venv/Scripts/python.exe";
    #[cfg(not(windows))]
    let relative = "venv/bin/python";
    root.join(relative)
}

fn installed(root: &Path) -> bool {
    root.is_absolute() && root.join("venv/pyvenv.cfg").is_file() && python(root).is_file()
}

fn discover(base: &Path, explicit: Option<PathBuf>) -> Option<PathBuf> {
    if let Some(path) = explicit {
        return path.is_absolute().then_some(path);
    }
    if !base.is_absolute() {
        return None;
    }
    let saved = std::fs::read_to_string(base.join("runtime-path.txt"))
        .ok()
        .map(|s| PathBuf::from(s.trim()));
    saved
        .into_iter()
        .chain([base.join("Pro"), base.join("MI-Drums-Runtime")])
        .find(|root| installed(root))
}

pub(crate) fn pro_runtime_dir() -> Option<PathBuf> {
    static ROOT: OnceLock<Option<PathBuf>> = OnceLock::new();
    ROOT.get_or_init(|| {
        discover(
            cache_home().parent()?,
            std::env::var_os("MI_DRUMS_HOME").map(PathBuf::from),
        )
    })
    .clone()
}

pub(crate) fn pro_python() -> Option<PathBuf> {
    let py = python(&pro_runtime_dir()?);
    py.is_file().then_some(py)
}

// The child uses the same interpreter and driver as audio jobs. Avoid loading
// PyTorch at app startup or keeping it resident during practice.
fn probe(py: &Path) -> String {
    let mut cmd = setup::hidden(py);
    cmd.args(["-I", "-c", include_str!("device.py")])
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let Ok(mut child) = cmd.spawn() else {
        return "Cannot start Pro runtime".into();
    };
    let start = Instant::now();
    while let Ok(None) = child.try_wait() {
        if start.elapsed() > Duration::from_secs(30) {
            let _ = child.kill();
            let _ = child.wait();
            return "Device check timed out".into();
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    child
        .wait_with_output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .and_then(|s| s.lines().last().map(str::to_owned))
        .unwrap_or_else(|| "Unable to verify Pro runtime".into())
}

const STAGES: [(&str, &str); 4] = [
    ("mix", "Drum removal"),
    ("hits", "Hit detection"),
    ("kit", "Kit separation"),
    ("beats", "Beat tracking"),
];
static LAST: Mutex<[Option<&str>; 4]> = Mutex::new([None; 4]);

pub(super) fn record_device(line: &str) -> bool {
    let Some((stage, device)) = line
        .strip_prefix("MI_DEVICE ")
        .and_then(|s| s.split_once(' '))
    else {
        return false;
    };
    let Some(i) = STAGES.iter().position(|(key, _)| *key == stage) else {
        return false;
    };
    let label = match device.split(':').next() {
        Some("cuda") => "GPU",
        Some("cpu") => "CPU",
        _ => return false,
    };
    LAST.lock().unwrap()[i] = Some(label);
    true
}

// Older installations used a drive root. Offer them once, but never run a
// shared or removable drive's interpreter merely because it exists.
#[cfg(windows)]
fn legacy_install(ui: &mut egui::Ui) {
    static LEGACY: OnceLock<Option<PathBuf>> = OnceLock::new();
    let Some(root) = LEGACY.get_or_init(|| {
        [r"C:\MI-Drums-Runtime", r"D:\MI-Drums-Runtime"]
            .into_iter()
            .map(PathBuf::from)
            .find(|dir| installed(dir))
    }) else {
        return;
    };
    let id = egui::Id::new("legacy_runtime");
    if let Some(message) = ui.data(|d| d.get_temp::<String>(id)) {
        ui.weak(message);
    } else {
        ui.horizontal_wrapped(|ui| {
            ui.label(format!("Pro found at {}", root.display()));
            if ui.button("Trust and use on restart").clicked() {
                let base = cache_home().parent().unwrap().to_owned();
                let result = std::fs::create_dir_all(&base).and_then(|_| {
                    std::fs::write(
                        base.join("runtime-path.txt"),
                        root.to_string_lossy().as_bytes(),
                    )
                });
                let message = match result {
                    Ok(()) => "Restart MI Drums to use Pro.".to_owned(),
                    Err(e) => format!("Could not save runtime path. {e}"),
                };
                ui.data_mut(|data| data.insert_temp(id, message));
            }
        });
    }
}

pub(crate) fn show(ui: &mut egui::Ui) {
    ui.horizontal_wrapped(|ui| {
        ui.strong("Audio processing");
        if let Some(py) = pro_python() {
            let id = egui::Id::new("audio_device_probe");
            let result = ui.data_mut(|data| {
                data.get_temp_mut_or_insert_with(id, || {
                    let result = Arc::new(OnceLock::new());
                    let slot = Arc::clone(&result);
                    let ctx = ui.ctx().clone();
                    std::thread::spawn(move || {
                        let _ = slot.set(probe(&py));
                        ctx.request_repaint();
                    });
                    result
                })
                .clone()
            });
            if let Some(text) = result.get() {
                ui.label(text);
                if ui.small_button("Recheck").clicked() {
                    ui.data_mut(|data| data.remove::<Arc<OnceLock<String>>>(id));
                }
            } else {
                ui.label("Checking CPU / GPU...");
            }
        } else {
            ui.label("CPU (standard)");
        }
    });
    #[cfg(windows)]
    if pro_runtime_dir().is_none() && std::env::var_os("MI_DRUMS_HOME").is_none() {
        legacy_install(ui);
    }
    let devices = *LAST.lock().unwrap();
    let used: Vec<_> = STAGES
        .iter()
        .zip(devices)
        .filter_map(|((_, stage), device)| Some(format!("{stage} {}", device?)))
        .collect();
    if !used.is_empty() {
        ui.weak(format!(
            "Last used in this session  |  {}",
            used.join("  /  ")
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn discovery_requires_private_environment_and_respects_override() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path();
        let root = base.join("Pro");
        let py = python(&root);
        std::fs::create_dir_all(py.parent().unwrap()).unwrap();
        std::fs::write(py, "").unwrap();
        assert_eq!(discover(base, None), None);
        std::fs::write(root.join("venv/pyvenv.cfg"), "").unwrap();
        assert_eq!(discover(base, None), Some(root.clone()));
        assert_eq!(discover(base, Some("relative".into())), None);
        assert_eq!(discover(base, Some(base.into())), Some(base.into()));
        let custom = base.join("external");
        std::fs::rename(root, &custom).unwrap();
        std::fs::write(base.join("runtime-path.txt"), custom.to_str().unwrap()).unwrap();
        assert_eq!(discover(base, None), Some(custom));
    }

    #[test]
    fn device_events_include_fallback() {
        assert!(!record_device("Writing MIDI"));
        assert!(record_device("MI_DEVICE mix cuda:0"));
        assert_eq!(LAST.lock().unwrap()[0], Some("GPU"));
        assert!(record_device("MI_DEVICE mix cpu"));
        assert_eq!(LAST.lock().unwrap()[0], Some("CPU"));
    }

    #[test]
    #[ignore = "Requires a local CUDA Pro installation"]
    fn installed_cuda() {
        assert!(std::env::var_os("MI_DRUMS_HOME").is_none());
        assert!(pro_python().is_some());
        let ctx = egui::Context::default();
        let start = Instant::now();
        loop {
            let output = ctx.run(Default::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, show);
            });
            let labels = output
                .shapes
                .iter()
                .filter_map(|item| match &item.shape {
                    egui::Shape::Text(t) => Some(t.galley.text()),
                    _ => None,
                })
                .collect::<Vec<_>>()
                .join(" ");
            if labels.contains("Recheck") {
                println!("{labels}");
                assert!(labels.contains("GPU (CUDA)"));
                break;
            }
            assert!(start.elapsed() < Duration::from_secs(35), "{labels}");
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}
