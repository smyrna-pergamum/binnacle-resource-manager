//! Shared application state, persisted configuration and the event log.

use crate::ai::{default_endpoints, AiEndpoint, AiStatus};
use crate::automation::{default_rules, Rule};
use crate::model::*;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, RwLock};

pub const HISTORY_CAP: usize = 3600; // 1 h at 1 s
pub const PROC_HIST_CAP: usize = 180; // 15 min at 5 s
pub const EVENT_CAP: usize = 2000;

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Config {
    pub interval_ms: u64,
    pub ai_endpoints: Vec<AiEndpoint>,
    pub ai_poll_secs: u64,
    pub automation_enabled: bool,
    pub rules: Vec<Rule>,
    pub leak_slope_mb_min: f64,
    pub leak_min_r2: f64,
    pub protected: Vec<String>,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            interval_ms: 1000,
            ai_endpoints: default_endpoints(),
            ai_poll_secs: 5,
            automation_enabled: false,
            rules: default_rules(),
            leak_slope_mb_min: 4.0,
            leak_min_r2: 0.8,
            protected: [
                "system",
                "idle",
                "registry",
                "smss.exe",
                "csrss.exe",
                "wininit.exe",
                "winlogon.exe",
                "lsass.exe",
                "services.exe",
                "svchost.exe",
                "dwm.exe",
                "explorer.exe",
                "fontdrvhost.exe",
                "memcompression",
                "systemd",
                "init",
                "kthreadd",
                "systemd-journald",
                "dbus-daemon",
                "xorg",
                "gnome-shell",
                "kwin_wayland",
                "kwin_x11",
                "launchd",
                "kernel_task",
                "windowserver",
                "loginwindow",
                "binnacle",
                "binnacle.exe",
            ]
            .iter()
            .map(|s| s.to_string())
            .collect(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct ProcSample {
    pub t: f64, // seconds since epoch
    pub mem: u64,
    pub cpu: f32,
    pub io: f64,
}

#[derive(Clone, Debug)]
pub struct ProcHist {
    pub pid: u32,
    pub name: String,
    pub samples: VecDeque<ProcSample>,
    pub threads: Option<u32>,
    pub gpu_mem: Option<u64>,
    pub ai: Option<String>,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct StressResult {
    pub kind: String,
    pub threads: usize,
    pub seconds: f64,
    pub score: f64,
    pub unit: String,
    pub avg_cpu: Option<f32>,
    pub peak_temp: Option<f32>,
    pub note: String,
}

#[derive(Default)]
pub struct StressState {
    pub stop: Option<Arc<std::sync::atomic::AtomicBool>>,
    pub running: bool,
    pub kind: String,
    pub started_ms: u64,
    pub duration_s: u64,
    pub last: Option<StressResult>,
}

pub struct Shared {
    pub host: RwLock<HostInfo>,
    pub latest: RwLock<Option<Arc<Snapshot>>>,
    pub history: Mutex<VecDeque<HistPoint>>,
    pub proc_hist: Mutex<HashMap<(u32, u64), ProcHist>>,
    pub disk_space: Mutex<HashMap<String, VecDeque<(f64, u64)>>>,
    pub events: Mutex<VecDeque<Event>>,
    pub config: RwLock<Config>,
    pub config_path: RwLock<Option<PathBuf>>,
    pub ai_cache: Mutex<Vec<AiStatus>>,
    pub stress: Mutex<StressState>,
}

impl Shared {
    pub fn new() -> Self {
        Shared {
            host: RwLock::new(HostInfo::default()),
            latest: RwLock::new(None),
            history: Mutex::new(VecDeque::with_capacity(HISTORY_CAP)),
            proc_hist: Mutex::new(HashMap::new()),
            disk_space: Mutex::new(HashMap::new()),
            events: Mutex::new(VecDeque::with_capacity(EVENT_CAP)),
            config: RwLock::new(Config::default()),
            config_path: RwLock::new(None),
            ai_cache: Mutex::new(Vec::new()),
            stress: Mutex::new(StressState::default()),
        }
    }

    pub fn latest(&self) -> Option<Arc<Snapshot>> {
        self.latest.read().ok().and_then(|g| g.clone())
    }

    pub fn cfg(&self) -> Config {
        self.config.read().map(|c| c.clone()).unwrap_or_default()
    }

    pub fn event(&self, level: &str, source: &str, message: impl Into<String>) {
        if let Ok(mut ev) = self.events.lock() {
            if ev.len() >= EVENT_CAP {
                ev.pop_front();
            }
            ev.push_back(Event {
                ts: now_ms(),
                level: level.into(),
                source: source.into(),
                message: message.into(),
            });
        }
    }

    pub fn load_config(&self, path: PathBuf) {
        if let Ok(text) = std::fs::read_to_string(&path) {
            match serde_json::from_str::<Config>(&text) {
                Ok(c) => {
                    if let Ok(mut g) = self.config.write() {
                        *g = c;
                    }
                }
                Err(e) => self.event("warning", "config", format!("config ignored: {e}")),
            }
        }
        if let Ok(mut p) = self.config_path.write() {
            *p = Some(path);
        }
    }

    pub fn save_config(&self) -> Result<(), String> {
        let path = self
            .config_path
            .read()
            .ok()
            .and_then(|p| p.clone())
            .ok_or("no config path")?;
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        let json = serde_json::to_string_pretty(&self.cfg()).map_err(|e| e.to_string())?;
        std::fs::write(&path, json).map_err(|e| e.to_string())
    }

    pub fn is_protected(&self, name: &str) -> bool {
        let n = name.to_ascii_lowercase();
        self.cfg()
            .protected
            .iter()
            .any(|p| p.eq_ignore_ascii_case(&n))
    }
}
