//! Resource Optimizer: produces explainable recommendations from live data.
//! Nothing is applied automatically — the user approves each action, and
//! every action re-validates that the target PID is still the same process.

use crate::analytics;
use crate::model::*;
use crate::platform;
use crate::state::Shared;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum OptAction {
    SetPriority {
        pid: u32,
        start_time: u64,
        level: PriorityLevel,
    },
    TrimWorkingSet {
        pid: u32,
        start_time: u64,
    },
    Terminate {
        pid: u32,
        start_time: u64,
    },
    AiUnload {
        endpoint_id: String,
        model: String,
    },
    SetPowerPlan {
        id: String,
    },
}

#[derive(Serialize, Clone, Debug)]
pub struct Recommendation {
    pub id: String,
    pub title: String,
    pub detail: String,
    pub impact: String,
    pub risk: String,
    pub category: String,
    pub action: OptAction,
}

pub fn scan(shared: &Shared) -> Vec<Recommendation> {
    let mut out = Vec::new();
    let Some(s) = shared.latest() else { return out };
    let mem_pct = if s.memory.total > 0 {
        s.memory.used as f64 / s.memory.total as f64 * 100.0
    } else {
        0.0
    };
    let own = std::process::id();

    // 1. Background CPU hogs → lower priority (uses 5-minute DNA averages, not a single spike)
    for p in s
        .processes
        .iter()
        .filter(|p| p.cpu > 20.0 && p.pid != own && !shared.is_protected(&p.name))
    {
        if let Some(d) = analytics::dna(shared, p.pid) {
            if d.samples >= 6 && d.cpu_avg > 20.0 {
                out.push(Recommendation {
                    id: format!("prio-{}", p.pid),
                    title: format!("Lower priority of {}", p.name),
                    detail: format!(
                        "Averaged {:.0}% CPU over {:.1} min (peak {:.0}%). Below-normal priority keeps it running but lets interactive work and AI inference go first.",
                        d.cpu_avg, d.minutes, d.cpu_peak
                    ),
                    impact: "Smoother foreground responsiveness".into(),
                    risk: "low".into(),
                    category: "CPU".into(),
                    action: OptAction::SetPriority { pid: p.pid, start_time: p.start_time, level: PriorityLevel::BelowNormal },
                });
            }
        }
    }

    // 2. Loaded AI models while memory is tight → unload
    if let Ok(cache) = shared.ai_cache.lock() {
        for rt in cache.iter().filter(|r| r.online && r.kind == "ollama") {
            for m in rt.models.iter().filter(|m| m.loaded) {
                let gb = m.size.unwrap_or(0) as f64 / 1073741824.0;
                let vram_tight = s.gpus.iter().any(|g| match (g.vram_used, g.vram_total) {
                    (Some(u), Some(t)) => t > 0 && u as f64 / t as f64 > 0.85,
                    _ => false,
                });
                if mem_pct > 80.0 || vram_tight || m.vram_pct.map(|p| p < 99.0).unwrap_or(false) {
                    out.push(Recommendation {
                        id: format!("unload-{}-{}", rt.id, m.name),
                        title: format!("Unload model {}", m.name),
                        detail: format!(
                            "Resident {:.1} GB ({}). Ollama reloads it automatically on the next request.{}",
                            gb,
                            m.vram_pct.map(|p| format!("{p:.0}% in VRAM")).unwrap_or("VRAM share unknown".into()),
                            m.expires_at.as_ref().map(|e| format!(" Scheduled expiry: {e}.")).unwrap_or_default()
                        ),
                        impact: format!("Frees ≈{gb:.1} GB RAM/VRAM"),
                        risk: "low".into(),
                        category: "AI".into(),
                        action: OptAction::AiUnload { endpoint_id: rt.id.clone(), model: m.name.clone() },
                    });
                }
            }
        }
    }

    // 3. Windows: trim working sets of large idle processes under memory pressure
    if cfg!(windows) && mem_pct > 85.0 {
        let mut idle: Vec<&ProcSnap> = s
            .processes
            .iter()
            .filter(|p| {
                p.cpu < 0.2
                    && p.mem > 400 * 1048576
                    && p.pid != own
                    && !shared.is_protected(&p.name)
            })
            .collect();
        idle.sort_by_key(|p| std::cmp::Reverse(p.mem));
        for p in idle.into_iter().take(5) {
            out.push(Recommendation {
                id: format!("trim-{}", p.pid),
                title: format!("Trim working set of {}", p.name),
                detail: format!(
                    "{:.0} MB resident while idle. Windows pages untouched memory out; it is faulted back in on demand.",
                    p.mem as f64 / 1048576.0
                ),
                impact: "Frees physical RAM immediately".into(),
                risk: "low".into(),
                category: "Memory".into(),
                action: OptAction::TrimWorkingSet { pid: p.pid, start_time: p.start_time },
            });
        }
    }

    // 4. Leak suspects → restart candidate
    for l in analytics::leaks(shared)
        .into_iter()
        .filter(|l| l.severity != "info")
        .take(3)
    {
        if let Some(p) = s.processes.iter().find(|p| p.pid == l.pid) {
            if shared.is_protected(&p.name) {
                continue;
            }
            out.push(Recommendation {
                id: format!("leak-{}", l.pid),
                title: format!("Restart leaking process {}", l.name),
                detail: format!(
                    "Grows {:.1} MB/min for {:.0} min (R² {:.2}). {}",
                    l.slope_mb_min,
                    l.minutes,
                    l.r2,
                    l.eta_exhaust_min
                        .map(|e| format!("Available RAM exhausted in ~{e:.0} min."))
                        .unwrap_or_default()
                ),
                impact: format!("Reclaims {:.0} MB", l.current_mb),
                risk: "high".into(),
                category: "Memory".into(),
                action: OptAction::Terminate {
                    pid: p.pid,
                    start_time: p.start_time,
                },
            });
        }
    }

    // 5. Power plan hints
    let power = platform::power_info();
    if power.supported {
        let active = power
            .plans
            .iter()
            .find(|p| p.active)
            .map(|p| p.name.to_lowercase())
            .unwrap_or_default();
        let on_battery = s
            .battery
            .as_ref()
            .map(|b| b.state == "discharging")
            .unwrap_or(false);
        let saver = power.plans.iter().find(|p| {
            let n = p.name.to_lowercase();
            n.contains("saver")
                || n.contains("power-saver")
                || n.contains("low power")
                || n.contains("tasarruf")
                || n.contains("energiespar")
        });
        let perf = power.plans.iter().find(|p| {
            let n = p.name.to_lowercase();
            n.contains("performance") || n.contains("performans") || n.contains("leistung")
        });
        if on_battery
            && s.battery
                .as_ref()
                .map(|b| b.percent < 30.0)
                .unwrap_or(false)
        {
            if let Some(sv) = saver.filter(|p| !p.active) {
                out.push(Recommendation {
                    id: "power-saver".into(),
                    title: format!("Switch to '{}'", sv.name),
                    detail: format!("On battery below 30% with plan '{active}'."),
                    impact: "Longer battery life".into(),
                    risk: "low".into(),
                    category: "Power".into(),
                    action: OptAction::SetPowerPlan { id: sv.id.clone() },
                });
            }
        } else if !on_battery && s.cpu.total > 60.0 {
            if let Some(pf) = perf.filter(|p| !p.active) {
                out.push(Recommendation {
                    id: "power-perf".into(),
                    title: format!("Switch to '{}'", pf.name),
                    detail: format!("Sustained load on AC power while using '{active}'."),
                    impact: "Higher sustained clocks for inference/builds".into(),
                    risk: "low".into(),
                    category: "Power".into(),
                    action: OptAction::SetPowerPlan { id: pf.id.clone() },
                });
            }
        }
    }
    out
}

/// Verify a PID still refers to the process the recommendation was made for.
pub fn verify_target(shared: &Shared, pid: u32, start_time: u64) -> Result<String, String> {
    let s = shared.latest().ok_or("no telemetry yet")?;
    let p = s
        .processes
        .iter()
        .find(|p| p.pid == pid)
        .ok_or("process has exited")?;
    if p.start_time != start_time {
        return Err("PID was reused by a different process — rescan".into());
    }
    if shared.is_protected(&p.name) {
        return Err(format!("{} is on the protected list", p.name));
    }
    Ok(p.name.clone())
}
