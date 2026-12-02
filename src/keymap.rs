use std::cell::RefCell;
use std::collections::BTreeMap;

use gtk4::gdk::{Key, ModifierType};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Action {
    NewWorkspace,
    NewTab,
    CloseTab,
    SplitRight,
    SplitDown,
    ToggleSidebar,
    NextTab,
    PrevTab,
    NextWorkspace,
    PrevWorkspace,
    GoWorkspace(u8),
    FocusLeft,
    FocusRight,
    FocusUp,
    FocusDown,
    ResizeLeft,
    ResizeRight,
    ResizeUp,
    ResizeDown,
    ZoomPane,
    MoveWorkspaceUp,
    MoveWorkspaceDown,
    JumpUnread,
    Settings,
}

pub const ACTIONS: &[(&str, Action, &str, &str)] = &[
    ("new_workspace", Action::NewWorkspace, "New workspace", "ctrl+shift+n"),
    ("new_tab", Action::NewTab, "New tab", "ctrl+shift+t"),
    ("close_tab", Action::CloseTab, "Close tab", "ctrl+shift+w"),
    ("split_right", Action::SplitRight, "Split right", "ctrl+shift+d"),
    ("split_down", Action::SplitDown, "Split down", "ctrl+shift+e"),
    ("toggle_sidebar", Action::ToggleSidebar, "Toggle sidebar", "ctrl+shift+b"),
    ("next_tab", Action::NextTab, "Next tab", "ctrl+tab"),
    ("prev_tab", Action::PrevTab, "Previous tab", "ctrl+shift+tab"),
    ("next_workspace", Action::NextWorkspace, "Next workspace", "ctrl+pagedown"),
    ("prev_workspace", Action::PrevWorkspace, "Previous workspace", "ctrl+pageup"),
    ("workspace_1", Action::GoWorkspace(1), "Workspace 1", "alt+1"),
    ("workspace_2", Action::GoWorkspace(2), "Workspace 2", "alt+2"),
    ("workspace_3", Action::GoWorkspace(3), "Workspace 3", "alt+3"),
    ("workspace_4", Action::GoWorkspace(4), "Workspace 4", "alt+4"),
    ("workspace_5", Action::GoWorkspace(5), "Workspace 5", "alt+5"),
    ("workspace_6", Action::GoWorkspace(6), "Workspace 6", "alt+6"),
    ("workspace_7", Action::GoWorkspace(7), "Workspace 7", "alt+7"),
    ("workspace_8", Action::GoWorkspace(8), "Workspace 8", "alt+8"),
    ("workspace_9", Action::GoWorkspace(9), "Workspace 9", "alt+9"),
    ("focus_left", Action::FocusLeft, "Focus pane to the left", "ctrl+alt+left"),
    ("focus_right", Action::FocusRight, "Focus pane to the right", "ctrl+alt+right"),
    ("focus_up", Action::FocusUp, "Focus pane above", "ctrl+alt+up"),
    ("focus_down", Action::FocusDown, "Focus pane below", "ctrl+alt+down"),
    ("resize_left", Action::ResizeLeft, "Move divider left", "ctrl+alt+shift+left"),
    ("resize_right", Action::ResizeRight, "Move divider right", "ctrl+alt+shift+right"),
    ("resize_up", Action::ResizeUp, "Move divider up", "ctrl+alt+shift+up"),
    ("resize_down", Action::ResizeDown, "Move divider down", "ctrl+alt+shift+down"),
    ("zoom_pane", Action::ZoomPane, "Zoom pane", "ctrl+shift+enter"),
    ("move_workspace_up", Action::MoveWorkspaceUp, "Move workspace up", "ctrl+shift+pageup"),
    ("move_workspace_down", Action::MoveWorkspaceDown, "Move workspace down", "ctrl+shift+pagedown"),
    ("jump_unread", Action::JumpUnread, "Jump to latest unread", "ctrl+shift+u"),
    ("settings", Action::Settings, "Settings", "ctrl+comma"),
];

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Accel {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    pub key: Key,
}

fn key_from_name(name: &str) -> Option<Key> {
    let n = name.trim();
    let mapped = match n.to_ascii_lowercase().as_str() {
        "left" => "Left",
        "right" => "Right",
        "up" => "Up",
        "down" => "Down",
        "pageup" | "pgup" => "Page_Up",
        "pagedown" | "pgdn" => "Page_Down",
        "home" => "Home",
        "end" => "End",
        "tab" => "Tab",
        "enter" | "return" => "Return",
        "space" => "space",
        "escape" | "esc" => "Escape",
        "comma" | "," => "comma",
        "period" | "." => "period",
        "plus" | "+" => "plus",
        "minus" | "-" => "minus",
        "equal" | "=" => "equal",
        "slash" | "/" => "slash",
        "backslash" | "\\" => "backslash",
        "bracketleft" | "[" => "bracketleft",
        "bracketright" | "]" => "bracketright",
        "backspace" => "BackSpace",
        "delete" => "Delete",
        "insert" => "Insert",
        other => {
            if other.len() == 1 || (other.starts_with('f') && other[1..].parse::<u8>().is_ok()) {
                return Key::from_name(other).map(|k| k.to_lower());
            }
            return Key::from_name(n).map(|k| k.to_lower());
        }
    };
    Key::from_name(mapped)
}

pub fn parse_accel(s: &str) -> Option<Accel> {
    let mut a = Accel { ctrl: false, shift: false, alt: false, key: Key::VoidSymbol };
    let mut have_key = false;
    for part in s.split('+') {
        let p = part.trim();
        if p.is_empty() {
            continue;
        }
        match p.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => a.ctrl = true,
            "shift" => a.shift = true,
            "alt" => a.alt = true,
            _ => {
                if have_key {
                    return None;
                }
                a.key = key_from_name(p)?;
                have_key = true;
            }
        }
    }
    have_key.then_some(a)
}

impl Accel {
    pub fn matches(&self, key: Key, mods: ModifierType) -> bool {
        let key = if key == Key::ISO_Left_Tab { Key::Tab } else { key.to_lower() };
        let ctrl = mods.contains(ModifierType::CONTROL_MASK);
        let alt = mods.contains(ModifierType::ALT_MASK);
        let shift = mods.contains(ModifierType::SHIFT_MASK);
        self.key == key && self.ctrl == ctrl && self.alt == alt && self.shift == shift
    }

    pub fn label(&self) -> String {
        let mut parts: Vec<String> = Vec::new();
        if self.ctrl {
            parts.push("Ctrl".into());
        }
        if self.alt {
            parts.push("Alt".into());
        }
        if self.shift {
            parts.push("Shift".into());
        }
        let name = self.key.name().map(|n| n.to_string()).unwrap_or_default();
        let pretty = match name.as_str() {
            "Page_Up" => "PageUp".to_string(),
            "Page_Down" => "PageDown".to_string(),
            "comma" => ",".to_string(),
            "Return" => "Enter".to_string(),
            other if other.len() == 1 => other.to_uppercase(),
            other => other.to_string(),
        };
        parts.push(pretty);
        parts.join("+")
    }
}

thread_local! {
    static MAP: RefCell<Vec<(Action, Accel)>> = const { RefCell::new(Vec::new()) };
}

pub fn build(overrides: &BTreeMap<String, String>) -> Vec<(Action, Accel)> {
    let mut out = Vec::new();
    for (name, action, _, default) in ACTIONS {
        let spec = overrides.get(*name).map(String::as_str).unwrap_or(default);
        if spec.trim().is_empty() {
            continue;
        }
        if let Some(a) = parse_accel(spec).or_else(|| parse_accel(default)) {
            out.push((*action, a));
        }
    }
    out
}

pub fn rebuild(overrides: &BTreeMap<String, String>) {
    let m = build(overrides);
    MAP.with(|x| *x.borrow_mut() = m);
}

pub fn lookup(key: Key, mods: ModifierType) -> Option<Action> {
    MAP.with(|m| m.borrow().iter().find(|(_, a)| a.matches(key, mods)).map(|(act, _)| *act))
}

pub fn bindings() -> Vec<(&'static str, String)> {
    MAP.with(|m| {
        let m = m.borrow();
        ACTIONS
            .iter()
            .filter_map(|(_, action, label, _)| m.iter().find(|(a, _)| a == action).map(|(_, acc)| (*label, acc.label())))
            .collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mods(ctrl: bool, shift: bool, alt: bool) -> ModifierType {
        let mut m = ModifierType::empty();
        if ctrl {
            m |= ModifierType::CONTROL_MASK;
        }
        if shift {
            m |= ModifierType::SHIFT_MASK;
        }
        if alt {
            m |= ModifierType::ALT_MASK;
        }
        m
    }

    #[test]
    fn parses_and_matches_accelerators() {
        let a = parse_accel("ctrl+shift+d").unwrap();
        assert!(a.matches(Key::D, mods(true, true, false)));
        assert!(a.matches(Key::d, mods(true, true, false)));
        assert!(!a.matches(Key::d, mods(true, false, false)));
        assert!(!a.matches(Key::d, mods(true, true, true)));
        let arrow = parse_accel("Ctrl+Alt+Left").unwrap();
        assert!(arrow.matches(Key::Left, mods(true, false, true)));
        assert!(parse_accel("ctrl+comma").unwrap().matches(Key::comma, mods(true, false, false)));
        assert!(parse_accel("ctrl+shift+tab").unwrap().matches(Key::ISO_Left_Tab, mods(true, true, false)));
        assert!(parse_accel("alt+3").unwrap().matches(Key::_3, mods(false, false, true)));
        assert!(parse_accel("ctrl+shift+enter").unwrap().matches(Key::Return, mods(true, true, false)));
        assert!(parse_accel("").is_none());
        assert!(parse_accel("ctrl+shift").is_none());
        assert!(parse_accel("ctrl+a+b").is_none());
        assert!(parse_accel("ctrl+nonsensekey").is_none());
    }

    #[test]
    fn defaults_are_valid_and_unique() {
        let map = build(&BTreeMap::new());
        assert_eq!(map.len(), ACTIONS.len());
        for (i, (_, a)) in map.iter().enumerate() {
            for (_, b) in &map[i + 1..] {
                assert_ne!(a, b, "duplicate default binding {}", a.label());
            }
        }
    }

    #[test]
    fn overrides_replace_disable_and_fall_back() {
        let mut o = BTreeMap::new();
        o.insert("split_right".to_string(), "ctrl+alt+r".to_string());
        o.insert("zoom_pane".to_string(), "".to_string());
        o.insert("new_tab".to_string(), "garbage+++".to_string());
        let map = build(&o);
        let find = |act: Action| map.iter().find(|(a, _)| *a == act).map(|(_, a)| a.clone());
        assert!(find(Action::SplitRight).unwrap().matches(Key::r, mods(true, false, true)));
        assert!(find(Action::ZoomPane).is_none());
        assert!(find(Action::NewTab).unwrap().matches(Key::t, mods(true, true, false)));
        assert_eq!(parse_accel("ctrl+shift+pagedown").unwrap().label(), "Ctrl+Shift+PageDown");
    }
}
