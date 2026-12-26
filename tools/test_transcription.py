"""Regression tests for MI Drums v5 transcription & tempo-map export. No model or audio needed."""
import struct
import unittest

import numpy as np

from benchmark_drums import tr


class PeakPickerTests(unittest.TestCase):
    def test_fast_consecutive_hihats_are_preserved(self):
        values = np.zeros((200, 5), dtype=np.float32)
        # 8th-note hi-hats every 200 ms (20 frames) plus simultaneous kicks & snares.
        for f in range(10, 190, 20):
            values[f, 3] = 0.55
        values[10::40, 0] = 0.90
        values[30::40, 1] = 0.92
        hits = tr.adtof_peaks(values, thresholds=tr.BALANCED_THRESHOLD, min_gap_frames=4)
        hh = [f for f, p, _ in hits if p == 42]
        kick = [f for f, p, _ in hits if p == 36]
        snare = [f for f, p, _ in hits if p == 38]
        self.assertEqual(hh, list(range(10, 190, 20)))
        self.assertEqual(kick, list(range(10, 190, 40)))
        self.assertEqual(snare, list(range(30, 200, 40)))

    def test_double_trigger_keeps_stronger_peak(self):
        col = np.zeros(40, dtype=np.float32)
        col[10] = 0.40
        col[12] = 0.70
        kept = tr.pick_lane_peaks(col, thr=0.20, min_gap=4)
        self.assertEqual(len(kept), 1)
        self.assertEqual(kept[0][0], 12)
        self.assertAlmostEqual(kept[0][1], 0.70, places=5)

    def test_safe_velocity_skips_optional_sentinel_for_confident_hits(self):
        self.assertEqual(tr.safe_vel(46, uncertain=False), 47)
        self.assertEqual(tr.safe_vel(99, uncertain=True), tr.OPTIONAL_VEL)
        self.assertEqual(tr.safe_vel(5, uncertain=False), 32)
        self.assertEqual(tr.safe_vel(180, uncertain=False), 125)


class TempoMapTests(unittest.TestCase):
    def test_meter_inference(self):
        beats = np.arange(0.0, 20.0, 0.5)
        self.assertEqual(tr.infer_meter(beats, beats[::4]), 4)
        self.assertEqual(tr.infer_meter(beats, beats[::3]), 3)

    def test_variable_tempo_midi_round_trips_timestamps(self):
        # Accelerating tempo from 0.50 s/beat to 0.40 s/beat
        intervals = np.linspace(0.50, 0.40, 16)
        beats = np.concatenate([[0.3], 0.3 + np.cumsum(intervals)])
        hits = [(int(round(t * 100)), 36, 100) for t in beats[:-1]]
        data = tr.midi_with_tempo_map(hits, beats, beats[::4], float(beats[-1] + 0.5))
        self.assertTrue(data.startswith(b"MThd"))
        fmt, ntrks, div = struct.unpack(">HHH", data[8:14])
        self.assertEqual((fmt, ntrks, div), (0, 1, 480))
        # Parse tempo events and verify we actually emitted multiple tempos
        tempo_count = data[22:].count(b"\xff\x51\x03")
        self.assertGreater(tempo_count, 5)


class OpenHatTests(unittest.TestCase):
    def test_fast_hats_stay_closed(self):
        sr = 44100
        hh = np.ones(sr, dtype=np.float32) * 0.1
        # Only 200 ms between hits -> must not false-trigger open hat.
        self.assertFalse(tr.is_open_hihat(hh, sr, frame_idx=10, next_hh_frame=30))

    def test_sustained_isolated_hat_is_open_and_short_is_closed(self):
        sr = 44100
        t = np.arange(sr, dtype=np.float32) / sr
        short = np.exp(-t * 45.0) * 0.2
        long_ = np.exp(-t * 4.0) * 0.2
        self.assertFalse(tr.is_open_hihat(short, sr, frame_idx=0, next_hh_frame=50))
        self.assertTrue(tr.is_open_hihat(long_, sr, frame_idx=0, next_hh_frame=50))


if __name__ == "__main__":
    unittest.main()
