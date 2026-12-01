//! System Integrity: lightweight, explainable resource-security heuristics
//! (DFIR-style triage). This is not an antivirus — findings are leads.

use crate::model::*;
use crate::platform;
use crate::state::Shared;
use std::collections::HashMap;
use std::path::Path;

fn finding(
    id: String,
    sev: &str,
    cat: &str,
    title: String,
    detail: String,
    sug: &str,
    pid: Option<u32>,
) -> Finding {
    Finding {
        id,
        severity: sev.into(),
        category: cat.into(),
        title,
        detail,
        suggestion: Some(sug.into()),
        pid,
    }
}

pub fn scan(shared: &Shared) -> Vec<Finding> {
    let mut out = Vec::new();
    let Some(s) = shared.latest() else { return out };
    let by_pid: HashMap<u32, &ProcSnap> = s.processes.iter().map(|p| (p.pid, p)).collect();

    let temp_markers: Vec<String> = {
        let mut v = vec![std::env::temp_dir().to_string_lossy().to_lowercase()];
        if cfg!(unix) {
            v.extend(["/tmp/".into(), "/dev/shm/".into(), "/var/tmp/".into()]);
        }
        v.push("\\downloads\\".into());
        v.push("/downloads/".into());
        v
    };

    for p in &s.processes {
        let Some(exe) = &p.exe else { continue };
        let lexe = exe.to_lowercase();
        // deleted / replaced binary still running
        if lexe.ends_with(" (deleted)")
            || (!exe.is_empty() && !Path::new(exe).exists() && !lexe.starts_with('['))
        {
            out.push(finding(
                format!("deleted-{}", p.pid),
                "warning",
                "Process",
                format!("{} runs from a missing executable", p.name),
                format!("PID {} · {}", p.pid, exe),
                "Common after updates; also a classic fileless/anti-forensics trait. Verify the parent and network activity.",
                Some(p.pid),
            ));
        }
        if temp_markers
            .iter()
            .any(|m| !m.is_empty() && lexe.contains(m.as_str()))
        {
            out.push(finding(
                format!("tempexec-{}", p.pid),
                "warning",
                "Process",
                format!("{} executes from a temporary/download location", p.name),
                format!("PID {} · {}", p.pid, exe),
                "Installers do this legitimately; persistent background processes from temp paths deserve review.",
                Some(p.pid),
            ));
        }
    }

    // Windows: system process masquerading and parent anomalies
    if cfg!(windows) {
        let expect_sys32 = [
            "svchost.exe",
            "lsass.exe",
            "csrss.exe",
            "winlogon.exe",
            "services.exe",
            "smss.exe",
            "wininit.exe",
            "taskhostw.exe",
            "spoolsv.exe",
        ];
        let expected_parent: HashMap<&str, &str> = [
            ("lsass.exe", "wininit.exe"),
            ("services.exe", "wininit.exe"),
            ("svchost.exe", "services.exe"),
        ]
        .into_iter()
        .collect();
        let mut lsass = 0;
        for p in &s.processes {
            let n = p.name.to_lowercase();
            if n == "lsass.exe" {
                lsass += 1;
            }
            if expect_sys32.contains(&n.as_str()) {
                if let Some(exe) = &p.exe {
                    let l = exe.to_lowercase();
                    if !l.contains("\\windows\\system32\\") && !l.contains("\\windows\\syswow64\\")
                    {
                        out.push(finding(
                            format!("masq-{}", p.pid),
                            "critical",
                            "Masquerading",
                            format!("{} outside System32", p.name),
                            format!("PID {} · {}", p.pid, exe),
                            "A system process name in a non-system path is a strong masquerading indicator — investigate immediately.",
                            Some(p.pid),
                        ));
                    }
                }
            }
            if let (Some(exp), Some(pp)) = (
                expected_parent.get(n.as_str()),
                p.ppid.and_then(|x| by_pid.get(&x)),
            ) {
                if pp.name.to_lowercase() != *exp {
                    out.push(finding(
                        format!("parent-{}", p.pid),
                        "warning",
                        "Process tree",
                        format!("Unusual parent for {}", p.name),
                        format!("PID {} parent is {} (PID {}), expected {exp}", p.pid, pp.name, pp.pid),
                        "Check for process injection / hollowing; correlate with EDR or Sysmon logs.",
                        Some(p.pid),
                    ));
                }
            }
        }
        if lsass > 1 {
            out.push(finding(
                "lsass-multi".into(),
                "critical",
                "Masquerading",
                format!("{lsass} lsass.exe instances"),
                "Windows runs exactly one LSASS.".into(),
                "Treat as a potential credential-theft indicator.",
                None,
            ));
        }
    }

    // Process explosion (fork-bomb / runaway spawner)
    let mut counts: HashMap<&str, usize> = HashMap::new();
    for p in &s.processes {
        *counts.entry(p.name.as_str()).or_default() += 1;
    }
    for (name, c) in counts {
        let common = [
            "chrome",
            "msedge",
            "firefox",
            "code",
            "svchost",
            "electron",
            "kworker",
            "conhost",
            "runtimebroker",
            "brave",
            "teams",
            "slack",
            "discord",
            "cursor",
            "steamwebhelper",
        ];
        if c > 60 && !common.iter().any(|x| name.to_lowercase().contains(x)) {
            out.push(finding(
                format!("spawn-{name}"),
                "warning",
                "Process",
                format!("{c} instances of {name}"),
                "Unusually many instances of one executable.".into(),
                "Could be a runaway spawner or worker pool misconfiguration.",
                None,
            ));
        }
    }

    // Exposed AI endpoints (listening on all interfaces)
    let ai_ports: [(u16, &str); 6] = [
        (11434, "Ollama"),
        (8080, "llama.cpp"),
        (1234, "LM Studio"),
        (8000, "vLLM"),
        (5001, "KoboldCpp"),
        (1337, "Jan"),
    ];
    if let Ok(conns) = platform::connections() {
        for c in conns.iter().filter(|c| {
            c.state.eq_ignore_ascii_case("LISTEN") || c.state.eq_ignore_ascii_case("LISTENING")
        }) {
            let port: u16 = c
                .local
                .rsplit(':')
                .next()
                .and_then(|p| p.parse().ok())
                .unwrap_or(0);
            let host = c.local.rsplit_once(':').map(|(h, _)| h).unwrap_or("");
            let wildcard = matches!(host, "0.0.0.0" | "*" | "[::]" | "::" | "[::0]");
            if let Some((_, svc)) = ai_ports.iter().find(|(p, _)| *p == port) {
                if wildcard {
                    let owner = c
                        .pid
                        .and_then(|p| by_pid.get(&p))
                        .map(|p| p.name.clone())
                        .unwrap_or("unknown".into());
                    out.push(finding(
                        format!("ai-exposed-{port}"),
                        "warning",
                        "AI exposure",
                        format!("{svc} port {port} listens on all interfaces"),
                        format!("{} · owner {owner}", c.local),
                        "Local model APIs have no authentication. Bind to 127.0.0.1 (e.g. OLLAMA_HOST=127.0.0.1) or front it with an authenticating proxy.",
                        c.pid,
                    ));
                }
            }
        }
    } else {
        out.push(finding(
            "conn-unavailable".into(),
            "info",
            "Coverage",
            "Socket table unavailable".into(),
            "Listening-port checks were skipped.".into(),
            "Run elevated for full socket ownership on some systems.",
            None,
        ));
    }

    if !platform::is_elevated() {
        out.push(finding(
            "coverage-user".into(),
            "info",
            "Coverage",
            "Running without administrator rights".into(),
            "Executable paths and sockets of other users' / system processes may be hidden.".into(),
            "Elevate for a complete integrity sweep.",
            None,
        ));
    }
    out.sort_by_key(|x| match x.severity.as_str() {
        "critical" => 0,
        "warning" => 1,
        _ => 2,
    });
    out
}
