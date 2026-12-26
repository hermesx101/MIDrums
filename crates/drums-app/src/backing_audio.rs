//! Optional backing-track playback synchronized to the musical transport.
//!
//! `BackingAudio` owns decoded media and its Rodio sink, but it does not own
//! practice time. `DrumApp` seeks and controls it from `MusicalTransport`, the
//! authoritative playback clock.

use rodio::{Decoder, OutputStreamHandle, Sink, Source};
use std::{
    fs::File,
    io::BufReader,
    path::{Path, PathBuf},
    time::Duration,
};

/// Decoded backing media and its current Rodio playback sink.
///
/// Track volume/mute are independent of the application-wide output gain.
/// Keep the source identity separate from the mix currently playing.
pub struct BackingAudio {
    temporary: Option<tempfile::NamedTempFile>,
    decoded_mix: Option<tempfile::NamedTempFile>,
    decoding_mix: bool,
    preparing: Option<std::sync::mpsc::Receiver<Result<tempfile::NamedTempFile, String>>>,
    handle: Option<OutputStreamHandle>,
    sink: Option<Sink>,
    path: Option<PathBuf>,
    original: Option<PathBuf>,
    pub mix: Option<PathBuf>,
    pub mix_ready: bool,
    pending_drumless: bool,
    pub error: Option<String>,
    pub peaks: Vec<f32>,
    scan: Option<std::sync::mpsc::Receiver<(Vec<f32>, Duration)>>,
    duration: Duration,
    volume: f32,
    muted: bool,
    output_gain: f32,
}

impl BackingAudio {
    pub fn new(handle: Option<OutputStreamHandle>, output_gain: f32) -> Self {
        Self {
            temporary: None,
            decoded_mix: None,
            decoding_mix: false,
            preparing: None,
            handle,
            sink: None,
            path: None,
            original: None,
            mix: None,
            mix_ready: false,
            pending_drumless: false,
            error: None,
            peaks: Vec::new(),
            scan: None,
            duration: Duration::ZERO,
            volume: 0.8,
            muted: false,
            output_gain: output_gain.clamp(0.0, 1.0),
        }
    }

    /// Rebuilds the active sink on a newly selected shared output stream.
    pub fn set_output(
        &mut self,
        handle: Option<OutputStreamHandle>,
        output_gain: f32,
    ) -> Result<(), String> {
        let path = self.path.clone();
        let position = self.position();
        let was_playing = self.is_playing();
        if let Some(sink) = self.sink.take() {
            sink.stop();
        }
        self.handle = handle;
        self.output_gain = output_gain.clamp(0.0, 1.0);
        if let Some(path) = path {
            self.rebuild_sink(&path, position, was_playing)?;
        }
        Ok(())
    }

    pub fn set_output_gain(&mut self, output_gain: f32) {
        self.output_gain = output_gain.clamp(0.0, 1.0);
        self.apply_volume();
    }

    pub fn load(&mut self, path: impl AsRef<Path>) -> Result<(), String> {
        let path = path.as_ref();
        if !path.exists() {
            return Err("Audio file unavailable".into());
        }
        if self.handle.is_none() {
            return Err("Audio output device unavailable".into());
        }
        if hound::WavReader::open(path).is_ok() {
            self.rebuild_sink(path, 0., false)?;
            self.preparing = None;
            self.temporary = None;
            self.scan_waveform(path.to_owned());
        } else {
            let native = File::open(path)
                .ok()
                .and_then(|file| Decoder::new(BufReader::new(file)).ok());
            self.unload();
            let (tx, rx) = std::sync::mpsc::channel();
            self.preparing = Some(rx);
            let source_path = path.to_owned();
            std::thread::spawn(move || {
                let res = match native {
                    Some(decoder) => prepare_pcm(decoder).map_err(|e| e.to_string()),
                    None => crate::imports::decode_with_ffmpeg(&source_path),
                };
                let _ = tx.send(res);
            });
        }
        self.decoding_mix = false;
        self.decoded_mix = None;
        self.pending_drumless = false;
        self.original = Some(path.to_owned());
        self.mix = crate::stems::mix_path(path);
        self.mix_ready = self.mix.as_ref().is_some_and(|p| p.is_file());
        self.error = None;
        self.peaks.clear();
        Ok(())
    }

    pub fn preparing(&self) -> bool {
        self.preparing.is_some()
    }

    pub fn finish_preparing(&mut self) -> bool {
        let Some(rx) = &self.preparing else {
            return false;
        };
        let result = match rx.try_recv() {
            Ok(result) => result,
            Err(std::sync::mpsc::TryRecvError::Empty) => return false,
            Err(_) => Err("Audio decoding stopped".into()),
        };
        self.preparing = None;
        if std::mem::take(&mut self.decoding_mix) {
            match result {
                Ok(file) => {
                    self.decoded_mix = Some(file);
                    self.switch_mix();
                }
                Err(e) => self.error = Some(e),
            }
            return self.drumless();
        }
        let result = result.and_then(|file| {
            self.rebuild_sink(file.path(), 0., false)?;
            self.scan_waveform(file.path().to_owned());
            self.temporary = Some(file);
            Ok(())
        });
        if let Err(error) = result {
            self.unload();
            self.error = Some(error);
            return false;
        }
        if self.pending_drumless {
            self.prefer_drumless();
        }
        true
    }

    pub fn prefer_drumless(&mut self) {
        self.pending_drumless = self.preparing();
        if !self.pending_drumless && !self.drumless() && self.mix_ready {
            self.switch_mix();
        }
    }

    fn scan_waveform(&mut self, source: PathBuf) {
        let (tx, rx) = std::sync::mpsc::channel();
        self.scan = Some(rx);
        std::thread::spawn(move || {
            if let Some(data) = waveform(&source) {
                let _ = tx.send(data);
            }
        });
    }

    pub fn poll_waveform(&mut self) {
        let Some(scan) = &self.scan else { return };
        match scan.try_recv() {
            Ok((peaks, duration)) => {
                self.peaks = peaks;
                self.duration = duration;
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => return,
            Err(_) => {}
        }
        self.scan = None;
    }

    pub fn drumless(&self) -> bool {
        self.path.is_some()
            && (self.path == self.mix
                || self
                    .decoded_mix
                    .as_ref()
                    .is_some_and(|f| Some(f.path()) == self.path.as_deref()))
    }

    pub fn switch_mix(&mut self) {
        if self.preparing() {
            return;
        }
        let path = if self.drumless() {
            self.temporary
                .as_ref()
                .map(|file| file.path().to_owned())
                .or_else(|| self.original.clone())
        } else if let Some(file) = &self.decoded_mix {
            Some(file.path().to_owned())
        } else if let Some(mix) = self
            .mix
            .clone()
            .filter(|p| p.extension().is_some_and(|ext| ext == "flac"))
        {
            // Decode once per open track, leaving playback running during the switch.
            let (tx, rx) = std::sync::mpsc::channel();
            self.preparing = Some(rx);
            self.decoding_mix = true;
            std::thread::spawn(move || {
                let result = File::open(mix)
                    .map_err(|e| e.to_string())
                    .and_then(|file| Decoder::new(BufReader::new(file)).map_err(|e| e.to_string()))
                    .and_then(|decoder| prepare_pcm(decoder).map_err(|e| e.to_string()));
                let _ = tx.send(result);
            });
            return;
        } else {
            self.mix.clone()
        };
        if let Some(path) = path {
            self.error = self
                .rebuild_sink(&path, self.position(), self.is_playing())
                .err();
            self.mix_ready = self.mix.as_ref().is_some_and(|p| p.is_file());
        }
    }

    fn rebuild_sink(
        &mut self,
        path: &Path,
        position: f64,
        should_play: bool,
    ) -> Result<(), String> {
        let handle = self
            .handle
            .as_ref()
            .ok_or("Audio output device unavailable")?;
        let file = File::open(path).map_err(|e| e.to_string())?;
        let decoder = Decoder::new(BufReader::new(file))
            .map_err(|e| format!("Could not decode audio file: {e}"))?;
        let duration = decoder.total_duration().unwrap_or_default();
        let sink = Sink::try_new(handle).map_err(|e| e.to_string())?;
        sink.pause();
        sink.append(decoder);
        if position > 0.0 {
            sink.try_seek(Duration::from_secs_f64(position))
                .map_err(|error| format!("Could not restore backing-track position: {error}"))?;
        }
        self.duration = duration;
        self.path = Some(path.to_owned());
        self.sink = Some(sink);
        self.apply_volume();
        if should_play {
            if let Some(sink) = &self.sink {
                sink.play();
            }
        }
        Ok(())
    }
    pub fn unload(&mut self) {
        if let Some(s) = self.sink.take() {
            s.stop();
        }
        self.path = None;
        self.temporary = None;
        self.preparing = None;
        self.original = None;
        self.mix = None;
        self.decoding_mix = false;
        self.decoded_mix = None;
        self.pending_drumless = false;
        self.mix_ready = false;
        self.error = None;
        self.peaks.clear();
        self.scan = None;
        self.duration = Duration::ZERO;
    }
    pub fn play(&mut self) {
        if self.sink.as_ref().is_some_and(Sink::empty) {
            if let Err(e) = self.seek(0.) {
                self.error = Some(e);
                return;
            }
        }
        if let Some(s) = &self.sink {
            s.play();
        }
    }
    pub fn pause(&self) {
        if let Some(s) = &self.sink {
            s.pause();
        }
    }
    pub fn stop(&mut self) {
        if let Some(s) = &self.sink {
            s.pause();
            let _ = self.seek(0.);
        }
    }
    pub fn seek(&mut self, seconds: f64) -> Result<(), String> {
        // Rodio discards the decoder at EOF. A loop needs a fresh one.
        if self.sink.as_ref().is_some_and(Sink::empty) {
            let path = self.path.clone().ok_or("No backing track loaded")?;
            let resume = self.sink.as_ref().is_some_and(|s| !s.is_paused());
            return self.rebuild_sink(&path, seconds, resume);
        }
        self.sink
            .as_ref()
            .ok_or("No backing track loaded")?
            .try_seek(Duration::from_secs_f64(
                seconds.clamp(0.0, self.duration.as_secs_f64()),
            ))
            .map_err(|e| e.to_string())
    }
    pub fn position(&self) -> f64 {
        self.sink
            .as_ref()
            .map(|s| s.get_pos().as_secs_f64())
            .unwrap_or(0.0)
    }
    pub fn duration(&self) -> f64 {
        self.duration.as_secs_f64()
    }
    pub fn is_loaded(&self) -> bool {
        self.original.is_some()
    }
    pub fn is_playing(&self) -> bool {
        self.sink
            .as_ref()
            .is_some_and(|sink| !sink.is_paused() && !sink.empty())
    }
    pub fn path(&self) -> Option<&Path> {
        self.original.as_deref()
    }
    pub fn volume(&self) -> f32 {
        self.volume
    }
    pub fn set_volume(&mut self, v: f32) {
        self.volume = v.clamp(0.0, 1.0);
        self.apply_volume();
    }
    pub fn muted(&self) -> bool {
        self.muted
    }
    pub fn set_muted(&mut self, v: bool) {
        self.muted = v;
        self.apply_volume();
    }
    fn apply_volume(&self) {
        if let Some(s) = &self.sink {
            s.set_volume(if self.muted {
                0.0
            } else {
                self.volume * self.output_gain
            });
        }
    }
}

// Rodio 0.20 cannot reliably seek every compressed format. Stream PCM to
// a temporary file so the audio callback never seeks a compressed decoder.
fn prepare_pcm(
    decoder: Decoder<BufReader<File>>,
) -> Result<tempfile::NamedTempFile, Box<dyn std::error::Error>> {
    let mut file = tempfile::NamedTempFile::new()?;
    let spec = hound::WavSpec {
        channels: decoder.channels(),
        sample_rate: decoder.sample_rate(),
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut writer = hound::WavWriter::new(std::io::BufWriter::new(&mut file), spec)?;
    for sample in decoder {
        writer.write_sample(sample)?;
    }
    if writer.duration() == 0 {
        return Err("Empty audio file".into());
    }
    writer.finalize()?;
    Ok(file)
}

// Decode once off the UI thread. Combine adjacent bins as the track grows
// so even files without duration metadata use bounded memory.
fn waveform(path: &Path) -> Option<(Vec<f32>, Duration)> {
    let audio = Decoder::new(BufReader::new(File::open(path).ok()?)).ok()?;
    let rate = audio.sample_rate() as u64 * audio.channels() as u64;
    let mut bins = Vec::with_capacity(2048);
    let mut width = 1024;
    let mut count = 0u64;
    let mut peak = 0f32;
    for sample in audio {
        peak = peak.max(sample.unsigned_abs() as f32 / 32768.);
        count += 1;
        if count.is_multiple_of(width) {
            bins.push(peak);
            peak = 0.;
            if bins.len() == 2048 {
                for i in 0..1024 {
                    bins[i] = bins[2 * i].max(bins[2 * i + 1]);
                }
                bins.truncate(1024);
                width *= 2;
            }
        }
    }
    if !count.is_multiple_of(width) {
        bins.push(peak);
    }
    Some((bins, Duration::from_secs_f64(count as f64 / rate as f64)))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn waveform_keeps_partial_bins_and_full_scale_negative_samples() {
        let path = std::env::temp_dir().join(format!("midrums-wave-{}.wav", std::process::id()));
        let mut wav = b"RIFF".to_vec();
        let size = 2 * (2048 * 1024 + 1u32);
        wav.extend((36 + size).to_le_bytes());
        wav.extend(b"WAVEfmt ");
        wav.extend(16u32.to_le_bytes());
        wav.extend([1, 0, 1, 0]);
        wav.extend(48000u32.to_le_bytes());
        wav.extend(96000u32.to_le_bytes());
        wav.extend([2, 0, 16, 0]);
        wav.extend(b"data");
        wav.extend(size.to_le_bytes());
        wav.resize(44 + size as usize - 2, 0);
        wav.extend(i16::MIN.to_le_bytes());
        std::fs::write(&path, wav).unwrap();
        let (bins, duration) = waveform(&path).unwrap();
        std::fs::remove_file(path).unwrap();
        assert_eq!(bins.len(), 1025);
        assert_eq!(bins.last(), Some(&1.));
        assert!((duration.as_secs_f64() - size as f64 / 96000.).abs() < 1e-8);
    }

    #[test]
    fn missing_audio_is_reported_without_crashing() {
        let mut audio = BackingAudio::new(None, 1.0);
        let missing =
            std::env::temp_dir().join(format!("missing-audio-{}.mp3", std::process::id()));
        assert!(audio.load(missing).unwrap_err().contains("unavailable"));
    }

    #[test]
    fn shared_output_gain_does_not_change_track_volume_or_mute() {
        let mut audio = BackingAudio::new(None, 0.5);
        audio.set_volume(0.7);
        audio.set_muted(true);
        audio.set_output_gain(0.25);
        assert_eq!(audio.volume(), 0.7);
        assert!(audio.muted());
        assert!(audio.set_output(None, 0.8).is_ok());
    }
}
