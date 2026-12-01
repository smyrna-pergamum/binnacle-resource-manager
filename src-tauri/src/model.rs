//! Serializable data model shared by the collector, analytics and the UI.
//! Every optional field is `Option<_>`: the UI renders `None` as "N/A" —
//! Binnacle never fabricates a value the OS did not report.

use serde::{Deserialize, Serialize};

#[derive(Serialize, Clone, Debug, Default)]
pub struct HostInfo {
    pub platform: String, // "windows" | "linux" | "macos"
    pub os_name: String,
    pub os_version: Option<String>,
    pub kernel: Option<String>,
    pub hostname: Option<String>,
    pub arch: String,
    pub cpu_brand: String,
    pub cpu_vendor: String,
    pub physical_cores: Option<usize>,
    pub logical_cores: usize,
    pub total_memory: u64,
    pub boot_time: u64,
    pub elevated: bool,
    pub app_version: String,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct CpuSnap {
    pub total: f32,
    pub per_core: Vec<f32>,
    pub freq_mhz: Vec<u64>,
    pub load_avg: Option<[f64; 3]>,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct MemExtras {
    pub cached: Option<u64>,
    pub buffers: Option<u64>,
    pub dirty: Option<u64>,
    pub shared: Option<u64>,
    pub slab: Option<u64>,
    pub page_tables: Option<u64>,
    pub commit_total: Option<u64>,
    pub commit_limit: Option<u64>,
    pub kernel_paged: Option<u64>,
    pub kernel_nonpaged: Option<u64>,
    pub wired: Option<u64>,
    pub compressed: Option<u64>,
    pub active: Option<u64>,
    pub inactive: Option<u64>,
    pub huge_pages_total: Option<u64>,
    pub handle_count: Option<u64>,
    pub thread_count: Option<u64>,
    /// macOS kern.memorystatus_level (percent of memory considered free)
    pub pressure_level: Option<u32>,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct MemSnap {
    pub total: u64,
    pub used: u64,
    pub available: u64,
    pub free: u64,
    pub swap_total: u64,
    pub swap_used: u64,
    pub extras: MemExtras,
}

/// Linux Pressure Stall Information (avg10 percentages).
#[derive(Serialize, Clone, Debug, Default)]
pub struct Pressure {
    pub cpu_some: Option<f32>,
    pub mem_some: Option<f32>,
    pub mem_full: Option<f32>,
    pub io_some: Option<f32>,
    pub io_full: Option<f32>,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct DiskSnap {
    pub name: String,
    pub mount: String,
    pub fs: String,
    pub kind: String,
    pub total: u64,
    pub available: u64,
    pub removable: bool,
    pub read_only: bool,
    pub read_bps: f64,
    pub write_bps: f64,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct NetIf {
    pub name: String,
    pub mac: String,
    pub ips: Vec<String>,
    pub mtu: u64,
    pub rx_bps: f64,
    pub tx_bps: f64,
    pub total_rx: u64,
    pub total_tx: u64,
    pub errors_rx: u64,
    pub errors_tx: u64,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct GpuProc {
    pub pid: u32,
    pub vram: Option<u64>,
    pub kind: String, // compute | graphics
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct GpuSnap {
    pub index: u32,
    pub vendor: String,
    pub name: String,
    pub util: Option<f32>,
    pub mem_util: Option<f32>,
    pub vram_used: Option<u64>,
    pub vram_total: Option<u64>,
    pub temp: Option<f32>,
    pub power_w: Option<f32>,
    pub power_limit_w: Option<f32>,
    pub clock_core_mhz: Option<u32>,
    pub clock_mem_mhz: Option<u32>,
    pub fan_pct: Option<u32>,
    pub pstate: Option<String>,
    pub encoder: Option<u32>,
    pub decoder: Option<u32>,
    pub processes: Vec<GpuProc>,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct Sensor {
    pub label: String,
    pub temp: Option<f32>,
    pub max: Option<f32>,
    pub critical: Option<f32>,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct BatterySnap {
    pub percent: f32,
    pub state: String,
    pub power_w: Option<f32>,
    pub health_pct: Option<f32>,
    pub cycle_count: Option<u32>,
    pub time_to_empty_s: Option<u64>,
    pub time_to_full_s: Option<u64>,
    pub vendor: Option<String>,
    pub model: Option<String>,
    pub technology: String,
    pub temp_c: Option<f32>,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct ProcSnap {
    pub pid: u32,
    pub ppid: Option<u32>,
    pub name: String,
    pub exe: Option<String>,
    pub user: Option<String>,
    pub status: String,
    /// normalised 0..100 over all logical cores
    pub cpu: f32,
    pub mem: u64,
    pub virt: u64,
    pub read_bps: f64,
    pub write_bps: f64,
    pub threads: Option<u32>,
    pub start_time: u64,
    pub run_time: u64,
    pub gpu_mem: Option<u64>,
    pub ai_runtime: Option<String>,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct Snapshot {
    pub ts: u64,
    pub seq: u64,
    pub uptime: u64,
    pub cpu: CpuSnap,
    pub memory: MemSnap,
    pub pressure: Option<Pressure>,
    pub disks: Vec<DiskSnap>,
    pub disk_read_bps: f64,
    pub disk_write_bps: f64,
    pub networks: Vec<NetIf>,
    pub net_rx_bps: f64,
    pub net_tx_bps: f64,
    pub gpus: Vec<GpuSnap>,
    pub gpu_status: String,
    pub sensors: Vec<Sensor>,
    pub battery: Option<BatterySnap>,
    pub processes: Vec<ProcSnap>,
    pub process_count: usize,
    pub thread_count: Option<u64>,
    pub health: u8,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct HistPoint {
    pub ts: u64,
    pub cpu: f32,
    pub mem: f32,
    pub swap: f32,
    pub disk_r: f64,
    pub disk_w: f64,
    pub net_rx: f64,
    pub net_tx: f64,
    pub gpu: Option<f32>,
    pub vram: Option<f32>,
    pub temp: Option<f32>,
}

#[derive(Serialize, Clone, Debug)]
pub struct ThreadInfo {
    pub tid: u64,
    pub name: Option<String>,
    pub state: Option<String>,
    pub priority: Option<i32>,
    pub cpu_time_ms: Option<u64>,
    pub last_cpu: Option<u32>,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct ProcessDetail {
    pub pid: u32,
    pub name: String,
    pub exe: Option<String>,
    pub cmd: Vec<String>,
    pub cwd: Option<String>,
    pub user: Option<String>,
    pub ppid: Option<u32>,
    pub status: String,
    pub start_time: u64,
    pub run_time: u64,
    pub cpu_time_ms: u64,
    pub mem: u64,
    pub virt: u64,
    pub total_read: u64,
    pub total_written: u64,
    pub open_files: Option<usize>,
    pub priority: Option<String>,
    pub affinity: Option<Vec<usize>>,
    pub threads: Option<u32>,
}

#[derive(Serialize, Clone, Debug)]
pub struct Connection {
    pub proto: String,
    pub local: String,
    pub remote: String,
    pub state: String,
    pub pid: Option<u32>,
    pub process: Option<String>,
}

#[derive(Serialize, Clone, Debug)]
pub struct PowerPlan {
    pub id: String,
    pub name: String,
    pub active: bool,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct PowerInfo {
    pub supported: bool,
    pub backend: String,
    pub plans: Vec<PowerPlan>,
    pub note: Option<String>,
}

/// Generic finding used by diagnostics, integrity and bottleneck hunter.
#[derive(Serialize, Clone, Debug)]
pub struct Finding {
    pub id: String,
    pub severity: String, // info | warning | critical
    pub category: String,
    pub title: String,
    pub detail: String,
    pub suggestion: Option<String>,
    pub pid: Option<u32>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum PriorityLevel {
    Idle,
    BelowNormal,
    Normal,
    AboveNormal,
    High,
}

#[derive(Serialize, Clone, Debug)]
pub struct Event {
    pub ts: u64,
    pub level: String,
    pub source: String,
    pub message: String,
}

pub fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}
