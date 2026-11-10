"""Generates Plico's copy sound: a short, soft two-note "pop" (about 120 ms).

Pure synthesis (sine + a quiet octave partial, 1 ms attack, fast exponential decay); no samples.
Usage: python3 scripts/assets/generate-copy-sound.py <out.wav>
then:  lame --quiet -b 96 -m m <out.wav> src-tauri/assets/sounds/plico-copy.mp3
"""

import math
import struct
import sys
import wave

RATE = 44100


def tone(freq, start, duration, amplitude):
    samples = []
    for i in range(int(duration * RATE)):
        t = i / RATE
        envelope = (1 - math.exp(-t * 900)) * math.exp(-t * 38)
        wave_value = math.sin(2 * math.pi * freq * t) + 0.25 * math.sin(2 * math.pi * 2 * freq * t)
        samples.append(amplitude * envelope * wave_value)
    return int(start * RATE), samples


def main(out_path):
    total = int(0.16 * RATE)
    buffer = [0.0] * total
    for start, samples in (tone(988, 0.0, 0.12, 0.38), tone(1480, 0.035, 0.12, 0.30)):
        for i, sample in enumerate(samples):
            if start + i < total:
                buffer[start + i] += sample

    peak = max(abs(x) for x in buffer)
    buffer = [x / peak * 0.55 for x in buffer]

    with wave.open(out_path, "wb") as out:
        out.setnchannels(1)
        out.setsampwidth(2)
        out.setframerate(RATE)
        out.writeframes(b"".join(struct.pack("<h", int(x * 32767)) for x in buffer))


if __name__ == "__main__":
    main(sys.argv[1])
