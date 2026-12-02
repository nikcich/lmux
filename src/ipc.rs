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
    Ping,
}

#[derive(Debug, Serialize, Deserialize)]
struct Response {
    ok: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    error: String,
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

fn handle(stream: UnixStream, on_request: &(dyn Fn(Request) + Send + Sync)) {
    let mut reader = BufReader::new(match stream.try_clone() {
        Ok(s) => s,
        Err(_) => return,
    });
    let mut line = String::new();
    if reader.read_line(&mut line).is_err() {
        return;
    }
    let resp = match serde_json::from_str::<Request>(line.trim()) {
        Ok(req) => {
            on_request(req);
            Response { ok: true, error: String::new() }
        }
        Err(e) => Response { ok: false, error: format!("bad request: {e}") },
    };
    let mut stream = stream;
    let _ = writeln!(stream, "{}", serde_json::to_string(&resp).unwrap_or_default());
}

pub fn serve(listener: UnixListener, on_request: impl Fn(Request) + Send + Sync + 'static) {
    let cb: std::sync::Arc<dyn Fn(Request) + Send + Sync> = std::sync::Arc::new(on_request);
    std::thread::spawn(move || {
        for conn in listener.incoming().flatten() {
            let cb = cb.clone();
            std::thread::spawn(move || handle(conn, &*cb));
        }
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
    let mut stream = UnixStream::connect(path).map_err(|e| format!("cannot reach lmux at {}: {e}", path.display()))?;
    let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(3)));
    writeln!(stream, "{}", serde_json::to_string(req).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let mut line = String::new();
    BufReader::new(stream).read_line(&mut line).map_err(|e| e.to_string())?;
    let resp: Response = serde_json::from_str(line.trim()).map_err(|e| format!("bad reply: {e}"))?;
    if resp.ok {
        Ok(())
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
  lmux version

Inside an lmux terminal, `lmux notify` marks that terminal as needing attention. Agent hooks can call it, e.g.
  lmux notify --title \"Claude Code\" --body \"Needs your input\"
";

pub fn try_run_cli(args: &[String]) -> Option<i32> {
    match args.get(1).map(String::as_str) {
        Some("version") | Some("--version") | Some("-V") => {
            println!("lmux {}", env!("CARGO_PKG_VERSION"));
            Some(0)
        }
        Some("help") | Some("--help") | Some("-h") => {
            print!("{HELP}");
            Some(0)
        }
        Some("notify") => Some(run_notify(&args[2..])),
        _ => None,
    }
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
}
