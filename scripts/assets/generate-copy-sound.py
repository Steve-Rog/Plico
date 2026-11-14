"""Generates Plico's copy sound: one short, soft tick (45 ms, peak -16 dBFS).

Pure synthesis, no samples: a sine gliding slightly down from 1850 to 1700 Hz with a faint octave
partial, 1.5 ms attack and a 9 ms exponential decay, so it reads as a quiet UI tick rather than a
note. Chosen by ear by the user (2026-11-14) over a two-note pop and a water drop, both judged
too loud and too long.

Usage: python3 scripts/assets/generate-copy-sound.py <out.wav>
then:  lame --quiet -m m -b 96 <out.wav> src-tauri/assets/sounds/plico-copy.mp3
"""

import math
import struct
import sys
import wave

RATE = 44100
PEAK_DB = -16


def tick(f_start, f_end, duration, tau, attack=0.0015, partial=0.05):
    """A short tone whose pitch moves linearly from f_start to f_end, decaying with `tau`."""
    samples = []
    phase = 0.0
    for i in range(int(duration * RATE)):
        t = i / RATE
        freq = f_start + (f_end - f_start) * min(1.0, t / duration)
        phase += 2 * math.pi * freq / RATE
        envelope = min(1.0, t / attack) * math.exp(-t / tau)
        samples.append(envelope * (math.sin(phase) + partial * math.sin(2 * phase)))
    return samples


def main(out_path):
    buffer = tick(1850, 1700, 0.045, 0.009)

    peak = max(abs(x) for x in buffer)
    scale = 10 ** (PEAK_DB / 20) / peak
    buffer = [x * scale for x in buffer]

    with wave.open(out_path, "wb") as out:
        out.setnchannels(1)
        out.setsampwidth(2)
        out.setframerate(RATE)
        out.writeframes(b"".join(struct.pack("<h", int(x * 32767)) for x in buffer))


if __name__ == "__main__":
    main(sys.argv[1])
