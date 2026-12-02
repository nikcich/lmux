use std::path::PathBuf;

use gtk4::prelude::*;
use std::process::{Command, Stdio};

const SOUND_FILES: &[&str] = &[
    "/usr/share/sounds/freedesktop/stereo/message-new-instant.oga",
    "/usr/share/sounds/freedesktop/stereo/message.oga",
    "/usr/share/sounds/freedesktop/stereo/dialog-information.oga",
];

fn in_path(bin: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(bin).is_file()))
}

/// Chooses how to play the notification sound: a command-line player with the freedesktop sound file when both
/// exist, otherwise the sound-theme event through canberra, otherwise nothing (the caller falls back to the bell).
pub fn pick_player(has_bin: &dyn Fn(&str) -> bool, file: Option<PathBuf>) -> Option<Vec<String>> {
    if let Some(f) = file {
        let f = f.to_string_lossy().into_owned();
        for bin in ["pw-play", "paplay"] {
            if has_bin(bin) {
                return Some(vec![bin.to_string(), f]);
            }
        }
    }
    if has_bin("canberra-gtk-play") {
        return Some(vec!["canberra-gtk-play".into(), "-i".into(), "message-new-instant".into(), "-d".into(), "lmux".into()]);
    }
    None
}

pub fn play() {
    let file = SOUND_FILES.iter().map(PathBuf::from).find(|p| p.is_file());
    match pick_player(&in_path, file) {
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
    fn prefers_a_file_player_then_canberra_then_nothing() {
        let file = Some(PathBuf::from("/s/ding.oga"));
        let all = |_: &str| true;
        assert_eq!(pick_player(&all, file.clone()).unwrap(), vec!["pw-play".to_string(), "/s/ding.oga".to_string()]);
        let only_paplay = |b: &str| b == "paplay" || b == "canberra-gtk-play";
        assert_eq!(pick_player(&only_paplay, file.clone()).unwrap()[0], "paplay");
        let only_canberra = |b: &str| b == "canberra-gtk-play";
        assert_eq!(pick_player(&only_canberra, file.clone()).unwrap()[0], "canberra-gtk-play");
        assert_eq!(pick_player(&all, None).unwrap()[0], "canberra-gtk-play");
        assert!(pick_player(&|_: &str| false, file).is_none());
    }
}
