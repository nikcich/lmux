use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TabState {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cwd: Option<String>,
    /// An agent that was running in this tab, so it can be resumed after a restart.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<AgentState>,
    /// The foreground command line that was running (not an agent), offered back after a restart.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AgentState {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
    /// What it was doing when lmux closed: `working`, `waiting` or `idle`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub state: String,
}

impl AgentState {
    /// The shell command that picks the conversation back up. Without a session id, falls back to the most
    /// recent conversation in the tab's directory.
    pub fn resume_command(&self) -> Option<String> {
        let id = self.session.as_deref().filter(|s| safe_token(s));
        match (self.name.as_str(), id) {
            ("Claude", Some(id)) => Some(format!("claude --resume {id}")),
            ("Claude", None) => Some("claude --continue".into()),
            ("Codex", Some(id)) => Some(format!("codex resume {id}")),
            ("Codex", None) => Some("codex resume --last".into()),
            _ => None,
        }
    }
}

/// Claude Code only writes a conversation to disk once a message is sent, so an id from a session that was started
/// and never used cannot be resumed.
pub fn claude_session_exists(config_dir: &std::path::Path, id: &str) -> bool {
    let Ok(dirs) = std::fs::read_dir(config_dir.join("projects")) else { return false };
    dirs.flatten().any(|d| d.path().join(format!("{id}.jsonl")).is_file())
}

pub fn codex_session_exists(codex_home: &std::path::Path, id: &str) -> bool {
    fn walk(dir: &std::path::Path, id: &str, depth: u32) -> bool {
        let Ok(rd) = std::fs::read_dir(dir) else { return false };
        for e in rd.flatten() {
            let path = e.path();
            if path.is_dir() {
                if depth > 0 && walk(&path, id, depth - 1) {
                    return true;
                }
            } else if path.file_name().is_some_and(|n| n.to_string_lossy().contains(id)) {
                return true;
            }
        }
        false
    }
    walk(&codex_home.join("sessions"), id, 4)
}

impl AgentState {
    /// Whether the saved conversation can still be found on disk (true when we cannot tell).
    pub fn session_exists(&self) -> bool {
        let Some(id) = self.session.as_deref() else { return true };
        let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
        let dir = |var: &str, sub: &str| std::env::var_os(var).map(std::path::PathBuf::from).or_else(|| home.clone().map(|h| h.join(sub)));
        match self.name.as_str() {
            "Claude" => dir("CLAUDE_CONFIG_DIR", ".claude").map_or(true, |d| claude_session_exists(&d, id)),
            "Codex" => dir("CODEX_HOME", ".codex").map_or(true, |d| codex_session_exists(&d, id)),
            _ => true,
        }
    }
}

/// Session ids come from outside lmux and end up typed into a shell, so only plain identifier characters pass.
pub fn safe_token(s: &str) -> bool {
    !s.is_empty() && s.len() <= 128 && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// Quotes one argument for a POSIX shell unless it is plainly safe.
pub fn shell_quote(arg: &str) -> String {
    if !arg.is_empty() && arg.chars().all(|c| c.is_ascii_alphanumeric() || "-_./=:@%+,".contains(c)) {
        arg.to_string()
    } else {
        format!("'{}'", arg.replace('\'', "'\\''"))
    }
}

pub fn command_line(argv: &[String]) -> Option<String> {
    let line = argv.iter().map(|a| shell_quote(a)).collect::<Vec<_>>().join(" ");
    (!line.is_empty() && line.len() <= 400 && !line.contains('\n')).then_some(line)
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
        Node::Pane { tabs: vec![TabState { title: title.map(String::from), cwd: Some(cwd.into()), agent: None, command: None }], active: 0 }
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
                            tabs: vec![TabState { title: Some("logs".into()), cwd: Some("/var/log".into()), agent: Some(AgentState { name: "Claude".into(), session: Some("abc-123".into()), state: "waiting".into() }), command: None }, TabState { title: None, cwd: None, agent: None, command: Some("tail -f x.log".into()) }],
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

    #[test]
    fn resume_commands_and_quoting() {
        let a = |n: &str, id: Option<&str>| AgentState { name: n.into(), session: id.map(String::from), state: String::new() };
        assert_eq!(a("Claude", Some("1b2c-3d")).resume_command().as_deref(), Some("claude --resume 1b2c-3d"));
        assert_eq!(a("Claude", None).resume_command().as_deref(), Some("claude --continue"));
        assert_eq!(a("Codex", Some("019a")).resume_command().as_deref(), Some("codex resume 019a"));
        assert_eq!(a("Codex", None).resume_command().as_deref(), Some("codex resume --last"));
        assert_eq!(a("Claude", Some("x; rm -rf ~")).resume_command().as_deref(), Some("claude --continue"));
        assert_eq!(a("Other", None).resume_command(), None);
        assert_eq!(command_line(&["tail".into(), "-f".into(), "my file".into(), "it's".into()]).unwrap(), "tail -f 'my file' 'it'\\''s'");
        assert_eq!(command_line(&[]), None);
    }

    #[test]
    fn old_sessions_without_resume_fields_still_load() {
        let s = parse(r#"{"workspaces":[{"layout":{"kind":"pane","tabs":[{"cwd":"/a"}]}}]}"#).unwrap();
        match &s.workspaces[0].layout {
            Node::Pane { tabs, .. } => assert!(tabs[0].agent.is_none() && tabs[0].command.is_none()),
            _ => panic!(),
        }
    }

    #[test]
    fn finds_saved_conversations_on_disk() {
        let root = std::env::temp_dir().join(format!("lmux-sess-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let proj = root.join("claude/projects/-home-a");
        std::fs::create_dir_all(&proj).unwrap();
        std::fs::write(proj.join("abc-1.jsonl"), "{}").unwrap();
        assert!(claude_session_exists(&root.join("claude"), "abc-1"));
        assert!(!claude_session_exists(&root.join("claude"), "never-used"));
        let day = root.join("codex/sessions/2026/12/03");
        std::fs::create_dir_all(&day).unwrap();
        std::fs::write(day.join("rollout-2026-12-03T10-00-00-019a.jsonl"), "{}").unwrap();
        assert!(codex_session_exists(&root.join("codex"), "019a"));
        assert!(!codex_session_exists(&root.join("codex"), "019b"));
        let _ = std::fs::remove_dir_all(&root);
    }
}
