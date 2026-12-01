//! Minimal backend for other Unix-like systems (e.g. FreeBSD).
use super::*;
use crate::model::*;
use std::collections::HashMap;

const NS: &str = "Unsupported on this platform";
pub fn is_elevated() -> bool {
    unix_is_elevated()
}
pub fn mem_extras() -> MemExtras {
    MemExtras::default()
}
pub fn pressure() -> Option<Pressure> {
    None
}
pub fn thread_counts(_p: &[u32]) -> HashMap<u32, u32> {
    HashMap::new()
}
pub fn threads(_p: u32) -> Result<Vec<ThreadInfo>, String> {
    Err(NS.into())
}
pub fn set_priority(pid: u32, l: &PriorityLevel) -> Result<(), String> {
    unix_set_nice(pid, nice_for(l))
}
pub fn get_priority(pid: u32) -> Option<String> {
    unix_get_nice(pid).map(|n| level_for_nice(n).to_string())
}
pub fn set_affinity(_p: u32, _c: &[usize]) -> Result<(), String> {
    Err(NS.into())
}
pub fn get_affinity(_p: u32) -> Option<Vec<usize>> {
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
pub fn trim_working_set(_p: u32) -> Result<(), String> {
    Err(NS.into())
}
pub fn connections() -> Result<Vec<Connection>, String> {
    Err(NS.into())
}
pub fn power_info() -> PowerInfo {
    PowerInfo {
        backend: "none".into(),
        ..Default::default()
    }
}
pub fn set_power_plan(_i: &str) -> Result<(), String> {
    Err(NS.into())
}
pub fn relaunch_elevated() -> Result<bool, String> {
    Err(NS.into())
}
pub fn elevated_signal(_p: u32, _a: &str) -> Result<(), String> {
    Err(NS.into())
}
pub fn elevated_priority(_p: u32, _l: &PriorityLevel) -> Result<(), String> {
    Err(NS.into())
}
pub fn elevated_power_plan(_i: &str) -> Result<(), String> {
    Err(NS.into())
}
