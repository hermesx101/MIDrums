"""Local stem separation for MI Drums: outputs both drumless backing and isolated drums.

Prefers GPU (CUDA) when available and Demucs v4 (htdemucs_ft / htdemucs) when installed,
falling back cleanly to torchaudio's HDEMUCS_HIGH_MUSDB_PLUS model.
Decodes non-soundfile formats (M4A, AAC, Opus, WebM, WMA) via FFmpeg if present.
"""
import contextlib
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

import numpy as np
import soundfile as sf
import torch
import torchaudio

torch.set_num_threads(min(6, max(1, (os.cpu_count() or 2) // 2)))


def find_ffmpeg():
    exe = shutil.which("ffmpeg")
    if exe:
        return exe
    if os.name == "nt":
        for root in (os.environ.get("LOCALAPPDATA", ""), os.environ.get("ProgramFiles", "")):
            if not root:
                continue
            for p in Path(root).glob("Microsoft/WinGet/Packages/*FFmpeg*/**/ffmpeg.exe"):
                return str(p)
    return None


@contextlib.contextmanager
def open_audio(source):
    """Yield (wav_path_or_source, temp_flag) readable by soundfile."""
    source = Path(source)
    try:
        with sf.SoundFile(source) as info:
            if info.frames > 0 and 1 <= info.channels <= 2:
                yield source
                return
    except Exception:
        pass
    ffmpeg = find_ffmpeg()
    if not ffmpeg:
        raise ValueError(
            f"Cannot decode '{source.name}'. Install FFmpeg or convert to WAV/FLAC/MP3."
        )
    with tempfile.TemporaryDirectory(prefix="midrums-dec-") as tmp:
        wav = Path(tmp) / "input.wav"
        cmd = [
            ffmpeg, "-hide_banner", "-loglevel", "error", "-y",
            "-protocol_whitelist", "file", "-i", str(source),
            "-vn", "-ac", "2", "-ar", "44100", "-c:a", "pcm_f32le",
            str(wav),
        ]
        res = subprocess.run(cmd, capture_output=True, text=True)
        if res.returncode != 0 or not wav.is_file():
            err = (res.stderr or "").strip().splitlines()
            raise ValueError(err[-1] if err else f"FFmpeg failed to decode {source.name}")
        yield wav


def select_device():
    if os.environ.get("MI_DRUMS_DEVICE"):
        return torch.device(os.environ["MI_DRUMS_DEVICE"])
    if torch.cuda.is_available():
        return torch.device("cuda")
    return torch.device("cpu")


def load_demucs_v4(model_name, device):
    from demucs.pretrained import get_model
    print(f"Loading Demucs v4 ({model_name}) on {device.type.upper()}", flush=True)
    model = get_model(model_name)
    model.eval()
    model.to(device)
    return model


def _apply_demucs_v4_chunked(model, wav, device):
    """Run Demucs v4 with overlap-add, fitting comfortably in 4 GB VRAM."""
    from demucs.apply import apply_model
    sr = model.samplerate
    # wav: [2, N] float32 CPU tensor
    mean = wav.mean(dim=0, keepdim=True)
    std = wav.std(dim=0, keepdim=True).clamp_min(1e-6)
    # Use global scalar std across channels like upstream demucs for balanced stereo
    gmean = wav.mean()
    gstd = wav.std().clamp_min(1e-6)
    mix = ((wav - gmean) / gstd).unsqueeze(0)  # [1, 2, N]

    def _run(dev, seg):
        return apply_model(
            model, mix, device=dev, shifts=1 if dev.type == "cuda" else 0,
            split=True, overlap=0.25, progress=False, segment=seg,
        )[0].cpu() * gstd

    if device.type == "cuda":
        try:
            seg = 7.0
            return _run(device, seg)
        except RuntimeError as exc:
            if "out of memory" not in str(exc).lower():
                raise
            print("GPU VRAM tight, retrying with smaller segment", flush=True)
            torch.cuda.empty_cache()
            try:
                return _run(device, 4.5)
            except RuntimeError as exc2:
                if "out of memory" not in str(exc2).lower():
                    raise
                print("MI_DEVICE mix cpu", flush=True)
                print("Falling back to CPU for separation", flush=True)
                torch.cuda.empty_cache()
                model.to("cpu")
                return _run(torch.device("cpu"), 6.0)
    return _run(device, 6.0)


@torch.inference_mode()
def separate_with_demucs_v4(wav_path, drumless_path, drums_path, device, model_name="htdemucs_ft"):
    model = load_demucs_v4(model_name, device)
    model_sr = model.samplerate
    drum_idx = model.sources.index("drums")

    data, sr = sf.read(wav_path, dtype="float32", always_2d=True)
    if not len(data):
        raise ValueError("Choose a nonempty audio recording.")
    if data.shape[1] == 1:
        data = np.repeat(data, 2, axis=1)
    elif data.shape[1] > 2:
        data = data[:, :2]

    orig_len = len(data)
    audio = torch.from_numpy(data.T.copy())  # [2, orig_len]
    if sr != model_sr:
        print(f"Resampling {sr} Hz -> {model_sr} Hz", flush=True)
        audio = torchaudio.functional.resample(audio, sr, model_sr)

    print(f"Separating stems ({model_name}, {device.type.upper()})", flush=True)
    stems = _apply_demucs_v4_chunked(model, audio, device)  # [S, 2, L]
    drums = stems[drum_idx]
    drumless = stems.sum(dim=0) - drums

    # Match original sample rate and length exactly for sample-accurate sync.
    if sr != model_sr:
        drums = torchaudio.functional.resample(drums, model_sr, sr)
        drumless = torchaudio.functional.resample(drumless, model_sr, sr)

    def _fit(t):
        if t.shape[1] > orig_len:
            return t[:, :orig_len]
        if t.shape[1] < orig_len:
            return torch.nn.functional.pad(t, (0, orig_len - t.shape[1]))
        return t

    drums = _fit(drums).clamp(-1.0, 1.0).T.numpy()
    drumless = _fit(drumless).clamp(-1.0, 1.0).T.numpy()

    # Use PCM_24 for isolated drums (better dynamic range for ghost notes / velocity)
    # and PCM_16 for drumless backing (smaller cache, fast playback decode).
    sf.write(drumless_path, drumless, sr, format="FLAC", subtype="PCM_16")
    sf.write(drums_path, drums, sr, format="FLAC", subtype="PCM_24")
    print("Removing drums  100%", flush=True)


@torch.inference_mode()
def separate_with_torchaudio_hdemucs(wav_path, drumless_path, drums_path, device):
    """Fallback using torchaudio's built-in HDEMUCS_HIGH_MUSDB_PLUS with Hann overlap-add."""
    key = "models/hdemucs_high_trained.pt"
    cached = Path(torch.hub.get_dir()) / "torchaudio" / key
    print(
        f"Loading Hybrid Demucs on {device.type.upper()}"
        if cached.is_file()
        else "Downloading model (335 MB)",
        flush=True,
    )
    bundle = torchaudio.pipelines.HDEMUCS_HIGH_MUSDB_PLUS
    torchaudio.utils.download_asset(
        key,
        hash="a004b2790d73ffeaa535db458a1a79b539dfdbafbccc31f275d07e632ebd7816",
        progress=False,
    )
    model = bundle.get_model().eval().to(device)
    drum_idx = model.sources.index("drums")
    model_sr = bundle.sample_rate

    with sf.SoundFile(wav_path) as audio, sf.SoundFile(
        drumless_path, "w", audio.samplerate, 2, format="FLAC", subtype="PCM_16"
    ) as out_clean, sf.SoundFile(
        drums_path, "w", audio.samplerate, 2, format="FLAC", subtype="PCM_24"
    ) as out_drums:
        if not audio.frames or audio.channels > 2:
            raise ValueError("Choose a nonempty mono or stereo recording.")
        sr = audio.samplerate
        chunk = 6 * sr
        pad_ctx = sr
        to_model = torchaudio.transforms.Resample(sr, model_sr) if sr != model_sr else None
        to_src = torchaudio.transforms.Resample(model_sr, sr) if sr != model_sr else None
        target_len = 8 * model_sr

        for start in range(0, audio.frames, chunk):
            print(f"Removing drums  {100 * start // audio.frames}%", flush=True)
            left = max(0, start - pad_ctx)
            audio.seek(left)
            raw = audio.read(start - left + chunk + pad_ctx, dtype="float32", always_2d=True)
            samples = torch.from_numpy(raw.T.copy()).expand(2, -1)
            mix = to_model(samples) if to_model else samples
            mean = mix.mean()
            scale = mix.std(unbiased=False).clamp_min(1e-6)
            normed = (mix - mean) / scale
            if normed.size(1) < target_len:
                normed = torch.nn.functional.pad(normed, (0, target_len - normed.size(1)))
            out = model(normed.unsqueeze(0).to(device))[0].cpu() * scale
            drums_m = out[drum_idx, :, : mix.size(1)]
            clean_m = (out.sum(dim=0) - out[drum_idx])[:, : mix.size(1)]
            drums = to_src(drums_m)[:, : samples.size(1)] if to_src else drums_m
            clean = to_src(clean_m)[:, : samples.size(1)] if to_src else clean_m
            offset = start - left
            n_out = min(chunk, audio.frames - start)
            out_clean.write(clean[:, offset : offset + n_out].clamp(-1, 1).T.numpy())
            out_drums.write(drums[:, offset : offset + n_out].clamp(-1, 1).T.numpy())
    print("Removing drums  100%", flush=True)


def separate(source, drumless_dest, drums_dest=None):
    drumless_dest = Path(drumless_dest)
    drums_dest = Path(drums_dest) if drums_dest else drumless_dest.with_suffix(".drums.flac")
    device = select_device()
    print("MI_DEVICE mix", device.type, flush=True)
    tmp_clean = drumless_dest.with_name(f".{drumless_dest.stem}.{os.getpid()}.tmp")
    tmp_drums = drums_dest.with_name(f".{drums_dest.stem}.{os.getpid()}.tmp")
    try:
        with open_audio(source) as wav_path:
            use_v4 = False
            model_name = os.environ.get("MI_DRUMS_DEMUCS_MODEL", "htdemucs_ft")
            if model_name.lower() != "legacy":
                try:
                    import demucs  # noqa: F401
                    use_v4 = True
                except ImportError:
                    use_v4 = False
            if use_v4:
                try:
                    separate_with_demucs_v4(wav_path, tmp_clean, tmp_drums, device, model_name)
                except Exception as exc:
                    print(f"Demucs v4 unavailable ({exc}); falling back to Hybrid Demucs", flush=True)
                    print("MI_DEVICE mix", device.type, flush=True)
                    separate_with_torchaudio_hdemucs(wav_path, tmp_clean, tmp_drums, device)
            else:
                separate_with_torchaudio_hdemucs(wav_path, tmp_clean, tmp_drums, device)
        tmp_clean.replace(drumless_dest)
        tmp_drums.replace(drums_dest)
    finally:
        tmp_clean.unlink(missing_ok=True)
        tmp_drums.unlink(missing_ok=True)


if __name__ == "__main__":
    drums_arg = sys.argv[3] if len(sys.argv) > 3 else None
    separate(sys.argv[1], sys.argv[2], drums_arg)
