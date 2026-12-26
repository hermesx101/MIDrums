//! Only typed search terms leave the app, on explicit submission. No audio uploads.
use eframe::egui;
use serde::Deserialize;
use std::{
    sync::mpsc::{self, Receiver, TryRecvError},
    time::Duration,
};

#[derive(Deserialize)]
struct Response {
    results: Vec<Recording>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Recording {
    artist_name: String,
    track_name: String,
    track_time_millis: Option<u64>,
}

impl Recording {
    fn title(&self) -> String {
        format!("{} — {}", self.artist_name, self.track_name)
    }
}

fn encoded(s: &str) -> String {
    percent_encoding::utf8_percent_encode(s, percent_encoding::NON_ALPHANUMERIC).to_string()
}

fn songsterr(term: &str) -> String {
    format!(
        "https://www.songsterr.com/a/wa/search?pattern={}",
        encoded(term.trim())
    )
}

fn lookup(term: &str) -> Result<Vec<Recording>, String> {
    let url = format!(
        "https://itunes.apple.com/search?term={}&entity=song&limit=10",
        encoded(term)
    );
    #[cfg(windows)]
    let mut cmd = {
        use std::os::windows::process::CommandExt;
        let root = std::env::var_os("SystemRoot").ok_or("Missing Windows system folder")?;
        let mut cmd =
            std::process::Command::new(std::path::PathBuf::from(root).join("System32/curl.exe"));
        cmd.creation_flags(0x08000000);
        cmd
    };
    #[cfg(not(windows))]
    let mut cmd = std::process::Command::new("curl");
    let out = cmd
        .args([
            "--disable",
            "--silent",
            "--fail",
            "--max-time",
            "10",
            "--max-filesize",
            "524288",
            "--proto",
            "=https",
            &url,
        ])
        .output()
        .map_err(|_| "Track lookup needs curl.")?;
    if !out.status.success() {
        return Err("Track lookup unavailable.".into());
    }
    parse(&out.stdout)
}

fn parse(data: &[u8]) -> Result<Vec<Recording>, String> {
    let mut tracks = serde_json::from_slice::<Response>(data)
        .map_err(|_| "Unexpected search response.")?
        .results;
    let mut seen = std::collections::HashSet::new();
    tracks.retain(|song| seen.insert(song.title().to_lowercase()));
    Ok(tracks)
}

#[derive(Default)]
pub struct Finder {
    term: String,
    pub focus_on_open: bool,
    choices: Vec<Recording>,
    pending: Option<Receiver<Result<Vec<Recording>, String>>>,
    notice: String,
}

impl Finder {
    fn submit(&mut self) {
        let term = self.term.trim().to_owned();
        if term.is_empty() || self.pending.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.pending = Some(rx);
        self.choices.clear();
        self.notice.clear();
        std::thread::spawn(move || {
            let _ = tx.send(lookup(&term));
        });
    }

    pub fn show(&mut self, ui: &mut egui::Ui) {
        ui.strong("Find a song");
        let field = ui.add(
            egui::TextEdit::singleline(&mut self.term)
                .desired_width(f32::INFINITY)
                .margin(egui::Margin::symmetric(10, 8))
                .hint_text("Search by title or artist")
                .char_limit(180),
        );
        if std::mem::take(&mut self.focus_on_open) {
            field.request_focus();
        }
        if field.changed() {
            self.pending = None;
            self.choices.clear();
            self.notice.clear();
        }
        let ready = !self.term.trim().is_empty();
        ui.horizontal_wrapped(|ui| {
            let search = egui::Button::new("Search Songsterr").min_size(egui::vec2(0., 32.));
            if ui.add_enabled(ready, search).clicked()
                || (ready && field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)))
            {
                ui.ctx()
                    .open_url(egui::OpenUrl::new_tab(songsterr(&self.term)));
            }
            if ui
                .add_enabled(
                    ready && self.pending.is_none(),
                    egui::Button::new("Match title with Apple").frame(false),
                )
                .on_hover_text(
                    "Look up this text in the Apple iTunes catalog to check the song title.",
                )
                .clicked()
            {
                self.submit();
            }
        });
        if let Some(rx) = &self.pending {
            match rx.try_recv() {
                Ok(Ok(rows)) => {
                    self.pending = None;
                    self.choices = rows;
                    if self.choices.is_empty() {
                        self.notice = "No matching titles. Try Songsterr directly.".into();
                    }
                }
                Err(TryRecvError::Empty) => {
                    ui.spinner();
                    ui.ctx().request_repaint_after(Duration::from_millis(120));
                }
                _ => {
                    self.pending = None;
                    self.notice = "Catalog unavailable. You can still search Songsterr.".into();
                }
            }
        }
        if !self.notice.is_empty() {
            ui.label(&self.notice);
        }
        if !self.choices.is_empty() {
            ui.strong("Choose a recording");
            let mut selected = None;
            egui::ScrollArea::vertical()
                .id_salt("recordings")
                .max_height(105.)
                .show(ui, |ui| {
                    for row in &self.choices {
                        let label = match row.track_time_millis {
                            Some(ms) => format!(
                                "{}   ·   {}:{:02}",
                                row.title(),
                                ms / 60000,
                                ms / 1000 % 60
                            ),
                            None => row.title(),
                        };
                        if ui.selectable_label(false, label).clicked() {
                            selected = Some(format!("{} {}", row.artist_name, row.track_name));
                        }
                    }
                });
            if let Some(name) = selected {
                self.term = name;
                self.choices.clear();
            }
        }
        ui.add_space(4.);
        ui.weak("Songsterr opens in your browser. Drop a downloaded MIDI file here to add it to your library.");
    }
}

#[test]
fn search_handles_duplicates_and_special_characters() {
    let input =
        br#"{"results":[{"trackName":"A","artistName":"B"},{"trackName":"a","artistName":"b"}]}"#;
    assert_eq!(parse(input).unwrap().len(), 1);
    assert_eq!(
        songsterr(" A&B #1 + drums "),
        "https://www.songsterr.com/a/wa/search?pattern=A%26B%20%231%20%2B%20drums"
    );
}

#[test]
#[ignore = "Requests title metadata from Apple"]
fn live_lookup() {
    let tracks = lookup("arctic monkeys i wanna be yours").unwrap();
    assert!(tracks
        .iter()
        .any(|row| row.track_name.to_lowercase() == "i wanna be yours"));
}

#[test]
fn enter_sends_only_the_encoded_search_to_songsterr() {
    for width in [260., 510.] {
        let ctx = egui::Context::default();
        let mut finder = Finder {
            focus_on_open: true,
            ..Default::default()
        };
        let mut draw = |events| {
            let input = egui::RawInput {
                events,
                ..Default::default()
            };
            ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    ui.scope(|ui| {
                        ui.set_width(width);
                        finder.show(ui);
                        assert!(
                            ui.min_rect().width() <= width + 1.,
                            "expected {width}, actual {}",
                            ui.min_rect().width()
                        );
                    });
                });
            })
            .platform_output
            .commands
        };
        draw(vec![]);
        draw(vec![egui::Event::Text("A & B".into())]);
        let commands = draw(vec![egui::Event::Key {
            key: egui::Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        }]);
        assert!(
            matches!(&commands[..],[egui::OutputCommand::OpenUrl(link)] if link.url==songsterr("A & B"))
        );
        assert!(finder.pending.is_none());
    }
}
