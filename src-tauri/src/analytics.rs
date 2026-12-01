//! Resource intelligence: Memory Leak Hunter, Bottleneck Hunter,
//! Resource Prediction, Process DNA and the health score.
//! All results are heuristics derived from measured history — every finding
//! carries the evidence it is based on.

use crate::model::*;
use crate::state::*;
use serde::Serialize;

/// Least-squares fit → (slope, intercept, r²).
pub fn regression(pts: &[(f64, f64)]) -> Option<(f64, f64, f64)> {
    let n = pts.len() as f64;
    if pts.len() < 3 {
        return None;
    }
    let (sx, sy) = pts.iter().fold((0.0, 0.0), |a, p| (a.0 + p.0, a.1 + p.1));
    let (mx, my) = (sx / n, sy / n);
    let (mut sxx, mut sxy, mut syy) = (0.0, 0.0, 0.0);
    for (x, y) in pts {
        sxx += (x - mx) * (x - mx);
        sxy += (x - mx) * (y - my);
        syy += (y - my) * (y - my);
    }
    if sxx == 0.0 {
        return None;
    }
    let slope = sxy / sxx;
    let r2 = if syy == 0.0 {
        0.0
    } else {
        (sxy * sxy) / (sxx * syy)
    };
    Some((slope, my - slope * mx, r2))
}

pub fn quick_health(s: &Snapshot) -> u8 {
    let mut score = 100.0f32;
    let mem = if s.memory.total > 0 {
        s.memory.used as f32 / s.memory.total as f32 * 100.0
    } else {
        0.0
    };
    score -= (s.cpu.total - 85.0).max(0.0) * 1.2;
    score -= (mem - 85.0).max(0.0) * 1.5;
    if s.memory.swap_total > 0 {
        let sw = s.memory.swap_used as f32 / s.memory.swap_total as f32 * 100.0;
        score -= (sw - 50.0).max(0.0) * 0.4;
    }
    for g in &s.gpus {
        if let (Some(u), Some(t)) = (g.vram_used, g.vram_total) {
            if t > 0 {
                score -= ((u as f32 / t as f32 * 100.0) - 95.0).max(0.0) * 1.0;
            }
        }
        if let Some(t) = g.temp {
            score -= (t - 83.0).max(0.0) * 1.5;
        }
    }
    for d in &s.disks {
        if d.total > 0 && (d.available as f64 / d.total as f64) < 0.05 && !d.read_only {
            score -= 8.0;
        }
    }
    if let Some(p) = &s.pressure {
        score -= p.mem_full.unwrap_or(0.0) * 2.0;
        score -= (p.io_full.unwrap_or(0.0) - 10.0).max(0.0);
    }
    score.clamp(0.0, 100.0) as u8
}

// ---------------- Memory Leak Hunter ----------------

#[derive(Serialize, Clone, Debug)]
pub struct LeakSuspect {
    pub pid: u32,
    pub name: String,
    pub slope_mb_min: f64,
    pub r2: f64,
    pub growth_mb: f64,
    pub current_mb: f64,
    pub minutes: f64,
    pub monotonic_pct: f64,
    pub eta_exhaust_min: Option<f64>,
    pub severity: String,
}

pub fn leaks(shared: &Shared) -> Vec<LeakSuspect> {
    let cfg = shared.cfg();
    let avail_mb = shared
        .latest()
        .map(|s| s.memory.available as f64 / 1048576.0)
        .unwrap_or(0.0);
    let ph = match shared.proc_hist.lock() {
        Ok(p) => p,
        Err(_) => return vec![],
    };
    let mut out = Vec::new();
    for h in ph.values() {
        if h.samples.len() < 24 {
            continue; // need ≥ 2 minutes of evidence
        }
        let t0 = h.samples[0].t;
        let pts: Vec<(f64, f64)> = h
            .samples
            .iter()
            .map(|s| ((s.t - t0) / 60.0, s.mem as f64 / 1048576.0))
            .collect();
        let Some((slope, _, r2)) = regression(&pts) else {
            continue;
        };
        let first = pts.first().map(|p| p.1).unwrap_or(0.0);
        let lastv = pts.last().map(|p| p.1).unwrap_or(0.0);
        let growth = lastv - first;
        let deltas: Vec<f64> = pts
            .windows(2)
            .map(|w| w[1].1 - w[0].1)
            .filter(|d| d.abs() > 0.05)
            .collect();
        let mono = if deltas.is_empty() {
            0.0
        } else {
            deltas.iter().filter(|d| **d > 0.0).count() as f64 / deltas.len() as f64 * 100.0
        };
        if slope >= cfg.leak_slope_mb_min && r2 >= cfg.leak_min_r2 && growth >= 32.0 && mono >= 60.0
        {
            let eta = if slope > 0.0 && avail_mb > 0.0 {
                Some(avail_mb / slope)
            } else {
                None
            };
            let severity = match eta {
                Some(e) if e < 30.0 => "critical",
                _ if slope > 50.0 => "critical",
                _ if slope > 15.0 => "warning",
                _ => "info",
            };
            out.push(LeakSuspect {
                pid: h.pid,
                name: h.name.clone(),
                slope_mb_min: slope,
                r2,
                growth_mb: growth,
                current_mb: lastv,
                minutes: pts.last().map(|p| p.0).unwrap_or(0.0),
                monotonic_pct: mono,
                eta_exhaust_min: eta,
                severity: severity.into(),
            });
        }
    }
    out.sort_by(|a, b| {
        b.slope_mb_min
            .partial_cmp(&a.slope_mb_min)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    out
}

// ---------------- Resource Prediction ----------------

#[derive(Serialize, Clone, Debug)]
pub struct Prediction {
    pub resource: String,
    pub label: String,
    pub current_pct: f64,
    pub slope_pct_per_hour: f64,
    pub eta_minutes: Option<f64>,
    pub confidence: f64,
    pub note: String,
}

pub fn predictions(shared: &Shared) -> Vec<Prediction> {
    let mut out = Vec::new();
    if let Ok(h) = shared.history.lock() {
        let recent: Vec<&HistPoint> = h.iter().rev().take(600).collect();
        if recent.len() >= 120 {
            let t0 = recent.last().map(|p| p.ts).unwrap_or(0) as f64;
            for (res, label, get) in [
                (
                    "memory",
                    "Physical memory",
                    (|p: &HistPoint| Some(p.mem as f64)) as fn(&HistPoint) -> Option<f64>,
                ),
                ("swap", "Swap / page file", |p: &HistPoint| {
                    Some(p.swap as f64)
                }),
                ("vram", "GPU memory (GPU 0)", |p: &HistPoint| {
                    p.vram.map(|v| v as f64)
                }),
            ] {
                let pts: Vec<(f64, f64)> = recent
                    .iter()
                    .filter_map(|p| get(p).map(|v| ((p.ts as f64 - t0) / 60000.0, v)))
                    .collect();
                if pts.len() < 120 {
                    continue; // need ≥ 2 minutes before extrapolating
                }
                if let Some((slope, _, r2)) = regression(&pts) {
                    let cur = pts.first().map(|p| p.1).unwrap_or(0.0); // recent is reversed
                    let eta = (slope > 0.01 && r2 > 0.5).then(|| (100.0 - cur) / slope);
                    out.push(Prediction {
                        resource: res.into(),
                        label: label.into(),
                        current_pct: cur,
                        slope_pct_per_hour: slope * 60.0,
                        eta_minutes: eta,
                        confidence: r2,
                        note: match eta {
                            Some(e) if e < 60.0 => format!(
                                "At the current trend this resource is exhausted in ~{e:.0} min"
                            ),
                            Some(e) => format!("Trend reaches 100% in ~{:.1} h", e / 60.0),
                            None => "Stable — no exhaustion trend detected".into(),
                        },
                    });
                }
            }
        }
    }
    let latest = shared.latest();
    if let (Ok(ds), Some(snap)) = (shared.disk_space.lock(), latest) {
        for d in &snap.disks {
            let Some(q) = ds.get(&d.mount) else { continue };
            if q.len() < 6 || d.total == 0 {
                continue;
            }
            let t0 = q[0].0;
            let pts: Vec<(f64, f64)> = q
                .iter()
                .map(|(t, used)| ((t - t0) / 60.0, *used as f64 / d.total as f64 * 100.0))
                .collect();
            if let Some((slope, _, r2)) = regression(&pts) {
                let cur = pts.last().map(|p| p.1).unwrap_or(0.0);
                let eta = (slope > 0.001 && r2 > 0.6).then(|| (100.0 - cur) / slope);
                out.push(Prediction {
                    resource: format!("disk:{}", d.mount),
                    label: format!("Volume {}", d.mount),
                    current_pct: cur,
                    slope_pct_per_hour: slope * 60.0,
                    eta_minutes: eta,
                    confidence: r2,
                    note: match eta {
                        Some(e) if e < 24.0 * 60.0 => format!(
                            "Volume fills in ~{:.1} h at the current write trend",
                            e / 60.0
                        ),
                        Some(_) => "Slow growth — more than a day of headroom".into(),
                        None => "No fill trend".into(),
                    },
                });
            }
        }
    }
    out
}

// ---------------- Process DNA ----------------

#[derive(Serialize, Clone, Debug)]
pub struct ProcessDna {
    pub pid: u32,
    pub name: String,
    pub samples: usize,
    pub minutes: f64,
    pub cpu_avg: f64,
    pub cpu_peak: f64,
    pub cpu_burstiness: f64,
    pub mem_avg_mb: f64,
    pub mem_peak_mb: f64,
    pub mem_slope_mb_min: f64,
    pub io_avg_bps: f64,
    pub threads: Option<u32>,
    pub gpu_mem: Option<u64>,
    pub traits: Vec<String>,
    pub cpu_series: Vec<f32>,
    pub mem_series: Vec<f64>,
}

pub fn dna(shared: &Shared, pid: u32) -> Option<ProcessDna> {
    let ph = shared.proc_hist.lock().ok()?;
    let h = ph
        .values()
        .filter(|h| h.pid == pid)
        .max_by_key(|h| h.samples.len())?;
    let n = h.samples.len();
    if n == 0 {
        return None;
    }
    let cpu: Vec<f64> = h.samples.iter().map(|s| s.cpu as f64).collect();
    let mem: Vec<f64> = h.samples.iter().map(|s| s.mem as f64 / 1048576.0).collect();
    let io: f64 = h.samples.iter().map(|s| s.io).sum::<f64>() / n as f64;
    let avg = cpu.iter().sum::<f64>() / n as f64;
    let peak = cpu.iter().cloned().fold(0.0, f64::max);
    let sd = (cpu.iter().map(|c| (c - avg).powi(2)).sum::<f64>() / n as f64).sqrt();
    let t0 = h.samples[0].t;
    let pts: Vec<(f64, f64)> = h
        .samples
        .iter()
        .zip(&mem)
        .map(|(s, m)| ((s.t - t0) / 60.0, *m))
        .collect();
    let (slope, _, r2) = regression(&pts).unwrap_or((0.0, 0.0, 0.0));
    let mem_avg = mem.iter().sum::<f64>() / n as f64;
    let logical = shared
        .host
        .read()
        .map(|h| h.logical_cores)
        .unwrap_or(1)
        .max(1) as f64;
    let mut traits = Vec::new();
    if avg > 50.0 {
        traits.push("CPU-bound".into());
    } else if avg > 100.0 / logical * 0.85 && peak <= 100.0 / logical * 1.15 {
        traits.push("Single-thread saturated".into());
    }
    if avg > 0.0 && sd / avg.max(0.01) > 1.2 && peak > 10.0 {
        traits.push("Bursty".into());
    }
    if avg < 0.5 && io < 4096.0 {
        traits.push("Idle / background".into());
    }
    if io > 5.0 * 1048576.0 {
        traits.push("I/O-heavy".into());
    }
    if mem_avg > 2048.0 {
        traits.push("Memory-heavy".into());
    }
    if slope > 1.0 && r2 > 0.7 {
        traits.push("Memory-growing".into());
    }
    if h.gpu_mem.unwrap_or(0) > 256 * 1048576 {
        traits.push("GPU compute".into());
    }
    if h.ai.is_some() {
        traits.push("AI runtime".into());
    }
    if h.threads.unwrap_or(0) > 100 {
        traits.push("Highly threaded".into());
    }
    if traits.is_empty() {
        traits.push("Balanced".into());
    }
    Some(ProcessDna {
        pid,
        name: h.name.clone(),
        samples: n,
        minutes: (h.samples[n - 1].t - t0) / 60.0,
        cpu_avg: avg,
        cpu_peak: peak,
        cpu_burstiness: if avg > 0.0 { sd / avg } else { 0.0 },
        mem_avg_mb: mem_avg,
        mem_peak_mb: mem.iter().cloned().fold(0.0, f64::max),
        mem_slope_mb_min: slope,
        io_avg_bps: io,
        threads: h.threads,
        gpu_mem: h.gpu_mem,
        traits,
        cpu_series: h.samples.iter().map(|s| s.cpu).collect(),
        mem_series: mem,
    })
}

// ---------------- Bottleneck Hunter ----------------

fn f(
    id: &str,
    sev: &str,
    cat: &str,
    title: String,
    detail: String,
    sug: Option<&str>,
    pid: Option<u32>,
) -> Finding {
    Finding {
        id: id.into(),
        severity: sev.into(),
        category: cat.into(),
        title,
        detail,
        suggestion: sug.map(String::from),
        pid,
    }
}

pub fn bottlenecks(shared: &Shared) -> Vec<Finding> {
    let mut out = Vec::new();
    let Some(s) = shared.latest() else { return out };
    let hist: Vec<HistPoint> = shared
        .history
        .lock()
        .map(|h| h.iter().rev().take(30).cloned().collect())
        .unwrap_or_default();
    if hist.is_empty() {
        return out;
    }
    let n = hist.len() as f32;
    let cpu_avg = hist.iter().map(|p| p.cpu).sum::<f32>() / n;
    let mem_now = hist[0].mem;
    let logical = s.cpu.per_core.len().max(1) as f32;
    let top = s.processes.iter().max_by(|a, b| {
        a.cpu
            .partial_cmp(&b.cpu)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    if cpu_avg > 90.0 {
        out.push(f(
            "cpu-saturated",
            "critical",
            "CPU",
            format!("CPU saturated — {cpu_avg:.0}% average over {} s", hist.len()),
            format!("Top consumer: {}", top.map(|p| format!("{} (PID {}, {:.0}%)", p.name, p.pid, p.cpu)).unwrap_or_default()),
            Some("Lower the priority of background work or move it to fewer cores (Resource Allocation)."),
            top.map(|p| p.pid),
        ));
    }
    // single-thread bottleneck: one process pinned at ≈ one full core while the machine is mostly idle
    if let Some(p) = top {
        let one_core = 100.0 / logical;
        if logical >= 4.0
            && s.cpu.total < 50.0
            && p.cpu > one_core * 0.85
            && p.cpu < one_core * 1.25
        {
            let hot = s.cpu.per_core.iter().cloned().fold(0.0, f32::max);
            out.push(f(
                "single-thread",
                "warning",
                "CPU",
                format!("Single-thread bottleneck: {}", p.name),
                format!(
                    "PID {} uses ≈1 full core ({:.0}% of the machine) while overall CPU is {:.0}%. Hottest core {hot:.0}%.",
                    p.pid, p.cpu, s.cpu.total
                ),
                Some("The workload cannot scale across cores; more cores will not help — higher clocks or a code change will."),
                Some(p.pid),
            ));
        }
    }
    let avail_pct = if s.memory.total > 0 {
        s.memory.available as f64 / s.memory.total as f64 * 100.0
    } else {
        100.0
    };
    if avail_pct < 10.0 {
        let top_mem = s.processes.iter().max_by_key(|p| p.mem);
        out.push(f(
            "mem-pressure",
            if avail_pct < 5.0 { "critical" } else { "warning" },
            "Memory",
            format!("Memory pressure — only {avail_pct:.1}% available"),
            format!(
                "Used {:.0}%. Largest process: {}",
                mem_now,
                top_mem.map(|p| format!("{} ({:.1} GB)", p.name, p.mem as f64 / 1073741824.0)).unwrap_or_default()
            ),
            Some("Unload idle AI models, close large applications or review Memory Leak Hunter results."),
            top_mem.map(|p| p.pid),
        ));
    }
    if hist.len() >= 20 {
        let sw_old = hist[hist.len() - 1].swap;
        let sw_new = hist[0].swap;
        if sw_new - sw_old > 2.0 && sw_new > 10.0 {
            out.push(f(
                "swap-growth",
                "warning",
                "Memory",
                "Active swapping detected".into(),
                format!("Swap usage rose from {sw_old:.1}% to {sw_new:.1}% in the last {} s — expect latency.", hist.len()),
                Some("Free physical memory; swapping AI models to disk degrades token throughput dramatically."),
                None,
            ));
        }
    }
    if let Some(p) = &s.pressure {
        if p.io_full.unwrap_or(0.0) > 10.0 {
            out.push(f(
                "io-stall",
                "warning",
                "Storage",
                format!(
                    "I/O stalls — {:.1}% of time all tasks waited on I/O",
                    p.io_full.unwrap_or(0.0)
                ),
                "Linux PSI io 'full' avg10.".into(),
                Some("Check the top I/O processes in Storage & I/O."),
                None,
            ));
        }
        if p.cpu_some.unwrap_or(0.0) > 40.0 {
            out.push(f(
                "cpu-runqueue",
                "warning",
                "CPU",
                format!(
                    "CPU run-queue contention ({:.0}% PSI some)",
                    p.cpu_some.unwrap_or(0.0)
                ),
                "Tasks are waiting for a CPU.".into(),
                None,
                None,
            ));
        }
    }
    let io_total = s.disk_read_bps + s.disk_write_bps;
    if io_total > 200.0 * 1048576.0 {
        let tio = s.processes.iter().max_by(|a, b| {
            (a.read_bps + a.write_bps)
                .partial_cmp(&(b.read_bps + b.write_bps))
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        out.push(f(
            "io-heavy",
            "info",
            "Storage",
            format!("Heavy disk activity — {:.0} MB/s", io_total / 1048576.0),
            tio.map(|p| {
                format!(
                    "Top I/O: {} ({:.0} MB/s)",
                    p.name,
                    (p.read_bps + p.write_bps) / 1048576.0
                )
            })
            .unwrap_or_default(),
            None,
            tio.map(|p| p.pid),
        ));
    }
    for d in &s.disks {
        if d.total > 0 && !d.read_only && (d.available as f64 / d.total as f64) < 0.08 {
            out.push(f(
                &format!("disk-full-{}", d.mount),
                "warning",
                "Storage",
                format!("Volume {} almost full", d.mount),
                format!(
                    "{:.1} GB free of {:.0} GB",
                    d.available as f64 / 1e9,
                    d.total as f64 / 1e9
                ),
                Some("Model files (GGUF / safetensors) are large — prune unused models."),
                None,
            ));
        }
    }
    for g in &s.gpus {
        if let (Some(u), Some(t)) = (g.vram_used, g.vram_total) {
            if t > 0 && u as f64 / t as f64 > 0.95 {
                out.push(f(
                    &format!("vram-{}", g.index),
                    "warning",
                    "GPU",
                    format!("VRAM nearly full on {}", g.name),
                    format!(
                        "{:.1} / {:.1} GB used",
                        u as f64 / 1073741824.0,
                        t as f64 / 1073741824.0
                    ),
                    Some("New model loads will spill layers to system RAM/CPU."),
                    None,
                ));
            }
        }
        if let Some(t) = g.temp {
            if t >= 85.0 {
                out.push(f(
                    &format!("gpu-hot-{}", g.index),
                    if t >= 92.0 { "critical" } else { "warning" },
                    "Thermal",
                    format!("{} running hot ({t:.0} °C)", g.name),
                    format!("Power {} W", g.power_w.map(|p| format!("{p:.0}")).unwrap_or("N/A".into())),
                    Some("Thermal throttling reduces inference throughput; check airflow or set a power limit."),
                    None,
                ));
            }
        }
    }
    for sn in &s.sensors {
        if let (Some(t), Some(c)) = (sn.temp, sn.critical) {
            if c > 0.0 && t >= c - 5.0 {
                out.push(f(
                    &format!("sensor-{}", sn.label),
                    "critical",
                    "Thermal",
                    format!("{} near critical temperature", sn.label),
                    format!("{t:.0} °C (critical {c:.0} °C)"),
                    None,
                    None,
                ));
            }
        }
    }
    // AI-specific: model partially offloaded to CPU
    if let Ok(ai) = shared.ai_cache.lock() {
        for rt in ai.iter().filter(|r| r.online) {
            for m in rt.models.iter().filter(|m| m.loaded) {
                if let Some(p) = m.vram_pct {
                    if p < 99.0 {
                        out.push(f(
                            &format!("offload-{}-{}", rt.id, m.name),
                            if p < 50.0 { "warning" } else { "info" },
                            "AI",
                            format!("{} is only {p:.0}% in VRAM", m.name),
                            format!(
                                "{} keeps {:.0}% of the model in system RAM, so those layers run on the CPU.",
                                rt.name,
                                100.0 - p
                            ),
                            Some("Use a smaller quantisation, shorter context, or unload other models to fit fully in VRAM."),
                            None,
                        ));
                    }
                }
            }
        }
    }
    for l in leaks(shared).into_iter().take(3) {
        out.push(f(
            &format!("leak-{}", l.pid),
            &l.severity,
            "Memory",
            format!("Possible memory leak: {}", l.name),
            format!(
                "+{:.1} MB/min over {:.0} min (R² {:.2}, {:.0}% monotonic)",
                l.slope_mb_min, l.minutes, l.r2, l.monotonic_pct
            ),
            Some(
                "Restart the process if growth continues; report to the vendor with this evidence.",
            ),
            Some(l.pid),
        ));
    }
    if let Some(b) = &s.battery {
        if b.state == "discharging" && b.percent < 15.0 {
            out.push(f(
                "battery-low",
                "warning",
                "Power",
                format!("Battery low ({:.0}%)", b.percent),
                "Heavy AI inference drains the battery quickly.".into(),
                Some("Switch to a power-saving profile or connect AC power."),
                None,
            ));
        }
    }
    out.sort_by_key(|x| match x.severity.as_str() {
        "critical" => 0,
        "warning" => 1,
        _ => 2,
    });
    out
}
