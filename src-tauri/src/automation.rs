//! Automation Engine (Auto-Healing). Rules are evaluated on every sample.
//! Safety model: the engine is OFF by default, every shipped rule is a
//! dry-run, protected processes are never touched, and each rule has a
//! cooldown so it cannot loop.

use crate::model::*;
use crate::platform;
use crate::state::Shared;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;
use tauri::{AppHandle, Emitter};

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Rule {
    pub id: String,
    pub name: String,
    pub enabled: bool,
    /// cpu | memory | swap | gpu | vram | temp | process_cpu | process_memory_mb
    pub metric: String,
    /// case-insensitive substring for process metrics (empty = any process)
    pub process: String,
    /// gt | lt
    pub op: String,
    pub threshold: f64,
    pub duration_secs: u64,
    /// notify | lower_priority | trim_memory | unload_ai_models | terminate
    pub action: String,
    pub cooldown_secs: u64,
    pub dry_run: bool,
}

impl Default for Rule {
    fn default() -> Self {
        Rule {
            id: String::new(),
            name: "New rule".into(),
            enabled: false,
            metric: "cpu".into(),
            process: String::new(),
            op: "gt".into(),
            threshold: 90.0,
            duration_secs: 30,
            action: "notify".into(),
            cooldown_secs: 300,
            dry_run: true,
        }
    }
}

pub fn default_rules() -> Vec<Rule> {
    vec![
        Rule {
            id: "cpu-sustained".into(),
            name: "CPU above 95% for 60 s → notify".into(),
            enabled: true,
            metric: "cpu".into(),
            threshold: 95.0,
            duration_secs: 60,
            ..Default::default()
        },
        Rule {
            id: "mem-ai-unload".into(),
            name: "Memory above 92% for 30 s → unload Ollama models".into(),
            enabled: true,
            metric: "memory".into(),
            threshold: 92.0,
            duration_secs: 30,
            action: "unload_ai_models".into(),
            ..Default::default()
        },
        Rule {
            id: "runaway-process".into(),
            name: "Any process above 12 GB → notify".into(),
            enabled: true,
            metric: "process_memory_mb".into(),
            threshold: 12288.0,
            duration_secs: 20,
            ..Default::default()
        },
        Rule {
            id: "hot-system".into(),
            name: "Temperature above 88 °C for 30 s → notify".into(),
            enabled: true,
            metric: "temp".into(),
            threshold: 88.0,
            duration_secs: 30,
            ..Default::default()
        },
        Rule {
            id: "bg-hog".into(),
            name: "Build tools above 60% CPU → lower priority".into(),
            enabled: false,
            metric: "process_cpu".into(),
            process: "cargo".into(),
            threshold: 60.0,
            duration_secs: 15,
            action: "lower_priority".into(),
            ..Default::default()
        },
    ]
}

#[derive(Default)]
struct RuleState {
    breach_since: Option<Instant>,
    last_fired: Option<Instant>,
}

fn states() -> &'static Mutex<HashMap<String, RuleState>> {
    static S: OnceLock<Mutex<HashMap<String, RuleState>>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(HashMap::new()))
}

#[derive(Serialize, Clone)]
pub struct AutomationEvent {
    pub rule_id: String,
    pub rule: String,
    pub message: String,
    pub dry_run: bool,
    pub ts: u64,
}

/// Returns (value, matching pids) for a rule.
fn measure(rule: &Rule, s: &Snapshot) -> (Option<f64>, Vec<(u32, String)>) {
    let pct = |a: u64, b: u64| {
        if b > 0 {
            Some(a as f64 / b as f64 * 100.0)
        } else {
            None
        }
    };
    match rule.metric.as_str() {
        "cpu" => (Some(s.cpu.total as f64), vec![]),
        "memory" => (pct(s.memory.used, s.memory.total), vec![]),
        "swap" => (pct(s.memory.swap_used, s.memory.swap_total), vec![]),
        "gpu" => (
            s.gpus
                .iter()
                .filter_map(|g| g.util)
                .fold(None, |m: Option<f64>, v| {
                    Some(m.unwrap_or(0.0).max(v as f64))
                }),
            vec![],
        ),
        "vram" => (
            s.gpus
                .iter()
                .filter_map(|g| pct(g.vram_used?, g.vram_total?))
                .fold(None, |m: Option<f64>, v| Some(m.unwrap_or(0.0).max(v))),
            vec![],
        ),
        "temp" => (
            s.sensors
                .iter()
                .filter_map(|x| x.temp)
                .chain(s.gpus.iter().filter_map(|g| g.temp))
                .fold(None, |m: Option<f64>, v| {
                    Some(m.unwrap_or(0.0).max(v as f64))
                }),
            vec![],
        ),
        "process_cpu" | "process_memory_mb" => {
            let pat = rule.process.to_ascii_lowercase();
            let mut worst: Option<f64> = None;
            let mut hits = Vec::new();
            for p in &s.processes {
                if !pat.is_empty() && !p.name.to_ascii_lowercase().contains(&pat) {
                    continue;
                }
                let v = if rule.metric == "process_cpu" {
                    p.cpu as f64
                } else {
                    p.mem as f64 / 1048576.0
                };
                let breach = if rule.op == "lt" {
                    v < rule.threshold
                } else {
                    v > rule.threshold
                };
                if breach {
                    hits.push((p.pid, p.name.clone()));
                }
                worst = Some(match worst {
                    None => v,
                    Some(w) if rule.op == "lt" => w.min(v),
                    Some(w) => w.max(v),
                });
            }
            (worst, hits)
        }
        _ => (None, vec![]),
    }
}

pub fn evaluate(app: Option<&AppHandle>, shared: &Arc<Shared>, s: &Snapshot) {
    let cfg = shared.cfg();
    if !cfg.automation_enabled {
        return;
    }
    let Ok(mut st) = states().lock() else { return };
    for rule in cfg.rules.iter().filter(|r| r.enabled) {
        let (value, hits) = measure(rule, s);
        let Some(v) = value else { continue };
        let breach = if rule.op == "lt" {
            v < rule.threshold
        } else {
            v > rule.threshold
        };
        let e = st.entry(rule.id.clone()).or_default();
        if !breach {
            e.breach_since = None;
            continue;
        }
        let since = *e.breach_since.get_or_insert_with(Instant::now);
        if since.elapsed().as_secs() < rule.duration_secs {
            continue;
        }
        if e.last_fired
            .map(|t| t.elapsed().as_secs() < rule.cooldown_secs)
            .unwrap_or(false)
        {
            continue;
        }
        e.last_fired = Some(Instant::now());
        e.breach_since = None;
        let msg = execute(shared, rule, v, &hits);
        shared.event(
            if rule.dry_run { "info" } else { "warning" },
            "automation",
            format!("[{}] {msg}", rule.name),
        );
        if let Some(app) = app {
            let _ = app.emit(
                "automation",
                AutomationEvent {
                    rule_id: rule.id.clone(),
                    rule: rule.name.clone(),
                    message: msg,
                    dry_run: rule.dry_run,
                    ts: now_ms(),
                },
            );
        }
    }
}

fn execute(shared: &Arc<Shared>, rule: &Rule, value: f64, hits: &[(u32, String)]) -> String {
    let base = format!(
        "{} = {:.1} (threshold {} {})",
        rule.metric,
        value,
        if rule.op == "lt" { "<" } else { ">" },
        rule.threshold
    );
    let targets: Vec<&(u32, String)> = hits
        .iter()
        .filter(|(pid, n)| !shared.is_protected(n) && *pid != std::process::id())
        .collect();
    let names = targets
        .iter()
        .map(|(p, n)| format!("{n}({p})"))
        .collect::<Vec<_>>()
        .join(", ");
    let prefix = if rule.dry_run { "DRY-RUN would " } else { "" };
    match rule.action.as_str() {
        "notify" => base,
        "lower_priority" | "trim_memory" | "terminate" => {
            if targets.is_empty() {
                return format!("{base}; no eligible (non-protected) process");
            }
            if !rule.dry_run {
                for (pid, _) in &targets {
                    let r = match rule.action.as_str() {
                        "lower_priority" => {
                            platform::set_priority(*pid, &PriorityLevel::BelowNormal)
                        }
                        "trim_memory" => platform::trim_working_set(*pid),
                        _ => platform::terminate(*pid),
                    };
                    if let Err(e) = r {
                        shared.event(
                            "warning",
                            "automation",
                            format!("action on {pid} failed: {e}"),
                        );
                    }
                }
            }
            format!(
                "{base}; {prefix}{} → {names}",
                rule.action.replace('_', " ")
            )
        }
        "unload_ai_models" => {
            let loaded: Vec<(crate::ai::AiEndpoint, String)> = {
                let cache = shared
                    .ai_cache
                    .lock()
                    .map(|c| c.clone())
                    .unwrap_or_default();
                let eps = shared.cfg().ai_endpoints;
                cache
                    .iter()
                    .filter(|r| r.kind == "ollama" && r.online)
                    .flat_map(|r| {
                        let ep = eps.iter().find(|e| e.id == r.id).cloned();
                        r.models
                            .iter()
                            .filter(|m| m.loaded)
                            .filter_map(move |m| ep.clone().map(|e| (e, m.name.clone())))
                    })
                    .collect()
            };
            if loaded.is_empty() {
                return format!("{base}; no loaded Ollama model to unload");
            }
            let list = loaded
                .iter()
                .map(|(_, m)| m.clone())
                .collect::<Vec<_>>()
                .join(", ");
            if !rule.dry_run {
                let sh = shared.clone();
                tauri::async_runtime::spawn(async move {
                    for (ep, m) in loaded {
                        match crate::ai::ollama_unload(&ep, &m).await {
                            Ok(()) => sh.event("info", "automation", format!("unloaded {m}")),
                            Err(e) => {
                                sh.event("warning", "automation", format!("unload {m} failed: {e}"))
                            }
                        }
                    }
                });
            }
            format!("{base}; {prefix}unload {list}")
        }
        other => format!("{base}; unknown action '{other}'"),
    }
}
