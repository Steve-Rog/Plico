"""Generates Plico's copy sound: one soft water drop (about 0.3 s, peak -9 dBFS).

Pure synthesis, no samples: a sine whose pitch glides up from 420 to 980 Hz (the "plop" of a drop),
a quiet octave partial, 4 ms attack and a 45 ms exponential decay, a one-pole low-pass to round it
off, and three faint early echoes for the wet tail. Chosen by ear by the user (2026-11-14) over the
older two-note pop, which sounded too bright.

Usage: python3 scripts/assets/generate-copy-sound.py <out.wav>
then:  lame --quiet -m m -b 96 <out.wav> src-tauri/assets/sounds/plico-copy.mp3
"""

import math
import struct
import sys
import wave

RATE = 44100
PEAK_DB = -9


def drop(f_start, f_end, sweep, tau, duration):
    """A droplet: the pitch rises from f_start towards f_end (time constant `sweep`), the level
    falls with time constant `tau`."""
    samples = []
    phase = 0.0
    for i in range(int(duration * RATE)):
        t = i / RATE
        freq = f_end - (f_end - f_start) * math.exp(-t / sweep)
        phase += 2 * math.pi * freq / RATE
        envelope = min(1.0, t / 0.004) * math.exp(-t / tau)
        samples.append(envelope * (math.sin(phase) + 0.12 * math.sin(2 * phase)))
    return samples


def low_pass(samples, alpha=0.35):
    out = []
    previous = 0.0
    for value in samples:
        previous += alpha * (value - previous)
        out.append(previous)
    return out


def wet_tail(samples, delays=(0.023, 0.037, 0.051), gain=0.18):
    """A few soft early echoes, so the drop sounds like it falls into water."""
    out = list(samples) + [0.0] * int(0.08 * RATE)
    for delay in delays:
        offset = int(delay * RATE)
        for i, value in enumerate(samples):
            out[i + offset] += value * gain
        gain *= 0.7
    return out


def fade_out(samples, ms=30):
    count = int(ms / 1000 * RATE)
    for i in range(count):
        samples[-1 - i] *= i / count
    return samples


def main(out_path):
    buffer = fade_out(wet_tail(low_pass(drop(420, 980, 0.018, 0.045, 0.22))))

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
