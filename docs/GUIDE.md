# MI Drums

Practice on an electronic drum kit with a scrolling timeline or sheet music. MI Drums listens to your MIDI hits, shows which ones landed early or late, and lets you loop the bars that need work.

[Download for Windows](https://github.com/hermesx101/MIDrums/releases/tag/v1.2.0-dev.2) · [Quick start](#quick-start) · [Track search](#find-tracks) · [Audio tools](#choosing-a-transcription-mode) · [CUDA setup](#optional-pro-runtime)

> **1.2.0-dev.2 preview**
> This README covers the development build. The latest published release may have fewer features. See the [release notes](RELEASE_NOTES.md) for changes, known limitations and contributor credits.

## Quick start

1. Extract the Windows x64 ZIP and run **MI-Drums.exe**. You can practice with MIDI offline without an account, Python or an NVIDIA GPU.
2. Connect your electronic kit and select its MIDI input. Open **MIDI Monitor** and hit a pad to check the connection. Run **Setup Wizard** to map the kit.
3. Open **Track Library > + Add track > Import files** and select a **.mid** or **.midi** file. You can also drop it onto the window.
4. Choose **Practice** and press **Play**. Use **Practice settings** to switch between Timeline and Sheet Music. Select an audio output for the metronome or backing track.
5. Open **Timing by bar**, select a difficult bar and choose **Loop bar**. Each pass clears the previous hit markers and keeps the session totals.

![Practice timeline with MIDI hit feedback](images/practice-timeline.png)

## What's new in the preview

| Goal | Start here |
| --- | --- |
| Look up a song | [Find tracks](#find-tracks) opens Songsterr and can match a recording through Apple. |
| Practice with a recording | Choose **Free play** or [remove the drums](#backing-tracks-and-optional-drum-removal) and play over the backing mix. |
| Turn audio into sheet music | [Generate MIDI](#generate-midi) creates an editable draft. **Balanced** is the default. |
| Correct a chart | [Edit MIDI](#edit-midi) lets you adjust notes and save a copy. |
| Work on timing | [Practice controls](#practice-controls) include Focus mode, daily routines and automatic tempo increases. |

## Track library

### Import files

Drop MIDI, audio, folders or ZIP packs into the window. Supported audio formats include WAV, MP3, FLAC and OGG. M4A, AAC and WebM may require FFmpeg. Import **Groove.mid** and **Groove.wav** together to link the backing automatically. Ambiguous matches stay separate.

Open **…** beside a track to rename it or show its file location. To remove just the entry, choose **Remove from Library** and confirm **Remove**. Your files, cached audio and practice history stay on disk.

Keep loose files in place because the library uses their original paths. On Windows, extracted packs and generated charts live in the `packs` and `charts` folders under `%APPDATA%\drums\imports`.

### Find tracks

Use **Search tracks** to filter your local library. To look up a new song, open **Add track > Find tracks**.

1. Enter the artist or song title.
2. Optionally choose **Match title with Apple**. MI Drums uses curl to request up to ten iTunes matches. Check the artist and duration, then select a recording to fill in the search.
3. Press Enter or choose **Search Songsterr** to open the results in your browser. Downloads and any payments happen on Songsterr.
4. Drop a MIDI file or ZIP you have permission to use into MI Drums, or choose **Add track > Import files**.

Online searches send your query to the selected service. Your audio stays on your computer.

### Edit MIDI

For imported MIDI, choose **Edit MIDI**, select a track and channel, then adjust start time, key, velocity or length. Add or remove notes and **Save a copy**. Other tracks, controller events and tempo changes stay in the copy. Choose **Save MIDI…** to export it.

### Generate MIDI

For audio alone, choose **Free play** to play along immediately. For notation and scoring, choose **Add track > Generate MIDI** and select a file or library recording. Set **Transcription quality** under **Settings > Appearance and preferences**. Use **… > Create another version** on an existing draft to compare modes.

### Choosing a transcription mode

The Windows x64 preview download is about **4.2 MiB** (9 MiB unpacked executable). Standard processing runs on CPU. Only the optional Pro setup supports NVIDIA acceleration.

| Feature | What it does | Approx. installed tools and models |
| --- | --- | ---: |
| MIDI practice, editing and search | Play and edit charts, filter the library or search online | None |
| Fast | Generate MIDI from the full mix at a fixed tempo | 150 MiB |
| Balanced (default) | Analyse the full mix with beat tracking when available | Same 150 MiB |
| Remove drums | Separate the drums and save a backing mix with Demucs | 1.62 GiB |
| Enhanced | Combine full-mix and isolated drum predictions | 1.65 GiB including drum removal |
| Optional Pro runtime | Add six-part drum analysis to Enhanced, Beat This! tempo tracking and optional CUDA | About 6.1 GiB |

These are measured disk sizes on one Windows installation. Modes share files, so avoid adding the rows together. Allow extra space for downloads, temporary files and saved audio. As a starting point, leave 2 GiB free for standard Enhanced or drum removal and 8 GiB for Pro. Longer recordings can need more.

See [standard setup](#standard-setup) and [optional Pro runtime](#optional-pro-runtime) for dependencies and CUDA checks.

### Reviewing a draft

Parentheses around a note mark an optional hit in a generated chart. Skipping it incurs no miss. A correct hit earns credit. Choose **Edit MIDI > Uncertain only** to review these hits. You can adjust times and instruments, confirm hits, add or remove notes and correct BPM without shifting hits. **Save a copy** preserves the original. **Save MIDI…** exports all notes. Other players interpret optional hits as quiet notes.

Balanced and Enhanced can export a variable tempo map. Without the optional beat tracker the app estimates a steady pulse.

Check the draft against the recording before scoring a performance. With six-part separation, Enhanced can estimate open hats, rides, tom pitches and velocities. Cymbals and fills can be misidentified. Export timing can drift when the beat tracker stops early.

The optional transcription model is **for noncommercial use only**. [ADTOF Frame_RNN](https://huggingface.co/thebluescreen/adtof-drums-onnx/blob/main/NOTICE.md) by M. Zehren, M. Alunno and P. Bientinesi was converted to ONNX by [Silly MIDI Tools](https://github.com/Sillybit-io/audio-to-midi-app). The app downloads the [unmodified model](https://huggingface.co/thebluescreen/adtof-drums-onnx) separately under [CC BY-NC-SA 4.0](https://creativecommons.org/licenses/by-nc-sa/4.0/).

## Practice controls

Press **Play** to begin and use the same button to pause. Choose **BPM** for speed presets or **Loop** for a repeating section. Custom ranges include both displayed bars.

**Practice settings** contains the Timeline and Sheet Music views, next-hit visibility, metronome, count-in, subdivisions, lookahead, backing tracks and timing offsets.

Press **F11** for Focus mode. Move the mouse to reveal playback controls. Press **Esc** or **F11** to exit.

Choose a bar range in **Loop**. Each pass clears the timeline markers, sheet feedback and last result. The session totals include earlier passes. Turn the loop off to continue through the rest of the track.

### Reading the score

![Drum notation in Sheet Music](images/sheet-music.png)

Sheet music combines adjacent bars with identical written rhythms, instruments and optional markers. The count shows total plays or the current pass during playback. A horizontal rest with a number represents several empty measures. Original notes, playback and scoring remain expanded. A short lead-in can shift the written grid of a generated chart relative to the transport's bar boundaries.

### Timing and routines

Feedback distinguishes correct, early, late, wrong-drum, missed and extra hits.

Open **Practice > Timing by bar** to pause and review the current attempt. Performance Analysis opens the chosen session. Progress opens the latest session. Reviewing history requires the original MIDI file.

- The suggested bar has the most targets missed, played on the wrong drum or outside the good timing window. Pick any scored bar on the timing map and choose **Loop bar**. Press Play to begin a new attempt.
- Blue indicates early hits and amber indicates late hits. The signed mean in milliseconds includes only hits on the correct drum. Opposite offsets can cancel, so check the early and late counts as well.
- **Where to focus** shows the lowest on-time rate for instruments, beat subdivisions and assigned limbs. Use **Drum details and limb assignments** for single-limb parts. MIDI does not tell which hand played a pad. Leave alternating parts unassigned. Assignments apply across tracks.
- For **Increase tempo automatically** in the BPM menu, lower Practice BPM below the original and choose a loop. Two consecutive passes with at least 90% on-time hits raise the tempo by 3 BPM by default, up to the original tempo. You can change the step. Extra mapped hits count against this threshold. Unload backing audio first.

From **Track Library > Daily routine**, add tracks in order. Set minutes and BPM for each exercise. Start the routine and press Play. The timer excludes pauses and count-ins. Select the timer to change exercises or end the routine. Review a timed exercise with Timing by bar before loading the next one. Timed loops do not create completed-song records.

The routine and limb assignments share the local practice settings file. Earlier app versions can discard these new fields when saving settings.

## Appearance and reports

Open **Settings > Appearance and preferences** to choose Light, Dark, or System, change the UI scale, or pick an accent. Apricot is the warm default. The app remembers your choices on this computer.

Use **Analysis** to review a completed session and **Progress** to compare sessions for the same track. Both views update after a session is saved. Use **Refresh** if you edited the history file outside the app.

## Kit mapping

Use **Drum Mapping** to assign multiple inputs to one drum or map closed, open and pedal hi-hat sounds. If your kit sends the same stick note for open and closed hits, see [pedal-position hi-hat mode](SHARED_HI_HAT.md).

### Separate cymbals

In Setup or Drum Mapping, use **Crash** for the first crash and **Ride** for the bow. Assign a distinct input to **Crash 2** or **Ride Bell** to score it separately. If the input is already an alias, remove it from the grouped instrument first. Skip either optional step to keep grouped scoring for that instrument.

Standalone Sheet Music shows both cymbals separately. In Practice, the score follows your kit configuration. General MIDI exercises use note 57 for Crash 2 and 53 for Ride Bell. The physical kit can send different note numbers. The kit must send distinguishable inputs for separate scoring.

## Backing tracks and optional drum removal

Choose **+ Backing track** in Practice to link a WAV, MP3, FLAC or Ogg Vorbis file to the current lesson. Reopening the lesson restores the original recording. Compressed files use a temporary WAV for accurate seeking. Click the waveform to seek. **Track > Remove audio** clears the link and keeps the file. Older versions may discard links when saving the library.

For free play, open **MIDI Monitor** and add a backing track there. Monitor selections are temporary. Practice settings let you adjust the sync offset or turn off automatic playback. Use the recording’s original BPM for sync. Changing practice tempo does not stretch the recording.

Choose **Remove drums…** to review storage and audio quality before confirming. The backing row shows setup and processing progress. The drumless mix starts at the current playback position when ready. Toggle **No drums** to compare it with the original. The model can leave traces of percussion or soften other instruments.

### Standard setup

On Windows x64, first use downloads a private Python runtime and the packages for the selected task. No separate Python installation, administrator access or NVIDIA hardware is required. Fast and Balanced use ONNX Runtime and ADTOF. Enhanced and **Remove drums** also need CPU PyTorch, torchaudio and the 335 MB [Hybrid Demucs model](https://docs.pytorch.org/audio/2.7.0/tutorials/hybrid_demucs_tutorial.html). Drum removal alone skips ADTOF. The app can reuse a full installation for lighter modes. An earlier lightweight runtime may remain on disk.

Once the required models are cached, processing works offline. If setup fails, check your connection and free space, then retry the action. Other platforms still require Python 3.10-3.13 with venv and pip for standard processing.

### Optional Pro runtime

Pro is a separate Python environment used by the same app. The Windows ZIP excludes Python, CUDA libraries and model weights. Automatic setup installs the standard CPU tools only.

For GPU acceleration, use a CUDA-capable NVIDIA GPU, a driver compatible with the PyTorch CUDA build and matching CUDA builds of PyTorch and torchaudio. The preview was tested on an RTX 3050 Laptop GPU with 4 GB VRAM and driver 621.01. Minimum RAM and VRAM have not been established.

| Component | Tested configuration |
| --- | --- |
| Runtime | Python 3.13.18, NumPy 2.2.6, SoundFile 0.13.1 |
| GPU processing | PyTorch and torchaudio 2.7.1+cu126 (CUDA 12.6) |
| Drum removal | Demucs 4.1.0 with `htdemucs_ft` |
| Enhanced drum analysis | mdxnet-infer 0.1.0 with MDX23C-DrumSep for kick, snare, toms, hi-hat, ride and crash |
| Beat and downbeat tracking | beat-this 1.1.0 for Balanced and Enhanced |
| Hit detection | ADTOF with ONNX Runtime 1.22.1 on CPU in this setup |

MI Drums detects a Pro environment under `%LOCALAPPDATA%\MI-Drums\Pro` or `%LOCALAPPDATA%\MI-Drums\MI-Drums-Runtime`. Older `C:\MI-Drums-Runtime` and `D:\MI-Drums-Runtime` installations appear in Settings for one-time approval. Only trust installations you control. The selected folder is saved in `%LOCALAPPDATA%\MI-Drums\runtime-path.txt`. An absolute `MI_DRUMS_HOME` overrides discovery.

Open **Settings > Storage locations** to check the active runtime and device. The check runs in the background. Supported stages prefer CUDA when available. Hit detection can still use CPU. After processing, Settings shows the last device reported by each stage in this session.

Pro caches models under the runtime folder. Allow internet access for first-use downloads.

From the extracted app folder, adjust the first line in PowerShell, check the environment, then run the app in the same session. The setting lasts for this session.

```powershell
$env:MI_DRUMS_HOME = 'D:\MI-Drums-Runtime'
& "$env:MI_DRUMS_HOME\venv\Scripts\python.exe" -I -c "import torch, torchaudio, demucs, mdxnet_infer, beat_this, onnxruntime as ort; print(torch.__version__, torch.version.cuda, torch.cuda.is_available(), ort.get_available_providers())"
.\MI-Drums.exe
```

The third value should be `True` for GPU acceleration. PyTorch stages fall back to CPU when CUDA is unavailable. Set `MI_DRUMS_DEVICE=cpu` to force CPU processing. ONNX Runtime selects its provider independently.

### Storage per song

Two roughly three-minute recordings used 45-48 MiB each for the drumless FLAC and isolated drums together. Size varies with the recording. Older WAV mixes still play. Each compressed source or mix in use may also need a temporary WAV of about 11 MB per minute at 44.1 kHz.

Windows stores library paths in `%APPDATA%\drums\track-library.toml`. Standard tools, ADTOF and generated mixes live under `%LOCALAPPDATA%\MI-Drums\demucs-v1`. Clearing this folder removes saved mixes as well as downloaded tools. Close the app and back up any mixes you want to keep first.

## Development

With stable Rust installed, run `cargo run --release --locked -p drums-app` from the repository root. See the [development guide](DEVELOPMENT.md), [product specification](SPECIFICATION.md), [contribution guide](../CONTRIBUTING.md) and [changelog](../CHANGELOG.md).

### Evaluating local MDB Drums recordings

Run `python tools/benchmark_mdb.py "path/to/MDB Drums" "path/to/adtof-1"` in the transcription environment with an installed model and a local [MDB Drums](https://github.com/CarlSouthall/MDBDrums) dataset. The tool reads full mixes and subclass labels and scores Balanced with one-to-one matching within 50 ms. Scores cover detected notes before sheet layout. Pedal hats count as closed hats, ride bells as rides, splash and china as crashes and side sticks as snares. Tambourine labels are ignored. No recordings are included.

## License

The application code is available under [MIT](../LICENSE-MIT) or [Apache 2.0](../LICENSE-APACHE). Optional models have separate terms. The ADTOF transcription model is for noncommercial use only.
