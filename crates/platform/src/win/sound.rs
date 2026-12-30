//! Pure-Rust synthesized in-memory "whoosh" UI sound effect played via WinMM `PlaySoundW`.
//!
//! Uses zero external audio files so the portable binary stays tiny and Defender-safe.

use std::sync::OnceLock;
use windows::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};
use windows_core::PCWSTR;

const SAMPLE_RATE: u32 = 44_100;
const DURATION_MS: u32 = 220;

/// Synthesizes a smooth, airy bandpass-swept whoosh WAV buffer (mono, 16-bit PCM).
pub fn build_whoosh_wav() -> Vec<u8> {
    let num_samples = (SAMPLE_RATE * DURATION_MS / 1000) as usize;
    let mut pcm = Vec::with_capacity(num_samples);
    let mut raw = vec![0.0_f32; num_samples];

    // Deterministic xorshift32 noise passed through a swept 2-stage low/high resonant envelope.
    let mut seed: u32 = 0x5A17_9C3D;
    let mut lp1 = 0.0_f32;
    let mut lp2 = 0.0_f32;
    let mut hp_prev_in = 0.0_f32;
    let mut hp_prev_out = 0.0_f32;
    let mut phase = 0.0_f32;

    for (i, out) in raw.iter_mut().enumerate() {
        let t = i as f32 / (num_samples.saturating_sub(1).max(1) as f32);
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        let white = (seed as f32 / u32::MAX as f32) * 2.0 - 1.0;

        // Smooth bell curve peaking around 38% through the gesture.
        let arch = (std::f32::consts::PI * t.powf(0.84)).sin().max(0.0);
        let env = arch.powf(1.55);

        // Sweep low-pass cutoff gently up from 260 Hz to 1,950 Hz then back down.
        let cutoff = 260.0 + 1_690.0 * arch.powf(1.2);
        let alpha_lp = (2.0 * std::f32::consts::PI * cutoff / SAMPLE_RATE as f32).clamp(0.01, 0.55);
        lp1 += alpha_lp * (white - lp1);
        lp2 += alpha_lp * (lp1 - lp2);

        // Gentle high-pass removes muddy sub-rumble for a crisp liquid-glass breeze.
        let hp = 0.94 * (hp_prev_out + lp2 - hp_prev_in);
        hp_prev_in = lp2;
        hp_prev_out = hp;

        // Subtle tonal air harmonic gliding upward.
        let tone_hz = 170.0 + 290.0 * t * (1.0 - 0.35 * t);
        phase += 2.0 * std::f32::consts::PI * tone_hz / SAMPLE_RATE as f32;
        let air = phase.sin() * 0.085 * arch.powf(2.0);

        *out = (hp * 0.95 + air) * env;
    }

    let peak = raw.iter().fold(0.0_f32, |m, v| m.max(v.abs())).max(1e-4);
    let gain = 0.34 / peak;
    for s in raw {
        let clamped = (s * gain).clamp(-1.0, 1.0);
        pcm.push((clamped * i16::MAX as f32) as i16);
    }

    let data_bytes = (pcm.len() * 2) as u32;
    let file_size_minus_8 = 36 + data_bytes;
    let mut wav = Vec::with_capacity(44 + data_bytes as usize);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&file_size_minus_8.to_le_bytes());
    wav.extend_from_slice(b"WAVE");
    wav.extend_from_slice(b"fmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes()); // PCM
    wav.extend_from_slice(&1u16.to_le_bytes()); // Mono
    wav.extend_from_slice(&SAMPLE_RATE.to_le_bytes());
    wav.extend_from_slice(&(SAMPLE_RATE * 2).to_le_bytes()); // Byte rate
    wav.extend_from_slice(&2u16.to_le_bytes()); // Block align
    wav.extend_from_slice(&16u16.to_le_bytes()); // Bits per sample
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_bytes.to_le_bytes());
    for sample in pcm {
        wav.extend_from_slice(&sample.to_le_bytes());
    }
    wav
}

/// Synthesizes a crystalline sonar/glass ping WAV buffer (mono, 16-bit PCM, ~180 ms).
pub fn build_ping_wav() -> Vec<u8> {
    let duration_ms = 180u32;
    let num_samples = (SAMPLE_RATE * duration_ms / 1000) as usize;
    let mut raw = vec![0.0_f32; num_samples];

    for (i, out) in raw.iter_mut().enumerate() {
        let t = i as f32 / SAMPLE_RATE as f32;
        let atk = (t / 0.003).min(1.0);
        let f1 = (2.0 * std::f32::consts::PI * 1318.5 * t).sin() * 0.72 * (-t * 16.0).exp();
        let f2 = (2.0 * std::f32::consts::PI * 2637.0 * t).sin() * 0.22 * (-t * 22.0).exp();
        let f3 = (2.0 * std::f32::consts::PI * 3955.5 * t).sin() * 0.08 * (-t * 32.0).exp();
        *out = atk * (f1 + f2 + f3);
    }

    let peak = raw.iter().fold(0.0_f32, |m, v| m.max(v.abs())).max(1e-4);
    let gain = 0.32 / peak;
    let data_bytes = (num_samples * 2) as u32;
    let mut wav = Vec::with_capacity(44 + data_bytes as usize);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + data_bytes).to_le_bytes());
    wav.extend_from_slice(b"WAVE");
    wav.extend_from_slice(b"fmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&SAMPLE_RATE.to_le_bytes());
    wav.extend_from_slice(&(SAMPLE_RATE * 2).to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_bytes.to_le_bytes());
    for s in raw {
        let clamped = (s * gain).clamp(-1.0, 1.0);
        wav.extend_from_slice(&((clamped * i16::MAX as f32) as i16).to_le_bytes());
    }
    wav
}

/// Synthesizes a bright upward-gliding crystalline "zing" WAV buffer (mono, 16-bit PCM, ~165 ms).
pub fn build_zing_wav() -> Vec<u8> {
    let duration_ms = 165u32;
    let num_samples = (SAMPLE_RATE * duration_ms / 1000) as usize;
    let mut raw = vec![0.0_f32; num_samples];
    let mut phase = 0.0_f32;

    for (i, out) in raw.iter_mut().enumerate() {
        let t = i as f32 / SAMPLE_RATE as f32;
        let atk = (t / 0.002).min(1.0);
        // Smooth exponential frequency glide from 880 Hz -> 2349 Hz over the first ~45 ms.
        let glide = 1.0 - (-t / 0.016).exp();
        let freq = 880.0 + (2349.0 - 880.0) * glide;
        phase += 2.0 * std::f32::consts::PI * freq / SAMPLE_RATE as f32;

        let sweep = phase.sin() * 0.48 * (-t * 20.0).exp();
        let h1 = (2.0 * std::f32::consts::PI * 1760.0 * t).sin() * 0.34 * (-t * 17.0).exp();
        let h2 = (2.0 * std::f32::consts::PI * 2637.0 * t).sin() * 0.24 * (-t * 24.0).exp();
        let h3 = (2.0 * std::f32::consts::PI * 3520.0 * t).sin() * 0.12 * (-t * 32.0).exp();
        *out = atk * (sweep + h1 + h2 + h3);
    }

    let peak = raw.iter().fold(0.0_f32, |m, v| m.max(v.abs())).max(1e-4);
    let gain = 0.34 / peak;
    let data_bytes = (num_samples * 2) as u32;
    let mut wav = Vec::with_capacity(44 + data_bytes as usize);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + data_bytes).to_le_bytes());
    wav.extend_from_slice(b"WAVE");
    wav.extend_from_slice(b"fmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&SAMPLE_RATE.to_le_bytes());
    wav.extend_from_slice(&(SAMPLE_RATE * 2).to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_bytes.to_le_bytes());
    for s in raw {
        let clamped = (s * gain).clamp(-1.0, 1.0);
        wav.extend_from_slice(&((clamped * i16::MAX as f32) as i16).to_le_bytes());
    }
    wav
}

/// Plays the cached crystalline zing sound asynchronously without blocking the UI thread.
pub fn play_zing_sound() {
    static ZING_WAV: OnceLock<Vec<u8>> = OnceLock::new();
    let wav = ZING_WAV.get_or_init(build_zing_wav);
    unsafe {
        let _ = PlaySoundW(
            PCWSTR(wav.as_ptr().cast::<u16>()),
            None,
            SND_MEMORY | SND_ASYNC | SND_NODEFAULT,
        );
    }
}

/// Plays the cached crystalline ping sound asynchronously without blocking the UI thread.
pub fn play_ping_sound() {
    static PING_WAV: OnceLock<Vec<u8>> = OnceLock::new();
    let wav = PING_WAV.get_or_init(build_ping_wav);
    unsafe {
        let _ = PlaySoundW(
            PCWSTR(wav.as_ptr().cast::<u16>()),
            None,
            SND_MEMORY | SND_ASYNC | SND_NODEFAULT,
        );
    }
}

/// Plays the cached whoosh sound effect asynchronously without blocking the UI thread.
pub fn play_whoosh_sound() {
    static WHOOSH_WAV: OnceLock<Vec<u8>> = OnceLock::new();
    let wav = WHOOSH_WAV.get_or_init(build_whoosh_wav);
    // `SND_MEMORY` interprets `pszSound` as an in-memory RIFF/WAVE buffer with `'static` lifetime.
    unsafe {
        let _ = PlaySoundW(
            PCWSTR(wav.as_ptr().cast::<u16>()),
            None,
            SND_MEMORY | SND_ASYNC | SND_NODEFAULT,
        );
    }
}

/// Sends a documented Windows virtual media key event (`VK_VOLUME_MUTE`, `VK_VOLUME_UP`, `VK_VOLUME_DOWN`).
/// Works cleanly across Windows 7, 8.1, 10, and 11 with zero extra COM dependencies.
fn send_volume_key(vk: u16) {
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, SendInput, VIRTUAL_KEY,
    };
    let inputs = [
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VIRTUAL_KEY(vk),
                    ..Default::default()
                },
            },
        },
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VIRTUAL_KEY(vk),
                    dwFlags: KEYEVENTF_KEYUP,
                    ..Default::default()
                },
            },
        },
    ];
    unsafe {
        let _ = SendInput(&inputs, size_of::<INPUT>() as i32);
    }
}

/// Toggles system master audio mute via documented `SendInput(VK_VOLUME_MUTE)`.
pub fn toggle_system_mute() {
    send_volume_key(0xAD); // VK_VOLUME_MUTE
}

/// Steps system master volume up or down via `SendInput(VK_VOLUME_UP / VK_VOLUME_DOWN)`.
pub fn volume_step(up: bool) {
    // Each key tap adjusts Windows volume by 2%; tap 5 times for a crisp ~10% step.
    let vk = if up { 0xAF } else { 0xAE }; // VK_VOLUME_UP / VK_VOLUME_DOWN
    for _ in 0..5 {
        send_volume_key(vk);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whoosh_wav_has_valid_riff_header_and_bounded_samples() {
        let wav = build_whoosh_wav();
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(&wav[8..12], b"WAVE");
        assert_eq!(&wav[12..16], b"fmt ");
        assert_eq!(&wav[36..40], b"data");
        let data_len = u32::from_le_bytes(wav[40..44].try_into().unwrap()) as usize;
        assert_eq!(wav.len(), 44 + data_len);
        assert!(data_len > 10_000);
        let peak = wav[44..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| i16::from_le_bytes([c[0], c[1]]).unsigned_abs())
            .max()
            .unwrap_or(0);
        assert!(peak > 5_000 && peak < 20_000, "unexpected peak amplitude: {peak}");
    }

    #[test]
    fn ping_wav_has_valid_riff_header_and_bounded_samples() {
        let wav = build_ping_wav();
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(&wav[8..12], b"WAVE");
        assert_eq!(&wav[12..16], b"fmt ");
        assert_eq!(&wav[36..40], b"data");
        let data_len = u32::from_le_bytes(wav[40..44].try_into().unwrap()) as usize;
        assert_eq!(wav.len(), 44 + data_len);
        assert!(data_len > 10_000);
        let peak = wav[44..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| i16::from_le_bytes([c[0], c[1]]).unsigned_abs())
            .max()
            .unwrap_or(0);
        assert!(peak > 5_000 && peak < 20_000, "unexpected ping peak: {peak}");
    }

    #[test]
    fn zing_wav_has_valid_riff_header_and_bounded_samples() {
        let wav = build_zing_wav();
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(&wav[8..12], b"WAVE");
        assert_eq!(&wav[12..16], b"fmt ");
        assert_eq!(&wav[36..40], b"data");
        let data_len = u32::from_le_bytes(wav[40..44].try_into().unwrap()) as usize;
        assert_eq!(wav.len(), 44 + data_len);
        assert!(data_len > 10_000);
        let peak = wav[44..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| i16::from_le_bytes([c[0], c[1]]).unsigned_abs())
            .max()
            .unwrap_or(0);
        assert!(peak > 5_000 && peak < 20_000, "unexpected zing peak: {peak}");
    }
}
