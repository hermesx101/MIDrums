# MI Drums

MI Drums is a native desktop MIDI drum practice application for electronic drum kits. It turns Standard MIDI Files into playable exercises and provides real-time timing, accuracy, and performance feedback.

MI Drums runs locally and does not require a server or cloud account.

[Download the Windows preview](https://github.com/hermesx101/MIDrums/releases/tag/v1.2.0-dev.2) | [Stable release](https://github.com/hermesx101/MIDrums/releases/latest) | [User guide](docs/GUIDE.md)

![MIDrums Timeline](docs/images/practice-timeline.png)

![MIDrums Sheet Music](docs/images/sheet-music.png)

## Features

These features are available in the 1.2.0 preview.

- MIDI device detection and live MIDI Monitor
- Guided Setup Wizard and Drum Mapping
- Multiple MIDI inputs per logical drum
- Closed/open hi-hat and pedal mapping
- Optional [pedal-position hi-hat mode](docs/SHARED_HI_HAT.md) for kits with shared open/closed stick notes
- Separate Crash 2 and Ride Bell scoring on compatible kits
- Track Library with MIDI, audio, folder and ZIP import
- Find tracks on Songsterr and edit imported or generated MIDI
- AI drum removal with Demucs and audio-to-MIDI transcription with ADTOF
- Practice mode with tempo, count-in, loops, and lookahead
- Real-time Timeline and drum feedback
- Generated drum Sheet Music
- Metronome and selectable audio output
- Optional backing tracks
- Correct, Early, Late, Wrong Drum, Missed, and Extra feedback
- Session statistics, Performance Analysis, and Progress tracking
- Customizable theme, accent colour, and UI scale
- CPU and GPU status, storage locations and Reset All Data

## Requirements

- Windows x86_64 (currently tested platform)
- A MIDI-capable electronic drum kit for live practice
- An audio output device for metronome, test audio, and backing tracks
- Standard MIDI Files (`.mid` / `.midi`) for practice
- Optional audio tools download on first use. Allow about 150 MiB for Fast or Balanced, 1.65 GiB for Enhanced, or 6.1 GiB for the separate Pro setup. CUDA requires a compatible NVIDIA GPU, driver and PyTorch build.

Drum removal and transcription accuracy vary by recording. ADTOF is for noncommercial use only. See [audio tools and model credits](docs/AUDIO_PROCESSING.md).

## Storage on Windows

MIDI and backing files stay where you imported them. Use **Track Library > Show File Location** for one track or **Settings > Storage locations** for all folders.

- `%APPDATA%\drums` holds settings, kit mappings, history and the library index. Generated and edited charts go in `imports\charts` and extracted packs in `imports\packs`.
- `%LOCALAPPDATA%\MI-Drums\demucs-v1` holds standard audio tools, models and mixes. Pro is detected automatically in `%LOCALAPPDATA%\MI-Drums\Pro`. [Other locations and CUDA setup](docs/GUIDE.md#optional-pro-runtime)

## Download

Extract the [Windows x64 preview ZIP](https://github.com/hermesx101/MIDrums/releases/download/v1.2.0-dev.2/MI-Drums-1.2.0-dev.2-windows.zip) and run `MI-Drums.exe`. The build is unsigned.

[Release notes](docs/RELEASE_NOTES.md) | [Changelog](CHANGELOG.md) | [Contributing](CONTRIBUTING.md)
