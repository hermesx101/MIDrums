//! Optional local drum removal. Only the worker touches Python or the network.
use std::{
    hash::{DefaultHasher, Hash, Hasher},
    io::{BufRead, BufReader},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::mpsc::{self, Receiver, Sender},
};

pub(crate) fn cache_home() -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            crate::track_library::storage_path()
                .parent()
                .unwrap()
                .to_owned()
        })
        .join("MI-Drums")
        .join("demucs-v1")
}

fn home() -> PathBuf {
    cache_home()
}

// Only launch a runtime explicitly selected by the user. A fixed drive
// letter can point to a different device after a reboot.
pub(crate) fn pro_runtime_dir() -> Option<PathBuf> {
    let root = PathBuf::from(std::env::var_os("MI_DRUMS_HOME")?);
    root.is_absolute().then_some(root)
}

pub fn pro_python() -> Option<PathBuf> {
    let root = pro_runtime_dir()?;
    #[cfg(windows)]
    let py = root.join("venv").join("Scripts").join(setup::EXECUTABLE);
    #[cfg(not(windows))]
    let py = root.join("venv").join("bin").join("python");
    py.is_file().then_some(py)
}

pub fn has_pro_runtime() -> bool {
    pro_python().is_some()
}

fn stem_key(source: &Path) -> Option<u64> {
    let info = source.metadata().ok()?;
    let mut key = DefaultHasher::new();
    (source, info.len(), info.modified().ok()?).hash(&mut key);
    Some(key.finish())
}

pub fn mix_path(source: &Path) -> Option<PathBuf> {
    let key = stem_key(source)?;
    let legacy = cache_home().join(format!("{key:016x}.wav"));
    Some(if legacy.is_file() {
        legacy
    } else {
        legacy.with_extension("flac")
    })
}

pub fn drums_path(source: &Path) -> Option<PathBuf> {
    let key = stem_key(source)?;
    Some(cache_home().join(format!("{key:016x}.drums.flac")))
}

mod setup;

pub fn installed() -> bool {
    if has_pro_runtime() {
        return true;
    }
    let root = home();
    root.join("runtime-1").join(setup::EXECUTABLE).is_file()
        && root
            .join("torch/hub/torchaudio/models/hdemucs_high_trained.pt")
            .is_file()
}

fn command(program: &Path) -> Command {
    let mut cmd = setup::hidden(program);
    cmd.arg("-I");
    if let Some(pro) = pro_runtime_dir() {
        if program.starts_with(&pro) {
            cmd.env("TORCH_HOME", pro.join("torch"))
                .env("MI_DRUMS_CACHE", pro.join("models"))
                .env("HF_HOME", pro.join("hf"));
            return cmd;
        }
    }
    cmd.env("TORCH_HOME", home().join("torch"));
    cmd
}

enum Event {
    Progress(String),
    Done(Result<(), String>),
}

fn run(
    source: &Path,
    target: &Path,
    mode: Option<crate::practice_settings::Quality>,
    tx: &Sender<Event>,
) -> Result<(), String> {
    let python = if let Some(py) = pro_python() {
        py
    } else {
        setup::ensure_runtime(mode.is_none(), |status| {
            let _ = tx.send(Event::Progress(status.into()));
        })?
    };
    let mut cmd = command(&python);
    let mix = mix_path(source).ok_or("Recording missing")?;
    let drums = drums_path(source).ok_or("Recording missing")?;
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    if let Some(quality) = mode {
        let _ = tx.send(Event::Progress("Preparing transcription".into()));
        let folder = if pro_python().is_some() {
            home().join("adtof-1")
        } else {
            setup::transcription_tools(&python)?
        };
        cmd.args(["-c", include_str!("transcribe.py")])
            .arg(source)
            .arg(target)
            .arg(folder)
            .arg(quality.label())
            .arg(mix)
            .arg(drums);
    } else {
        cmd.args(["-c", include_str!("separate.py")])
            .arg(source)
            .arg(target)
            .arg(drums);
    }
    let mut child = cmd
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    let stdout = child.stdout.take().unwrap();
    std::thread::scope(|scope| {
        scope.spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                let _ = tx.send(Event::Progress(line));
            }
        });
        let output = child.wait_with_output().map_err(|e| e.to_string())?;
        if output.status.success() && target.is_file() {
            Ok(())
        } else {
            Err(String::from_utf8_lossy(&output.stderr)
                .lines()
                .last()
                .unwrap_or("Drum removal failed. Check free disk space.")
                .into())
        }
    })
}

pub fn process(
    source: &Path,
    target: &Path,
    mode: Option<crate::practice_settings::Quality>,
    progress: impl Fn(String),
) -> Result<(), String> {
    let (tx, rx) = mpsc::channel();
    std::thread::scope(|scope| {
        let worker = scope.spawn(move || run(source, target, mode, &tx));
        for event in rx {
            if let Event::Progress(text) = event {
                progress(text);
            }
        }
        worker.join().map_err(|_| "Audio processing stopped")?
    })
}

pub struct Job {
    pub target: PathBuf,
    pub status: String,
    events: Receiver<Event>,
}

impl Job {
    pub fn start(source: PathBuf, target: PathBuf) -> Self {
        let (tx, events) = mpsc::channel();
        let out = target.clone();
        std::thread::spawn(move || {
            let result = run(&source, &out, None, &tx);
            let _ = tx.send(Event::Done(result));
        });
        Self {
            target,
            status: "Preparing".into(),
            events,
        }
    }

    pub fn poll(&mut self) -> Option<Result<(), String>> {
        loop {
            match self.events.try_recv() {
                Ok(Event::Progress(text)) => self.status = text,
                Ok(Event::Done(result)) => return Some(result),
                Err(mpsc::TryRecvError::Empty) => return None,
                Err(mpsc::TryRecvError::Disconnected) => {
                    return Some(Err("Drum removal stopped".into()))
                }
            }
        }
    }
}

#[test]
#[ignore = "Installs the optional model and requires an audio output and MIDRUMS_TEST_AUDIO"]
fn local_mix_playback() {
    let source = PathBuf::from(std::env::var_os("MIDRUMS_TEST_AUDIO").unwrap());
    let target = mix_path(&source).unwrap();
    let mut job = Job::start(source.clone(), target);
    let mut last = String::new();
    loop {
        if let Some(result) = job.poll() {
            result.unwrap();
            break;
        }
        if last != job.status {
            last.clone_from(&job.status);
            println!("{last}");
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    let (_stream, handle) = rodio::OutputStream::try_default().unwrap();
    let mut audio = crate::backing_audio::BackingAudio::new(Some(handle), 0.);
    audio.load(&source).unwrap();
    while audio.preparing() {
        audio.finish_preparing();
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(audio.mix_ready, "{:?}", audio.error);
    audio.seek(0.5).unwrap();
    audio.play();
    std::thread::sleep(std::time::Duration::from_millis(180));
    let before = audio.position();
    assert!(before > 0.5);
    audio.switch_mix();
    while audio.preparing() {
        audio.finish_preparing();
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(audio.drumless() && audio.is_playing(), "{:?}", audio.error);
    assert!(audio.position() >= before - 0.1);
    audio.seek(1.0).unwrap();
    audio.pause();
    audio.switch_mix();
    assert!(!audio.drumless() && !audio.is_playing());
    audio.seek(audio.duration() - 0.1).unwrap();
    audio.play();
    std::thread::sleep(std::time::Duration::from_millis(400));
    assert!(!audio.is_playing());
    audio.seek(0.).unwrap();
    assert!(audio.is_playing());
    audio.stop();
}
