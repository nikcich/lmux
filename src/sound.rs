use std::path::PathBuf;
use std::process::{Command, Stdio};

use gtk4::prelude::*;

use crate::config;

const DING: &[u8] = include_bytes!("../packaging/sounds/ding.wav");

const FALLBACK_FILES: &[&str] = &[
    "/usr/share/sounds/freedesktop/stereo/message-new-instant.oga",
    "/usr/share/sounds/freedesktop/stereo/message.oga",
];

fn in_path(bin: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(bin).is_file()))
}

fn cache_file() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))?;
    let dir = base.join("lmux");
    std::fs::create_dir_all(&dir).ok()?;
    let f = dir.join("ding.wav");
    let stale = std::fs::metadata(&f).map(|m| m.len() != DING.len() as u64).unwrap_or(true);
    if stale {
        std::fs::write(&f, DING).ok()?;
    }
    Some(f)
}

/// Chooses how to play a sound file: pw-play, then paplay, each at the requested volume; otherwise the sound-theme
/// event through canberra; otherwise nothing (the caller falls back to the terminal bell).
pub fn pick_player(has_bin: &dyn Fn(&str) -> bool, file: Option<PathBuf>, volume_pct: u32) -> Option<Vec<String>> {
    let pct = volume_pct.min(100);
    if let Some(f) = file {
        let f = f.to_string_lossy().into_owned();
        if has_bin("afplay") {
            return Some(vec!["afplay".into(), "-v".into(), format!("{:.2}", pct as f64 / 100.0), f]);
        }
        if has_bin("pw-play") {
            return Some(vec!["pw-play".into(), format!("--volume={:.2}", pct as f64 / 100.0), f]);
        }
        if has_bin("paplay") {
            return Some(vec!["paplay".into(), format!("--volume={}", pct * 65536 / 100), f]);
        }
    }
    if has_bin("canberra-gtk-play") {
        return Some(vec!["canberra-gtk-play".into(), "-i".into(), "message-new-instant".into(), "-d".into(), "lmux".into()]);
    }
    None
}

pub fn play() {
    let volume = config::current().notifications.sound_volume;
    if volume == 0 {
        return;
    }
    let file = cache_file().or_else(|| FALLBACK_FILES.iter().map(PathBuf::from).find(|p| p.is_file()));
    match pick_player(&in_path, file, volume) {
        Some(cmd) => {
            let spawned = Command::new(&cmd[0]).args(&cmd[1..]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
            match spawned {
                Ok(mut child) => {
                    std::thread::spawn(move || {
                        let _ = child.wait();
                    });
                }
                Err(_) => beep(),
            }
        }
        None => beep(),
    }
}

fn beep() {
    if let Some(d) = gtk4::gdk::Display::default() {
        d.beep();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_ding_is_a_real_wav() {
        assert_eq!(&DING[..4], b"RIFF");
        assert_eq!(&DING[8..12], b"WAVE");
        assert!(DING.len() > 50_000);
    }

    #[test]
    fn prefers_a_file_player_then_canberra_then_nothing_and_applies_volume() {
        let file = Some(PathBuf::from("/s/ding.wav"));
        let all = |_: &str| true;
        let linux = |b: &str| b != "afplay";
        assert_eq!(pick_player(&linux, file.clone(), 80).unwrap(), vec!["pw-play".to_string(), "--volume=0.80".to_string(), "/s/ding.wav".to_string()]);
        let only_paplay = |b: &str| b == "paplay" || b == "canberra-gtk-play";
        assert_eq!(pick_player(&only_paplay, file.clone(), 50).unwrap(), vec!["paplay".to_string(), "--volume=32768".to_string(), "/s/ding.wav".to_string()]);
        let only_canberra = |b: &str| b == "canberra-gtk-play";
        assert_eq!(pick_player(&only_canberra, file.clone(), 100).unwrap()[0], "canberra-gtk-play");
        assert_eq!(pick_player(&all, None, 100).unwrap()[0], "canberra-gtk-play");
        let mac = |b: &str| b == "afplay";
        assert_eq!(pick_player(&mac, file.clone(), 25).unwrap(), vec!["afplay".to_string(), "-v".to_string(), "0.25".to_string(), "/s/ding.wav".to_string()]);
        assert!(pick_player(&|_: &str| false, file.clone(), 100).is_none());
        assert_eq!(pick_player(&linux, file, 400).unwrap()[1], "--volume=1.00");
    }
}
