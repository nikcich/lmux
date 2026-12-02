#!/usr/bin/env python3
"""Synthesizes packaging/sounds/ding.wav: a bright bell strike with ringing overtones (mono, 44.1 kHz, 16-bit)."""
import math
import random
import struct
import wave
from pathlib import Path

RATE = 44100
DUR = 1.5
F0 = 1318.5  # E6
PARTIALS = [(1.0, 1.00, 3.0), (2.0, 0.55, 4.2), (2.76, 0.40, 5.5), (4.07, 0.22, 8.0), (5.4, 0.12, 11.0), (0.5, 0.35, 2.2)]
random.seed(7)
n = int(RATE * DUR)
samples = []
for i in range(n):
    t = i / RATE
    v = 0.0
    for ratio, amp, decay in PARTIALS:
        v += amp * math.sin(2 * math.pi * F0 * ratio * t) * math.exp(-decay * t)
    if t < 0.004:
        v += (random.random() * 2 - 1) * 1.4 * (1 - t / 0.004)
    attack = min(1.0, t / 0.0015)
    samples.append(v * attack)
peak = max(abs(s) for s in samples)
scale = 0.9 / peak
out = Path(__file__).resolve().parent / "sounds" / "ding.wav"
with wave.open(str(out), "wb") as w:
    w.setnchannels(1)
    w.setsampwidth(2)
    w.setframerate(RATE)
    w.writeframes(b"".join(struct.pack("<h", int(max(-1, min(1, s * scale)) * 32767)) for s in samples))
print("wrote", out, out.stat().st_size, "bytes")
