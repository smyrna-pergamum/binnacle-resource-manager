//! OS abstraction layer. Each backend exposes the same function set;
//! anything an OS cannot provide returns `None` / `Err("Unsupported …")`.

use std::io::Read;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::*;

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub use macos::*;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use self::windows::*;

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
mod fallback;
#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
pub use fallback::*;

pub const PLATFORM: &str = if cfg!(windows) {
    "windows"
} else if cfg!(target_os = "macos") {
    "macos"
} else if cfg!(target_os = "linux") {
    "linux"
} else {
    "other"
};

/// Build a command that never flashes a console window on Windows.
pub fn command(program: &str) -> Command {
    #[allow(unused_mut)]
    let mut c = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        c.creation_flags(CREATE_NO_WINDOW);
    }
    c
}

/// Run a helper tool with a hard timeout; returns stdout on success.
pub fn run_capture(program: &str, args: &[&str], timeout: Duration) -> Option<String> {
    let mut child = command(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut stdout = child.stdout.take()?;
    let reader = std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = stdout.read_to_end(&mut buf);
        buf
    });
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let buf = reader.join().unwrap_or_default();
                return if status.success() {
                    Some(String::from_utf8_lossy(&buf).into_owned())
                } else {
                    None
                };
            }
            Ok(None) if start.elapsed() > timeout => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(15)),
            Err(_) => return None,
        }
    }
}

/// Run a command and report success / stderr.
pub fn run_status(program: &str, args: &[&str]) -> Result<(), String> {
    let out = command(program)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("{program}: {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        Err(if err.is_empty() {
            format!("{program} exited with {}", out.status)
        } else {
            err
        })
    }
}

/// Unix nice value for a priority level (shared by Linux and macOS).
#[allow(dead_code)]
pub fn nice_for(level: &crate::model::PriorityLevel) -> i32 {
    use crate::model::PriorityLevel::*;
    match level {
        Idle => 19,
        BelowNormal => 10,
        Normal => 0,
        AboveNormal => -5,
        High => -10,
    }
}

#[allow(dead_code)]
pub fn level_for_nice(n: i32) -> &'static str {
    match n {
        i32::MIN..=-8 => "high",
        -7..=-1 => "above_normal",
        0 => "normal",
        1..=14 => "below_normal",
        _ => "idle",
    }
}

#[cfg(unix)]
pub fn unix_set_nice(pid: u32, nice: i32) -> Result<(), String> {
    // SAFETY: plain libc call with validated integer arguments.
    let r = unsafe { libc::setpriority(libc::PRIO_PROCESS, pid as libc::id_t, nice) };
    if r == 0 {
        Ok(())
    } else {
        let e = std::io::Error::last_os_error();
        Err(format!(
            "setpriority failed: {e} (raising priority needs administrator rights)"
        ))
    }
}

#[cfg(unix)]
pub fn unix_get_nice(pid: u32) -> Option<i32> {
    // getpriority can legitimately return -1, so clear errno first.
    unsafe {
        #[cfg(target_os = "linux")]
        {
            *libc::__errno_location() = 0;
        }
        #[cfg(target_os = "macos")]
        {
            *libc::__error() = 0;
        }
        let v = libc::getpriority(libc::PRIO_PROCESS, pid as libc::id_t);
        let err = std::io::Error::last_os_error().raw_os_error().unwrap_or(0);
        if v == -1 && err != 0 {
            None
        } else {
            Some(v)
        }
    }
}

#[cfg(unix)]
pub fn unix_signal(pid: u32, sig: libc::c_int) -> Result<(), String> {
    if pid == 0 || pid > i32::MAX as u32 {
        return Err("invalid pid".into());
    }
    let r = unsafe { libc::kill(pid as libc::pid_t, sig) };
    if r == 0 {
        Ok(())
    } else {
        Err(format!(
            "signal failed: {}",
            std::io::Error::last_os_error()
        ))
    }
}

#[cfg(unix)]
pub fn unix_is_elevated() -> bool {
    unsafe { libc::geteuid() == 0 }
}
