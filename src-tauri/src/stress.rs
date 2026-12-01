//! System Stress Lab — bounded, cancellable load generators.
//! Limits: ≤ 120 s, memory ≤ 50% of currently available RAM (max 16 GB).

use crate::model::now_ms;
use crate::state::{Shared, StressResult};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub fn start(
    shared: Arc<Shared>,
    kind: String,
    threads: usize,
    seconds: u64,
    mb: u64,
) -> Result<(), String> {
    let seconds = seconds.clamp(5, 120);
    let logical = shared
        .host
        .read()
        .map(|h| h.logical_cores)
        .unwrap_or(1)
        .max(1);
    let threads = threads.clamp(1, logical);
    let stop = Arc::new(AtomicBool::new(false));
    {
        let mut st = shared.stress.lock().map_err(|_| "lock")?;
        if st.running {
            return Err("a stress test is already running".into());
        }
        st.running = true;
        st.kind = kind.clone();
        st.started_ms = now_ms();
        st.duration_s = seconds;
        st.stop = Some(stop.clone());
    }
    let mb = if kind == "memory" {
        let avail = shared.latest().map(|s| s.memory.available).unwrap_or(0) / 1048576;
        let cap = (avail / 2).min(16384);
        if cap < 64 {
            if let Ok(mut st) = shared.stress.lock() {
                st.running = false;
            }
            return Err("not enough available memory for a safe test".into());
        }
        mb.clamp(64, cap)
    } else {
        0
    };
    shared.event(
        "warning",
        "stress",
        format!(
            "{kind} stress started: {threads} threads, {seconds} s{}",
            if mb > 0 {
                format!(", {mb} MB")
            } else {
                String::new()
            }
        ),
    );
    std::thread::spawn(move || {
        let t0 = Instant::now();
        let deadline = t0 + Duration::from_secs(seconds);
        let (score, unit) = if kind == "memory" {
            memory_test(mb, deadline, &stop)
        } else {
            cpu_test(threads, deadline, &stop)
        };
        let secs = t0.elapsed().as_secs_f64();
        let (avg_cpu, peak_temp) = shared
            .history
            .lock()
            .map(|h| {
                let n = (secs as usize).max(1);
                let pts: Vec<_> = h.iter().rev().take(n).collect();
                let avg = if pts.is_empty() {
                    None
                } else {
                    Some(pts.iter().map(|p| p.cpu).sum::<f32>() / pts.len() as f32)
                };
                let pk = pts
                    .iter()
                    .filter_map(|p| p.temp)
                    .fold(None, |m: Option<f32>, t| Some(m.map_or(t, |m| m.max(t))));
                (avg, pk)
            })
            .unwrap_or((None, None));
        let res = StressResult {
            kind: kind.clone(),
            threads,
            seconds: secs,
            score,
            unit,
            avg_cpu,
            peak_temp,
            note: if stop.load(Ordering::Relaxed) {
                "stopped by user".into()
            } else {
                "completed".into()
            },
        };
        shared.event(
            "info",
            "stress",
            format!("{kind} stress finished: {:.1} {}", res.score, res.unit),
        );
        if let Ok(mut st) = shared.stress.lock() {
            st.running = false;
            st.stop = None;
            st.last = Some(res);
        }
    });
    Ok(())
}

fn cpu_test(threads: usize, deadline: Instant, stop: &Arc<AtomicBool>) -> (f64, String) {
    let total = Arc::new(AtomicU64::new(0));
    let t0 = Instant::now();
    let hs: Vec<_> = (0..threads)
        .map(|i| {
            let total = total.clone();
            let stop = stop.clone();
            std::thread::spawn(move || {
                let mut x = 1.000_001f64 + i as f64;
                let mut n = 0u64;
                while Instant::now() < deadline && !stop.load(Ordering::Relaxed) {
                    for _ in 0..200_000 {
                        x = (x * 1.000_000_7).sqrt() + 0.5;
                    }
                    n += 1;
                }
                std::hint::black_box(x);
                total.fetch_add(n, Ordering::Relaxed);
            })
        })
        .collect();
    for h in hs {
        let _ = h.join();
    }
    let secs = t0.elapsed().as_secs_f64().max(0.001);
    (
        total.load(Ordering::Relaxed) as f64 * 0.2 / secs,
        "M ops/s".into(),
    )
}

fn memory_test(mb: u64, deadline: Instant, stop: &Arc<AtomicBool>) -> (f64, String) {
    let n = (mb * 1048576 / 8) as usize;
    let mut buf: Vec<u64> = Vec::new();
    if buf.try_reserve_exact(n).is_err() {
        return (0.0, "allocation failed".into());
    }
    buf.resize(n, 1);
    let mut bytes = 0u128;
    let t0 = Instant::now();
    let mut pass = 0u64;
    while Instant::now() < deadline && !stop.load(Ordering::Relaxed) {
        pass += 1;
        for v in buf.iter_mut() {
            *v = v.wrapping_add(pass);
        }
        let s: u64 = buf.iter().fold(0u64, |a, v| a.wrapping_add(*v));
        std::hint::black_box(s);
        bytes += (n as u128) * 8 * 3; // read+write, then read
    }
    let secs = t0.elapsed().as_secs_f64().max(0.001);
    (
        bytes as f64 / secs / 1e9,
        format!("GB/s ({mb} MB working set)"),
    )
}

pub fn stop(shared: &Shared) {
    if let Ok(st) = shared.stress.lock() {
        if let Some(s) = &st.stop {
            s.store(true, Ordering::Relaxed);
        }
    }
}
