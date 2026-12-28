"""Zero-dependency procedural soundtrack + synchronized SFX generator for the Redemption 2.0 trailer.

Outputs trailer/public/soundtrack.wav: 48 kHz, 16-bit stereo, exact 28.0 seconds.
"""

from __future__ import annotations

import math
import os
import struct
import wave

SAMPLE_RATE = 48_000
DURATION = 28.0
NUM_FRAMES = int(SAMPLE_RATE * DURATION)
TWO_PI = 2.0 * math.pi


def clamp(v: float, lo: float = -1.0, hi: float = 1.0) -> float:
    return lo if v < lo else (hi if v > hi else v)


def xorshift32(seed: int) -> int:
    seed &= 0xFFFFFFFF
    seed ^= (seed << 13) & 0xFFFFFFFF
    seed ^= (seed >> 17) & 0xFFFFFFFF
    seed ^= (seed << 5) & 0xFFFFFFFF
    return seed & 0xFFFFFFFF


def add_stereo(buf_l: list[float], buf_r: list[float], idx: int, val_l: float, val_r: float) -> None:
    if 0 <= idx < NUM_FRAMES:
        buf_l[idx] += val_l
        buf_r[idx] += val_r


def add_sub_drop(buf_l: list[float], buf_r: list[float], start_s: float, dur_s: float = 0.72, gain: float = 0.42) -> None:
    start = int(start_s * SAMPLE_RATE)
    n = int(dur_s * SAMPLE_RATE)
    phase = 0.0
    for i in range(n):
        t = i / SAMPLE_RATE
        u = i / max(n - 1, 1)
        freq = 128.0 * (0.28 ** (u ** 0.75)) + 34.0
        phase += TWO_PI * freq / SAMPLE_RATE
        env = math.sin(min(1.0, t / 0.012) * math.pi * 0.5) * math.exp(-t * 4.4)
        s = math.tanh(math.sin(phase) * 1.4) * env * gain
        add_stereo(buf_l, buf_r, start + i, s, s)


def add_whoosh(
    buf_l: list[float],
    buf_r: list[float],
    start_s: float,
    dur_s: float = 0.28,
    gain: float = 0.26,
    pan_start: float = -0.5,
    pan_end: float = 0.5,
    reverse: bool = False,
    seed_init: int = 0x5A179C3D,
) -> None:
    start = int(start_s * SAMPLE_RATE)
    n = int(dur_s * SAMPLE_RATE)
    seed = seed_init
    lp1 = 0.0
    lp2 = 0.0
    hp_in = 0.0
    hp_out = 0.0
    phase = 0.0
    peak = 1e-4
    tmp_l = [0.0] * n
    tmp_r = [0.0] * n

    for i in range(n):
        u = i / max(n - 1, 1)
        t = 1.0 - u if reverse else u
        seed = xorshift32(seed)
        white = (seed / 0xFFFFFFFF) * 2.0 - 1.0

        arch = max(0.0, math.sin(math.pi * (t ** 0.84)))
        env = arch ** 1.55

        cutoff = 260.0 + 1850.0 * (arch ** 1.2)
        alpha = min(0.55, max(0.01, TWO_PI * cutoff / SAMPLE_RATE))
        lp1 += alpha * (white - lp1)
        lp2 += alpha * (lp1 - lp2)
        hp = 0.94 * (hp_out + lp2 - hp_in)
        hp_in = lp2
        hp_out = hp

        tone_hz = 175.0 + 310.0 * t * (1.0 - 0.32 * t)
        phase += TWO_PI * tone_hz / SAMPLE_RATE
        air = math.sin(phase) * 0.095 * (arch ** 2.0)

        sample = (hp * 0.95 + air) * env
        pan = pan_start + (pan_end - pan_start) * u
        gl = math.cos((pan + 1.0) * math.pi * 0.25)
        gr = math.sin((pan + 1.0) * math.pi * 0.25)
        tmp_l[i] = sample * gl
        tmp_r[i] = sample * gr
        peak = max(peak, abs(tmp_l[i]), abs(tmp_r[i]))

    scale = gain / peak
    for i in range(n):
        add_stereo(buf_l, buf_r, start + i, tmp_l[i] * scale, tmp_r[i] * scale)


def add_glass_chime(
    buf_l: list[float],
    buf_r: list[float],
    start_s: float,
    freq: float,
    dur_s: float = 0.42,
    gain: float = 0.14,
    pan: float = 0.0,
) -> None:
    start = int(start_s * SAMPLE_RATE)
    n = int(dur_s * SAMPLE_RATE)
    gl = math.cos((pan + 1.0) * math.pi * 0.25)
    gr = math.sin((pan + 1.0) * math.pi * 0.25)
    for i in range(n):
        t = i / SAMPLE_RATE
        atk = min(1.0, t / 0.004)
        env = atk * math.exp(-t * 9.0)
        s = (
            math.sin(TWO_PI * freq * t) * 0.72
            + math.sin(TWO_PI * freq * 2.002 * t) * 0.20 * math.exp(-t * 12.0)
            + math.sin(TWO_PI * freq * 3.99 * t) * 0.08 * math.exp(-t * 20.0)
        ) * env * gain
        add_stereo(buf_l, buf_r, start + i, s * gl, s * gr)


def add_ping(
    buf_l: list[float],
    buf_r: list[float],
    start_s: float,
    freq: float = 1318.5,
    dur_s: float = 0.24,
    gain: float = 0.19,
    pan: float = 0.0,
) -> None:
    start = int(start_s * SAMPLE_RATE)
    n = int(dur_s * SAMPLE_RATE)
    gl = math.cos((pan + 1.0) * math.pi * 0.25)
    gr = math.sin((pan + 1.0) * math.pi * 0.25)
    for i in range(n):
        t = i / SAMPLE_RATE
        atk = min(1.0, t / 0.003)
        s = (
            math.sin(TWO_PI * freq * t) * 0.72 * math.exp(-t * 15.0)
            + math.sin(TWO_PI * freq * 2.0 * t) * 0.22 * math.exp(-t * 21.0)
            + math.sin(TWO_PI * freq * 3.0 * t) * 0.08 * math.exp(-t * 30.0)
        ) * atk * gain
        add_stereo(buf_l, buf_r, start + i, s * gl, s * gr)


def add_click(buf_l: list[float], buf_r: list[float], start_s: float, gain: float = 0.16, freq: float = 1650.0, pan: float = 0.0) -> None:
    start = int(start_s * SAMPLE_RATE)
    n = int(0.028 * SAMPLE_RATE)
    gl = math.cos((pan + 1.0) * math.pi * 0.25)
    gr = math.sin((pan + 1.0) * math.pi * 0.25)
    for i in range(n):
        t = i / SAMPLE_RATE
        env = math.exp(-t * 180.0)
        s = (math.sin(TWO_PI * freq * t) + 0.4 * math.sin(TWO_PI * freq * 1.9 * t)) * env * gain
        add_stereo(buf_l, buf_r, start + i, s * gl, s * gr)


def add_kick(buf_l: list[float], buf_r: list[float], start_s: float, gain: float = 0.20) -> None:
    start = int(start_s * SAMPLE_RATE)
    n = int(0.18 * SAMPLE_RATE)
    phase = 0.0
    for i in range(n):
        t = i / SAMPLE_RATE
        freq = 105.0 * math.exp(-t * 22.0) + 42.0
        phase += TWO_PI * freq / SAMPLE_RATE
        env = min(1.0, t / 0.003) * math.exp(-t * 15.0)
        s = math.sin(phase) * env * gain
        add_stereo(buf_l, buf_r, start + i, s, s)


def add_hat(buf_l: list[float], buf_r: list[float], start_s: float, gain: float = 0.032, pan: float = 0.2, seed_init: int = 1337) -> None:
    start = int(start_s * SAMPLE_RATE)
    n = int(0.036 * SAMPLE_RATE)
    seed = seed_init
    prev = 0.0
    gl = math.cos((pan + 1.0) * math.pi * 0.25)
    gr = math.sin((pan + 1.0) * math.pi * 0.25)
    for i in range(n):
        t = i / SAMPLE_RATE
        seed = xorshift32(seed)
        white = (seed / 0xFFFFFFFF) * 2.0 - 1.0
        hp = white - prev
        prev = white * 0.9
        s = hp * math.exp(-t * 110.0) * gain
        add_stereo(buf_l, buf_r, start + i, s * gl, s * gr)


def main() -> None:
    buf_l = [0.0] * NUM_FRAMES
    buf_r = [0.0] * NUM_FRAMES

    # 1. Warm D-minor ambient pad bed (Dm9 -> Bbmaj7 -> Fmaj7 -> C6), 120 BPM (2s per bar).
    chords = [
        [146.83, 174.61, 220.00, 261.63, 329.63],  # Dm9
        [116.54, 174.61, 220.00, 293.66],          # Bbmaj7
        [174.61, 220.00, 261.63, 329.63],          # Fmaj7
        [130.81, 196.00, 220.00, 261.63, 329.63],  # C6
    ]
    bar_s = 2.0
    lp_l = 0.0
    lp_r = 0.0
    for i in range(NUM_FRAMES):
        t = i / SAMPLE_RATE
        bar_idx = int(t / bar_s) % len(chords)
        bar_t = t % bar_s
        fade = min(1.0, bar_t / 0.14) * min(1.0, (bar_s - bar_t) / 0.18 + 0.35)
        intensity = 0.35 + 0.65 * min(1.0, t / 3.0)
        if t > 24.8:
            intensity *= max(0.38, 1.0 - (t - 24.8) * 0.18)
        notes = chords[bar_idx]
        sl = 0.0
        sr = 0.0
        for j, f in enumerate(notes):
            det = 0.35 if j % 2 == 0 else -0.35
            v_l = math.sin(TWO_PI * (f + det) * t) + 0.22 * math.sin(TWO_PI * (f * 2.0) * t)
            v_r = math.sin(TWO_PI * (f - det) * t) + 0.22 * math.sin(TWO_PI * (f * 2.0) * t)
            sl += v_l
            sr += v_r
        # Soft bass root anchor.
        root = notes[0] * 0.5
        bass = math.sin(TWO_PI * root * t) * 0.28
        inv = 1.0 / len(notes)
        sl = (sl * inv * 0.18 + bass * 0.14) * fade * intensity
        sr = (sr * inv * 0.18 + bass * 0.14) * fade * intensity
        alpha = 0.085 + 0.06 * math.sin(TWO_PI * t / 8.0) ** 2
        lp_l += alpha * (sl - lp_l)
        lp_r += alpha * (sr - lp_r)
        buf_l[i] += lp_l
        buf_r[i] += lp_r

    # 2. Tight muted pulse kick + subtle hi-hats + glassy 8th arpeggio (120 BPM).
    arp_notes = [587.33, 659.25, 880.00, 698.46, 523.25, 659.25, 783.99, 659.25]
    for beat in range(52):
        bt = beat * 0.5
        if 3.0 <= bt < 24.5:
            add_kick(buf_l, buf_r, bt, gain=0.19 if bt < 6.5 or bt >= 14.0 else 0.14)
        if 3.0 <= bt < 24.75:
            add_hat(buf_l, buf_r, bt + 0.25, gain=0.028, pan=0.25 if beat % 2 == 0 else -0.25, seed_init=900 + beat)
        if 3.0 <= bt < 25.0:
            freq = arp_notes[beat % len(arp_notes)]
            pan = -0.35 if beat % 2 == 0 else 0.35
            add_glass_chime(buf_l, buf_r, bt, freq, dur_s=0.34, gain=0.036, pan=pan)

    # 3. Frame-exact cinematic SFX matched to the 8 scenes (60fps).
    # Sub-bass drops
    add_sub_drop(buf_l, buf_r, 0.00, dur_s=0.80, gain=0.40)
    add_sub_drop(buf_l, buf_r, 6.50, dur_s=0.68, gain=0.34)
    add_sub_drop(buf_l, buf_r, 14.00, dur_s=0.72, gain=0.34)
    add_sub_drop(buf_l, buf_r, 25.00, dur_s=1.25, gain=0.42)

    # Whooshes (including authentic MoState™ whoosh at 6.75s!)
    add_whoosh(buf_l, buf_r, 0.17, dur_s=0.30, gain=0.25, pan_start=-0.7, pan_end=0.4, seed_init=101)
    add_whoosh(buf_l, buf_r, 0.70, dur_s=0.26, gain=0.22, pan_start=0.6, pan_end=-0.4, seed_init=202)
    add_whoosh(buf_l, buf_r, 3.00, dur_s=0.30, gain=0.26, pan_start=-0.6, pan_end=0.6, seed_init=303)
    add_whoosh(buf_l, buf_r, 6.75, dur_s=0.24, gain=0.34, pan_start=0.0, pan_end=0.0, seed_init=0x5A179C3D)
    add_whoosh(buf_l, buf_r, 11.00, dur_s=0.28, gain=0.27, pan_start=-0.2, pan_end=0.8, reverse=True, seed_init=505)
    add_whoosh(buf_l, buf_r, 14.00, dur_s=0.36, gain=0.28, pan_start=-0.7, pan_end=0.7, seed_init=606)
    add_whoosh(buf_l, buf_r, 18.50, dur_s=0.28, gain=0.25, pan_start=0.5, pan_end=-0.5, seed_init=707)
    add_whoosh(buf_l, buf_r, 22.00, dur_s=0.28, gain=0.25, pan_start=-0.5, pan_end=0.5, seed_init=808)

    # Glass taps, pings, clicks, shield lock, telemetry pings, card snaps
    add_ping(buf_l, buf_r, 1.78, freq=1318.5, dur_s=0.38, gain=0.20, pan=0.0)  # Title emblem ping
    for s, f in [(4.00, 880.0), (4.75, 1174.66), (5.50, 1318.51)]:
        add_glass_chime(buf_l, buf_r, s, f, dur_s=0.32, gain=0.085, pan=0.15)
    add_ping(buf_l, buf_r, 8.75, freq=1318.5, dur_s=0.24, gain=0.18, pan=-0.1)  # MoState Pause ping
    add_ping(buf_l, buf_r, 9.50, freq=1567.98, dur_s=0.26, gain=0.18, pan=0.1)  # MoState Next ping
    add_ping(buf_l, buf_r, 11.80, freq=1318.5, dur_s=0.28, gain=0.17, pan=0.65)  # Orb radar ping 1
    add_ping(buf_l, buf_r, 12.35, freq=1760.0, dur_s=0.32, gain=0.18, pan=0.65)  # Orb radar ping 2
    for i in range(6):
        add_click(buf_l, buf_r, 15.25 + i * 0.09, gain=0.075, freq=2150.0 + (i % 3) * 180.0, pan=-0.2)
    # Guardrail / Auto-run ping + shield chime
    add_ping(buf_l, buf_r, 16.45, freq=1318.5, dur_s=0.30, gain=0.19, pan=-0.15)
    add_glass_chime(buf_l, buf_r, 16.58, 880.00, dur_s=0.55, gain=0.14, pan=0.0)
    # Telemetry leak sonar ping
    add_ping(buf_l, buf_r, 19.80, freq=1479.98, dur_s=0.32, gain=0.19, pan=-0.15)
    add_glass_chime(buf_l, buf_r, 20.67, 1760.00, dur_s=0.35, gain=0.095, pan=0.25)
    # Dual Explorer / Wi-Fi card snap
    add_click(buf_l, buf_r, 23.25, gain=0.15, freq=1420.0, pan=-0.3)
    add_click(buf_l, buf_r, 23.35, gain=0.15, freq=1680.0, pan=0.3)
    # Final shimmer chord (Dmaj9/add9 feel resolving cleanly)
    for j, f in enumerate([293.66, 440.00, 587.33, 659.25, 880.00, 1174.66]):
        add_glass_chime(buf_l, buf_r, 25.00 + j * 0.03, f, dur_s=2.6, gain=0.075, pan=(j - 2.5) * 0.22)

    # 4. Soft limiter + fade-in (0.15s) / fade-out (1.2s).
    fade_in = int(0.15 * SAMPLE_RATE)
    fade_out = int(1.20 * SAMPLE_RATE)
    peak = 0.0
    for i in range(NUM_FRAMES):
        env = 1.0
        if i < fade_in:
            env = i / fade_in
        elif i >= NUM_FRAMES - fade_out:
            env = (NUM_FRAMES - i) / fade_out
        l = math.tanh(buf_l[i] * 1.15) * env
        r = math.tanh(buf_r[i] * 1.15) * env
        buf_l[i] = l
        buf_r[i] = r
        peak = max(peak, abs(l), abs(r))

    out_path = os.path.join(os.path.dirname(os.path.dirname(__file__)), "public", "soundtrack.wav")
    os.makedirs(os.path.dirname(out_path), exist_ok=True)
    with wave.open(out_path, "wb") as wf:
        wf.setnchannels(2)
        wf.setsampwidth(2)
        wf.setframerate(SAMPLE_RATE)
        frames = bytearray(NUM_FRAMES * 4)
        for i in range(NUM_FRAMES):
            sl = int(clamp(buf_l[i]) * 32767)
            sr = int(clamp(buf_r[i]) * 32767)
            struct.pack_into("<hh", frames, i * 4, sl, sr)
        wf.writeframes(frames)

    print(f"Generated {out_path}: {DURATION:.1f}s ({NUM_FRAMES} frames), peak={peak:.3f}")


if __name__ == "__main__":
    main()
