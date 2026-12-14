use serde::Serialize;
use std::sync::Mutex;
use sysinfo::{Pid, Process, ProcessRefreshKind, ProcessesToUpdate, System};
use tauri::Manager;

#[derive(Default)]
pub struct ResourceMonitor(Mutex<Option<Sampler>>);

struct Sampler {
    system: System,
    has_sample: bool,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
enum MemoryKind {
    #[cfg(target_os = "linux")]
    Pss,
    Rss,
}

#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
struct MemoryBreakdown {
    vanta_bytes: u64,
    webview_bytes: u64,
}

impl MemoryBreakdown {
    fn add(&mut self, is_vanta: bool, bytes: u64) {
        if is_vanta {
            self.vanta_bytes += bytes;
        } else {
            self.webview_bytes += bytes;
        }
    }

    fn total(&self) -> u64 {
        self.vanta_bytes + self.webview_bytes
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResourceUsage {
    cpu_percent: Option<f32>,
    memory_bytes: u64,
    memory_kind: MemoryKind,
    memory_breakdown: MemoryBreakdown,
}

impl Sampler {
    fn new() -> Self {
        // Monitor tidak perlu menyimpan file /proc terbuka untuk semua proses di sistem.
        #[cfg(target_os = "linux")]
        sysinfo::set_open_files_limit(0);
        Self {
            system: System::new(),
            has_sample: false,
        }
    }

    fn sample(&mut self) -> Option<ResourceUsage> {
        let root = Pid::from_u32(std::process::id());
        let refresh = ProcessRefreshKind::nothing()
            .without_tasks()
            .with_cpu()
            .with_memory();
        // Satu pembacaan per interval menjaga selisih waktu CPU antar-sampel.
        self.system
            .refresh_processes_specifics(ProcessesToUpdate::All, true, refresh);
        self.system.process(root)?;
        let processes = self.system.processes().values().filter(|process| {
            process.pid() == root
                || (is_webview(process) && belongs_to(&self.system, process, root))
        });
        let cpu_percent = self
            .has_sample
            .then(|| processes.clone().map(Process::cpu_usage).sum());
        self.has_sample = true;
        let (memory_breakdown, memory_kind) = memory_usage(
            processes.map(|process| (process.pid(), process.memory())),
            root,
            #[cfg(target_os = "linux")]
            pss_bytes,
        );
        Some(ResourceUsage {
            cpu_percent,
            memory_bytes: memory_breakdown.total(),
            memory_kind,
            memory_breakdown,
        })
    }
}

fn is_webview(process: &Process) -> bool {
    let name = process.name().to_string_lossy();
    #[cfg(windows)]
    return name.eq_ignore_ascii_case("msedgewebview2.exe");
    #[cfg(not(windows))]
    return name.starts_with("WebKit") || name.starts_with("com.apple.WebKit.");
}

fn belongs_to<'a>(system: &'a System, mut process: &'a Process, root: Pid) -> bool {
    while let Some(parent) = process.parent().and_then(|pid| system.process(pid)) {
        // PID induk lama bisa dipakai kembali setelah proses induk keluar.
        if parent.pid() == process.pid() || parent.start_time() > process.start_time() {
            return false;
        }
        if parent.pid() == root {
            return true;
        }
        process = parent;
    }
    false
}

fn memory_usage(
    processes: impl Iterator<Item = (Pid, u64)>,
    root: Pid,
    #[cfg(target_os = "linux")] pss_for: impl Fn(Pid) -> Option<u64>,
) -> (MemoryBreakdown, MemoryKind) {
    let mut rss = MemoryBreakdown::default();
    #[cfg(target_os = "linux")]
    let mut pss = Some(MemoryBreakdown::default());

    for (pid, rss_bytes) in processes {
        let is_vanta = pid == root;
        rss.add(is_vanta, rss_bytes);
        #[cfg(target_os = "linux")]
        if rss_bytes > 0 {
            pss = pss.and_then(|mut breakdown| {
                breakdown.add(is_vanta, pss_for(pid)?);
                Some(breakdown)
            });
        }
    }

    #[cfg(target_os = "linux")]
    if let Some(breakdown) = pss.filter(|breakdown| breakdown.total() > 0) {
        return (breakdown, MemoryKind::Pss);
    }
    (rss, MemoryKind::Rss)
}

#[cfg(target_os = "linux")]
fn pss_bytes(pid: Pid) -> Option<u64> {
    let report = std::fs::read_to_string(format!("/proc/{pid}/smaps_rollup")).ok()?;
    let pss = report.lines().find_map(|line| line.strip_prefix("Pss:"))?;
    let kib: u64 = pss.split_whitespace().next()?.parse().ok()?;
    Some(kib * 1024)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "linux")]
    #[test]
    fn memory_usage_sums_pss_for_vanta_and_webviews() {
        let root = Pid::from_u32(1);
        let webview = Pid::from_u32(2);
        let other_webview = Pid::from_u32(3);
        let empty_webview = Pid::from_u32(4);
        let processes = [
            (root, 80),
            (webview, 50),
            (other_webview, 35),
            (empty_webview, 0),
        ];

        let (breakdown, kind) = memory_usage(processes.into_iter(), root, |pid| {
            assert_ne!(pid, empty_webview);
            Some(if pid == root { 60 } else { 20 })
        });

        assert_eq!(kind, MemoryKind::Pss);
        assert_eq!(breakdown.vanta_bytes, 60);
        assert_eq!(breakdown.webview_bytes, 40);
        assert_eq!(breakdown.total(), 100);
    }

    #[test]
    fn memory_usage_uses_rss_for_both_groups_when_pss_is_unavailable() {
        let root = Pid::from_u32(1);
        let webview = Pid::from_u32(2);
        let other_webview = Pid::from_u32(3);
        let processes = [(root, 80), (webview, 50), (other_webview, 35)];

        let (breakdown, kind) = memory_usage(
            processes.into_iter(),
            root,
            #[cfg(target_os = "linux")]
            |pid| (pid == root).then_some(60),
        );

        assert_eq!(kind, MemoryKind::Rss);
        assert_eq!(breakdown.vanta_bytes, 80);
        assert_eq!(breakdown.webview_bytes, 85);
        assert_eq!(breakdown.total(), 165);
    }

    #[test]
    fn memory_usage_reports_zero_for_absent_webviews() {
        let root = Pid::from_u32(1);
        let (breakdown, kind) = memory_usage(
            [(root, 80)].into_iter(),
            root,
            #[cfg(target_os = "linux")]
            |_| Some(0),
        );

        assert_eq!(kind, MemoryKind::Rss);
        assert_eq!(breakdown.vanta_bytes, 80);
        assert_eq!(breakdown.webview_bytes, 0);
        assert_eq!(breakdown.total(), 80);
    }
}

#[tauri::command]
pub async fn resource_usage(window: tauri::WebviewWindow) -> Option<ResourceUsage> {
    if !window.is_visible().unwrap_or(false) || window.is_minimized().unwrap_or(false) {
        return None;
    }
    let app = window.app_handle().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let monitor = app.state::<ResourceMonitor>();
        let mut sampler = monitor.0.lock().ok()?;
        sampler.get_or_insert_with(Sampler::new).sample()
    })
    .await
    .ok()
    .flatten()
}

// ---- MCP `vanta-resources`: rincian resource Vanta untuk agent. ----

pub const INSTRUCTIONS: &str = "Resource Vanta (CPU dan RAM). resource_usage: CPU dan memori proses Vanta, WebView, dan semua proses turunannya (agent, terminal), plus thread tersibuk di Linux. ui_activity: aktivitas UI Vanta (animasi yang berjalan, frame per detik, task panjang, jumlah elemen DOM, timer). Pakai keduanya untuk mencari penyebab CPU atau RAM tinggi.";

pub fn tools() -> serde_json::Value {
    let seconds = serde_json::json!({ "seconds": { "type": "number", "description": "Lama pengukuran dalam detik (1–30, default 3)." } });
    serde_json::json!([
        { "name": "resource_usage", "description": "CPU (%) dan memori (PSS/RSS) Vanta, WebView, dan proses turunannya, diurutkan dari CPU tertinggi. Di Linux juga thread tersibuk. Gunakan bersama ui_activity.", "inputSchema": { "type": "object", "properties": seconds } },
        { "name": "ui_activity", "description": "Ukur aktivitas UI Vanta selama beberapa detik: animasi CSS yang berjalan (dan elemennya), frame per detik, task panjang JavaScript, jumlah elemen DOM, dan jumlah timer yang dipasang.", "inputSchema": { "type": "object", "properties": seconds } },
    ])
}

pub fn call_tool(app: &tauri::AppHandle, name: &str, args: serde_json::Value) -> serde_json::Value {
    let secs = args["seconds"].as_f64().unwrap_or(3.0).clamp(1.0, 30.0);
    let text = |t: String, err: bool| serde_json::json!({ "content": [{ "type": "text", "text": t }], "isError": err });
    match name {
        "resource_usage" => text(serde_json::to_string_pretty(&detail(secs)).unwrap_or_default(), false),
        "ui_activity" => crate::browser::ask_ui(app, "ui-activity", serde_json::json!({ "seconds": secs })),
        _ => text(format!("Tool tidak dikenal: {name}"), true),
    }
}

fn mib(bytes: u64) -> f64 {
    (bytes as f64 / 1048576.0 * 10.0).round() / 10.0
}

/// Proses Vanta dan semua turunannya, dengan CPU yang diukur selama `secs` detik.
fn detail(secs: f64) -> serde_json::Value {
    let root = Pid::from_u32(std::process::id());
    let mut system = System::new();
    let refresh = ProcessRefreshKind::nothing().without_tasks().with_cpu().with_memory().with_cmd(sysinfo::UpdateKind::OnlyIfNotSet);
    system.refresh_processes_specifics(ProcessesToUpdate::All, true, refresh);
    #[cfg(target_os = "linux")]
    let before = thread_times(&system, root);
    std::thread::sleep(std::time::Duration::from_secs_f64(secs.max(sysinfo::MINIMUM_CPU_UPDATE_INTERVAL.as_secs_f64())));
    system.refresh_processes_specifics(ProcessesToUpdate::All, true, refresh);

    let mut rows: Vec<_> = system
        .processes()
        .values()
        .filter(|p| p.pid() == root || belongs_to(&system, p, root))
        .map(|p| {
            #[cfg(target_os = "linux")]
            let (mem, kind) = pss_bytes(p.pid()).map(|b| (b, "pss")).unwrap_or((p.memory(), "rss"));
            #[cfg(not(target_os = "linux"))]
            let (mem, kind) = (p.memory(), "rss");
            let cmd = p.cmd().iter().map(|c| c.to_string_lossy()).collect::<Vec<_>>().join(" ");
            let footer = p.pid() == root || is_webview(p);
            (p.cpu_usage(), mem, footer, serde_json::json!({
                "pid": p.pid().as_u32(),
                "parent": p.parent().map(|x| x.as_u32()),
                "name": p.name().to_string_lossy(),
                "cpuPercent": (p.cpu_usage() * 10.0).round() / 10.0,
                "memoryMiB": mib(mem),
                "memoryKind": kind,
                "command": cmd.chars().take(160).collect::<String>(),
            }))
        })
        .collect();
    rows.sort_by(|a, b| b.0.total_cmp(&a.0));
    let sum = |footer: bool| rows.iter().filter(|r| !footer || r.2).fold((0.0f32, 0u64), |(c, m), r| (c + r.0, m + r.1));
    let (app_cpu, app_mem) = sum(true);
    let (all_cpu, all_mem) = sum(false);
    let mut out = serde_json::json!({
        "seconds": secs,
        "vantaAndWebview": { "cpuPercent": (app_cpu * 10.0).round() / 10.0, "memoryMiB": mib(app_mem), "note": "Proses yang sama dengan footer Vanta. Bagi persentase CPU dengan 100 untuk mendapat nilai dalam core." },
        "withDescendants": { "cpuPercent": (all_cpu * 10.0).round() / 10.0, "memoryMiB": mib(all_mem), "processes": rows.len() },
        "processes": rows.iter().take(25).map(|r| r.3.clone()).collect::<Vec<_>>(),
    });
    #[cfg(target_os = "linux")]
    {
        out["busyThreads"] = busy_threads(&system, root, before, secs);
    }
    out
}

/// Waktu CPU (tick) tiap thread milik Vanta dan WebView, dari /proc.
#[cfg(target_os = "linux")]
fn thread_times(system: &System, root: Pid) -> std::collections::HashMap<(u32, u32), u64> {
    let mut map = std::collections::HashMap::new();
    for p in system.processes().values().filter(|p| p.pid() == root || (is_webview(p) && belongs_to(system, p, root))) {
        let pid = p.pid().as_u32();
        let Ok(dir) = std::fs::read_dir(format!("/proc/{pid}/task")) else { continue };
        for tid in dir.flatten().filter_map(|e| e.file_name().to_str()?.parse::<u32>().ok()) {
            let Ok(stat) = std::fs::read_to_string(format!("/proc/{pid}/task/{tid}/stat")) else { continue };
            // Field setelah ")" agar nama thread berspasi tidak menggeser kolom.
            let Some(rest) = stat.rsplit_once(')').map(|x| x.1) else { continue };
            let f: Vec<&str> = rest.split_whitespace().collect();
            let ticks = f.get(11).and_then(|x| x.parse::<u64>().ok()).unwrap_or(0) + f.get(12).and_then(|x| x.parse::<u64>().ok()).unwrap_or(0);
            map.insert((pid, tid), ticks);
        }
    }
    map
}

#[cfg(target_os = "linux")]
fn busy_threads(system: &System, root: Pid, before: std::collections::HashMap<(u32, u32), u64>, secs: f64) -> serde_json::Value {
    let hz = unsafe { libc::sysconf(libc::_SC_CLK_TCK) }.max(1) as f64;
    let mut rows: Vec<(f64, serde_json::Value)> = thread_times(system, root)
        .into_iter()
        .filter_map(|((pid, tid), now)| {
            let pct = now.saturating_sub(*before.get(&(pid, tid))?) as f64 / hz / secs * 100.0;
            (pct >= 1.0).then(|| {
                let name = std::fs::read_to_string(format!("/proc/{pid}/task/{tid}/comm")).unwrap_or_default();
                let process = system.process(Pid::from_u32(pid)).map(|p| p.name().to_string_lossy().into_owned()).unwrap_or_default();
                (pct, serde_json::json!({ "process": process, "pid": pid, "tid": tid, "thread": name.trim(), "cpuPercent": (pct * 10.0).round() / 10.0 }))
            })
        })
        .collect();
    rows.sort_by(|a, b| b.0.total_cmp(&a.0));
    serde_json::json!(rows.into_iter().take(15).map(|r| r.1).collect::<Vec<_>>())
}
