//! GPU telemetry providers.
//! * NVIDIA — NVML loaded dynamically at runtime (Windows + Linux), no CUDA SDK needed.
//! * AMD    — Linux amdgpu sysfs.
//! * Apple  — IOAccelerator statistics via `ioreg` (macOS).
//!
//! Anything a provider cannot read stays `None` and is shown as N/A.

#[allow(unused_imports)]
use crate::model::{GpuProc, GpuSnap};

pub struct GpuCollector {
    #[cfg(any(windows, target_os = "linux"))]
    nvml: Option<nvml_wrapper::Nvml>,
    pub status: String,
}

impl GpuCollector {
    pub fn new() -> Self {
        #[cfg(any(windows, target_os = "linux"))]
        {
            match nvml_wrapper::Nvml::init() {
                Ok(n) => {
                    let ver = n.sys_driver_version().unwrap_or_default();
                    GpuCollector {
                        nvml: Some(n),
                        status: format!("NVML online · driver {ver}"),
                    }
                }
                Err(e) => GpuCollector {
                    nvml: None,
                    status: format!("NVML unavailable ({e})"),
                },
            }
        }
        #[cfg(not(any(windows, target_os = "linux")))]
        {
            GpuCollector {
                status: "Apple GPU via IOAccelerator".into(),
            }
        }
    }

    pub fn collect(&mut self) -> Vec<GpuSnap> {
        #[allow(unused_mut)]
        let mut out: Vec<GpuSnap> = Vec::new();
        #[cfg(any(windows, target_os = "linux"))]
        if let Some(n) = &self.nvml {
            out.extend(nvidia(n));
        }
        #[cfg(target_os = "linux")]
        out.extend(amd_sysfs(out.len() as u32));
        #[cfg(target_os = "macos")]
        out.extend(apple());
        out
    }
}

#[cfg(any(windows, target_os = "linux"))]
fn nvidia(n: &nvml_wrapper::Nvml) -> Vec<GpuSnap> {
    use nvml_wrapper::enum_wrappers::device::{Clock, TemperatureSensor};
    use nvml_wrapper::enums::device::UsedGpuMemory;
    let mut v = Vec::new();
    let count = n.device_count().unwrap_or(0);
    for i in 0..count {
        let Ok(d) = n.device_by_index(i) else {
            continue;
        };
        let util = d.utilization_rates().ok();
        let mem = d.memory_info().ok();
        let mut procs: Vec<GpuProc> = Vec::new();
        let conv = |u: &UsedGpuMemory| match u {
            UsedGpuMemory::Used(b) => Some(*b),
            UsedGpuMemory::Unavailable => None,
        };
        if let Ok(ps) = d.running_compute_processes() {
            procs.extend(ps.iter().map(|p| GpuProc {
                pid: p.pid,
                vram: conv(&p.used_gpu_memory),
                kind: "compute".into(),
            }));
        }
        if let Ok(ps) = d.running_graphics_processes() {
            for p in ps {
                if !procs.iter().any(|x| x.pid == p.pid) {
                    procs.push(GpuProc {
                        pid: p.pid,
                        vram: conv(&p.used_gpu_memory),
                        kind: "graphics".into(),
                    });
                }
            }
        }
        v.push(GpuSnap {
            index: i,
            vendor: "NVIDIA".into(),
            name: d.name().unwrap_or_else(|_| "NVIDIA GPU".into()),
            util: util.as_ref().map(|u| u.gpu as f32),
            mem_util: util.as_ref().map(|u| u.memory as f32),
            vram_used: mem.as_ref().map(|m| m.used),
            vram_total: mem.as_ref().map(|m| m.total),
            temp: d.temperature(TemperatureSensor::Gpu).ok().map(|t| t as f32),
            power_w: d.power_usage().ok().map(|p| p as f32 / 1000.0),
            power_limit_w: d.enforced_power_limit().ok().map(|p| p as f32 / 1000.0),
            clock_core_mhz: d.clock_info(Clock::Graphics).ok(),
            clock_mem_mhz: d.clock_info(Clock::Memory).ok(),
            fan_pct: d.fan_speed(0).ok(),
            pstate: d.performance_state().ok().map(|p| format!("{p:?}")),
            encoder: d.encoder_utilization().ok().map(|e| e.utilization),
            decoder: d.decoder_utilization().ok().map(|e| e.utilization),
            processes: procs,
        });
    }
    v
}

#[cfg(target_os = "linux")]
fn amd_sysfs(start: u32) -> Vec<GpuSnap> {
    use std::fs;
    let read_u64 = |p: &std::path::Path| {
        fs::read_to_string(p)
            .ok()
            .and_then(|s| s.trim().parse::<u64>().ok())
    };
    let mut v = Vec::new();
    let Ok(rd) = fs::read_dir("/sys/class/drm") else {
        return v;
    };
    let mut cards: Vec<_> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            let n = p
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            n.starts_with("card") && !n.contains('-')
        })
        .collect();
    cards.sort();
    for card in cards {
        let dev = card.join("device");
        let vendor = fs::read_to_string(dev.join("vendor")).unwrap_or_default();
        if vendor.trim() != "0x1002" {
            continue;
        }
        let hw = fs::read_dir(dev.join("hwmon"))
            .ok()
            .and_then(|mut r| r.next())
            .and_then(|e| e.ok())
            .map(|e| e.path());
        let temp = hw
            .as_ref()
            .and_then(|h| read_u64(&h.join("temp1_input")))
            .map(|t| t as f32 / 1000.0);
        let power = hw
            .as_ref()
            .and_then(|h| {
                read_u64(&h.join("power1_average")).or_else(|| read_u64(&h.join("power1_input")))
            })
            .map(|p| p as f32 / 1_000_000.0);
        let plimit = hw
            .as_ref()
            .and_then(|h| read_u64(&h.join("power1_cap")))
            .map(|p| p as f32 / 1_000_000.0);
        v.push(GpuSnap {
            index: start + v.len() as u32,
            vendor: "AMD".into(),
            name: fs::read_to_string(dev.join("product_name"))
                .map(|s| s.trim().to_string())
                .unwrap_or_else(|_| {
                    format!(
                        "AMD GPU ({})",
                        card.file_name().unwrap_or_default().to_string_lossy()
                    )
                }),
            util: read_u64(&dev.join("gpu_busy_percent")).map(|x| x as f32),
            mem_util: read_u64(&dev.join("mem_busy_percent")).map(|x| x as f32),
            vram_used: read_u64(&dev.join("mem_info_vram_used")),
            vram_total: read_u64(&dev.join("mem_info_vram_total")),
            temp,
            power_w: power,
            power_limit_w: plimit,
            ..Default::default()
        });
    }
    v
}

#[cfg(target_os = "macos")]
fn apple() -> Vec<GpuSnap> {
    use crate::platform::run_capture;
    use std::time::Duration;
    let Some(out) = run_capture(
        "ioreg",
        &["-r", "-d", "1", "-w", "0", "-c", "IOAccelerator"],
        Duration::from_secs(3),
    ) else {
        return vec![];
    };
    let num = |key: &str| -> Option<u64> {
        let i = out.find(&format!("\"{key}\"="))?;
        out[i + key.len() + 3..]
            .chars()
            .take_while(|c| c.is_ascii_digit())
            .collect::<String>()
            .parse()
            .ok()
    };
    let model = out
        .find("\"model\" = ")
        .and_then(|i| out[i + 10..].split('"').nth(1).map(|s| s.to_string()))
        .or_else(|| {
            out.find("\"IOGLBundleName\" = \"").map(|i| {
                out[i + 20..]
                    .split('"')
                    .next()
                    .unwrap_or("Apple GPU")
                    .to_string()
            })
        })
        .unwrap_or_else(|| "Apple GPU".into());
    vec![GpuSnap {
        index: 0,
        vendor: "Apple".into(),
        name: model,
        util: num("Device Utilization %").map(|x| x as f32),
        vram_used: num("In use system memory"),
        vram_total: None,
        ..Default::default()
    }]
}
