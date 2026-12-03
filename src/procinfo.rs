//! Process introspection (cwd, child command) for the shell running in a terminal: /proc on Linux, libproc on macOS.

#[cfg(target_os = "linux")]
pub fn cwd(pid: u32) -> Option<String> {
    std::fs::read_link(format!("/proc/{pid}/cwd")).ok().map(|p| p.to_string_lossy().into_owned())
}

#[cfg(target_os = "linux")]
pub fn child_command(pid: u32) -> Option<String> {
    for task in std::fs::read_dir(format!("/proc/{pid}/task")).ok()?.flatten() {
        let Ok(children) = std::fs::read_to_string(task.path().join("children")) else { continue };
        for child in children.split_whitespace() {
            if let Ok(comm) = std::fs::read_to_string(format!("/proc/{child}/comm")) {
                let comm = comm.trim();
                if !comm.is_empty() {
                    return Some(comm.to_string());
                }
            }
        }
    }
    None
}

/// Full argv of the shell's foreground child (Linux only; elsewhere None).
#[cfg(target_os = "linux")]
pub fn child_argv(pid: u32) -> Option<Vec<String>> {
    for task in std::fs::read_dir(format!("/proc/{pid}/task")).ok()?.flatten() {
        let Ok(children) = std::fs::read_to_string(task.path().join("children")) else { continue };
        for child in children.split_whitespace() {
            if let Ok(raw) = std::fs::read(format!("/proc/{child}/cmdline")) {
                let argv: Vec<String> = raw.split(|b| *b == 0).filter(|a| !a.is_empty()).map(|a| String::from_utf8_lossy(a).into_owned()).collect();
                if !argv.is_empty() {
                    return Some(argv);
                }
            }
        }
    }
    None
}

#[cfg(not(target_os = "linux"))]
pub fn child_argv(_pid: u32) -> Option<Vec<String>> {
    None
}

#[cfg(target_os = "macos")]
pub fn cwd(pid: u32) -> Option<String> {
    use std::ffi::CStr;
    // SAFETY: proc_pidinfo fills at most `size_of::<proc_vnodepathinfo>()` bytes of a zeroed struct we own.
    unsafe {
        let mut info: libc::proc_vnodepathinfo = std::mem::zeroed();
        let size = std::mem::size_of::<libc::proc_vnodepathinfo>() as libc::c_int;
        let n = libc::proc_pidinfo(pid as libc::c_int, libc::PROC_PIDVNODEPATHINFO, 0, &mut info as *mut _ as *mut libc::c_void, size);
        if n < size {
            return None;
        }
        let ptr = info.pvi_cdir.vip_path.as_ptr() as *const libc::c_char;
        let s = CStr::from_ptr(ptr).to_string_lossy().into_owned();
        (!s.is_empty()).then_some(s)
    }
}

#[cfg(target_os = "macos")]
pub fn child_command(pid: u32) -> Option<String> {
    // SAFETY: buffers are sized and owned here; libproc writes at most the given byte counts.
    unsafe {
        let mut pids = [0 as libc::pid_t; 64];
        // Returns the number of pids written (not bytes).
        let n = libc::proc_listchildpids(pid as libc::pid_t, pids.as_mut_ptr() as *mut libc::c_void, std::mem::size_of_val(&pids) as libc::c_int);
        if n <= 0 {
            return None;
        }
        let count = (n as usize).min(pids.len());
        for &child in &pids[..count] {
            let mut name = [0u8; 256];
            let n = libc::proc_name(child, name.as_mut_ptr() as *mut libc::c_void, name.len() as u32);
            if n > 0 {
                let s = String::from_utf8_lossy(&name[..n as usize]).trim().to_string();
                if !s.is_empty() {
                    return Some(s);
                }
            }
        }
        None
    }
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
pub fn cwd(_pid: u32) -> Option<String> {
    None
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
pub fn child_command(_pid: u32) -> Option<String> {
    None
}

#[cfg(test)]
mod tests {
    #[test]
    fn reports_our_own_cwd() {
        let want = std::env::current_dir().unwrap().canonicalize().unwrap();
        let got = super::cwd(std::process::id()).expect("cwd");
        assert_eq!(std::path::Path::new(&got).canonicalize().unwrap(), want);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn reads_a_child_command_line() {
        let mut c = {
            let _guard = crate::SPAWN_LOCK.lock().unwrap_or_else(|e| e.into_inner());
            std::process::Command::new("sleep").arg("7").spawn().unwrap()
        };
        std::thread::sleep(std::time::Duration::from_millis(200));
        let got = super::child_argv(std::process::id());
        let _ = c.kill();
        assert_eq!(got, Some(vec!["sleep".to_string(), "7".to_string()]));
    }

    #[test]
    fn finds_a_child_process_name() {
        let mut c = {
            let _guard = crate::SPAWN_LOCK.lock().unwrap_or_else(|e| e.into_inner());
            std::process::Command::new("sleep").arg("5").spawn().unwrap()
        };
        std::thread::sleep(std::time::Duration::from_millis(200));
        let got = super::child_command(std::process::id());
        let _ = c.kill();
        assert_eq!(got.as_deref(), Some("sleep"));
    }
}
