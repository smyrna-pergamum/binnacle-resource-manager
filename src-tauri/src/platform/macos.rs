//! macOS backend: vm_stat / sysctl / proc_pidinfo / lsof / pmset and
//! administrator elevation through the native AppleScript auth prompt.

use super::*;
use crate::model::*;
use std::collections::HashMap;

pub fn is_elevated() -> bool {
    unix_is_elevated()
}

pub fn mem_extras() -> MemExtras {
    let mut x = MemExtras::default();
    if let Some(out) = run_capture("vm_stat", &[], Duration::from_secs(2)) {
        let page: u64 = out
            .lines()
            .next()
            .and_then(|l| l.split("page size of ").nth(1))
            .and_then(|s| s.split_whitespace().next())
            .and_then(|s| s.parse().ok())
            .unwrap_or(4096);
        let mut m: HashMap<String, u64> = HashMap::new();
        for line in out.lines().skip(1) {
            if let Some((k, v)) = line.split_once(':') {
                if let Ok(n) = v.trim().trim_end_matches('.').parse::<u64>() {
                    m.insert(k.trim().to_string(), n * page);
                }
            }
        }
        x.wired = m.get("Pages wired down").copied();
        x.compressed = m.get("Pages occupied by compressor").copied();
        x.active = m.get("Pages active").copied();
        x.inactive = m.get("Pages inactive").copied();
        x.cached = m.get("File-backed pages").copied();
    }
    x.pressure_level = run_capture(
        "sysctl",
        &["-n", "kern.memorystatus_level"],
        Duration::from_secs(2),
    )
    .and_then(|s| s.trim().parse().ok());
    x
}

pub fn pressure() -> Option<Pressure> {
    None
}

pub fn thread_counts(pids: &[u32]) -> HashMap<u32, u32> {
    let mut out = HashMap::with_capacity(pids.len());
    for &pid in pids {
        unsafe {
            let mut info: libc::proc_taskinfo = std::mem::zeroed();
            let size = std::mem::size_of::<libc::proc_taskinfo>() as libc::c_int;
            let r = libc::proc_pidinfo(
                pid as libc::c_int,
                libc::PROC_PIDTASKINFO,
                0,
                &mut info as *mut _ as *mut libc::c_void,
                size,
            );
            if r == size {
                out.insert(pid, info.pti_threadnum.max(0) as u32);
            }
        }
    }
    out
}

pub fn threads(_pid: u32) -> Result<Vec<ThreadInfo>, String> {
    Err(
        "Unsupported on macOS: per-thread inspection needs task_for_pid entitlements (planned)."
            .into(),
    )
}

pub fn set_priority(pid: u32, level: &PriorityLevel) -> Result<(), String> {
    unix_set_nice(pid, nice_for(level))
}

pub fn get_priority(pid: u32) -> Option<String> {
    unix_get_nice(pid).map(|n| format!("{} (nice {n})", level_for_nice(n)))
}

pub fn set_affinity(_pid: u32, _cores: &[usize]) -> Result<(), String> {
    Err("Unsupported on macOS: the XNU scheduler does not expose hard CPU affinity.".into())
}

pub fn get_affinity(_pid: u32) -> Option<Vec<usize>> {
    None
}

pub fn suspend(pid: u32) -> Result<(), String> {
    unix_signal(pid, libc::SIGSTOP)
}
pub fn resume(pid: u32) -> Result<(), String> {
    unix_signal(pid, libc::SIGCONT)
}
pub fn terminate(pid: u32) -> Result<(), String> {
    unix_signal(pid, libc::SIGTERM)
}

pub fn trim_working_set(_pid: u32) -> Result<(), String> {
    Err("Unsupported on macOS: memory is reclaimed by the compressor automatically.".into())
}

/// `lsof -nP -i` → connections with owning PID.
pub fn connections() -> Result<Vec<Connection>, String> {
    let out = run_capture("lsof", &["-nP", "-i"], Duration::from_secs(5)).ok_or("lsof failed")?;
    let mut v = Vec::new();
    for line in out.lines().skip(1) {
        let f: Vec<&str> = line.split_whitespace().collect();
        if f.len() < 9 {
            continue;
        }
        let proto = f[7].to_string();
        let name = f[8];
        let state = f
            .get(9)
            .map(|s| s.trim_matches(|c| c == '(' || c == ')').to_string())
            .unwrap_or_default();
        let (local, remote) = match name.split_once("->") {
            Some((l, r)) => (l.to_string(), r.to_string()),
            None => (name.to_string(), "*:*".to_string()),
        };
        v.push(Connection {
            proto,
            local,
            remote,
            state,
            pid: f[1].parse().ok(),
            process: Some(f[0].replace("\\x20", " ")),
        });
    }
    Ok(v)
}

pub fn power_info() -> PowerInfo {
    let out = run_capture("pmset", &["-g"], Duration::from_secs(3));
    let low = out
        .as_deref()
        .and_then(|s| {
            s.lines()
                .find(|l| l.trim_start().starts_with("lowpowermode"))
        })
        .and_then(|l| l.split_whitespace().nth(1))
        .map(|v| v == "1");
    match low {
        Some(lp) => PowerInfo {
            supported: true,
            backend: "pmset".into(),
            plans: vec![
                PowerPlan {
                    id: "normal".into(),
                    name: "Automatic / Normal".into(),
                    active: !lp,
                },
                PowerPlan {
                    id: "low_power".into(),
                    name: "Low Power Mode".into(),
                    active: lp,
                },
            ],
            note: Some("Switching requires administrator approval.".into()),
        },
        None => PowerInfo {
            supported: false,
            backend: "pmset".into(),
            plans: vec![],
            note: Some("Low Power Mode is not available on this Mac.".into()),
        },
    }
}

pub fn set_power_plan(id: &str) -> Result<(), String> {
    elevated_power_plan(id)
}

fn osascript_admin(shell: &str) -> Result<(), String> {
    // `shell` is assembled only from validated integers / fixed tokens.
    let script = format!("do shell script \"{shell}\" with administrator privileges");
    run_status("osascript", &["-e", &script])
}

pub fn relaunch_elevated() -> Result<bool, String> {
    Err(
        "On macOS Binnacle stays unprivileged and asks for administrator approval per action."
            .into(),
    )
}

pub fn elevated_signal(pid: u32, action: &str) -> Result<(), String> {
    let sig = match action {
        "terminate" => "TERM",
        "kill" => "KILL",
        "suspend" => "STOP",
        "resume" => "CONT",
        _ => return Err("unsupported action".into()),
    };
    osascript_admin(&format!("/bin/kill -{sig} {pid}"))
}

pub fn elevated_priority(pid: u32, level: &PriorityLevel) -> Result<(), String> {
    osascript_admin(&format!("/usr/bin/renice -n {} -p {pid}", nice_for(level)))
}

pub fn elevated_power_plan(id: &str) -> Result<(), String> {
    let v = match id {
        "normal" => 0,
        "low_power" => 1,
        _ => return Err("unknown power mode".into()),
    };
    osascript_admin(&format!("/usr/bin/pmset -a lowpowermode {v}"))
}
