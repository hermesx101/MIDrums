# Changelog

All notable changes to MI Drums are documented in this file.

## 1.2.0

- MI Drums finds Pro in its local app folder. Older drive-root installations need one approval in Settings. `MI_DRUMS_HOME` remains an optional override.
- Audio settings show CPU or GPU availability and the last device used by each stage. A CUDA system can still run hit detection on CPU.
- **Settings > Storage locations** shows the loaded chart, backing file, preferences, kit mappings, history, audio cache and Pro runtime. Open folders or copy paths directly.
- Practice now scores separate open hi-hat and pedal notes correctly. Kits with one hi-hat input keep grouped scoring.

### Import safeguards

- Updated ZIP, URL and rustix dependencies. Restricted FFmpeg input protocols to local files.

### Library and editing

- Drop MIDI, audio, folders or ZIP packs into the library. Import matching MIDI and audio files together to link them. Additional formats such as M4A, AAC and WebM may need FFmpeg.
- Filter the library with **Search tracks**. In **Add track > Find tracks**, enter an artist or title, optionally match a recording with Apple, then open Songsterr results in your browser. Import a downloaded MIDI or ZIP with **Import files**.
- Choose **Generate MIDI** for a local recording. Compare versions, review uncertain hits and export a corrected copy. For imported MIDI, edit one track and channel while keeping tempo changes, controllers and other tracks.
- Open **…** on a track to rename it, show its file location or remove it. Track options and confirmation now appear in the center of the window, even on long pages. Removing a library entry keeps the files and practice history. A failed save leaves the entry intact.

### Practice and reports

- Link a backing track, follow its waveform or create a drumless mix. Use Focus mode, daily routines and automatic tempo increases for repeated practice.
- Each loop clears old hit markers while preserving session totals. Review timing by bar and start a loop from a difficult section.
- Read repeated measures and long rests in compact notation. Map a second crash and ride bell independently on compatible kits.
- Choose light or dark mode and an accent colour. Analysis and Progress share cached results and load history in the background.

### Processing modes and requirements

The Windows x64 download is about **4.3 MiB** (9 MiB unpacked executable). Standard processing runs on CPU. Only the optional Pro setup supports NVIDIA acceleration.

| Feature | What it does | Approx. installed tools and models |
| --- | --- | ---: |
| MIDI practice, editing and search | Play and edit charts, filter the library or search online | None |
| Fast | Generate MIDI from the full mix at a fixed tempo | 150 MiB |
| Balanced (default) | Analyse the full mix with beat tracking when available | Same 150 MiB |
| Remove drums | Separate the drums and save a backing mix with Demucs | 1.62 GiB |
| Enhanced | Combine full-mix and isolated drum predictions | 1.65 GiB including drum removal |
| Optional Pro runtime | Add six-part drum analysis to Enhanced, Beat This! tempo tracking and optional CUDA | About 6.1 GiB |

These are measured disk sizes on one Windows installation. Modes share files, so avoid adding the rows together. Allow extra space for downloads, temporary files and saved audio. As a starting point, leave 2 GiB free for standard Enhanced or drum removal and 8 GiB for Pro. Longer recordings can need more.

Standard Windows setup downloads Python and models on first use. Pro requires a separately prepared environment. CUDA acceleration needs a compatible NVIDIA GPU and driver. We tested an RTX 3050 Laptop GPU (4 GB VRAM), driver 621.01 and PyTorch and torchaudio 2.7.1+cu126 (CUDA 12.6). Minimum RAM and VRAM remain unverified. ADTOF ran on CPU. See the [guide](docs/GUIDE.md#optional-pro-runtime) for the package list and GPU check.

### Known limitations

- Check draft cymbals, ghost notes and fills before scoring a performance. Exported timing can drift after the last tracked beat. The synthetic benchmark does not exercise the full Enhanced pipeline.
- The optional ADTOF model is for noncommercial use only. Review each model's licence before using or distributing it. Audio processing runs locally. Online search and first-use downloads require a network connection.

See the release notes for credits.

## [1.1.0] - Unreleased

### Practice and sheet music

- Looping clears previous hit markers and the last result on every pass. Session scores still include earlier passes.
- Map Crash 2 and Ride Bell independently in Setup or Drum Mapping. Kits with one crash and one ride keep grouped scoring. Standalone sheet music distinguishes both crashes and the ride bell.
- Enable pedal-position detection for hi-hats that send the same stick note when open and closed. Pedal movement alone does not score a hit.

### Appearance and performance

- Choose Apricot, Blue, Teal, Purple or Amber in Settings. Apricot is the new default. Existing colour choices are preserved.
- Updated light and dark themes, aligned report headings and controls, and removed boxes around the metrics.
- Load practice history in the background and share chart calculations across the library, Analysis and Progress.
- Limit note matching to relevant events, build sheet music in a forward pass after sorting, and draw only visible rows.

### Thanks

[Stanislav Gabenov (@sgabenov)](https://github.com/sgabenov) contributed shared-note hi-hat support, setup instructions and Roland V51/VH-14D replay tests in [PR #3](https://github.com/hermesx101/MIDrums/pull/3) for [issue #1](https://github.com/hermesx101/MIDrums/issues/1). He also requested separate cymbal targets in [issue #2](https://github.com/hermesx101/MIDrums/issues/2).

## [1.0.0] - 2026-08-26

### Added

- Live MIDI device discovery, connection, parsing, monitoring, and disconnect detection.
- Per-device Drum Mapping with explicit conflicts, reassignment, and multiple physical aliases per logical drum.
- Guided Setup Wizard, including hi-hat Note mappings and continuous pedal-CC calibration.
- Track Library and Standard MIDI File import with track metadata and drum-track selection.
- Tempo-aware Practice transport, count-in, seeking, looping, subdivision, and metronome controls.
- Timeline and generated drum Sheet Music views over the same PracticeSession and transport.
- Correct, Early, Late, Wrong Drum, Missed, and Extra feedback with completed-session statistics.
- Selectable audio output, default-device fallback, global gain/mute, test sound, and optional backing audio.
- Progress and detailed Performance Analysis derived from local completed-session history.
- Persisted practice, timing, audio, theme, accent-colour, and UI-scale preferences.
- Confirmed Reset All Data flow limited to application-owned data.

### Known limitations

- Continuous hi-hat pedal CC is calibrated and tracked but does not create a scored hit or infer
  Practice articulation.
- Practice groups General MIDI hi-hat notes 42, 44, and 46 as general `HiHat`; standalone notation
  distinguishes their placement.
- Backing-audio selection is not persisted, and Track Library entries reference their source MIDI paths.
- The Windows executable is unsigned and may trigger Microsoft Defender SmartScreen warnings.
