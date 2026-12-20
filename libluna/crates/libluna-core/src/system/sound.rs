//! Wbudowane dźwięki systemowe — bez plików audio i bez sieci.
//!
//! Dzwonek jest generowany w locie jako krótki plik WAV (16-bit PCM, mono)
//! i odtwarzany przez pierwszy dostępny program sesji audio (`pw-play`,
//! `paplay`, `aplay`, `ffplay`, `canberra-gtk-play`). Odtwarzanie idzie
//! w wątku w tle, więc nigdy nie blokuje interfejsu, a dźwięk nie opuszcza
//! urządzenia.

use std::f32::consts::TAU;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::thread;

/// Częstotliwość próbkowania generowanego dzwonka.
pub const SAMPLE_RATE: u32 = 44_100;

/// Odtwarza dzwonek zakończenia minutnika w tle (nie blokuje wywołującego).
pub fn play_timer_alarm() {
    // Generujemy dzwonek raz i trzymamy w pamięci — kolejne alarmy są natychmiastowe.
    let wav = chime_wav_cached();
    let _ = thread::Builder::new()
        .name("luna-sound".into())
        .spawn(move || {
            let _ = play_wav(wav);
        });
}

fn chime_wav_cached() -> &'static [u8] {
    static CHIME: OnceLock<Vec<u8>> = OnceLock::new();
    CHIME.get_or_init(timer_chime_wav)
}

/// Synchroniczna wersja [`play_timer_alarm`] — zwraca błąd, gdy żaden
/// odtwarzacz nie jest dostępny (przydatne w testach i narzędziach).
pub fn play_timer_alarm_blocking() -> Result<(), String> {
    play_wav(chime_wav_cached())
}

fn play_wav(wav: &[u8]) -> Result<(), String> {
    let path = alarm_file_path()?;
    write_chime(&path, wav)?;
    play_file(&path)
}

/// Generuje dzwonek minutnika jako plik WAV (16-bit PCM, mono).
///
/// Dwa krótkie dwutonowe sygnały (A5 → E6) z miękkim atakiem i wybrzmieniem —
/// słyszalne, ale nie ostrą syreną. Łączny czas trwania to około sekundy.
pub fn timer_chime_wav() -> Vec<u8> {
    encode_wav(&timer_chime_samples(), SAMPLE_RATE)
}

fn timer_chime_samples() -> Vec<f32> {
    // (częstotliwość Hz, czas trwania s); 0 Hz = cisza.
    const NOTES: &[(f32, f32)] = &[
        (880.0, 0.18),
        (1318.51, 0.22),
        (0.0, 0.10),
        (880.0, 0.18),
        (1318.51, 0.28),
    ];
    let mut samples = Vec::new();
    for &(freq, duration) in NOTES {
        let count = (duration * SAMPLE_RATE as f32).round() as usize;
        if freq <= 0.0 {
            samples.resize(samples.len() + count, 0.0);
            continue;
        }
        let attack = ((0.008 * SAMPLE_RATE as f32) as usize).max(1);
        let release = ((0.030 * SAMPLE_RATE as f32) as usize).max(1);
        for index in 0..count {
            let t = index as f32 / SAMPLE_RATE as f32;
            // Podstawa + delikatna druga harmoniczna = dzwonek zamiast czystego piszczenia.
            let tone = (TAU * freq * t).sin() + 0.35 * (TAU * 2.0 * freq * t).sin();
            let attack_gain = (index.min(attack) as f32 / attack as f32).min(1.0);
            let remaining = count.saturating_sub(index);
            let release_gain = (remaining.min(release) as f32 / release as f32).min(1.0);
            let decay = (-2.2 * t / duration).exp();
            samples.push((tone * 0.28 * attack_gain * release_gain * decay).clamp(-1.0, 1.0));
        }
    }
    samples
}

fn encode_wav(samples: &[f32], sample_rate: u32) -> Vec<u8> {
    let data_len = (samples.len() * 2) as u32;
    let mut out = Vec::with_capacity(44 + data_len as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_len).to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&1u16.to_le_bytes()); // mono
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&(sample_rate * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    for &sample in samples {
        let value = (sample.clamp(-1.0, 1.0) * i16::MAX as f32).round() as i16;
        out.extend_from_slice(&value.to_le_bytes());
    }
    out
}

fn alarm_file_path() -> Result<PathBuf, String> {
    let base = if let Some(runtime) =
        std::env::var_os("XDG_RUNTIME_DIR").filter(|value| !value.is_empty())
    {
        PathBuf::from(runtime).join("luna")
    } else if let Some(cache) = std::env::var_os("XDG_CACHE_HOME").filter(|value| !value.is_empty())
    {
        PathBuf::from(cache).join("luna")
    } else if let Some(home) = std::env::var_os("HOME").filter(|value| !value.is_empty()) {
        PathBuf::from(home).join(".cache/luna")
    } else {
        return Err("brak katalogu runtime/cache na plik dźwięku".into());
    };
    fs::create_dir_all(&base).map_err(|err| format!("{}: {err}", base.display()))?;
    Ok(base.join("timer-alarm.wav"))
}

fn write_chime(path: &Path, wav: &[u8]) -> Result<(), String> {
    // Ten sam dzwonek jest wielokrotnie używany — nie przepisujemy pliku bez potrzeby.
    if fs::metadata(path)
        .map(|meta| meta.len() == wav.len() as u64)
        .unwrap_or(false)
    {
        return Ok(());
    }
    let tmp = path.with_file_name(format!("timer-alarm-{}.tmp", std::process::id()));
    fs::write(&tmp, wav).map_err(|err| err.to_string())?;
    fs::rename(&tmp, path).map_err(|err| {
        let _ = fs::remove_file(&tmp);
        err.to_string()
    })
}

fn play_file(path: &Path) -> Result<(), String> {
    let file = path.to_string_lossy().into_owned();
    let file_str = file.as_str();
    let programs = ["pw-play", "paplay", "aplay", "ffplay", "canberra-gtk-play"];
    let arguments: [Vec<&str>; 5] = [
        vec![file_str],
        vec![file_str],
        vec!["-q", file_str],
        vec!["-nodisp", "-autoexit", "-loglevel", "quiet", file_str],
        vec!["-f", file_str],
    ];
    let mut last = String::from("brak odtwarzacza dźwięku");
    for (program, args) in programs.iter().zip(arguments.iter()) {
        match Command::new(program)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
        {
            Ok(status) if status.success() => return Ok(()),
            Ok(status) => last = format!("{program}: {status}"),
            Err(err) => last = format!("{program}: {err}"),
        }
    }
    Err(last)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chime_is_a_valid_16bit_mono_wav() {
        let wav = timer_chime_wav();
        assert!(wav.len() > 44 + SAMPLE_RATE as usize);
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(&wav[8..12], b"WAVE");
        assert_eq!(&wav[12..16], b"fmt ");
        assert_eq!(u16::from_le_bytes([wav[20], wav[21]]), 1); // PCM
        assert_eq!(u16::from_le_bytes([wav[22], wav[23]]), 1); // mono
        assert_eq!(
            u32::from_le_bytes([wav[24], wav[25], wav[26], wav[27]]),
            SAMPLE_RATE
        );
        let data_len = u32::from_le_bytes([wav[40], wav[41], wav[42], wav[43]]) as usize;
        assert_eq!(wav.len(), 44 + data_len);
        let peak = wav[44..]
            .chunks_exact(2)
            .map(|bytes| i16::from_le_bytes([bytes[0], bytes[1]]))
            .map(i16::unsigned_abs)
            .max()
            .unwrap_or(0);
        assert!(peak > 2_000, "dzwonek nie może być cichy: {peak}");
        assert!(peak < i16::MAX as u16, "dzwonek nie może się przesterować");
    }

    #[test]
    fn chime_duration_is_about_a_second() {
        let wav = timer_chime_wav();
        let seconds = ((wav.len() - 44) / 2) as f32 / SAMPLE_RATE as f32;
        assert!((0.8..=2.0).contains(&seconds), "czas trwania: {seconds}");
    }
}
