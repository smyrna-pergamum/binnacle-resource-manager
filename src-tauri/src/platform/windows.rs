//! Windows backend: Win32 (ToolHelp, PSAPI, token elevation, priority,
//! affinity), ntdll suspend/resume, netstat, powercfg and UAC relaunch.

use super::*;
use crate::model::*;
use std::collections::HashMap;
use windows_sys::Win32::Foundation::{CloseHandle, FILETIME, HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Security::{
    GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY,
};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, Thread32First, Thread32Next,
    PROCESSENTRY32W, TH32CS_SNAPPROCESS, TH32CS_SNAPTHREAD, THREADENTRY32,
};
use windows_sys::Win32::System::ProcessStatus::{
    K32EmptyWorkingSet, K32GetPerformanceInfo, PERFORMANCE_INFORMATION,
};
use windows_sys::Win32::System::Threading::*;

#[link(name = "ntdll")]
extern "system" {
    fn NtSuspendProcess(process: HANDLE) -> i32;
    fn NtResumeProcess(process: HANDLE) -> i32;
}

/// RAII wrapper so every opened handle is closed.
struct Handle(HANDLE);
impl Drop for Handle {
    fn drop(&mut self) {
        if !self.0.is_null() && self.0 != INVALID_HANDLE_VALUE {
            unsafe { CloseHandle(self.0) };
        }
    }
}

fn open_process(pid: u32, access: PROCESS_ACCESS_RIGHTS) -> Result<Handle, String> {
    let h = unsafe { OpenProcess(access, 0, pid) };
    if h.is_null() {
        Err(format!(
            "OpenProcess({pid}) failed: {} — run Binnacle as administrator for protected processes",
            std::io::Error::last_os_error()
        ))
    } else {
        Ok(Handle(h))
    }
}

pub fn is_elevated() -> bool {
    unsafe {
        let mut token: HANDLE = std::ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return false;
        }
        let token = Handle(token);
        let mut elev = TOKEN_ELEVATION { TokenIsElevated: 0 };
        let mut ret = 0u32;
        let ok = GetTokenInformation(
            token.0,
            TokenElevation,
            &mut elev as *mut _ as *mut core::ffi::c_void,
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut ret,
        );
        ok != 0 && elev.TokenIsElevated != 0
    }
}

pub fn mem_extras() -> MemExtras {
    unsafe {
        let mut pi: PERFORMANCE_INFORMATION = std::mem::zeroed();
        pi.cb = std::mem::size_of::<PERFORMANCE_INFORMATION>() as u32;
        if K32GetPerformanceInfo(&mut pi, pi.cb) == 0 {
            return MemExtras::default();
        }
        let p = pi.PageSize as u64;
        MemExtras {
            cached: Some(pi.SystemCache as u64 * p),
            commit_total: Some(pi.CommitTotal as u64 * p),
            commit_limit: Some(pi.CommitLimit as u64 * p),
            kernel_paged: Some(pi.KernelPaged as u64 * p),
            kernel_nonpaged: Some(pi.KernelNonpaged as u64 * p),
            handle_count: Some(pi.HandleCount as u64),
            thread_count: Some(pi.ThreadCount as u64),
            ..Default::default()
        }
    }
}

pub fn pressure() -> Option<Pressure> {
    None
}

pub fn thread_counts(_pids: &[u32]) -> HashMap<u32, u32> {
    let mut out = HashMap::new();
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE {
            return out;
        }
        let snap = Handle(snap);
        let mut e: PROCESSENTRY32W = std::mem::zeroed();
        e.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        if Process32FirstW(snap.0, &mut e) != 0 {
            loop {
                out.insert(e.th32ProcessID, e.cntThreads);
                if Process32NextW(snap.0, &mut e) == 0 {
                    break;
                }
            }
        }
    }
    out
}

fn ft_ms(ft: &FILETIME) -> u64 {
    (((ft.dwHighDateTime as u64) << 32) | ft.dwLowDateTime as u64) / 10_000
}

pub fn threads(pid: u32) -> Result<Vec<ThreadInfo>, String> {
    let mut v = Vec::new();
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0);
        if snap == INVALID_HANDLE_VALUE {
            return Err(format!(
                "CreateToolhelp32Snapshot: {}",
                std::io::Error::last_os_error()
            ));
        }
        let snap = Handle(snap);
        let mut e: THREADENTRY32 = std::mem::zeroed();
        e.dwSize = std::mem::size_of::<THREADENTRY32>() as u32;
        if Thread32First(snap.0, &mut e) != 0 {
            loop {
                if e.th32OwnerProcessID == pid {
                    let mut cpu = None;
                    let th = OpenThread(THREAD_QUERY_LIMITED_INFORMATION, 0, e.th32ThreadID);
                    if !th.is_null() {
                        let th = Handle(th);
                        let z = FILETIME {
                            dwLowDateTime: 0,
                            dwHighDateTime: 0,
                        };
                        let (mut c, mut x, mut k, mut u) = (z, z, z, z);
                        if GetThreadTimes(th.0, &mut c, &mut x, &mut k, &mut u) != 0 {
                            cpu = Some(ft_ms(&k) + ft_ms(&u));
                        }
                    }
                    v.push(ThreadInfo {
                        tid: e.th32ThreadID as u64,
                        name: None,
                        state: None,
                        priority: Some(e.tpBasePri),
                        cpu_time_ms: cpu,
                        last_cpu: None,
                    });
                }
                if Thread32Next(snap.0, &mut e) == 0 {
                    break;
                }
            }
        }
    }
    v.sort_by_key(|t| std::cmp::Reverse(t.cpu_time_ms));
    Ok(v)
}

fn class_for(level: &PriorityLevel) -> PROCESS_CREATION_FLAGS {
    match level {
        PriorityLevel::Idle => IDLE_PRIORITY_CLASS,
        PriorityLevel::BelowNormal => BELOW_NORMAL_PRIORITY_CLASS,
        PriorityLevel::Normal => NORMAL_PRIORITY_CLASS,
        PriorityLevel::AboveNormal => ABOVE_NORMAL_PRIORITY_CLASS,
        PriorityLevel::High => HIGH_PRIORITY_CLASS,
    }
}

pub fn set_priority(pid: u32, level: &PriorityLevel) -> Result<(), String> {
    let h = open_process(pid, PROCESS_SET_INFORMATION)?;
    if unsafe { SetPriorityClass(h.0, class_for(level)) } == 0 {
        return Err(format!(
            "SetPriorityClass: {}",
            std::io::Error::last_os_error()
        ));
    }
    Ok(())
}

pub fn get_priority(pid: u32) -> Option<String> {
    let h = open_process(pid, PROCESS_QUERY_LIMITED_INFORMATION).ok()?;
    let c = unsafe { GetPriorityClass(h.0) };
    Some(
        match c {
            x if x == IDLE_PRIORITY_CLASS => "idle",
            x if x == BELOW_NORMAL_PRIORITY_CLASS => "below_normal",
            x if x == NORMAL_PRIORITY_CLASS => "normal",
            x if x == ABOVE_NORMAL_PRIORITY_CLASS => "above_normal",
            x if x == HIGH_PRIORITY_CLASS => "high",
            x if x == REALTIME_PRIORITY_CLASS => "realtime",
            _ => return None,
        }
        .to_string(),
    )
}

pub fn set_affinity(pid: u32, cores: &[usize]) -> Result<(), String> {
    if cores.is_empty() {
        return Err("at least one core is required".into());
    }
    let mut mask: usize = 0;
    for &c in cores {
        if c >= usize::BITS as usize {
            return Err("cores beyond the first processor group (64) are not supported yet".into());
        }
        mask |= 1usize << c;
    }
    let h = open_process(
        pid,
        PROCESS_SET_INFORMATION | PROCESS_QUERY_LIMITED_INFORMATION,
    )?;
    if unsafe { SetProcessAffinityMask(h.0, mask) } == 0 {
        return Err(format!(
            "SetProcessAffinityMask: {}",
            std::io::Error::last_os_error()
        ));
    }
    Ok(())
}

pub fn get_affinity(pid: u32) -> Option<Vec<usize>> {
    let h = open_process(pid, PROCESS_QUERY_LIMITED_INFORMATION).ok()?;
    let (mut pm, mut sm) = (0usize, 0usize);
    if unsafe { GetProcessAffinityMask(h.0, &mut pm, &mut sm) } == 0 {
        return None;
    }
    Some(
        (0..usize::BITS as usize)
            .filter(|b| pm & (1 << b) != 0)
            .collect(),
    )
}

pub fn suspend(pid: u32) -> Result<(), String> {
    let h = open_process(pid, PROCESS_SUSPEND_RESUME)?;
    let st = unsafe { NtSuspendProcess(h.0) };
    if st < 0 {
        Err(format!("NtSuspendProcess NTSTATUS 0x{:08X}", st as u32))
    } else {
        Ok(())
    }
}

pub fn resume(pid: u32) -> Result<(), String> {
    let h = open_process(pid, PROCESS_SUSPEND_RESUME)?;
    let st = unsafe { NtResumeProcess(h.0) };
    if st < 0 {
        Err(format!("NtResumeProcess NTSTATUS 0x{:08X}", st as u32))
    } else {
        Ok(())
    }
}

pub fn terminate(pid: u32) -> Result<(), String> {
    // Windows has no SIGTERM; ask taskkill without /F so the app may close gracefully.
    let p = pid.to_string();
    run_status("taskkill", &["/PID", &p])
}

pub fn trim_working_set(pid: u32) -> Result<(), String> {
    let h = open_process(pid, PROCESS_SET_QUOTA | PROCESS_QUERY_LIMITED_INFORMATION)?;
    if unsafe { K32EmptyWorkingSet(h.0) } == 0 {
        return Err(format!(
            "EmptyWorkingSet: {}",
            std::io::Error::last_os_error()
        ));
    }
    Ok(())
}

/// `netstat -ano` is locale-independent in its columns.
pub fn connections() -> Result<Vec<Connection>, String> {
    let out = run_capture("netstat", &["-ano"], Duration::from_secs(6)).ok_or("netstat failed")?;
    let mut v = Vec::new();
    for line in out.lines() {
        let f: Vec<&str> = line.split_whitespace().collect();
        match f.first() {
            Some(&"TCP") if f.len() >= 5 => v.push(Connection {
                proto: "TCP".into(),
                local: f[1].into(),
                remote: f[2].into(),
                state: f[3].into(),
                pid: f[4].parse().ok(),
                process: None,
            }),
            Some(&"UDP") if f.len() >= 4 => v.push(Connection {
                proto: "UDP".into(),
                local: f[1].into(),
                remote: f[2].into(),
                state: String::new(),
                pid: f[f.len() - 1].parse().ok(),
                process: None,
            }),
            _ => {}
        }
    }
    Ok(v)
}

fn is_guid(s: &str) -> bool {
    s.len() == 36
        && s.chars().enumerate().all(|(i, c)| match i {
            8 | 13 | 18 | 23 => c == '-',
            _ => c.is_ascii_hexdigit(),
        })
}

/// `powercfg /list` — parsed by GUID + "(name)" so localised output works.
pub fn power_info() -> PowerInfo {
    let Some(out) = run_capture("powercfg", &["/list"], Duration::from_secs(4)) else {
        return PowerInfo {
            supported: false,
            backend: "powercfg".into(),
            plans: vec![],
            note: Some("powercfg unavailable".into()),
        };
    };
    let mut plans = Vec::new();
    for line in out.lines() {
        let guid = line.split_whitespace().find(|t| is_guid(t));
        if let Some(g) = guid {
            let name = line
                .split_once('(')
                .and_then(|(_, r)| r.rsplit_once(')'))
                .map(|(n, _)| n.trim().to_string())
                .unwrap_or_else(|| g.to_string());
            plans.push(PowerPlan {
                id: g.to_string(),
                name,
                active: line.trim_end().ends_with('*'),
            });
        }
    }
    PowerInfo {
        supported: true,
        backend: "powercfg".into(),
        plans,
        note: None,
    }
}

pub fn set_power_plan(id: &str) -> Result<(), String> {
    if !is_guid(id) {
        return Err("invalid power scheme GUID".into());
    }
    run_status("powercfg", &["/setactive", id])
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Relaunch Binnacle through UAC ("runas"). Returns Ok(true) when the
/// elevated instance was started and this one should exit.
pub fn relaunch_elevated() -> Result<bool, String> {
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    if is_elevated() {
        return Ok(false);
    }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let verb = wide("runas");
    let file = wide(&exe.to_string_lossy());
    let r = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            file.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    if (r as isize) > 32 {
        Ok(true)
    } else {
        Err("UAC elevation was cancelled or failed".into())
    }
}

pub fn elevated_signal(_pid: u32, _action: &str) -> Result<(), String> {
    Err(
        "ELEVATION_REQUIRED: restart Binnacle as administrator (UAC) to control this process."
            .into(),
    )
}

pub fn elevated_priority(_pid: u32, _level: &PriorityLevel) -> Result<(), String> {
    Err(
        "ELEVATION_REQUIRED: restart Binnacle as administrator (UAC) to change this priority."
            .into(),
    )
}

pub fn elevated_power_plan(id: &str) -> Result<(), String> {
    set_power_plan(id)
}
