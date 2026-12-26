//! Provision a private runtime. Publish the directory only after imports work.
use super::home;
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

pub(super) fn hidden(program: &Path) -> Command {
    #[allow(unused_mut)]
    let mut cmd = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    cmd
}

fn run(cmd: &mut Command, stage: &str) -> Result<(), String> {
    let output = cmd.output().map_err(|e| format!("{stage} failed. {e}"))?;
    if output.status.success() {
        return Ok(());
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    let reason = stderr
        .lines()
        .rev()
        .find(|line| !line.is_empty() && !line.starts_with("[notice]"))
        .unwrap_or("Check internet access and available disk space.");
    Err(format!("{stage} failed. {reason}"))
}

#[cfg(windows)]
pub(super) const EXECUTABLE: &str = "python.exe";
#[cfg(not(windows))]
pub(super) const EXECUTABLE: &str = "bin/python";

#[cfg(windows)]
fn provision(stage: &Path) -> Result<(), String> {
    use sha2::{Digest, Sha256};
    // Pin the archive and digest together. Never run unverified downloaded code.
    const URL: &str = concat!(
        "https://github.com/astral-sh/python-build-standalone/releases/download/20261215/",
        "cpython-3.13.18%2B20261215-x86_64-pc-windows-msvc-install_only_stripped.tar.gz"
    );
    const SHA256: &str = "8eeb270d51cc9cd544cb6c314719f170b251859b61016ec7915494d016ef5932";
    let system =
        PathBuf::from(std::env::var_os("SystemRoot").ok_or("Missing Windows system folder")?)
            .join("System32");
    let archive = stage.join("runtime.tar.gz");
    run(
        hidden(&system.join("curl.exe"))
            .args([
                "--disable",
                "--fail",
                "--silent",
                "--show-error",
                "--location",
                "--proto",
                "=https",
                "--retry",
                "2",
                "--connect-timeout",
                "20",
                "--max-time",
                "300",
                "--output",
            ])
            .arg(&archive)
            .arg(URL),
        "Runtime download",
    )?;
    let bytes = fs::read(&archive).map_err(|e| e.to_string())?;
    if format!("{:x}", Sha256::digest(bytes)) != SHA256 {
        return Err("Runtime verification failed. Click Remove drums to retry.".into());
    }
    run(
        hidden(&system.join("tar.exe"))
            .arg("-xf")
            .arg(archive)
            .arg("-C")
            .arg(stage),
        "Runtime extraction",
    )
}

#[cfg(not(windows))]
fn provision(stage: &Path) -> Result<(), String> {
    run(
        hidden(Path::new("python3"))
            .args(["-I", "-m", "venv"])
            .arg(stage.join("python")),
        "Python environment",
    )
}

pub(super) fn ensure_runtime(heavy: bool, progress: impl Fn(&str)) -> Result<PathBuf, String> {
    let root = home();
    let full = root.join("runtime-1");
    // Existing full installs can also run the lightweight detector.
    let runtime = if heavy || full.join(EXECUTABLE).is_file() {
        full
    } else {
        root.join("chart-runtime-1")
    };
    let python = runtime.join(EXECUTABLE);
    if python.is_file() {
        return Ok(python);
    }
    fs::create_dir_all(&root).map_err(|e| e.to_string())?;
    let lock = fs::File::create(root.join("setup.lock")).map_err(|e| e.to_string())?;
    lock.try_lock().map_err(|_| {
        "Another MI Drums window is setting up drum removal. Retry when it finishes."
    })?;
    if python.is_file() {
        return Ok(python);
    }
    let stage = tempfile::tempdir_in(&root).map_err(|e| e.to_string())?;
    progress("Preparing private runtime");
    provision(stage.path())?;
    let folder = stage.path().join("python");
    let interpreter = folder.join(EXECUTABLE);
    let install = |packages: &[&str]| {
        run(
            hidden(&interpreter)
                .args([
                    "-I",
                    "-m",
                    "pip",
                    "--isolated",
                    "install",
                    "--disable-pip-version-check",
                    "--no-compile",
                    "--only-binary=:all:",
                    "--no-cache-dir",
                ])
                .args(packages),
            "Audio package setup",
        )
    };
    if heavy {
        progress("Installing CPU runtime");
        install(&[
            "torch==2.7.1",
            "torchaudio==2.7.1",
            "--index-url",
            "https://download.pytorch.org/whl/cpu",
        ])?;
    }
    progress("Installing audio tools");
    install(&["numpy==2.2.6", "soundfile==0.13.1"])?;
    progress("Checking audio tools");
    run(
        hidden(&interpreter).args([
            "-I",
            "-c",
            if heavy {
                "import torch, torchaudio, soundfile, numpy"
            } else {
                "import soundfile, numpy"
            },
        ]),
        "Runtime check",
    )?;
    fs::rename(folder, runtime).map_err(|e| format!("Could not save the private runtime. {e}"))?;
    Ok(python)
}

/// Optional add-on kept separate so existing drum removal installs stay usable.
pub(super) fn transcription_tools(python: &Path) -> Result<PathBuf, String> {
    let folder = home().join("adtof-1");
    if !folder.is_dir() {
        let stage = tempfile::tempdir_in(home()).map_err(|e| e.to_string())?;
        run(
            hidden(python)
                .args([
                    "-I",
                    "-m",
                    "pip",
                    "--isolated",
                    "install",
                    "--disable-pip-version-check",
                    "--no-compile",
                    "--only-binary=:all:",
                    "--no-deps",
                    "--no-cache-dir",
                    "--target",
                ])
                .arg(stage.path())
                .arg("onnxruntime==1.22.1"),
            "Transcription setup",
        )?;
        fs::rename(stage.path(), &folder).map_err(|e| e.to_string())?;
    }
    Ok(folder)
}
