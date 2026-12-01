//! AI runtime connectors. Binnacle embeds no model or inference engine —
//! it only talks to services already running on this machine.
//!
//! Adding a new engine: add an `AiKind` variant, a `probe_*` function and
//! (optionally) a process-name rule in `classify_process`. Every engine that
//! speaks the OpenAI REST dialect already works through `AiKind::OpenAi`.

use crate::model::now_ms;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::time::{Duration, Instant};

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum AiKind {
    Ollama,
    LlamaCpp,
    LmStudio,
    Vllm,
    OpenAi,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct AiEndpoint {
    pub id: String,
    pub name: String,
    pub kind: AiKind,
    pub url: String,
    #[serde(default = "yes")]
    pub enabled: bool,
    #[serde(default)]
    pub api_key: Option<String>,
    /// Remote (non-loopback) hosts are refused unless explicitly allowed.
    #[serde(default)]
    pub allow_remote: bool,
}
fn yes() -> bool {
    true
}

pub fn default_endpoints() -> Vec<AiEndpoint> {
    let mk = |id: &str, name: &str, kind: AiKind, url: &str| AiEndpoint {
        id: id.into(),
        name: name.into(),
        kind,
        url: url.into(),
        enabled: true,
        api_key: None,
        allow_remote: false,
    };
    vec![
        mk("ollama", "Ollama", AiKind::Ollama, "http://127.0.0.1:11434"),
        mk(
            "llamacpp",
            "llama.cpp server",
            AiKind::LlamaCpp,
            "http://127.0.0.1:8080",
        ),
        mk(
            "lmstudio",
            "LM Studio",
            AiKind::LmStudio,
            "http://127.0.0.1:1234",
        ),
        mk("vllm", "vLLM", AiKind::Vllm, "http://127.0.0.1:8000"),
    ]
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct AiModel {
    pub name: String,
    pub family: Option<String>,
    pub params: Option<String>,
    pub quant: Option<String>,
    pub size: Option<u64>,
    pub loaded: bool,
    pub size_vram: Option<u64>,
    /// share of the loaded model resident in VRAM (0..100)
    pub vram_pct: Option<f32>,
    pub context: Option<u64>,
    pub expires_at: Option<String>,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct AiMetrics {
    pub requests_running: Option<f64>,
    pub tokens_per_sec: Option<f64>,
    pub prompt_tokens_per_sec: Option<f64>,
    pub kv_cache_pct: Option<f64>,
    pub tokens_generated_total: Option<f64>,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct AiStatus {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub url: String,
    pub online: bool,
    pub version: Option<String>,
    pub latency_ms: Option<u64>,
    pub detail: String,
    pub models: Vec<AiModel>,
    pub metrics: AiMetrics,
    pub checked_at: u64,
}

/// Only http(s) and — unless allowed — loopback hosts.
pub fn validate_url(ep: &AiEndpoint) -> Result<String, String> {
    let u = ep.url.trim().trim_end_matches('/').to_string();
    let rest = u
        .strip_prefix("http://")
        .or_else(|| u.strip_prefix("https://"))
        .ok_or("endpoint must start with http:// or https://")?;
    let host_port = rest.split('/').next().unwrap_or("");
    let host = if host_port.starts_with('[') {
        host_port
            .split(']')
            .next()
            .unwrap_or("")
            .trim_start_matches('[')
    } else {
        host_port.split(':').next().unwrap_or("")
    };
    let loopback = host == "localhost"
        || host
            .parse::<std::net::IpAddr>()
            .map(|ip| ip.is_loopback())
            .unwrap_or(false);
    if !loopback && !ep.allow_remote {
        return Err(format!(
            "'{host}' is not a loopback address — enable 'allow remote' for this endpoint first"
        ));
    }
    Ok(u)
}

fn client() -> Client {
    Client::builder()
        .timeout(Duration::from_millis(2500))
        .no_proxy()
        .build()
        .unwrap_or_else(|_| Client::new())
}

async fn get_json(c: &Client, ep: &AiEndpoint, url: &str) -> Result<Value, String> {
    let mut rq = c.get(url);
    if let Some(k) = ep.api_key.as_deref().filter(|k| !k.is_empty()) {
        rq = rq.bearer_auth(k);
    }
    let r = rq.send().await.map_err(|e| short_err(&e))?;
    if !r.status().is_success() {
        return Err(format!("HTTP {}", r.status().as_u16()));
    }
    r.json::<Value>().await.map_err(|e| e.to_string())
}

async fn get_text(c: &Client, url: &str) -> Option<String> {
    let r = c.get(url).send().await.ok()?;
    if !r.status().is_success() {
        return None;
    }
    r.text().await.ok()
}

fn short_err(e: &reqwest::Error) -> String {
    if e.is_connect() {
        "not running (connection refused)".into()
    } else if e.is_timeout() {
        "timed out".into()
    } else {
        e.to_string()
    }
}

/// Minimal Prometheus text parser: sum of all samples for a metric name.
fn prom(text: &str, name: &str) -> Option<f64> {
    let mut found = false;
    let mut sum = 0.0;
    for line in text.lines() {
        if line.starts_with('#') {
            continue;
        }
        let key = line.split(['{', ' ']).next().unwrap_or("");
        if key == name {
            if let Some(v) = line.rsplit(' ').next().and_then(|v| v.parse::<f64>().ok()) {
                sum += v;
                found = true;
            }
        }
    }
    found.then_some(sum)
}

pub async fn probe(ep: &AiEndpoint) -> AiStatus {
    let mut st = AiStatus {
        id: ep.id.clone(),
        name: ep.name.clone(),
        kind: format!("{:?}", ep.kind).to_lowercase(),
        url: ep.url.clone(),
        checked_at: now_ms(),
        ..Default::default()
    };
    let base = match validate_url(ep) {
        Ok(u) => u,
        Err(e) => {
            st.detail = e;
            return st;
        }
    };
    let c = client();
    let t0 = Instant::now();
    let res = match ep.kind {
        AiKind::Ollama => probe_ollama(&c, ep, &base, &mut st).await,
        AiKind::LlamaCpp => probe_llamacpp(&c, ep, &base, &mut st).await,
        AiKind::LmStudio => probe_lmstudio(&c, ep, &base, &mut st).await,
        AiKind::Vllm | AiKind::OpenAi => probe_openai(&c, ep, &base, &mut st).await,
    };
    match res {
        Ok(()) => {
            st.online = true;
            st.latency_ms = Some(t0.elapsed().as_millis() as u64);
        }
        Err(e) => st.detail = e,
    }
    st
}

async fn probe_ollama(
    c: &Client,
    ep: &AiEndpoint,
    base: &str,
    st: &mut AiStatus,
) -> Result<(), String> {
    let tags = get_json(c, ep, &format!("{base}/api/tags")).await?;
    st.version = get_json(c, ep, &format!("{base}/api/version"))
        .await
        .ok()
        .and_then(|v| v["version"].as_str().map(String::from));
    let ps = get_json(c, ep, &format!("{base}/api/ps"))
        .await
        .unwrap_or(Value::Null);
    let loaded: Vec<&Value> = ps["models"]
        .as_array()
        .map(|a| a.iter().collect())
        .unwrap_or_default();
    for m in tags["models"].as_array().cloned().unwrap_or_default() {
        let name = m["name"].as_str().unwrap_or("unknown").to_string();
        let run = loaded
            .iter()
            .find(|l| l["name"].as_str() == Some(name.as_str()));
        let size_loaded = run.and_then(|r| r["size"].as_u64());
        let size_vram = run.and_then(|r| r["size_vram"].as_u64());
        st.models.push(AiModel {
            family: m["details"]["family"].as_str().map(String::from),
            params: m["details"]["parameter_size"].as_str().map(String::from),
            quant: m["details"]["quantization_level"]
                .as_str()
                .map(String::from),
            size: size_loaded.or(m["size"].as_u64()),
            loaded: run.is_some(),
            size_vram,
            vram_pct: match (size_vram, size_loaded) {
                (Some(v), Some(s)) if s > 0 => Some(v as f32 / s as f32 * 100.0),
                _ => None,
            },
            context: run.and_then(|r| r["context_length"].as_u64()),
            expires_at: run.and_then(|r| r["expires_at"].as_str().map(String::from)),
            name,
        });
    }
    let n_loaded = st.models.iter().filter(|m| m.loaded).count();
    st.detail = format!("{} models installed · {} loaded", st.models.len(), n_loaded);
    Ok(())
}

async fn probe_llamacpp(
    c: &Client,
    ep: &AiEndpoint,
    base: &str,
    st: &mut AiStatus,
) -> Result<(), String> {
    let health = get_json(c, ep, &format!("{base}/health")).await?;
    let props = get_json(c, ep, &format!("{base}/props"))
        .await
        .unwrap_or(Value::Null);
    let ctx = props["default_generation_settings"]["n_ctx"].as_u64();
    let models = get_json(c, ep, &format!("{base}/v1/models"))
        .await
        .unwrap_or(Value::Null);
    for m in models["data"].as_array().cloned().unwrap_or_default() {
        st.models.push(AiModel {
            name: m["id"].as_str().unwrap_or("model").to_string(),
            size: m["meta"]["size"].as_u64(),
            params: m["meta"]["n_params"]
                .as_u64()
                .map(|p| format!("{:.1}B", p as f64 / 1e9)),
            loaded: true,
            context: ctx.or(m["meta"]["n_ctx_train"].as_u64()),
            ..Default::default()
        });
    }
    st.version = props["build_info"].as_str().map(String::from);
    if let Some(text) = get_text(c, &format!("{base}/metrics")).await {
        st.metrics = AiMetrics {
            requests_running: prom(&text, "llamacpp:requests_processing"),
            tokens_per_sec: prom(&text, "llamacpp:predicted_tokens_seconds"),
            prompt_tokens_per_sec: prom(&text, "llamacpp:prompt_tokens_seconds"),
            kv_cache_pct: prom(&text, "llamacpp:kv_cache_usage_ratio").map(|r| r * 100.0),
            tokens_generated_total: prom(&text, "llamacpp:tokens_predicted_total"),
        };
    }
    st.detail = format!(
        "status {} · {}",
        health["status"].as_str().unwrap_or("ok"),
        if st.metrics.tokens_per_sec.is_some() {
            "metrics on"
        } else {
            "start with --metrics for throughput"
        }
    );
    Ok(())
}

async fn probe_lmstudio(
    c: &Client,
    ep: &AiEndpoint,
    base: &str,
    st: &mut AiStatus,
) -> Result<(), String> {
    match get_json(c, ep, &format!("{base}/api/v0/models")).await {
        Ok(v) => {
            for m in v["data"].as_array().cloned().unwrap_or_default() {
                st.models.push(AiModel {
                    name: m["id"].as_str().unwrap_or("model").to_string(),
                    family: m["arch"].as_str().map(String::from),
                    quant: m["quantization"].as_str().map(String::from),
                    loaded: m["state"].as_str() == Some("loaded"),
                    context: m["loaded_context_length"]
                        .as_u64()
                        .or(m["max_context_length"].as_u64()),
                    ..Default::default()
                });
            }
            let n = st.models.iter().filter(|m| m.loaded).count();
            st.detail = format!("{} models · {} loaded", st.models.len(), n);
            Ok(())
        }
        Err(_) => probe_openai(c, ep, base, st).await,
    }
}

async fn probe_openai(
    c: &Client,
    ep: &AiEndpoint,
    base: &str,
    st: &mut AiStatus,
) -> Result<(), String> {
    let v = get_json(c, ep, &format!("{base}/v1/models")).await?;
    for m in v["data"].as_array().cloned().unwrap_or_default() {
        st.models.push(AiModel {
            name: m["id"].as_str().unwrap_or("model").to_string(),
            context: m["max_model_len"].as_u64(),
            loaded: true,
            ..Default::default()
        });
    }
    if ep.kind == AiKind::Vllm {
        if let Some(text) = get_text(c, &format!("{base}/metrics")).await {
            st.metrics = AiMetrics {
                requests_running: prom(&text, "vllm:num_requests_running"),
                kv_cache_pct: prom(&text, "vllm:gpu_cache_usage_perc")
                    .or_else(|| prom(&text, "vllm:kv_cache_usage_perc"))
                    .map(|r| r * 100.0),
                tokens_generated_total: prom(&text, "vllm:generation_tokens_total"),
                ..Default::default()
            };
        }
    }
    st.detail = format!("OpenAI-compatible API · {} models served", st.models.len());
    Ok(())
}

/// Ask Ollama to evict a model from memory (keep_alive = 0).
pub async fn ollama_unload(ep: &AiEndpoint, model: &str) -> Result<(), String> {
    if ep.kind != AiKind::Ollama {
        return Err("model unloading is currently implemented for Ollama only".into());
    }
    let base = validate_url(ep)?;
    let r = client()
        .post(format!("{base}/api/generate"))
        .json(&serde_json::json!({ "model": model, "keep_alive": 0 }))
        .send()
        .await
        .map_err(|e| short_err(&e))?;
    if r.status().is_success() {
        Ok(())
    } else {
        Err(format!("HTTP {}", r.status().as_u16()))
    }
}

/// Map a process name to the AI runtime it belongs to (for resource attribution).
pub fn classify_process(name: &str) -> Option<&'static str> {
    let n = name.to_ascii_lowercase();
    if n.contains("ollama") {
        Some("ollama")
    } else if n.starts_with("llama-server") || n.starts_with("llama-cli") || n.starts_with("llama-")
    {
        Some("llamacpp")
    } else if n.contains("lm studio")
        || n.starts_with("lms")
        || n.contains("lmstudio")
        || n.contains("llmworker")
    {
        Some("lmstudio")
    } else if n.contains("vllm") {
        Some("vllm")
    } else if n.contains("koboldcpp")
        || n.contains("localai")
        || n.starts_with("jan")
        || n.contains("text-generation")
    {
        Some("other")
    } else {
        None
    }
}

/// Default ports scanned by "Discover".
pub fn discovery_candidates() -> Vec<AiEndpoint> {
    let mut v = default_endpoints();
    v.push(AiEndpoint {
        id: "koboldcpp".into(),
        name: "KoboldCpp".into(),
        kind: AiKind::OpenAi,
        url: "http://127.0.0.1:5001".into(),
        enabled: true,
        api_key: None,
        allow_remote: false,
    });
    v.push(AiEndpoint {
        id: "jan".into(),
        name: "Jan".into(),
        kind: AiKind::OpenAi,
        url: "http://127.0.0.1:1337".into(),
        enabled: true,
        api_key: None,
        allow_remote: false,
    });
    v
}
