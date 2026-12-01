//! Background collector. One long-lived thread owns the sysinfo handles
//! (so CPU / I/O deltas are correct), builds a `Snapshot` every interval,
//! feeds history + per-process timelines and pushes the result to the UI.

use crate::ai::classify_process;
use crate::analytics;
use crate::automation;
use crate::gpu::GpuCollector;
use crate::model::*;
use crate::platform;
use crate::state::*;
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;
use std::time::{Duration, Instant};
use sysinfo::{
    Components, Disks, Networks, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind, Users,
};
use tauri::{AppHandle, Emitter};

pub fn host_info(sys: &System) -> HostInfo {
    let cpu0 = sys.cpus().first();
    HostInfo {
        platform: platform::PLATFORM.into(),
        os_name: System::long_os_version()
            .or_else(System::name)
            .unwrap_or_else(|| platform::PLATFORM.into()),
        os_version: System::os_version(),
        kernel: System::kernel_long_version().into(),
        hostname: System::host_name(),
        arch: System::cpu_arch(),
        cpu_brand: cpu0
            .map(|c| c.brand().trim().to_string())
            .unwrap_or_default(),
        cpu_vendor: cpu0.map(|c| c.vendor_id().to_string()).unwrap_or_default(),
        physical_cores: System::physical_core_count(),
        logical_cores: sys.cpus().len(),
        total_memory: sys.total_memory(),
        boot_time: System::boot_time(),
        elevated: platform::is_elevated(),
        app_version: env!("CARGO_PKG_VERSION").into(),
    }
}

fn battery_snap(mgr: &Option<starship_battery::Manager>) -> Option<BatterySnap> {
    use starship_battery::units::{
        power::watt, ratio::percent, thermodynamic_temperature::degree_celsius, time::second,
    };
    let m = mgr.as_ref()?;
    let b = m.batteries().ok()?.flatten().next()?;
    Some(BatterySnap {
        percent: b.state_of_charge().get::<percent>(),
        state: format!("{:?}", b.state()).to_lowercase(),
        power_w: Some(b.energy_rate().get::<watt>()).filter(|w| *w > 0.0),
        health_pct: Some(b.state_of_health().get::<percent>()),
        cycle_count: b.cycle_count(),
        time_to_empty_s: b.time_to_empty().map(|t| t.get::<second>() as u64),
        time_to_full_s: b.time_to_full().map(|t| t.get::<second>() as u64),
        vendor: b.vendor().map(String::from),
        model: b.model().map(String::from),
        technology: format!("{:?}", b.technology()),
        temp_c: b.temperature().map(|t| t.get::<degree_celsius>()),
    })
}

pub fn spawn(app: Option<AppHandle>, shared: Arc<Shared>) {
    std::thread::Builder::new()
        .name("binnacle-sampler".into())
        .spawn(move || run(app, shared))
        .expect("sampler thread");
}

fn run(app: Option<AppHandle>, shared: Arc<Shared>) {
    let mut sys = System::new();
    sys.refresh_cpu_all();
    sys.refresh_memory();
    if let Ok(mut h) = shared.host.write() {
        *h = host_info(&sys);
    }
    let logical = sys.cpus().len().max(1) as f32;
    let mut disks = Disks::new_with_refreshed_list();
    let mut networks = Networks::new_with_refreshed_list();
    let mut components = Components::new_with_refreshed_list();
    let mut users = Users::new_with_refreshed_list();
    let mut gpu = GpuCollector::new();
    shared.event("info", "gpu", gpu.status.clone());
    let battery_mgr = starship_battery::Manager::new().ok();
    let mut battery: Option<BatterySnap> = None;
    let mut extras = MemExtras::default();
    let mut sensors: Vec<Sensor> = Vec::new();
    let mut gpus: Vec<GpuSnap> = Vec::new();
    let mut seq: u64 = 0;
    let mut last = Instant::now();
    let mut last_proc_sample = Instant::now() - Duration::from_secs(10);
    let mut last_disk_sample = Instant::now() - Duration::from_secs(60);
    let refresh_kind = ProcessRefreshKind::nothing()
        .with_cpu()
        .with_memory()
        .with_disk_usage()
        .with_exe(UpdateKind::OnlyIfNotSet)
        .with_user(UpdateKind::OnlyIfNotSet);
    std::thread::sleep(Duration::from_millis(300));

    loop {
        let tick = Instant::now();
        let interval = shared.cfg().interval_ms.clamp(500, 10_000);
        let dt = last.elapsed().as_secs_f64().max(0.001);
        last = Instant::now();

        sys.refresh_cpu_all();
        sys.refresh_memory();
        sys.refresh_processes_specifics(ProcessesToUpdate::All, true, refresh_kind);
        disks.refresh(true);
        networks.refresh(true);
        if seq % 2 == 0 {
            components.refresh(true);
            sensors = components
                .iter()
                .map(|c| Sensor {
                    label: c.label().to_string(),
                    temp: c.temperature(),
                    max: c.max(),
                    critical: c.critical(),
                })
                .collect();
        }
        let slow_platform = cfg!(target_os = "macos");
        if !slow_platform || seq % 3 == 0 {
            gpus = gpu.collect();
        }
        if !slow_platform || seq % 5 == 0 {
            extras = platform::mem_extras();
        }
        if seq % 10 == 0 {
            battery = battery_snap(&battery_mgr);
        }
        if seq % 60 == 0 {
            users.refresh();
        }

        // ---- processes ----
        let pids: Vec<u32> = sys
            .processes()
            .iter()
            .filter(|(_, p)| p.thread_kind() != Some(sysinfo::ThreadKind::Userland))
            .map(|(pid, _)| pid.as_u32())
            .collect();
        let threads = platform::thread_counts(&pids);
        let mut gpu_mem: HashMap<u32, u64> = HashMap::new();
        for g in &gpus {
            for p in &g.processes {
                if let Some(v) = p.vram {
                    *gpu_mem.entry(p.pid).or_default() += v;
                }
            }
        }
        let mut procs: Vec<ProcSnap> = Vec::with_capacity(pids.len());
        for (pid, p) in sys.processes() {
            if p.thread_kind() == Some(sysinfo::ThreadKind::Userland) {
                continue;
            }
            let pid = pid.as_u32();
            let name = p.name().to_string_lossy().to_string();
            let du = p.disk_usage();
            procs.push(ProcSnap {
                pid,
                ppid: p.parent().map(|x| x.as_u32()),
                ai_runtime: classify_process(&name).map(String::from),
                exe: p.exe().map(|e| e.to_string_lossy().to_string()),
                user: p
                    .user_id()
                    .and_then(|u| users.get_user_by_id(u))
                    .map(|u| u.name().to_string()),
                status: format!("{:?}", p.status()),
                cpu: p.cpu_usage() / logical,
                mem: p.memory(),
                virt: p.virtual_memory(),
                read_bps: du.read_bytes as f64 / dt,
                write_bps: du.written_bytes as f64 / dt,
                threads: threads.get(&pid).copied(),
                start_time: p.start_time(),
                run_time: p.run_time(),
                gpu_mem: gpu_mem.get(&pid).copied(),
                name,
            });
        }
        let thread_total = extras
            .thread_count
            .or_else(|| (!threads.is_empty()).then(|| threads.values().map(|&v| v as u64).sum()));

        // ---- disks / network ----
        let mut dr = 0.0;
        let mut dw = 0.0;
        let disk_list: Vec<DiskSnap> = disks
            .iter()
            .map(|d| {
                let u = d.usage();
                let (r, w) = (u.read_bytes as f64 / dt, u.written_bytes as f64 / dt);
                dr += r;
                dw += w;
                DiskSnap {
                    name: d.name().to_string_lossy().to_string(),
                    mount: d.mount_point().to_string_lossy().to_string(),
                    fs: d.file_system().to_string_lossy().to_string(),
                    kind: format!("{:?}", d.kind()),
                    total: d.total_space(),
                    available: d.available_space(),
                    removable: d.is_removable(),
                    read_only: d.is_read_only(),
                    read_bps: r,
                    write_bps: w,
                }
            })
            .collect();
        let mut nrx = 0.0;
        let mut ntx = 0.0;
        let net_list: Vec<NetIf> = networks
            .iter()
            .map(|(name, n)| {
                let (rx, tx) = (n.received() as f64 / dt, n.transmitted() as f64 / dt);
                let lname = name.to_ascii_lowercase();
                let is_loop =
                    lname == "lo" || lname.starts_with("lo0") || lname.contains("loopback");
                if !is_loop {
                    nrx += rx;
                    ntx += tx;
                }
                NetIf {
                    name: name.clone(),
                    mac: n.mac_address().to_string(),
                    ips: n
                        .ip_networks()
                        .iter()
                        .map(|i| format!("{}/{}", i.addr, i.prefix))
                        .collect(),
                    mtu: n.mtu(),
                    rx_bps: rx,
                    tx_bps: tx,
                    total_rx: n.total_received(),
                    total_tx: n.total_transmitted(),
                    errors_rx: n.total_errors_on_received(),
                    errors_tx: n.total_errors_on_transmitted(),
                }
            })
            .collect();

        let la = System::load_average();
        let cpu = CpuSnap {
            total: sys.global_cpu_usage(),
            per_core: sys.cpus().iter().map(|c| c.cpu_usage()).collect(),
            freq_mhz: sys.cpus().iter().map(|c| c.frequency()).collect(),
            load_avg: if cfg!(windows) {
                None
            } else {
                Some([la.one, la.five, la.fifteen])
            },
        };
        let memory = MemSnap {
            total: sys.total_memory(),
            used: sys.used_memory(),
            available: sys.available_memory(),
            free: sys.free_memory(),
            swap_total: sys.total_swap(),
            swap_used: sys.used_swap(),
            extras: extras.clone(),
        };
        seq += 1;
        let mut snap = Snapshot {
            ts: now_ms(),
            seq,
            uptime: System::uptime(),
            cpu,
            memory,
            pressure: platform::pressure(),
            disks: disk_list,
            disk_read_bps: dr,
            disk_write_bps: dw,
            networks: net_list,
            net_rx_bps: nrx,
            net_tx_bps: ntx,
            gpus: gpus.clone(),
            gpu_status: gpu.status.clone(),
            sensors: sensors.clone(),
            battery: battery.clone(),
            process_count: procs.len(),
            processes: procs,
            thread_count: thread_total,
            health: 100,
        };
        snap.health = analytics::quick_health(&snap);

        // ---- history ----
        let pct = |a: u64, b: u64| {
            if b > 0 {
                a as f32 / b as f32 * 100.0
            } else {
                0.0
            }
        };
        let g0 = snap.gpus.first();
        let temp_max = snap
            .sensors
            .iter()
            .filter_map(|s| s.temp)
            .chain(snap.gpus.iter().filter_map(|g| g.temp))
            .filter(|t| t.is_finite() && *t > 0.0)
            .fold(None, |m: Option<f32>, t| Some(m.map_or(t, |m| m.max(t))));
        if let Ok(mut h) = shared.history.lock() {
            if h.len() >= HISTORY_CAP {
                h.pop_front();
            }
            h.push_back(HistPoint {
                ts: snap.ts,
                cpu: snap.cpu.total,
                mem: pct(snap.memory.used, snap.memory.total),
                swap: pct(snap.memory.swap_used, snap.memory.swap_total),
                disk_r: dr,
                disk_w: dw,
                net_rx: nrx,
                net_tx: ntx,
                gpu: g0.and_then(|g| g.util),
                vram: g0.and_then(|g| match (g.vram_used, g.vram_total) {
                    (Some(u), Some(t)) if t > 0 => Some(u as f32 / t as f32 * 100.0),
                    _ => None,
                }),
                temp: temp_max,
            });
        }

        // ---- per-process timelines (every 5 s) ----
        if last_proc_sample.elapsed() >= Duration::from_secs(5) {
            last_proc_sample = Instant::now();
            let t = snap.ts as f64 / 1000.0;
            if let Ok(mut ph) = shared.proc_hist.lock() {
                let mut alive: HashSet<(u32, u64)> = HashSet::with_capacity(snap.processes.len());
                for p in &snap.processes {
                    let key = (p.pid, p.start_time);
                    alive.insert(key);
                    let e = ph.entry(key).or_insert_with(|| ProcHist {
                        pid: p.pid,
                        name: p.name.clone(),
                        samples: VecDeque::with_capacity(PROC_HIST_CAP),
                        threads: None,
                        gpu_mem: None,
                        ai: p.ai_runtime.clone(),
                    });
                    if e.samples.len() >= PROC_HIST_CAP {
                        e.samples.pop_front();
                    }
                    e.samples.push_back(ProcSample {
                        t,
                        mem: p.mem,
                        cpu: p.cpu,
                        io: p.read_bps + p.write_bps,
                    });
                    e.threads = p.threads;
                    e.gpu_mem = p.gpu_mem;
                }
                ph.retain(|k, _| alive.contains(k));
            }
        }
        if last_disk_sample.elapsed() >= Duration::from_secs(30) {
            last_disk_sample = Instant::now();
            let t = snap.ts as f64 / 1000.0;
            if let Ok(mut ds) = shared.disk_space.lock() {
                for d in &snap.disks {
                    let q = ds.entry(d.mount.clone()).or_default();
                    if q.len() >= 240 {
                        q.pop_front();
                    }
                    q.push_back((t, d.total.saturating_sub(d.available)));
                }
            }
        }

        let snap = Arc::new(snap);
        automation::evaluate(app.as_ref(), &shared, &snap);
        if let Ok(mut l) = shared.latest.write() {
            *l = Some(snap.clone());
        }
        if let Some(app) = &app {
            let _ = app.emit("telemetry", &*snap);
        }

        let spent = tick.elapsed();
        let target = Duration::from_millis(interval);
        if spent < target {
            std::thread::sleep(target - spent);
        }
    }
}
