//! Exercise the desktop MIDI event path without opening a hardware port.
use super::finish_wizard;
use crate::{imports, storage_ui, track_library, DrumApp, PracticeLoopMode, SetupWizard, View};
use drums_core::{DrumComponent::*, MidiParser, PracticeResultKind, SetupWizardState};
use eframe::egui;
use std::{path::Path, sync::mpsc};

const KIT: &str = "Simulated kit";
// A diagnostic sweep of each General MIDI target, one beat apart.
const TARGETS: [u8; 12] = [49, 51, 42, 46, 44, 38, 36, 48, 47, 41, 57, 53];

#[test]
fn virtual_kit_session() {
    // The real persistence layer reads process-wide paths. Isolate all of them.
    if std::env::var_os("MIDRUMS_SIMULATION").is_none() {
        let root = tempfile::tempdir().unwrap();
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "wizard_ui::simulation::virtual_kit_session",
                "--nocapture",
            ])
            .env("MIDRUMS_SIMULATION", "1")
            .env("APPDATA", root.path())
            .env("HOME", root.path())
            .env("LOCALAPPDATA", root.path())
            .env("DRUMS_CONFIG_DIR", root.path().join("kit"))
            .env("DRUMS_HISTORY_PATH", root.path().join("history.toml"))
            .env_remove("MI_DRUMS_HOME")
            .current_dir(root.path())
            .status()
            .unwrap();
        assert!(status.success());
        assert!(root.path().join("history.toml").is_file());
        return;
    }
    let root = std::env::current_dir().unwrap();
    assert!(root.starts_with(std::env::temp_dir()));
    let path = root.join("pads.mid");
    let mut track = Vec::new();
    for (i, key) in TARGETS.into_iter().enumerate() {
        if i == 0 {
            track.push(0)
        } else {
            track.extend([0x83, 0x60]);
        }
        track.extend([0x99, key, 90]);
    }
    track.extend([0x83, 0x60, 0xff, 0x2f, 0]);
    let mut data = b"MThd\0\0\0\x06\0\0\0\x01\x01\xe0MTrk".to_vec();
    data.extend((track.len() as u32).to_be_bytes());
    data.extend(track);
    std::fs::write(&path, data).unwrap();
    let (tx, rx) = mpsc::channel();
    imports::scan(vec![path.clone()], tx);
    let row = rx
        .into_iter()
        .find_map(|event| match event {
            imports::Event::Entry(row) => Some(row),
            imports::Event::Error(e) => panic!("{e}"),
            _ => None,
        })
        .unwrap();
    assert_eq!(Path::new(&row.path), path);
    track_library::save(&[row]).unwrap();
    for (shared, split) in [(false, false), (false, true), (true, false), (true, true)] {
        let ctx = egui::Context::default();
        let mut app = DrumApp::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
        assert_eq!(app.track_library.len(), 1);
        configure(&mut app, shared, split);
        let config = app.store.load(KIT).unwrap().unwrap();
        config.validate().unwrap();
        app.active_config = Some(config);
        app.open_library_entry(path.to_str().unwrap()).unwrap();
        assert!(app.notation_score.is_some());
        app.view = View::Practice;
        app.configure_loop(PracticeLoopMode::FullTrack);
        app.transport.as_mut().unwrap().play();
        app.begin_session_recording_if_needed();
        let (start, end) = app.active_loop_region().unwrap();
        for pass in 0..2 {
            for (i, key) in TARGETS.into_iter().enumerate() {
                app.transport.as_mut().unwrap().seek(i as i64 * 480);
                let time = 10_000_000 + (pass * 12 + i) as u64 * 500_000;
                let note = match key {
                    42 | 46 if shared => {
                        send(&mut app, time, 0xb9, 4, if key == 42 { 127 } else { 0 });
                        26
                    }
                    57 if !split => 49,
                    53 if !split => 51,
                    _ => key,
                };
                send(&mut app, time + 1, 0x99, note, 99);
                send(&mut app, time + 2, 0x89, note, 0);
                let session = app.practice_session.as_ref().unwrap();
                assert_eq!(session.pass_results().len(), i + 1);
                assert_eq!(
                    session.pass_results()[i].kind,
                    PracticeResultKind::CorrectHit,
                    "{key}, shared={shared}, split={split}"
                );
            }
            if pass == 0 {
                let session = app.practice_session.as_mut().unwrap();
                session.on_loop_wrap(start, end);
                assert!(session.pass_results().is_empty());
            }
        }
        app.configure_loop(PracticeLoopMode::Off);
        app.transport.as_mut().unwrap().seek_to_end();
        let session = app.practice_session.as_mut().unwrap();
        session.finish();
        assert_eq!(session.performance().correct_hits, 24);
        let before = app.session_store.load_all().unwrap().len();
        app.persist_completed_session();
        app.persist_completed_session();
        assert_eq!(app.session_store.load_all().unwrap().len(), before + 1);
        assert!(track_library::load()[0].last_accuracy.is_some());
        app.navigate_away_from_practice(View::Storage);
        let output = ctx.run(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| storage_ui::show(&app, ui));
        });
        let text = output
            .shapes
            .iter()
            .filter_map(|item| match &item.shape {
                egui::Shape::Text(t) => Some(t.galley.text()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("\n");
        assert!(
            text.contains("pads.mid") && text.contains("track-library.toml"),
            "{text}"
        );
    }
}

fn send(app: &mut DrumApp, time: u64, status: u8, key: u8, value: u8) {
    app.process_midi_events(
        MidiParser::new().push_bytes(time, &[status, key, value]),
        time,
    );
}

fn configure(app: &mut DrumApp, shared: bool, split: bool) {
    let mut wizard = SetupWizard::new();
    if shared {
        assert!(wizard.set_hi_hat_pedal_mode(KIT, Some(Default::default())));
    }
    wizard.start();
    app.wizard = Some(wizard);
    for step in 1..=13 {
        let Some(pad) = app.wizard.as_ref().unwrap().current_component() else {
            break;
        };
        let time = step * 500_000;
        let note = match pad {
            Crash => 49,
            Ride => 51,
            HiHat if shared => 26,
            HiHat => 42,
            HiHatOpen => 46,
            HiHatPedal => 44,
            Snare => 38,
            Kick => 36,
            HiTom => 48,
            MidTom => 47,
            LowTom => 41,
            Crash2 if split => 57,
            RideBell if split => 53,
            HiHatPedalPosition if shared => {
                send(app, time, 0xb9, 4, 0);
                send(app, time + 1, 0xb9, 4, 127);
                app.wizard.as_mut().unwrap().accept();
                continue;
            }
            _ => {
                app.wizard.as_mut().unwrap().skip();
                continue;
            }
        };
        send(app, time, 0x99, note, 100);
        let wizard = app.wizard.as_mut().unwrap();
        assert!(wizard.can_accept(), "{pad:?}");
        wizard.accept();
    }
    assert_eq!(
        app.wizard.as_ref().unwrap().state(),
        SetupWizardState::Completed
    );
    finish_wizard(app, KIT);
    assert!(app.wizard.is_none(), "{}", app.status);
}
