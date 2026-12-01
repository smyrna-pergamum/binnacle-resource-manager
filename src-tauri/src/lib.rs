//! Binnacle — System & AI Resource Control Center.
//! Tauri command surface (the "System API" the UI talks to over IPC).

mod ai;
mod analytics;
mod automation;
mod gpu;
mod integrity;
mod model;
mod optimizer;
mod platform;
mod sampler;
mod state;
mod stress;

use model::*;
use serde::Serialize;
use state::Shared;
use std::sync::Arc;
use std::time::Duration;
use tauri::{Emitter, Manager, State};

type S<'a> = State<'a, Arc<Shared>>;

// ---------------------------------------------------------------- telemetry

#[tauri::command]
fn get_host(s: S) -> HostInfo {
    let mut h = s.host.read().map(|h| h.clone()).unwrap_or_default();
    h.elevated = platform::is_elevated();
    h
}

#[tauri::command]
fn get_snapshot(s: S) -> Option<Snapshot> {
    s.latest().map(|a| (*a).clone())
}

#[tauri::command]
fn get_history(s: S, seconds: Option<u64>) -> Vec<HistPoint> {
    let secs = seconds.unwrap_or(300) as usize;
    s.history
        .lock()
        .map(|h| {
            let skip = h.len().saturating_sub(secs);
            h.iter().skip(skip).cloned().collect()
        })
        .unwrap_or_default()
}

#[tauri::command]
fn get_events(s: S, limit: Option<usize>) -> Vec<Event> {
    let n = limit.unwrap_or(500);
    s.events
        .lock()
        .map(|e| e.iter().rev().take(n).cloned().collect())
        .unwrap_or_default()
}

// ---------------------------------------------------------------- processes

fn guard(s: &Shared, pid: u32, destructive: bool) -> Result<String, String> {
    if pid == 0
        || pid == std::process::id()
        || (cfg!(windows) && pid == 4)
        || (cfg!(unix) && pid == 1)
    {
        return Err("Refusing to act on a kernel/init process or on Binnacle itself".into());
    }
    let name = s
        .latest()
        .and_then(|snap| {
            snap.processes
                .iter()
                .find(|p| p.pid == pid)
                .map(|p| p.name.clone())
        })
        .unwrap_or_else(|| format!("PID {pid}"));
    if destructive && s.is_protected(&name) {
        return Err(format!(
            "{name} is on the protected list (Settings → Protected processes)"
        ));
    }
    Ok(name)
}

#[tauri::command]
fn get_process_detail(pid: u32) -> Result<ProcessDetail, String> {
    use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System, Users};
    let mut sys = System::new();
    let p_id = Pid::from_u32(pid);
    sys.refresh_processes_specifics(
        ProcessesToUpdate::Some(&[p_id]),
        false,
        ProcessRefreshKind::everything(),
    );
    let p = sys.process(p_id).ok_or("process not found")?;
    let users = Users::new_with_refreshed_list();
    let du = p.disk_usage();
    Ok(ProcessDetail {
        pid,
        name: p.name().to_string_lossy().into(),
        exe: p.exe().map(|e| e.to_string_lossy().into()),
        cmd: p.cmd().iter().map(|c| c.to_string_lossy().into()).collect(),
        cwd: p.cwd().map(|c| c.to_string_lossy().into()),
        user: p
            .user_id()
            .and_then(|u| users.get_user_by_id(u))
            .map(|u| u.name().into()),
        ppid: p.parent().map(|x| x.as_u32()),
        status: format!("{:?}", p.status()),
        start_time: p.start_time(),
        run_time: p.run_time(),
        cpu_time_ms: p.accumulated_cpu_time(),
        mem: p.memory(),
        virt: p.virtual_memory(),
        total_read: du.total_read_bytes,
        total_written: du.total_written_bytes,
        open_files: p.open_files(),
        priority: platform::get_priority(pid),
        affinity: platform::get_affinity(pid),
        threads: platform::thread_counts(&[pid]).get(&pid).copied(),
    })
}

#[tauri::command]
fn get_threads(pid: u32) -> Result<Vec<ThreadInfo>, String> {
    platform::threads(pid)
}

/// action: terminate | kill | suspend | resume. `elevated` retries through
/// pkexec (Linux) / administrator prompt (macOS); Windows needs a UAC relaunch.
#[tauri::command]
fn process_action(
    s: S,
    pid: u32,
    action: String,
    elevated: Option<bool>,
) -> Result<String, String> {
    let name = guard(&s, pid, action != "resume")?;
    let r = if elevated.unwrap_or(false) {
        platform::elevated_signal(pid, &action)
    } else {
        match action.as_str() {
            "terminate" => platform::terminate(pid),
            "kill" => {
                let mut sys = sysinfo::System::new();
                let p = sysinfo::Pid::from_u32(pid);
                sys.refresh_processes(sysinfo::ProcessesToUpdate::Some(&[p]), false);
                match sys.process(p) {
                    Some(proc_) if proc_.kill() => Ok(()),
                    Some(_) => Err("Access denied — the OS refused to kill this process".into()),
                    None => Err("process not found".into()),
                }
            }
            "suspend" => platform::suspend(pid),
            "resume" => platform::resume(pid),
            _ => Err("unknown action".into()),
        }
    };
    match &r {
        Ok(()) => s.event(
            "warning",
            "process",
            format!("{action} → {name} (PID {pid})"),
        ),
        Err(e) => s.event(
            "error",
            "process",
            format!("{action} {name} (PID {pid}) failed: {e}"),
        ),
    }
    r.map(|_| format!("{action} sent to {name}"))
}

#[tauri::command]
fn set_priority(
    s: S,
    pid: u32,
    level: PriorityLevel,
    elevated: Option<bool>,
) -> Result<(), String> {
    let name = guard(&s, pid, false)?;
    let r = if elevated.unwrap_or(false) {
        platform::elevated_priority(pid, &level)
    } else {
        platform::set_priority(pid, &level)
    };
    if r.is_ok() {
        s.event(
            "info",
            "allocation",
            format!("priority {level:?} → {name} (PID {pid})"),
        );
    }
    r
}

#[tauri::command]
fn set_affinity(s: S, pid: u32, cores: Vec<usize>) -> Result<(), String> {
    let name = guard(&s, pid, false)?;
    let r = platform::set_affinity(pid, &cores);
    if r.is_ok() {
        s.event(
            "info",
            "allocation",
            format!("affinity {cores:?} → {name} (PID {pid})"),
        );
    }
    r
}

#[tauri::command]
async fn get_connections(s: S<'_>) -> Result<Vec<Connection>, String> {
    let mut v = tauri::async_runtime::spawn_blocking(platform::connections)
        .await
        .map_err(|e| e.to_string())??;
    if let Some(snap) = s.latest() {
        for c in v.iter_mut() {
            if c.process.is_none() {
                c.process = c.pid.and_then(|pid| {
                    snap.processes
                        .iter()
                        .find(|p| p.pid == pid)
                        .map(|p| p.name.clone())
                });
            }
        }
    }
    Ok(v)
}

// ---------------------------------------------------------------- power / elevation

#[tauri::command]
async fn get_power() -> PowerInfo {
    tauri::async_runtime::spawn_blocking(platform::power_info)
        .await
        .unwrap_or_default()
}

#[tauri::command]
fn set_power_plan(s: S, id: String, elevated: Option<bool>) -> Result<(), String> {
    let r = if elevated.unwrap_or(false) {
        platform::elevated_power_plan(&id)
    } else {
        platform::set_power_plan(&id)
    };
    if r.is_ok() {
        s.event("info", "power", format!("power profile → {id}"));
    }
    r
}

#[tauri::command]
fn relaunch_elevated(app: tauri::AppHandle) -> Result<bool, String> {
    let exit = platform::relaunch_elevated()?;
    if exit {
        app.exit(0);
    }
    Ok(exit)
}

// ---------------------------------------------------------------- AI

#[tauri::command]
fn ai_status(s: S) -> Vec<ai::AiStatus> {
    s.ai_cache.lock().map(|c| c.clone()).unwrap_or_default()
}

async fn refresh_ai(shared: &Arc<Shared>) -> Vec<ai::AiStatus> {
    let eps: Vec<ai::AiEndpoint> = shared
        .cfg()
        .ai_endpoints
        .into_iter()
        .filter(|e| e.enabled)
        .collect();
    let handles: Vec<_> = eps
        .into_iter()
        .map(|e| tauri::async_runtime::spawn(async move { ai::probe(&e).await }))
        .collect();
    let mut res: Vec<ai::AiStatus> = Vec::with_capacity(handles.len());
    for h in handles {
        if let Ok(r) = h.await {
            res.push(r);
        }
    }
    if let Ok(mut c) = shared.ai_cache.lock() {
        for r in &res {
            let was_online = c.iter().find(|x| x.id == r.id).map(|x| x.online);
            if was_online.is_some() && was_online != Some(r.online) {
                shared.event(
                    if r.online { "info" } else { "warning" },
                    "ai",
                    format!(
                        "{} is {}",
                        r.name,
                        if r.online { "online" } else { "offline" }
                    ),
                );
            }
        }
        *c = res.clone();
    }
    res
}

#[tauri::command]
async fn ai_refresh(s: S<'_>) -> Result<Vec<ai::AiStatus>, String> {
    Ok(refresh_ai(&s).await)
}

#[tauri::command]
async fn ai_discover() -> Vec<ai::AiStatus> {
    let mut out = Vec::new();
    for ep in ai::discovery_candidates() {
        out.push(ai::probe(&ep).await);
    }
    out
}

#[tauri::command]
fn ai_save_endpoints(s: S, endpoints: Vec<ai::AiEndpoint>) -> Result<(), String> {
    for e in &endpoints {
        ai::validate_url(e)?;
    }
    if let Ok(mut c) = s.config.write() {
        c.ai_endpoints = endpoints;
    }
    s.save_config()
}

#[tauri::command]
fn ai_endpoints(s: S) -> Vec<ai::AiEndpoint> {
    s.cfg().ai_endpoints
}

#[tauri::command]
async fn ai_unload(s: S<'_>, endpoint_id: String, model: String) -> Result<(), String> {
    let ep = s
        .cfg()
        .ai_endpoints
        .into_iter()
        .find(|e| e.id == endpoint_id)
        .ok_or("unknown endpoint")?;
    ai::ollama_unload(&ep, &model).await?;
    s.event("info", "ai", format!("unloaded {model} from {}", ep.name));
    let _ = refresh_ai(&s).await;
    Ok(())
}

// ---------------------------------------------------------------- intelligence

#[derive(Serialize)]
struct Insights {
    bottlenecks: Vec<Finding>,
    leaks: Vec<analytics::LeakSuspect>,
    predictions: Vec<analytics::Prediction>,
}

#[tauri::command]
fn get_insights(s: S) -> Insights {
    Insights {
        bottlenecks: analytics::bottlenecks(&s),
        leaks: analytics::leaks(&s),
        predictions: analytics::predictions(&s),
    }
}

#[tauri::command]
fn get_dna(s: S, pid: u32) -> Option<analytics::ProcessDna> {
    analytics::dna(&s, pid)
}

#[tauri::command]
fn optimizer_scan(s: S) -> Vec<optimizer::Recommendation> {
    optimizer::scan(&s)
}

#[tauri::command]
async fn optimizer_apply(s: S<'_>, action: optimizer::OptAction) -> Result<String, String> {
    use optimizer::OptAction::*;
    let msg = match &action {
        SetPriority {
            pid,
            start_time,
            level,
        } => {
            let n = optimizer::verify_target(&s, *pid, *start_time)?;
            platform::set_priority(*pid, level)?;
            format!("{n}: priority → {level:?}")
        }
        TrimWorkingSet { pid, start_time } => {
            let n = optimizer::verify_target(&s, *pid, *start_time)?;
            platform::trim_working_set(*pid)?;
            format!("{n}: working set trimmed")
        }
        Terminate { pid, start_time } => {
            let n = optimizer::verify_target(&s, *pid, *start_time)?;
            platform::terminate(*pid)?;
            format!("{n}: terminate requested")
        }
        AiUnload { endpoint_id, model } => {
            let ep = s
                .cfg()
                .ai_endpoints
                .into_iter()
                .find(|e| &e.id == endpoint_id)
                .ok_or("unknown endpoint")?;
            ai::ollama_unload(&ep, model).await?;
            let _ = refresh_ai(&s).await;
            format!("{model} unloaded")
        }
        SetPowerPlan { id } => {
            platform::set_power_plan(id)?;
            format!("power profile → {id}")
        }
    };
    s.event("warning", "optimizer", msg.clone());
    Ok(msg)
}

#[derive(Serialize)]
struct AutomationCfg {
    enabled: bool,
    rules: Vec<automation::Rule>,
}

#[tauri::command]
fn automation_get(s: S) -> AutomationCfg {
    let c = s.cfg();
    AutomationCfg {
        enabled: c.automation_enabled,
        rules: c.rules,
    }
}

#[tauri::command]
fn automation_save(s: S, enabled: bool, rules: Vec<automation::Rule>) -> Result<(), String> {
    let destructive_live = rules
        .iter()
        .any(|r| r.enabled && !r.dry_run && r.action == "terminate" && r.process.trim().is_empty());
    if destructive_live {
        return Err("A live 'terminate' rule must target a specific process name".into());
    }
    if let Ok(mut c) = s.config.write() {
        c.automation_enabled = enabled;
        c.rules = rules;
    }
    s.event(
        "info",
        "automation",
        format!("engine {}", if enabled { "enabled" } else { "disabled" }),
    );
    s.save_config()
}

#[tauri::command]
async fn integrity_scan(s: S<'_>) -> Result<Vec<Finding>, String> {
    let sh = s.inner().clone();
    tauri::async_runtime::spawn_blocking(move || integrity::scan(&sh))
        .await
        .map_err(|e| e.to_string())
}

// ---------------------------------------------------------------- stress lab

#[derive(Serialize)]
struct StressStatus {
    running: bool,
    kind: String,
    started_ms: u64,
    duration_s: u64,
    last: Option<state::StressResult>,
}

#[tauri::command]
fn stress_start(
    s: S,
    kind: String,
    threads: usize,
    seconds: u64,
    mb: Option<u64>,
) -> Result<(), String> {
    if kind != "cpu" && kind != "memory" {
        return Err("kind must be cpu or memory".into());
    }
    stress::start(
        s.inner().clone(),
        kind,
        threads,
        seconds,
        mb.unwrap_or(1024),
    )
}

#[tauri::command]
fn stress_stop(s: S) {
    stress::stop(&s)
}

#[tauri::command]
fn stress_status(s: S) -> StressStatus {
    let st = s.stress.lock();
    match st {
        Ok(st) => StressStatus {
            running: st.running,
            kind: st.kind.clone(),
            started_ms: st.started_ms,
            duration_s: st.duration_s,
            last: st.last.clone(),
        },
        Err(_) => StressStatus {
            running: false,
            kind: String::new(),
            started_ms: 0,
            duration_s: 0,
            last: None,
        },
    }
}

// ---------------------------------------------------------------- settings / export

#[derive(Serialize)]
struct SettingsView {
    interval_ms: u64,
    ai_poll_secs: u64,
    leak_slope_mb_min: f64,
    leak_min_r2: f64,
    protected: Vec<String>,
    config_path: Option<String>,
}

#[tauri::command]
fn get_settings(s: S) -> SettingsView {
    let c = s.cfg();
    SettingsView {
        interval_ms: c.interval_ms,
        ai_poll_secs: c.ai_poll_secs,
        leak_slope_mb_min: c.leak_slope_mb_min,
        leak_min_r2: c.leak_min_r2,
        protected: c.protected,
        config_path: s
            .config_path
            .read()
            .ok()
            .and_then(|p| p.as_ref().map(|p| p.to_string_lossy().into())),
    }
}

#[tauri::command]
fn save_settings(
    s: S,
    interval_ms: u64,
    ai_poll_secs: u64,
    leak_slope_mb_min: f64,
    leak_min_r2: f64,
    protected: Vec<String>,
) -> Result<(), String> {
    if let Ok(mut c) = s.config.write() {
        c.interval_ms = interval_ms.clamp(500, 10_000);
        c.ai_poll_secs = ai_poll_secs.clamp(2, 300);
        c.leak_slope_mb_min = leak_slope_mb_min.clamp(0.5, 1000.0);
        c.leak_min_r2 = leak_min_r2.clamp(0.3, 0.99);
        c.protected = protected
            .into_iter()
            .map(|p| p.trim().to_lowercase())
            .filter(|p| !p.is_empty())
            .collect();
    }
    s.save_config()
}

#[tauri::command]
fn export_telemetry(app: tauri::AppHandle, s: S, format: String) -> Result<String, String> {
    let dir = app
        .path()
        .download_dir()
        .or_else(|_| app.path().document_dir())
        .map_err(|e| e.to_string())?;
    let ts = now_ms();
    let hist: Vec<HistPoint> = s
        .history
        .lock()
        .map(|h| h.iter().cloned().collect())
        .unwrap_or_default();
    let (path, body) = if format == "csv" {
        let mut out = String::from("timestamp_ms,cpu_pct,mem_pct,swap_pct,disk_read_Bps,disk_write_Bps,net_rx_Bps,net_tx_Bps,gpu_pct,vram_pct,temp_max_c\n");
        let o = |v: Option<f32>| v.map(|x| format!("{x:.2}")).unwrap_or_default();
        for p in &hist {
            out.push_str(&format!(
                "{},{:.2},{:.2},{:.2},{:.0},{:.0},{:.0},{:.0},{},{},{}\n",
                p.ts,
                p.cpu,
                p.mem,
                p.swap,
                p.disk_r,
                p.disk_w,
                p.net_rx,
                p.net_tx,
                o(p.gpu),
                o(p.vram),
                o(p.temp)
            ));
        }
        (dir.join(format!("binnacle-telemetry-{ts}.csv")), out)
    } else {
        let events: Vec<Event> = s
            .events
            .lock()
            .map(|e| e.iter().cloned().collect())
            .unwrap_or_default();
        let body = serde_json::json!({
            "host": *s.host.read().map_err(|_| "lock")?,
            "exported_at": ts,
            "history": hist,
            "events": events,
            "insights": get_insights(s.clone()),
        });
        (
            dir.join(format!("binnacle-report-{ts}.json")),
            serde_json::to_string_pretty(&body).map_err(|e| e.to_string())?,
        )
    };
    std::fs::write(&path, body).map_err(|e| e.to_string())?;
    s.event("info", "export", format!("exported {}", path.display()));
    Ok(path.to_string_lossy().into())
}

// ---------------------------------------------------------------- headless self-test

/// `binnacle --selftest` — runs the collector and every analysis headless and
/// prints a JSON report. Useful for CI, bug reports and new platform ports.
pub fn selftest() {
    let shared = Arc::new(Shared::new());
    sampler::spawn(None, shared.clone());
    std::thread::sleep(Duration::from_secs(7));
    let snap = shared.latest();
    let ai: Vec<ai::AiStatus> = tauri::async_runtime::block_on(async {
        let mut v = Vec::new();
        for ep in ai::default_endpoints() {
            v.push(ai::probe(&ep).await);
        }
        v
    });
    if let Ok(mut c) = shared.ai_cache.lock() {
        *c = ai.clone();
    }
    let conns = platform::connections();
    let report = serde_json::json!({
        "host": *shared.host.read().expect("host"),
        "samples": shared.history.lock().map(|h| h.len()).unwrap_or(0),
        "snapshot": snap.as_ref().map(|s| serde_json::json!({
            "cpu_total": s.cpu.total, "cores": s.cpu.per_core.len(), "freq_mhz": s.cpu.freq_mhz.first(),
            "load_avg": s.cpu.load_avg, "memory": s.memory, "pressure": s.pressure,
            "disks": s.disks, "networks": s.networks.len(), "gpus": s.gpus, "gpu_status": s.gpu_status,
            "sensors": s.sensors.len(), "battery": s.battery, "process_count": s.process_count,
            "thread_count": s.thread_count, "health": s.health,
            "top_cpu": s.processes.iter().max_by(|a, b| a.cpu.partial_cmp(&b.cpu).unwrap_or(std::cmp::Ordering::Equal)),
            "processes_with_threads": s.processes.iter().filter(|p| p.threads.is_some()).count(),
            "processes_with_exe": s.processes.iter().filter(|p| p.exe.is_some()).count(),
        })),
        "own_threads": platform::threads(std::process::id()).map(|t| t.len()),
        "own_priority": platform::get_priority(std::process::id()),
        "own_affinity": platform::get_affinity(std::process::id()).map(|a| a.len()),
        "connections": conns.as_ref().map(|c| c.len()).map_err(|e| e.clone()),
        "power": platform::power_info(),
        "elevated": platform::is_elevated(),
        "ai": ai,
        "bottlenecks": analytics::bottlenecks(&shared),
        "predictions": analytics::predictions(&shared),
        "optimizer": optimizer::scan(&shared),
        "integrity": integrity::scan(&shared),
        "events": shared.events.lock().map(|e| e.iter().cloned().collect::<Vec<_>>()).unwrap_or_default(),
    });
    println!(
        "{}",
        serde_json::to_string_pretty(&report).unwrap_or_default()
    );
}

// ---------------------------------------------------------------- bootstrap

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let shared = Arc::new(Shared::new());
    tauri::Builder::default()
        .manage(shared.clone())
        .setup(move |app| {
            if let Ok(dir) = app.path().app_config_dir() {
                shared.load_config(dir.join("binnacle.json"));
            }
            shared.event(
                "info",
                "core",
                format!(
                    "Binnacle {} started on {}",
                    env!("CARGO_PKG_VERSION"),
                    platform::PLATFORM
                ),
            );
            if platform::is_elevated() {
                shared.event("warning", "core", "running with administrator privileges");
            }
            sampler::spawn(Some(app.handle().clone()), shared.clone());
            let sh = shared.clone();
            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                loop {
                    let res = refresh_ai(&sh).await;
                    let _ = handle.emit("ai-status", &res);
                    tokio::time::sleep(Duration::from_secs(sh.cfg().ai_poll_secs.max(2))).await;
                }
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_host,
            get_snapshot,
            get_history,
            get_events,
            get_process_detail,
            get_threads,
            process_action,
            set_priority,
            set_affinity,
            get_connections,
            get_power,
            set_power_plan,
            relaunch_elevated,
            ai_status,
            ai_refresh,
            ai_discover,
            ai_save_endpoints,
            ai_endpoints,
            ai_unload,
            get_insights,
            get_dna,
            optimizer_scan,
            optimizer_apply,
            automation_get,
            automation_save,
            integrity_scan,
            stress_start,
            stress_stop,
            stress_status,
            get_settings,
            save_settings,
            export_telemetry
        ])
        .run(tauri::generate_context!())
        .expect("error while running Binnacle");
}

// ---------------------------------------------------------------- tests

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn regression_detects_linear_growth() {
        let pts: Vec<(f64, f64)> = (0..30)
            .map(|i| (i as f64, 100.0 + 5.0 * i as f64))
            .collect();
        let (slope, _, r2) = analytics::regression(&pts).unwrap();
        assert!((slope - 5.0).abs() < 1e-9 && r2 > 0.999);
    }

    #[test]
    fn leak_hunter_flags_growing_process() {
        let sh = Shared::new();
        let mut q = std::collections::VecDeque::new();
        for i in 0..40 {
            q.push_back(state::ProcSample {
                t: i as f64 * 5.0,
                mem: (500 + i * 3) as u64 * 1048576,
                cpu: 1.0,
                io: 0.0,
            });
        }
        sh.proc_hist.lock().unwrap().insert(
            (4242, 1),
            state::ProcHist {
                pid: 4242,
                name: "leaky".into(),
                samples: q,
                threads: None,
                gpu_mem: None,
                ai: None,
            },
        );
        let l = analytics::leaks(&sh);
        assert_eq!(l.len(), 1);
        assert!(
            (l[0].slope_mb_min - 36.0).abs() < 0.5,
            "slope {}",
            l[0].slope_mb_min
        );
    }

    #[test]
    fn url_policy_blocks_remote_hosts() {
        let mut ep = ai::default_endpoints().remove(0);
        assert!(ai::validate_url(&ep).is_ok());
        ep.url = "http://10.0.0.5:11434".into();
        assert!(ai::validate_url(&ep).is_err());
        ep.allow_remote = true;
        assert!(ai::validate_url(&ep).is_ok());
        ep.url = "file:///etc/passwd".into();
        assert!(ai::validate_url(&ep).is_err());
    }

    #[test]
    fn process_classifier() {
        assert_eq!(ai::classify_process("ollama.exe"), Some("ollama"));
        assert_eq!(ai::classify_process("llama-server"), Some("llamacpp"));
        assert_eq!(ai::classify_process("LM Studio.exe"), Some("lmstudio"));
        assert_eq!(ai::classify_process("chrome.exe"), None);
    }

    #[cfg(unix)]
    #[test]
    fn process_controls_on_child() {
        let mut child = std::process::Command::new("sleep")
            .arg("30")
            .spawn()
            .unwrap();
        let pid = child.id();
        platform::set_priority(pid, &PriorityLevel::BelowNormal).unwrap();
        assert!(platform::get_priority(pid)
            .unwrap()
            .starts_with("below_normal"));
        #[cfg(target_os = "linux")]
        {
            platform::set_affinity(pid, &[0]).unwrap();
            assert_eq!(platform::get_affinity(pid).unwrap(), vec![0]);
            assert!(!platform::threads(pid).unwrap().is_empty());
        }
        platform::suspend(pid).unwrap();
        std::thread::sleep(Duration::from_millis(100));
        let st = std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap_or_default();
        if !st.is_empty() {
            assert!(st.contains(") T "), "expected stopped state: {st}");
        }
        platform::resume(pid).unwrap();
        platform::terminate(pid).unwrap();
        let status = child.wait().unwrap();
        assert!(!status.success());
    }

    #[test]
    fn ollama_unload_against_local_server() {
        // Only runs when a (real or fake) Ollama listens on 127.0.0.1:11434.
        if std::net::TcpStream::connect("127.0.0.1:11434").is_err() {
            return;
        }
        let ep = ai::default_endpoints().remove(0);
        tauri::async_runtime::block_on(ai::ollama_unload(&ep, "qwen3:14b")).unwrap();
    }
}
