# MI Drums 1.2.0-dev.2

This preview brings audio import, editable drum charts and optional GPU processing to MI Drums. Existing MIDI practice works without the AI tools.

## Changes since the first preview

- MI Drums finds Pro in its local app folder. Older drive-root installations need one approval in Settings. `MI_DRUMS_HOME` remains an optional override.
- Audio settings show CPU or GPU availability and the last device used by each stage. A CUDA system can still run hit detection on CPU.
- **Settings > Storage locations** shows the loaded chart, backing file, preferences, kit mappings, history, audio cache and Pro runtime. Open folders or copy paths directly.
- Practice now scores separate open hi-hat and pedal notes correctly. Kits with one hi-hat input keep grouped scoring.

## Library and editing

- Drop MIDI, audio, folders or ZIP packs into the library. Import matching MIDI and audio files together to link them. Additional formats such as M4A, AAC and WebM may need FFmpeg.
- Filter the library with **Search tracks**. In **Add track > Find tracks**, enter an artist or title, optionally match a recording with Apple, then open Songsterr results in your browser. Import a downloaded MIDI or ZIP with **Import files**.
- Choose **Generate MIDI** for a local recording. Compare versions, review uncertain hits and export a corrected copy. For imported MIDI, edit one track and channel while keeping tempo changes, controllers and other tracks.
- Open **…** on a track to rename it, show its file location or remove it. Track options and confirmation now appear in the center of the window, even on long pages. Removing a library entry keeps the files and practice history. A failed save leaves the entry intact.

## Practice and reports

- Link a backing track, follow its waveform or create a drumless mix. Use Focus mode, daily routines and automatic tempo increases for repeated practice.
- Each loop clears old hit markers while preserving session totals. Review timing by bar and start a loop from a difficult section.
- Read repeated measures and long rests in compact notation. Map a second crash and ride bell independently on compatible kits.
- Choose light or dark mode and an accent colour. Analysis and Progress share cached results and load history in the background.

## Processing modes and requirements

The Windows x64 download is about **4.2 MiB** (9 MiB unpacked executable). Standard processing runs on CPU. Only the optional Pro setup supports NVIDIA acceleration.

| Feature | What it does | Approx. installed tools and models |
| --- | --- | ---: |
| MIDI practice, editing and search | Play and edit charts, filter the library or search online | None |
| Fast | Generate MIDI from the full mix at a fixed tempo | 150 MiB |
| Balanced (default) | Analyse the full mix with beat tracking when available | Same 150 MiB |
| Remove drums | Separate the drums and save a backing mix with Demucs | 1.62 GiB |
| Enhanced | Combine full-mix and isolated drum predictions | 1.65 GiB including drum removal |
| Optional Pro runtime | Add six-part drum analysis to Enhanced, Beat This! tempo tracking and optional CUDA | About 6.1 GiB |

These are measured disk sizes on one Windows installation. Modes share files, so avoid adding the rows together. Allow extra space for downloads, temporary files and saved audio. As a starting point, leave 2 GiB free for standard Enhanced or drum removal and 8 GiB for Pro. Longer recordings can need more.

Standard Windows setup downloads Python and models on first use. Pro requires a separately prepared environment. CUDA acceleration needs a compatible NVIDIA GPU and driver. We tested an RTX 3050 Laptop GPU (4 GB VRAM), driver 621.01 and PyTorch and torchaudio 2.7.1+cu126 (CUDA 12.6). Minimum RAM and VRAM remain unverified. ADTOF ran on CPU. MI Drums detects `%LOCALAPPDATA%\MI-Drums\Pro` automatically. Check CPU and GPU use in Settings. See the [guide](https://github.com/hermesx101/MIDrums/blob/v1.2.0-dev.2/docs/GUIDE.md#optional-pro-runtime) for the GPU check.

## Import and runtime safeguards

- Updated ZIP, URL and rustix dependencies. Restricted FFmpeg input protocols to local files and removed automatic execution of Python from a fixed drive path.
- Verified grouped, crash-only, bell-only and fully split kits with simulated MIDI. Separate scoring requires distinct MIDI inputs. Physical Roland hardware remains untested.

## Dependency review

The Windows dependency tree still includes [paste](https://rustsec.org/advisories/RUSTSEC-2024-0436.html) and [ttf-parser](https://rustsec.org/advisories/RUSTSEC-2026-0192.html), both marked unmaintained. Other targets still lock quick-xml 0.30.0 ([0194](https://rustsec.org/advisories/RUSTSEC-2026-0194.html), [0195](https://rustsec.org/advisories/RUSTSEC-2026-0195.html)). The Windows build excludes this version. Optional Python environments and third-party weights require separate review.

## Preview limitations

- Check draft cymbals, ghost notes and fills before scoring a performance. Exported timing can drift after the last tracked beat. The synthetic benchmark does not exercise the full Enhanced pipeline.
- The optional ADTOF model is for noncommercial use only. Review each model's licence before using or distributing it. Audio processing runs locally. Online search and first-use downloads require a network connection.

## Credits

Thanks to [Stanislav Gabenov (@sgabenov)](https://github.com/sgabenov) for shared-note hi-hat support and replay tests in [PR #3](https://github.com/hermesx101/MIDrums/pull/3), and for the [separate cymbal request](https://github.com/hermesx101/MIDrums/issues/2). The shared-note fix is already on the main development line.

Thanks to the ADTOF authors, Silly MIDI Tools, Demucs, Beat This!, aufr33 and jarredou for DrumSep, and the mdxnet-infer contributors.
