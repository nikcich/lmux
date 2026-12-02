use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TabState {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cwd: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Node {
    Pane { tabs: Vec<TabState>, #[serde(default)] active: usize },
    Split { horizontal: bool, ratio: f64, a: Box<Node>, b: Box<Node> },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WsState {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<usize>,
    pub layout: Node,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Session {
    #[serde(default)]
    pub version: u32,
    #[serde(default)]
    pub selected: usize,
    #[serde(default = "yes")]
    pub sidebar: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window: Option<(i32, i32)>,
    pub workspaces: Vec<WsState>,
}

fn yes() -> bool {
    true
}

pub fn path() -> PathBuf {
    let base = std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/state")))
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("lmux").join("session.json")
}

fn valid_node(n: &Node) -> bool {
    match n {
        Node::Pane { tabs, .. } => !tabs.is_empty(),
        Node::Split { ratio, a, b, .. } => ratio.is_finite() && valid_node(a) && valid_node(b),
    }
}

impl Node {
    pub fn clamp(&mut self) {
        match self {
            Node::Pane { tabs, active } => {
                if *active >= tabs.len() {
                    *active = 0;
                }
            }
            Node::Split { ratio, a, b, .. } => {
                *ratio = ratio.clamp(0.1, 0.9);
                a.clamp();
                b.clamp();
            }
        }
    }

    #[cfg(test)]
    pub fn pane_count(&self) -> usize {
        match self {
            Node::Pane { .. } => 1,
            Node::Split { a, b, .. } => a.pane_count() + b.pane_count(),
        }
    }
}

pub fn parse(text: &str) -> Option<Session> {
    let mut s: Session = serde_json::from_str(text).ok()?;
    s.workspaces.retain(|w| valid_node(&w.layout));
    if s.workspaces.is_empty() {
        return None;
    }
    for w in &mut s.workspaces {
        w.layout.clamp();
    }
    if s.selected >= s.workspaces.len() {
        s.selected = 0;
    }
    Some(s)
}

pub fn load() -> Option<Session> {
    parse(&std::fs::read_to_string(path()).ok()?)
}

pub fn to_json(s: &Session) -> String {
    serde_json::to_string_pretty(s).unwrap_or_default()
}

pub fn write(text: &str) {
    let p = path();
    if let Some(dir) = p.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let tmp = p.with_extension("json.tmp");
    if std::fs::write(&tmp, text).is_ok() {
        let _ = std::fs::rename(&tmp, &p);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pane(cwd: &str, title: Option<&str>) -> Node {
        Node::Pane { tabs: vec![TabState { title: title.map(String::from), cwd: Some(cwd.into()) }], active: 0 }
    }

    fn sample() -> Session {
        Session {
            version: 1,
            selected: 1,
            sidebar: true,
            window: Some((1400, 900)),
            workspaces: vec![
                WsState { name: Some("api".into()), color: Some(2), layout: pane("/home/a", None) },
                WsState {
                    name: None,
                    color: None,
                    layout: Node::Split {
                        horizontal: true,
                        ratio: 0.4,
                        a: Box::new(Node::Pane {
                            tabs: vec![TabState { title: Some("logs".into()), cwd: Some("/var/log".into()) }, TabState { title: None, cwd: None }],
                            active: 1,
                        }),
                        b: Box::new(Node::Split { horizontal: false, ratio: 0.5, a: Box::new(pane("/x", None)), b: Box::new(pane("/y", Some("t"))) }),
                    },
                },
            ],
        }
    }

    #[test]
    fn roundtrips_through_json() {
        let s = sample();
        assert_eq!(parse(&to_json(&s)).unwrap(), s);
        assert_eq!(s.workspaces[1].layout.pane_count(), 3);
    }

    #[test]
    fn rejects_garbage_and_drops_broken_workspaces() {
        assert!(parse("not json").is_none());
        assert!(parse(r#"{"workspaces": []}"#).is_none());
        let mixed = r#"{"workspaces":[{"layout":{"kind":"pane","tabs":[]}},{"layout":{"kind":"pane","tabs":[{}]}}]}"#;
        let s = parse(mixed).unwrap();
        assert_eq!(s.workspaces.len(), 1);
    }

    #[test]
    fn clamps_out_of_range_values() {
        let text = r#"{"selected":9,"workspaces":[{"layout":{"kind":"split","horizontal":true,"ratio":3.0,
            "a":{"kind":"pane","tabs":[{}],"active":7},"b":{"kind":"pane","tabs":[{}]}}}]}"#;
        let s = parse(text).unwrap();
        assert_eq!(s.selected, 0);
        match &s.workspaces[0].layout {
            Node::Split { ratio, a, .. } => {
                assert_eq!(*ratio, 0.9);
                assert!(matches!(**a, Node::Pane { active: 0, .. }));
            }
            _ => panic!("expected split"),
        }
    }
}
