# Audio processing in MI Drums

This guide covers the 1.2.0 preview. MIDI practice and editing work without downloading any models. Audio processing runs locally. First use needs internet access for tools and model files.

## Generate a drum chart

Choose **Add track > Generate MIDI** and select a recording. Change **Transcription quality** under **Settings > Appearance and preferences**.

- **Fast** detects drum hits in the full mix and uses a fixed tempo.
- **Balanced** is the default. It analyses the full mix and follows tempo changes when the optional beat tracker is available.
- **Enhanced** combines predictions from the original recording and the isolated drum track. It takes longer and can help when other instruments obscure the drums.

Start with Balanced. Use **Create another version** to compare a difficult passage in Enhanced. In **Edit MIDI**, select **Uncertain only** to review optional hits, then **Save a copy** to preserve the original.

## Remove drums

Link a backing track in Practice and choose **Remove drums**. MI Drums saves the isolated drums and a backing mix. Toggle **No drums** to compare the result with the original.

## Accuracy

Results vary with the recording and mix. Check cymbals, quiet notes and simultaneous hits before using a generated chart for scoring. Drum removal can leave percussion behind or soften other instruments. Earlier synthetic tests do not establish an accuracy percentage for complete songs or the current Pro setup.

## Setup and storage

On Windows x64, standard tools install on demand and run on the CPU. Fast and Balanced share about 150 MiB. Drum removal uses about 1.62 GiB. Enhanced uses about 1.65 GiB including drum removal. Saved audio needs additional space.

The optional Pro environment uses about 6.1 GiB and requires separate setup. For NVIDIA acceleration, use a compatible driver and matching CUDA builds of PyTorch and torchaudio. MI Drums detects `%LOCALAPPDATA%\MI-Drums\Pro` automatically. Check CPU and GPU use in Settings. See the [setup guide](GUIDE.md#optional-pro-runtime) for tested versions and the GPU check.

## Models and credits

- **ADTOF Frame_RNN** by M. Zehren, M. Alunno and P. Bientinesi detects and classifies drum hits. [Silly MIDI Tools](https://github.com/Sillybit-io/audio-to-midi-app) converted the model to ONNX. MI Drums uses the [unmodified conversion and its attribution notice](https://huggingface.co/thebluescreen/adtof-drums-onnx/blob/main/NOTICE.md). The model is for **noncommercial use only** under [CC BY-NC-SA 4.0](https://creativecommons.org/licenses/by-nc-sa/4.0/).
- **Hybrid Demucs** separates drums from the backing mix. Pro can use [Demucs v4](https://github.com/facebookresearch/demucs).
- **MDX23C-DrumSep** by aufr33 and jarredou, through openmirlab's mdxnet-infer, separates kick, snare, toms, hi-hat, ride and crash for Enhanced analysis in Pro.
- **[Beat This!](https://github.com/CPJKU/beat_this)** by CPJKU estimates beats and downbeats for tempo tracking in Pro.

Third-party software and model weights have their own terms. Check each project's licence before redistributing files.