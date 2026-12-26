# MI Drums

Practice with an electronic drum kit on Windows. Follow a scrolling timeline or sheet music, see which hits landed early or late, and repeat difficult bars. MIDI practice works offline without an account.

[Stable download](https://github.com/hermesx101/MIDrums/releases/latest) · [1.2.0 preview](https://github.com/hermesx101/MIDrums/releases/tag/v1.2.0-dev) · [Preview guide](https://github.com/hermesx101/MIDrums/blob/v1.2.0-dev/docs/GUIDE.md)

![MI Drums practice timeline](docs/images/practice-timeline.png)

## Features

- Connect a kit, check input in MIDI Monitor and map pads with the Setup Wizard. The preview supports pedal position for kits that share open and closed hi-hat notes.
- Import MIDI, set the tempo and count-in, and practice with a metronome or backing track.
- Review missed notes, wrong drums and timing in Performance Analysis. Compare sessions in Progress.

### In the 1.2.0 preview

- **Find tracks** searches Songsterr in your browser. Optionally match the title and artist with Apple. Drop MIDI, audio, folders or ZIP packs into the library.
- **Generate MIDI** creates a local draft from audio. Edit imported or generated notes and export a copy. Check cymbals, fills and timing by ear before scoring.
- **Remove drums** creates a backing mix. Switch between it and the original while following the waveform.
- **Practice** adds independent Crash 2 and Ride Bell scoring, compact notation, daily routines, Focus mode and automatic tempo increases. Each loop clears old hit markers and keeps session totals.
- Choose a light, dark or system theme, accent colour and UI scale. Track options let you rename or remove an entry without deleting the source.

![MI Drums sheet music](docs/images/sheet-music.png)

## Requirements

Windows x64, a MIDI-capable electronic kit for live scoring and an audio output for playback. Scoring uses a MIDI chart. Online search and first-time model downloads require internet access. Some audio formats need FFmpeg.

| Preview feature | Approximate extra disk space | Processing |
| --- | ---: | --- |
| MIDI practice, editing and search | None | No AI tools |
| Fast or Balanced (default) | 150 MiB shared | CPU |
| Remove drums | 1.62 GiB | CPU |
| Enhanced | 1.65 GiB including drum removal | CPU |
| Optional Pro runtime | 6.1 GiB | CPU or NVIDIA CUDA |

Standard tools install on first use without a separate Python installation. Allow extra space for downloads and recordings. Pro adds six-part drum analysis and beat tracking. Set `MI_DRUMS_HOME` to a trusted runtime folder. GPU acceleration requires a compatible NVIDIA driver and matching CUDA builds of PyTorch and torchaudio. Tested on an RTX 3050 Laptop (4 GB VRAM) with CUDA 12.6. Minimum RAM and VRAM are unverified. [Setup and GPU check](https://github.com/hermesx101/MIDrums/blob/v1.2.0-dev/docs/GUIDE.md#optional-pro-runtime)

Audio processing stays local. Online search sends your query to the selected service. The optional [ADTOF transcription model](https://huggingface.co/thebluescreen/adtof-drums-onnx/blob/main/NOTICE.md) is for **noncommercial use only**.

## Storage on Windows

MIDI and backing files stay where you imported them. In the [development build](https://github.com/hermesx101/MIDrums/tree/preview/1.2.0), use **Track Library > Show File Location** for one track or **Settings > Storage locations** for all folders.

- `%APPDATA%\drums` holds settings, kit mappings, history and the library index. Generated and edited charts go in `imports\charts` and extracted packs in `imports\packs`.
- `%LOCALAPPDATA%\MI-Drums\demucs-v1` holds standard audio tools, models and mixes. Optional Pro uses `%MI_DRUMS_HOME%` with CUDA packages under `venv` when installed separately.

## Download and play

1. Open [Releases](https://github.com/hermesx101/MIDrums/releases). Run the stable Windows executable or extract the preview ZIP and run `MI-Drums.exe`.
2. Connect the kit, select its MIDI input and run **Setup Wizard**.
3. Import a MIDI file in **Track Library**, choose **Practice** and press **Play**.

[Contributing](CONTRIBUTING.md) · [Changelog](CHANGELOG.md) · [Security](SECURITY.md) · [MIT](LICENSE-MIT) or [Apache 2.0](LICENSE-APACHE)
