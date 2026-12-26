"""Score Balanced against a local MDB Drums folder, without retrieving recordings."""
import argparse
from pathlib import Path

from benchmark_drums import np, tr

LANES = {36: "Kick", 38: "Snare", 47: "Tom", 42: "Closed/pedal hat",
         46: "Open hat", 49: "Crash", 51: "Ride"}
SUBCLASSES = {
    36: "KD", 38: "SD SDB SDD SDF SDG SDNS SST", 47: "HTT MHT HFT LFT",
    42: "CHH PHH", 46: "OHH", 49: "CRC CHC SPC", 51: "RDC RDB",
}
PITCH = {code: note for note, codes in SUBCLASSES.items() for code in codes.split()}


def annotations(path):
    hits = []
    for line in path.read_text(encoding="utf-8-sig").splitlines():
        fields = line.replace(",", " ").split()
        if not fields:
            continue
        code = fields[-1].upper()
        if code == 'TMB':  # No tambourine lane in the model.
            continue
        if code not in PITCH:
            raise ValueError(f"Unknown subclass {code} in {path.name}")
        hits.append((float(fields[0]), PITCH[code]))
    return hits


def score(reference, estimated, tolerance=.05):
    """Count each hit at most once, matching the earliest compatible pair."""
    counts = []
    for pitch in LANES:
        actual = sorted(t for t, n in reference if n == pitch)
        predicted = sorted(t for t, n in estimated if n == pitch)
        i = matched = 0
        for t in predicted:
            while i < len(actual) and actual[i] < t - tolerance - 1e-9:
                i += 1
            if i < len(actual) and actual[i] <= t + tolerance + 1e-9:
                i += 1
                matched += 1
        counts.append((matched, len(predicted) - matched, len(actual) - matched))
    return np.array(counts)


def f1(counts):
    tp, fp, fn = counts
    return 200 * tp / max(1, 2 * tp + fp + fn)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path, help="MDB Drums directory with annotations and audio")
    parser.add_argument("model", type=Path, help="Existing ADTOF runtime directory")
    args = parser.parse_args()
    paths = sorted((args.root / "annotations/subclass").glob("*_subclass.txt"))
    if not paths or not (args.model / "adtof.onnx").is_file():
        parser.error("Expected local subclass annotations and an installed model")
    session = tr.model(args.model)
    total = np.zeros((len(LANES), 3), dtype=int)
    for path in paths:
        name = path.stem.removesuffix("_subclass")
        audio = args.root / "audio/full_mix" / f"{name}_MIX.wav"
        reference = annotations(path)
        values, _ = tr.activations(audio, session)
        hits, _ = tr.detect(values, "Balanced", audio, session, None)
        counts = score(reference, [(f / 100, n) for f, n, _ in hits])
        total += counts
        print(name, f"{f1(counts.sum(axis=0)):.2f}")
    print(f"{len(paths)} recordings, 50 ms tolerance, TP FP FN F1")
    for name, counts in zip(LANES.values(), total):
        print(name, *counts, f"{f1(counts):.2f}")
    print("Overall", *total.sum(axis=0), f"{f1(total.sum(axis=0)):.2f}")


if __name__ == "__main__":
    main()
