use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "cmd", rename_all = "lowercase")]
pub enum Request {
    Notify {
        #[serde(default)]
        tab: Option<u64>,
        #[serde(default)]
        title: String,
        #[serde(default)]
        body: String,
    },
    /// Agent activity for a tab: `working`, `waiting`, `idle` or `clear`.
    Status {
        #[serde(default)]
        tab: Option<u64>,
        state: String,
        #[serde(default)]
        agent: String,
        /// The agent's conversation id, kept so the tab can resume it after a restart.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        session: Option<String>,
    },
    /// Workspaces, panes and tabs as JSON.
    List,
    NewWorkspace {
        #[serde(default)]
        name: Option<String>,
        #[serde(default)]
        cwd: Option<String>,
    },
    NewTab {
        #[serde(default)]
        tab: Option<u64>,
    },
    Split {
        #[serde(default)]
        tab: Option<u64>,
        /// `right` or `down`
        dir: String,
    },
    Send {
        #[serde(default)]
        tab: Option<u64>,
        text: String,
        #[serde(default)]
        enter: bool,
    },
    Focus {
        tab: u64,
    },
    Close {
        tab: u64,
    },
    Ping,
}

#[derive(Debug, Serialize, Deserialize)]
struct Response {
    ok: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    error: String,
    #[serde(default, skip_serializing_if = "serde_json::Value::is_null")]
    data: serde_json::Value,
}

/// PATH for child terminals: puts the running app's directory first when it is not on PATH yet, so `lmux` typed
/// inside an lmux terminal is always the copy that is running (e.g. a dev build next to an older installed one).
pub fn child_path(exe_dir: &str, path: &str) -> Option<String> {
    if exe_dir.is_empty() || path.split(':').any(|p| p == exe_dir) {
        return None;
    }
    Some(if path.is_empty() { exe_dir.to_string() } else { format!("{exe_dir}:{path}") })
}

pub fn socket_path() -> PathBuf {
    let base = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute() && p.is_dir())
        .unwrap_or_else(|| std::env::temp_dir().join(format!("lmux-{}", unsafe { libc_uid() })));
    base.join("lmux").join("lmux.sock")
}

unsafe fn libc_uid() -> u32 {
    extern "C" {
        fn getuid() -> u32;
    }
    getuid()
}

fn handle(stream: UnixStream, on_request: &Handler) {
    let mut reader = BufReader::new(match stream.try_clone() {
        Ok(s) => s,
        Err(_) => return,
    });
    let mut line = String::new();
    if reader.read_line(&mut line).is_err() {
        return;
    }
    let resp = match serde_json::from_str::<Request>(line.trim()) {
        Ok(req) => match on_request(req) {
            Ok(data) => Response { ok: true, error: String::new(), data },
            Err(error) => Response { ok: false, error, data: serde_json::Value::Null },
        },
        Err(e) => Response { ok: false, error: format!("bad request: {e}"), data: serde_json::Value::Null },
    };
    let mut stream = stream;
    let _ = writeln!(stream, "{}", serde_json::to_string(&resp).unwrap_or_default());
}

type Handler = dyn Fn(Request) -> Result<serde_json::Value, String> + Send + Sync;

/// Like `serve`, but the handler answers each request with data or an error message.
pub fn serve_reply(listener: UnixListener, on_request: impl Fn(Request) -> Result<serde_json::Value, String> + Send + Sync + 'static) {
    let cb: std::sync::Arc<Handler> = std::sync::Arc::new(on_request);
    std::thread::spawn(move || {
        for conn in listener.incoming().flatten() {
            let cb = cb.clone();
            std::thread::spawn(move || handle(conn, &*cb));
        }
    });
}

#[cfg(test)]
pub fn serve(listener: UnixListener, on_request: impl Fn(Request) + Send + Sync + 'static) {
    serve_reply(listener, move |r| {
        on_request(r);
        Ok(serde_json::Value::Null)
    });
}

pub fn bind(path: &PathBuf) -> std::io::Result<UnixListener> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
        let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700));
    }
    if path.exists() {
        if UnixStream::connect(path).is_ok() {
            return Err(std::io::Error::new(std::io::ErrorKind::AddrInUse, "another lmux owns the socket"));
        }
        let _ = std::fs::remove_file(path);
    }
    let l = UnixListener::bind(path)?;
    let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
    Ok(l)
}

pub fn send(path: &PathBuf, req: &Request) -> Result<(), String> {
    request(path, req).map(|_| ())
}

/// Sends one request and returns the reply's data (null when the command has none).
pub fn request(path: &PathBuf, req: &Request) -> Result<serde_json::Value, String> {
    let mut stream = UnixStream::connect(path).map_err(|e| format!("cannot reach lmux at {}: {e}", path.display()))?;
    let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(8)));
    writeln!(stream, "{}", serde_json::to_string(req).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let mut line = String::new();
    BufReader::new(stream).read_line(&mut line).map_err(|e| e.to_string())?;
    let resp: Response = serde_json::from_str(line.trim()).map_err(|e| format!("bad reply: {e}"))?;
    if resp.ok {
        Ok(resp.data)
    } else {
        Err(resp.error)
    }
}

const HELP: &str = "lmux: terminal multiplexer

Usage:
  lmux                       start the app
  lmux notify [options] [BODY...]
      --title TEXT           notification title (default: lmux)
      --body TEXT            notification text (or pass it as plain arguments)
      --tab ID               target tab (default: $LMUX_TAB_ID, the terminal you run this in)
  lmux status STATE [--agent NAME] [--session ID | --stdin] [--tab ID]
                             show what an agent is doing in a tab: working, waiting, idle or clear.
                             --session (or --stdin: read a hook's JSON for its session_id) lets lmux resume it after a restart
  lmux list [--json]         workspaces and their tabs (ids, titles, directories, agent status)
  lmux new-workspace [--name TEXT] [--cwd DIR]
  lmux new-tab [--tab ID]    prints the new tab's id (as do new-workspace and split)
  lmux split right|down [--tab ID]
  lmux send [--tab ID] [--no-enter] TEXT...
                             type TEXT into a tab and press Enter (unless --no-enter)
  lmux focus TAB
  lmux close TAB
  lmux setup claude          add Claude Code hooks to ~/.claude/settings.json (lmux already injects them in its
                             own terminals, so this is only for launching claude some other way)
  lmux version

Inside an lmux terminal these act on the terminal you run them in. Agent hooks can call them, e.g.
  lmux notify --title \"Claude Code\" --body \"Needs your input\"
";

pub fn try_run_cli(args: &[String]) -> Option<i32> {
    let rest = &args[args.len().min(2)..];
    match args.get(1).map(String::as_str) {
        Some("version") | Some("--version") | Some("-V") => {
            println!("lmux {}", env!("CARGO_PKG_VERSION"));
            Some(0)
        }
        Some("help") | Some("--help") | Some("-h") => {
            print!("{HELP}");
            Some(0)
        }
        Some("notify") => Some(run_notify(rest)),
        Some("setup") => Some(crate::setup::run(rest)),
        Some("status") => Some(run_status(rest)),
        Some("hook") => Some(run_hook(rest)),
        Some("list") => Some(run_list(rest)),
        Some("new-workspace") => Some(run_new_workspace(rest)),
        Some("new-tab") => Some(run_with_tab("new-tab", rest, |tab| Request::NewTab { tab })),
        Some("split") => Some(run_split(rest)),
        Some("send") => Some(run_send(rest)),
        Some("focus") => Some(run_required_tab("focus", rest, |tab| Request::Focus { tab })),
        Some("close") => Some(run_required_tab("close", rest, |tab| Request::Close { tab })),
        _ => None,
    }
}

fn env_tab() -> Option<u64> {
    std::env::var("LMUX_TAB_ID").ok().and_then(|v| v.parse().ok())
}

fn socket() -> PathBuf {
    std::env::var_os("LMUX_SOCKET").map(PathBuf::from).unwrap_or_else(socket_path)
}

/// Sends a request, prints a tab id (or nothing) on success, and maps failure to exit code 2.
fn call(name: &str, req: &Request) -> i32 {
    match request(&socket(), req) {
        Ok(data) => {
            if let Some(id) = data["tab"].as_u64() {
                println!("{id}");
            }
            0
        }
        Err(e) => {
            eprintln!("lmux {name}: {e}");
            2
        }
    }
}

/// The conversation id in an agent hook's JSON payload (`session_id` for Claude Code, `thread-id` for Codex).
pub fn session_from_payload(text: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(text.trim()).ok()?;
    ["session_id", "thread-id", "thread_id"]
        .iter()
        .find_map(|k| v[*k].as_str())
        .filter(|s| crate::session::safe_token(s))
        .map(String::from)
}

fn run_status(args: &[String]) -> i32 {
    let (mut state, mut agent, mut tab, mut session) = (String::new(), String::new(), env_tab(), None);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--agent" => agent = it.next().cloned().unwrap_or_default(),
            "--tab" => tab = it.next().and_then(|v| v.parse().ok()),
            "--session" => session = it.next().cloned().filter(|s| crate::session::safe_token(s)),
            "--stdin" => {
                use std::io::{IsTerminal, Read};
                let mut text = String::new();
                if !std::io::stdin().is_terminal() {
                    let _ = std::io::stdin().take(1 << 20).read_to_string(&mut text);
                }
                session = session_from_payload(&text);
            }
            other if state.is_empty() => state = other.to_string(),
            _ => {}
        }
    }
    if !["working", "waiting", "idle", "clear"].contains(&state.as_str()) {
        eprintln!("usage: lmux status working|waiting|idle|clear [--agent NAME] [--session ID | --stdin] [--tab ID]");
        return 1;
    }
    call("status", &Request::Status { tab, state, agent, session })
}

/// Entry point for agents that report through their own callback mechanism. Codex runs
/// `lmux hook codex '<json>'` when a turn completes.
fn run_hook(args: &[String]) -> i32 {
    match args.first().map(String::as_str) {
        Some("codex") => {
            let v: serde_json::Value = args.last().and_then(|a| serde_json::from_str(a).ok()).unwrap_or_default();
            if v["type"].as_str() != Some("agent-turn-complete") {
                return 0;
            }
            let tab = env_tab();
            let session = session_from_payload(&args.last().cloned().unwrap_or_default());
            let _ = request(&socket(), &Request::Status { tab, state: "idle".into(), agent: "Codex".into(), session });
            call("hook", &Request::Notify { tab, title: "Codex".into(), body: "Finished".into() })
        }
        _ => {
            eprintln!("usage: lmux hook codex JSON");
            1
        }
    }
}

fn run_list(args: &[String]) -> i32 {
    match request(&socket(), &Request::List) {
        Ok(data) => {
            if args.iter().any(|a| a == "--json") {
                println!("{}", serde_json::to_string_pretty(&data).unwrap_or_default());
                return 0;
            }
            for ws in data.as_array().into_iter().flatten() {
                let mark = if ws["selected"].as_bool() == Some(true) { "*" } else { " " };
                println!("{mark} {}  {}", ws["id"].as_str().unwrap_or(""), ws["name"].as_str().unwrap_or(""));
                for t in ws["tabs"].as_array().into_iter().flatten() {
                    let status = t["status"].as_str().filter(|s| !s.is_empty()).map(|s| format!("  [{s}]")).unwrap_or_default();
                    println!(
                        "    tab {:<4} {}  {}{status}",
                        t["id"].as_u64().unwrap_or(0),
                        t["title"].as_str().unwrap_or(""),
                        t["cwd"].as_str().unwrap_or("")
                    );
                }
            }
            0
        }
        Err(e) => {
            eprintln!("lmux list: {e}");
            2
        }
    }
}

fn run_new_workspace(args: &[String]) -> i32 {
    let (mut name, mut cwd) = (None, None);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--name" => name = it.next().cloned(),
            "--cwd" => cwd = it.next().cloned(),
            _ => {}
        }
    }
    call("new-workspace", &Request::NewWorkspace { name, cwd })
}

/// Commands whose only option is `--tab ID` (default: this terminal).
fn run_with_tab(name: &str, args: &[String], make: impl Fn(Option<u64>) -> Request) -> i32 {
    let mut tab = env_tab();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        if a == "--tab" {
            tab = it.next().and_then(|v| v.parse().ok());
        }
    }
    call(name, &make(tab))
}

fn run_required_tab(name: &str, args: &[String], make: impl Fn(u64) -> Request) -> i32 {
    match args.first().and_then(|a| a.parse().ok()) {
        Some(tab) => call(name, &make(tab)),
        None => {
            eprintln!("usage: lmux {name} TAB_ID   (see `lmux list`)");
            1
        }
    }
}

fn run_split(args: &[String]) -> i32 {
    let dir = args.iter().find(|a| !a.starts_with("--") && a.parse::<u64>().is_err()).cloned().unwrap_or_default();
    if dir != "right" && dir != "down" {
        eprintln!("usage: lmux split right|down [--tab ID]");
        return 1;
    }
    run_with_tab("split", args, |tab| Request::Split { tab, dir: dir.clone() })
}

fn run_send(args: &[String]) -> i32 {
    let mut tab = env_tab();
    let (mut enter, mut words) = (true, Vec::new());
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--tab" => tab = it.next().and_then(|v| v.parse().ok()),
            "--no-enter" => enter = false,
            other => words.push(other.to_string()),
        }
    }
    if words.is_empty() {
        eprintln!("usage: lmux send [--tab ID] [--no-enter] TEXT...");
        return 1;
    }
    call("send", &Request::Send { tab, text: words.join(" "), enter })
}

fn run_notify(args: &[String]) -> i32 {
    let mut title = String::new();
    let mut body = String::new();
    let mut tab: Option<u64> = std::env::var("LMUX_TAB_ID").ok().and_then(|v| v.parse().ok());
    let mut rest: Vec<String> = Vec::new();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--title" | "-t" => title = it.next().cloned().unwrap_or_default(),
            "--body" | "-b" => body = it.next().cloned().unwrap_or_default(),
            "--tab" => tab = it.next().and_then(|v| v.parse().ok()),
            "--help" | "-h" => {
                print!("{HELP}");
                return 0;
            }
            other => rest.push(other.to_string()),
        }
    }
    if body.is_empty() && !rest.is_empty() {
        body = rest.join(" ");
    }
    if title.is_empty() && body.is_empty() {
        eprintln!("lmux notify: nothing to send (give --title and/or --body)");
        return 1;
    }
    if title.is_empty() {
        title = "lmux".into();
    }
    let path = std::env::var_os("LMUX_SOCKET").map(PathBuf::from).unwrap_or_else(socket_path);
    match send(&path, &Request::Notify { tab, title, body }) {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("lmux notify: {e}");
            2
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::time::Duration;

    /// The CLI tests steer the client through environment variables, so they cannot run side by side.
    static ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn temp_sock(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("lmux-ipc-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir.join("t.sock")
    }

    #[test]
    fn notify_requests_round_trip_over_the_socket() {
        let path = temp_sock("rt");
        let listener = bind(&path).unwrap();
        let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
        let (tx, rx) = mpsc::channel();
        let tx = std::sync::Mutex::new(tx);
        serve(listener, move |r| {
            let _ = tx.lock().unwrap().send(r);
        });
        send(&path, &Request::Notify { tab: Some(7), title: "Claude Code".into(), body: "Needs input".into() }).unwrap();
        assert_eq!(rx.recv_timeout(Duration::from_secs(2)).unwrap(), Request::Notify { tab: Some(7), title: "Claude Code".into(), body: "Needs input".into() });
        send(&path, &Request::Ping).unwrap();
        assert_eq!(rx.recv_timeout(Duration::from_secs(2)).unwrap(), Request::Ping);
    }

    #[test]
    fn rejects_garbage_and_missing_server() {
        let path = temp_sock("bad");
        let listener = bind(&path).unwrap();
        serve(listener, |_| {});
        let mut s = UnixStream::connect(&path).unwrap();
        writeln!(s, "not json").unwrap();
        let mut line = String::new();
        BufReader::new(s).read_line(&mut line).unwrap();
        assert!(line.contains("\"ok\":false"), "{line}");
        let gone = temp_sock("gone");
        assert!(send(&gone, &Request::Ping).is_err());
    }

    #[test]
    fn a_live_owner_blocks_a_second_bind_but_a_stale_socket_is_replaced() {
        let _guard = crate::SPAWN_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let path = temp_sock("own");
        let first = bind(&path).unwrap();
        serve(first, |_| {});
        assert!(bind(&path).is_err());
        let stale = temp_sock("stale");
        drop(UnixListener::bind(&stale).unwrap());
        assert!(stale.exists());
        assert!(bind(&stale).is_ok());
    }

    #[test]
    fn the_notify_command_sends_the_right_request_using_the_environment() {
        let _env = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let path = temp_sock("cli");
        let listener = bind(&path).unwrap();
        let (tx, rx) = mpsc::channel();
        let tx = std::sync::Mutex::new(tx);
        serve(listener, move |r| {
            let _ = tx.lock().unwrap().send(r);
        });
        std::env::set_var("LMUX_SOCKET", &path);
        std::env::set_var("LMUX_TAB_ID", "5");
        let args: Vec<String> = ["lmux", "notify", "--title", "Claude Code", "needs", "your", "input"].iter().map(|s| s.to_string()).collect();
        assert_eq!(try_run_cli(&args), Some(0));
        assert_eq!(
            rx.recv_timeout(Duration::from_secs(2)).unwrap(),
            Request::Notify { tab: Some(5), title: "Claude Code".into(), body: "needs your input".into() }
        );
        let explicit: Vec<String> = ["lmux", "notify", "--tab", "9", "--body", "done"].iter().map(|s| s.to_string()).collect();
        assert_eq!(try_run_cli(&explicit), Some(0));
        assert_eq!(
            rx.recv_timeout(Duration::from_secs(2)).unwrap(),
            Request::Notify { tab: Some(9), title: "lmux".into(), body: "done".into() }
        );
        assert_eq!(try_run_cli(&["lmux".to_string(), "notify".to_string()]), Some(1));
        std::env::set_var("LMUX_SOCKET", temp_sock("nobody-home"));
        assert_eq!(try_run_cli(&["lmux".to_string(), "notify".to_string(), "hi".to_string()]), Some(2));
        std::env::remove_var("LMUX_SOCKET");
        std::env::remove_var("LMUX_TAB_ID");
    }

    #[test]
    fn scripting_commands_send_requests_and_print_replies() {
        let _env = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let path = temp_sock("script");
        let listener = bind(&path).unwrap();
        let (tx, rx) = mpsc::channel();
        let tx = std::sync::Mutex::new(tx);
        serve_reply(listener, move |r| {
            let _ = tx.lock().unwrap().send(r.clone());
            match r {
                Request::List => Ok(serde_json::json!([{"id": "ws0", "name": "w", "selected": true, "tabs": []}])),
                Request::Split { .. } => Ok(serde_json::json!({"tab": 12})),
                Request::Close { tab: 99 } => Err("no tab 99".into()),
                _ => Ok(serde_json::Value::Null),
            }
        });
        std::env::set_var("LMUX_SOCKET", &path);
        std::env::set_var("LMUX_TAB_ID", "5");
        let run = |a: &[&str]| try_run_cli(&std::iter::once("lmux").chain(a.iter().copied()).map(String::from).collect::<Vec<_>>());
        let next = || rx.recv_timeout(Duration::from_secs(2)).unwrap();

        assert_eq!(run(&["status", "working", "--agent", "Claude"]), Some(0));
        assert_eq!(next(), Request::Status { tab: Some(5), state: "working".into(), agent: "Claude".into(), session: None });
        assert_eq!(run(&["status", "bogus"]), Some(1));
        assert_eq!(run(&["split", "down"]), Some(0));
        assert_eq!(next(), Request::Split { tab: Some(5), dir: "down".into() });
        assert_eq!(run(&["split", "sideways"]), Some(1));
        assert_eq!(run(&["send", "--tab", "3", "echo", "hi"]), Some(0));
        assert_eq!(next(), Request::Send { tab: Some(3), text: "echo hi".into(), enter: true });
        assert_eq!(run(&["send", "--no-enter", "ls"]), Some(0));
        assert_eq!(next(), Request::Send { tab: Some(5), text: "ls".into(), enter: false });
        assert_eq!(run(&["new-workspace", "--name", "x", "--cwd", "/tmp"]), Some(0));
        assert_eq!(next(), Request::NewWorkspace { name: Some("x".into()), cwd: Some("/tmp".into()) });
        assert_eq!(run(&["list"]), Some(0));
        assert_eq!(next(), Request::List);
        assert_eq!(run(&["focus", "4"]), Some(0));
        assert_eq!(next(), Request::Focus { tab: 4 });
        assert_eq!(run(&["focus"]), Some(1));
        assert_eq!(run(&["close", "99"]), Some(2)); // the server's error becomes a failing exit code
        let _ = next();
        // Codex's callback: only a finished turn reports.
        assert_eq!(run(&["hook", "codex", r#"{"type":"agent-turn-complete"}"#]), Some(0));
        assert_eq!(next(), Request::Status { tab: Some(5), state: "idle".into(), agent: "Codex".into(), session: None });
        assert_eq!(next(), Request::Notify { tab: Some(5), title: "Codex".into(), body: "Finished".into() });
        assert_eq!(run(&["hook", "codex", r#"{"type":"something-else"}"#]), Some(0));
        assert!(rx.recv_timeout(Duration::from_millis(200)).is_err());
        std::env::remove_var("LMUX_SOCKET");
        std::env::remove_var("LMUX_TAB_ID");
    }

    #[test]
    fn child_path_only_prepends_a_missing_directory() {
        assert_eq!(child_path("/opt/lmux/bin", "/usr/bin:/bin"), Some("/opt/lmux/bin:/usr/bin:/bin".into()));
        assert_eq!(child_path("/usr/bin", "/usr/local/bin:/usr/bin:/bin"), None);
        assert_eq!(child_path("/x", ""), Some("/x".into()));
        assert_eq!(child_path("", "/usr/bin"), None);
    }

    #[test]
    fn parses_wire_format() {
        let r: Request = serde_json::from_str(r#"{"cmd":"notify","body":"hi"}"#).unwrap();
        assert_eq!(r, Request::Notify { tab: None, title: String::new(), body: "hi".into() });
        assert!(serde_json::from_str::<Request>(r#"{"cmd":"explode"}"#).is_err());
        assert_eq!(try_run_cli(&["lmux".into(), "version".into()]), Some(0));
        assert_eq!(try_run_cli(&["lmux".into()]), None);
    }

    #[test]
    fn reads_session_ids_from_hook_payloads() {
        assert_eq!(session_from_payload(r#"{"session_id":"ab-12","hook_event_name":"Stop"}"#).as_deref(), Some("ab-12"));
        assert_eq!(session_from_payload(r#"{"type":"agent-turn-complete","thread-id":"019a_x"}"#).as_deref(), Some("019a_x"));
        assert_eq!(session_from_payload(r#"{"session_id":"a b; ls"}"#), None);
        assert_eq!(session_from_payload("garbage"), None);
        assert_eq!(session_from_payload(""), None);
    }
}
