use super::*;

#[test]
fn track_dialog_clicks() {
    use egui::{Event, PointerButton, Pos2};
    // Run the app in a separate process with an isolated profile.
    if std::env::var_os("MIDRUMS_UI_TEST_CHILD").is_none() {
        let dir = tempfile::tempdir().unwrap();
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "library_ui::tests::track_dialog_clicks",
                "--nocapture",
            ])
            .env("MIDRUMS_UI_TEST_CHILD", "1")
            .env("APPDATA", dir.path())
            .env("LOCALAPPDATA", dir.path())
            .status()
            .unwrap();
        assert!(status.success());
        return;
    }
    assert!(crate::track_library::storage_path().starts_with(std::env::temp_dir()));
    let ctx = egui::Context::default();
    let mut app = DrumApp::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    assert!(app.track_library.is_empty());
    for i in 0..40 {
        app.track_library.push(crate::LibraryEntry {
            path: format!("track{i}.mid"),
            display_name: format!("Track {i}"),
            added_at: i,
            draft: false,
            backing_path: None,
            bpm: None,
            time_signature: None,
            duration_seconds: None,
            note_count: 1,
            likely_drums: true,
            last_practiced_at: None,
            last_accuracy: None,
        });
    }
    let mut frame = |events: Vec<Event>| {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                Pos2::ZERO,
                egui::vec2(900., 540.),
            )),
            events,
            ..Default::default()
        };
        let out = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| show(&mut app, ui));
            });
        });
        out.shapes
            .iter()
            .filter_map(|s| {
                if let egui::Shape::Text(t) = &s.shape {
                    Some((
                        t.galley.text().to_owned(),
                        t.visual_bounding_rect().center(),
                    ))
                } else {
                    None
                }
            })
            .collect::<Vec<_>>()
    };
    for label in [
        "…",
        "Remove from Library",
        "Cancel",
        "…",
        "Rename",
        "Save Rename",
        "…",
        "Remove from Library",
        "Escape",
        "…",
        "Remove from Library",
        "Remove",
    ] {
        frame(vec![]);
        let labels = frame(vec![]);
        if label == "Escape" {
            frame(vec![Event::Key {
                key: egui::Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Default::default(),
            }]);
            continue;
        }
        let pos = labels
            .iter()
            .find(|(s, _)| s == label)
            .unwrap_or_else(|| panic!("missing {label} {labels:?}"))
            .1;
        assert!(pos.y < 540.);
        frame(vec![Event::PointerMoved(pos)]);
        for pressed in [true, false] {
            frame(vec![Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            }]);
        }
    }
    assert!(app.library_dialog.is_none());
    assert_eq!(app.track_library.len(), 39);
    assert_eq!(crate::track_library::load().len(), 39);
}
