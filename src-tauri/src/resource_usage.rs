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

#[derive(Serialize)]
#[serde(rename_all = "lowercase")]
enum MemoryKind {
    #[cfg(target_os = "linux")]
    Pss,
    Rss,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResourceUsage {
    cpu_percent: Option<f32>,
    memory_bytes: u64,
    memory_kind: MemoryKind,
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
        let (memory_bytes, memory_kind) = memory_usage(processes);
        Some(ResourceUsage {
            cpu_percent,
            memory_bytes,
            memory_kind,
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

fn memory_usage<'a>(processes: impl Iterator<Item = &'a Process> + Clone) -> (u64, MemoryKind) {
    #[cfg(target_os = "linux")]
    {
        let pss = processes
            .clone()
            .filter(|process| process.memory() > 0)
            .try_fold(0, |sum, process| {
                pss_bytes(process.pid()).map(|bytes| sum + bytes)
            });
        if let Some(bytes) = pss.filter(|bytes| *bytes > 0) {
            return (bytes, MemoryKind::Pss);
        }
    }
    (processes.map(Process::memory).sum(), MemoryKind::Rss)
}

#[cfg(target_os = "linux")]
fn pss_bytes(pid: Pid) -> Option<u64> {
    let report = std::fs::read_to_string(format!("/proc/{pid}/smaps_rollup")).ok()?;
    let pss = report.lines().find_map(|line| line.strip_prefix("Pss:"))?;
    let kib: u64 = pss.split_whitespace().next()?.parse().ok()?;
    Some(kib * 1024)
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
