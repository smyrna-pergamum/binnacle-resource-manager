//! Linux backend: /proc, /sys, PSI, sched_* and polkit (pkexec) elevation.

use super::*;
use crate::model::*;
use std::collections::HashMap;
use std::fs;

pub fn is_elevated() -> bool {
    unix_is_elevated()
}

fn meminfo() -> HashMap<String, u64> {
    let mut m = HashMap::new();
    if let Ok(s) = fs::read_to_string("/proc/meminfo") {
        for line in s.lines() {
            let mut it = line.split_whitespace();
            if let (Some(k), Some(v)) = (it.next(), it.next()) {
                if let Ok(v) = v.parse::<u64>() {
                    let mult = if it.next() == Some("kB") { 1024 } else { 1 };
                    m.insert(k.trim_end_matches(':').to_string(), v * mult);
                }
            }
        }
    }
    m
}

pub fn mem_extras() -> MemExtras {
    let m = meminfo();
    let g = |k: &str| m.get(k).copied();
    let huge = match (g("HugePages_Total"), g("Hugepagesize")) {
        (Some(n), Some(sz)) => Some(n * sz),
        _ => None,
    };
    MemExtras {
        cached: g("Cached"),
        buffers: g("Buffers"),
        dirty: g("Dirty"),
        shared: g("Shmem"),
        slab: g("Slab"),
        page_tables: g("PageTables"),
        commit_total: g("Committed_AS"),
        commit_limit: g("CommitLimit"),
        active: g("Active"),
        inactive: g("Inactive"),
        huge_pages_total: huge,
        ..Default::default()
    }
}

fn psi(file: &str) -> (Option<f32>, Option<f32>) {
    let mut some = None;
    let mut full = None;
    if let Ok(s) = fs::read_to_string(format!("/proc/pressure/{file}")) {
        for line in s.lines() {
            let v = line
                .split_whitespace()
                .find_map(|t| t.strip_prefix("avg10="))
                .and_then(|v| v.parse::<f32>().ok());
            if line.starts_with("some") {
                some = v;
            } else if line.starts_with("full") {
                full = v;
            }
        }
    }
    (some, full)
}

pub fn pressure() -> Option<Pressure> {
    if !std::path::Path::new("/proc/pressure/cpu").exists() {
        return None;
    }
    let (cpu_some, _) = psi("cpu");
    let (mem_some, mem_full) = psi("memory");
    let (io_some, io_full) = psi("io");
    Some(Pressure {
        cpu_some,
        mem_some,
        mem_full,
        io_some,
        io_full,
    })
}

/// Parse /proc/<pid>/stat safely (comm may contain spaces and parentheses).
fn stat_fields(path: &str) -> Option<(String, Vec<String>)> {
    let s = fs::read_to_string(path).ok()?;
    let open = s.find('(')?;
    let close = s.rfind(')')?;
    let comm = s[open + 1..close].to_string();
    let rest: Vec<String> = s[close + 2..]
        .split_whitespace()
        .map(String::from)
        .collect();
    Some((comm, rest))
}

pub fn thread_counts(pids: &[u32]) -> HashMap<u32, u32> {
    let mut out = HashMap::with_capacity(pids.len());
    for &pid in pids {
        // field 20 (num_threads) => index 17 after "pid (comm)"
        if let Some((_, f)) = stat_fields(&format!("/proc/{pid}/stat")) {
            if let Some(n) = f.get(17).and_then(|v| v.parse().ok()) {
                out.insert(pid, n);
            }
        }
    }
    out
}

pub fn threads(pid: u32) -> Result<Vec<ThreadInfo>, String> {
    let dir = format!("/proc/{pid}/task");
    let rd = fs::read_dir(&dir).map_err(|e| format!("{dir}: {e}"))?;
    let tick = unsafe { libc::sysconf(libc::_SC_CLK_TCK) }.max(1) as u64;
    let mut v = Vec::new();
    for e in rd.flatten() {
        let tid: u64 = match e.file_name().to_string_lossy().parse() {
            Ok(t) => t,
            Err(_) => continue,
        };
        if let Some((comm, f)) = stat_fields(&format!("{dir}/{tid}/stat")) {
            let ut: u64 = f.get(11).and_then(|x| x.parse().ok()).unwrap_or(0);
            let st: u64 = f.get(12).and_then(|x| x.parse().ok()).unwrap_or(0);
            v.push(ThreadInfo {
                tid,
                name: Some(comm),
                state: f.first().cloned(),
                priority: f.get(16).and_then(|x| x.parse().ok()), // nice
                cpu_time_ms: Some((ut + st) * 1000 / tick),
                last_cpu: f.get(36).and_then(|x| x.parse().ok()),
            });
        }
    }
    v.sort_by_key(|t| std::cmp::Reverse(t.cpu_time_ms));
    Ok(v)
}

pub fn set_priority(pid: u32, level: &PriorityLevel) -> Result<(), String> {
    unix_set_nice(pid, nice_for(level))
}

pub fn get_priority(pid: u32) -> Option<String> {
    unix_get_nice(pid).map(|n| format!("{} (nice {n})", level_for_nice(n)))
}

pub fn set_affinity(pid: u32, cores: &[usize]) -> Result<(), String> {
    if cores.is_empty() {
        return Err("at least one core is required".into());
    }
    unsafe {
        let mut set: libc::cpu_set_t = std::mem::zeroed();
        for &c in cores {
            if c >= libc::CPU_SETSIZE as usize {
                return Err(format!("core {c} out of range"));
            }
            libc::CPU_SET(c, &mut set);
        }
        let r = libc::sched_setaffinity(
            pid as libc::pid_t,
            std::mem::size_of::<libc::cpu_set_t>(),
            &set,
        );
        if r == 0 {
            Ok(())
        } else {
            Err(format!(
                "sched_setaffinity: {}",
                std::io::Error::last_os_error()
            ))
        }
    }
}

pub fn get_affinity(pid: u32) -> Option<Vec<usize>> {
    unsafe {
        let mut set: libc::cpu_set_t = std::mem::zeroed();
        if libc::sched_getaffinity(
            pid as libc::pid_t,
            std::mem::size_of::<libc::cpu_set_t>(),
            &mut set,
        ) != 0
        {
            return None;
        }
        Some(
            (0..libc::CPU_SETSIZE as usize)
                .filter(|&c| libc::CPU_ISSET(c, &set))
                .collect(),
        )
    }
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
    Err("Unsupported on Linux: the kernel reclaims page cache automatically".into())
}

// ---------- connections ----------

fn hex_addr(s: &str, v6: bool) -> String {
    let (ip, port) = match s.split_once(':') {
        Some(x) => x,
        None => return s.to_string(),
    };
    let port = u16::from_str_radix(port, 16).unwrap_or(0);
    if !v6 {
        let n = u32::from_str_radix(ip, 16).unwrap_or(0);
        let b = n.to_le_bytes();
        format!("{}.{}.{}.{}:{port}", b[0], b[1], b[2], b[3])
    } else {
        let mut bytes = [0u8; 16];
        for i in 0..4 {
            let w = u32::from_str_radix(ip.get(i * 8..i * 8 + 8).unwrap_or("0"), 16).unwrap_or(0);
            bytes[i * 4..i * 4 + 4].copy_from_slice(&w.to_le_bytes());
        }
        format!("[{}]:{port}", std::net::Ipv6Addr::from(bytes))
    }
}

const TCP_STATES: [&str; 12] = [
    "UNKNOWN",
    "ESTABLISHED",
    "SYN_SENT",
    "SYN_RECV",
    "FIN_WAIT1",
    "FIN_WAIT2",
    "TIME_WAIT",
    "CLOSE",
    "CLOSE_WAIT",
    "LAST_ACK",
    "LISTEN",
    "CLOSING",
];

fn inode_pid_map() -> HashMap<u64, u32> {
    let mut map = HashMap::new();
    if let Ok(rd) = fs::read_dir("/proc") {
        for e in rd.flatten() {
            let pid: u32 = match e.file_name().to_string_lossy().parse() {
                Ok(p) => p,
                Err(_) => continue,
            };
            if let Ok(fds) = fs::read_dir(format!("/proc/{pid}/fd")) {
                for fd in fds.flatten() {
                    if let Ok(t) = fs::read_link(fd.path()) {
                        let t = t.to_string_lossy();
                        if let Some(n) =
                            t.strip_prefix("socket:[").and_then(|x| x.strip_suffix(']'))
                        {
                            if let Ok(i) = n.parse() {
                                map.insert(i, pid);
                            }
                        }
                    }
                }
            }
        }
    }
    map
}

pub fn connections() -> Result<Vec<Connection>, String> {
    let inodes = inode_pid_map();
    let mut out = Vec::new();
    for (file, proto, v6) in [
        ("/proc/net/tcp", "TCP", false),
        ("/proc/net/tcp6", "TCP6", true),
        ("/proc/net/udp", "UDP", false),
        ("/proc/net/udp6", "UDP6", true),
    ] {
        let Ok(s) = fs::read_to_string(file) else {
            continue;
        };
        for line in s.lines().skip(1) {
            let f: Vec<&str> = line.split_whitespace().collect();
            if f.len() < 10 {
                continue;
            }
            let st = usize::from_str_radix(f[3], 16).unwrap_or(0);
            let state = if proto.starts_with("UDP") {
                if st == 7 {
                    "UNCONN".into()
                } else {
                    "ESTABLISHED".into()
                }
            } else {
                TCP_STATES.get(st).unwrap_or(&"UNKNOWN").to_string()
            };
            let inode: u64 = f[9].parse().unwrap_or(0);
            out.push(Connection {
                proto: proto.into(),
                local: hex_addr(f[1], v6),
                remote: hex_addr(f[2], v6),
                state,
                pid: inodes.get(&inode).copied(),
                process: None,
            });
        }
    }
    Ok(out)
}

// ---------- power ----------

pub fn power_info() -> PowerInfo {
    if let Some(out) = run_capture("powerprofilesctl", &["list"], Duration::from_secs(3)) {
        let mut plans = Vec::new();
        for line in out.lines() {
            let t = line.trim();
            if let Some(name) = t.trim_start_matches('*').trim().strip_suffix(':') {
                if !name.contains(' ') && !name.is_empty() {
                    plans.push(PowerPlan {
                        id: name.into(),
                        name: name.into(),
                        active: t.starts_with('*'),
                    });
                }
            }
        }
        return PowerInfo {
            supported: true,
            backend: "power-profiles-daemon".into(),
            plans,
            note: None,
        };
    }
    let choices = fs::read_to_string("/sys/firmware/acpi/platform_profile_choices").ok();
    let cur = fs::read_to_string("/sys/firmware/acpi/platform_profile").ok();
    if let (Some(ch), Some(cur)) = (choices, cur) {
        let plans = ch
            .split_whitespace()
            .map(|p| PowerPlan {
                id: p.into(),
                name: p.into(),
                active: p == cur.trim(),
            })
            .collect();
        return PowerInfo {
            supported: false,
            backend: "ACPI platform_profile (read-only)".into(),
            plans,
            note: Some("Install power-profiles-daemon to switch profiles from Binnacle.".into()),
        };
    }
    PowerInfo {
        supported: false,
        backend: "none".into(),
        plans: vec![],
        note: Some("No power profile backend detected (power-profiles-daemon / ACPI).".into()),
    }
}

pub fn set_power_plan(id: &str) -> Result<(), String> {
    let info = power_info();
    if !info.plans.iter().any(|p| p.id == id) {
        return Err("unknown power profile".into());
    }
    run_status("powerprofilesctl", &["set", id])
}

// ---------- elevation ----------

pub fn relaunch_elevated() -> Result<bool, String> {
    Err(
        "On Linux Binnacle stays unprivileged and elevates single actions through polkit (pkexec)."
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
    let pid = pid.to_string();
    run_status("pkexec", &["kill", "-s", sig, &pid])
}

pub fn elevated_priority(pid: u32, level: &PriorityLevel) -> Result<(), String> {
    let n = nice_for(level).to_string();
    let pid = pid.to_string();
    run_status("pkexec", &["renice", "-n", &n, "-p", &pid])
}

pub fn elevated_power_plan(id: &str) -> Result<(), String> {
    set_power_plan(id)
}
