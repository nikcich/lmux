use gtk4::gdk::{Key, ModifierType};

fn modifier_param(state: ModifierType) -> u8 {
    1 + state.contains(ModifierType::SHIFT_MASK) as u8
        + 2 * state.contains(ModifierType::ALT_MASK) as u8
        + 4 * state.contains(ModifierType::CONTROL_MASK) as u8
}

fn csi(final_byte: u8, n: Option<u8>, state: ModifierType, app: bool) -> Vec<u8> {
    let m = modifier_param(state);
    match (n, m) {
        (None, 1) => {
            if app {
                vec![0x1b, b'O', final_byte]
            } else {
                vec![0x1b, b'[', final_byte]
            }
        }
        (None, m) => format!("\x1b[1;{m}{}", final_byte as char).into_bytes(),
        (Some(n), 1) => format!("\x1b[{n}{}", final_byte as char).into_bytes(),
        (Some(n), m) => format!("\x1b[{n};{m}{}", final_byte as char).into_bytes(),
    }
}

pub fn encode(key: Key, state: ModifierType, app_cursor: bool) -> Option<Vec<u8>> {
    let tilde = |n: u8| csi(b'~', Some(n), state, false);
    let ss3 = |c: u8| -> Vec<u8> {
        if modifier_param(state) == 1 {
            vec![0x1b, b'O', c]
        } else {
            csi(c, None, state, false)
        }
    };
    let named = match key {
        Key::Return | Key::KP_Enter => Some(b"\r".to_vec()),
        Key::BackSpace => Some(if state.contains(ModifierType::CONTROL_MASK) {
            vec![0x08]
        } else {
            vec![0x7f]
        }),
        Key::Tab => Some(b"\t".to_vec()),
        Key::ISO_Left_Tab => Some(b"\x1b[Z".to_vec()),
        Key::Escape => Some(vec![0x1b]),
        Key::Up => Some(csi(b'A', None, state, app_cursor)),
        Key::Down => Some(csi(b'B', None, state, app_cursor)),
        Key::Right => Some(csi(b'C', None, state, app_cursor)),
        Key::Left => Some(csi(b'D', None, state, app_cursor)),
        Key::Home => Some(csi(b'H', None, state, app_cursor)),
        Key::End => Some(csi(b'F', None, state, app_cursor)),
        Key::Page_Up => Some(tilde(5)),
        Key::Page_Down => Some(tilde(6)),
        Key::Insert => Some(tilde(2)),
        Key::Delete => Some(tilde(3)),
        Key::F1 => Some(ss3(b'P')),
        Key::F2 => Some(ss3(b'Q')),
        Key::F3 => Some(ss3(b'R')),
        Key::F4 => Some(ss3(b'S')),
        Key::F5 => Some(tilde(15)),
        Key::F6 => Some(tilde(17)),
        Key::F7 => Some(tilde(18)),
        Key::F8 => Some(tilde(19)),
        Key::F9 => Some(tilde(20)),
        Key::F10 => Some(tilde(21)),
        Key::F11 => Some(tilde(23)),
        Key::F12 => Some(tilde(24)),
        _ => None,
    };
    if named.is_some() {
        return named;
    }

    let c = key.to_unicode()?;
    if c.is_control() && !state.contains(ModifierType::CONTROL_MASK) {
        return None;
    }
    let mut out = Vec::new();
    if state.contains(ModifierType::ALT_MASK) {
        out.push(0x1b);
    }
    if state.contains(ModifierType::CONTROL_MASK) {
        let b = match c {
            ' ' | '@' | '2' => 0,
            'a'..='z' => c as u8 - b'a' + 1,
            'A'..='Z' => c as u8 - b'A' + 1,
            '[' | '3' => 0x1b,
            '\\' | '4' => 0x1c,
            ']' | '5' => 0x1d,
            '^' | '6' => 0x1e,
            '_' | '7' | '/' => 0x1f,
            '8' => 0x7f,
            _ => return None,
        };
        out.push(b);
    } else {
        let mut buf = [0u8; 4];
        out.extend_from_slice(c.encode_utf8(&mut buf).as_bytes());
    }
    Some(out)
}
