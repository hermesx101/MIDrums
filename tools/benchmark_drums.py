"""Repeatable nonmusical detector test. All hits count, including optional hits."""
import sys
import tempfile
from pathlib import Path
import numpy as np
import soundfile as sf

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "crates/drums-app/src"))
import transcribe as tr


def fixture(seed):
    rng = np.random.default_rng(seed)
    sr = 44100
    interval = [25, 31, 21][seed % 3] if seed >= 100 else 25
    wave = rng.normal(0, .002, sr * (1 + int(np.ceil(.8*interval))))
    labels = []
    t = np.arange(sr // 2) / sr
    for i in range(80):
        frame = 25 + i * interval + rng.integers(-2, 3)
        start = frame * 441
        for group in rng.choice(5, 1 + int(rng.random() < .3), replace=False):
            noise = rng.normal(size=len(t))
            high = np.diff(noise, prepend=0)
            freq = rng.uniform(.88, 1.12)
            def tone(hz):
                return np.sin(2*np.pi*freq*(hz*t + 1.4*(1-np.exp(-80*t))))

            hit = [
                (tone(55) + noise*.9*np.exp(-350*t))*np.exp(-18*t),
                (.65*tone(188)+noise)*np.exp(-24*t),
                (tone(113)+.12*noise)*np.exp(-12*t),
                high*np.exp(-53*t),
                high*np.exp(-6*t),
            ][group]
            wave[start:start+len(t)] += rng.uniform(.14, .9)*hit
            labels.append((frame, tr.PITCHES[group]))
    return wave / np.abs(wave).max(), labels


def score(labels, hits):
    remaining = list(labels)
    counts = np.zeros((5, 3), dtype=int)
    for frame, pitch, _ in hits:
        # The original five-lane benchmark groups open hats and rides.
        pitch = {46: 42, 51: 49}.get(pitch, pitch)
        near = [pair for pair in remaining if pair[1] == pitch and abs(frame-pair[0]) <= 5]
        counts[tr.PITCHES.index(pitch), int(not near)] += 1
        if near:
            remaining.remove(min(near, key=lambda pair: abs(frame-pair[0])))
    for _, pitch in remaining:
        counts[tr.PITCHES.index(pitch), 2] += 1
    return counts


def benchmark(folder, model_folder, seeds):
    session = tr.model(model_folder)
    totals = {}
    residuals = []
    for seed in seeds:
        wave, labels = fixture(seed)
        source = folder / f"probe-{seed}.wav"
        sf.write(source, wave, 44100)
        mix = source.with_suffix(".flac")
        import separate
        separate.separate(source, mix)
        original, _ = sf.read(source)
        backing, _ = sf.read(mix)
        residuals.append(np.mean(backing**2) / np.mean(original**2))
        values, _ = tr.activations(source, session)
        for mode in ("Fast", "Balanced", "Enhanced"):
            hits, bpm = tr.detect(values, mode, source, session, mix)
            totals[mode] = totals.get(mode, 0) + score(labels, hits)
            print(seed, mode, bpm)
    print(f"Mean energy reduction on drum-only clips: {100*(1-np.mean(residuals)):.2f}%")
    print("TP FP FN | F1 for kick, snare, tom, hi-hat, cymbal and all hits")
    for mode, counts in totals.items():
        tp, fp, fn = np.vstack([counts, counts.sum(axis=0)]).T
        print(mode, counts.sum(axis=0), np.round(200*tp/(2*tp+fp+fn), 2))

if __name__ == "__main__":
    seeds = list(map(int, sys.argv[2:])) or range(200, 208)
    with tempfile.TemporaryDirectory() as scratch:
        benchmark(Path(scratch), Path(sys.argv[1]), seeds)
