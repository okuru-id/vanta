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

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
struct VantaMemoryDetail {
    binary_bytes: u64,
    libraries_bytes: u64,
    heap_bytes: u64,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
struct WebviewMemory {
    name: String,
    bytes: u64,
}

#[derive(Debug, PartialEq, Eq, Serialize, Default)]
#[serde(rename_all = "camelCase")]
struct MemoryDetail {
    vanta: Option<VantaMemoryDetail>,
    webview: Vec<WebviewMemory>,
}

#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
struct MemoryBreakdown {
    vanta_bytes: u64,
    webview_bytes: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    detail: Option<MemoryDetail>,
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

#[derive(Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
struct DbSize {
    total_bytes: u64,
    main_bytes: u64,
    wal_bytes: u64,
    shm_bytes: u64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResourceUsage {
    cpu_percent: Option<f32>,
    memory_bytes: u64,
    memory_kind: MemoryKind,
    memory_breakdown: MemoryBreakdown,
    #[serde(skip_serializing_if = "Option::is_none")]
    db_size: Option<DbSize>,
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
            processes.map(|process| {
                (
                    process.pid(),
                    process.name().to_string_lossy().into_owned(),
                    process.memory(),
                )
            }),
            root,
            #[cfg(target_os = "linux")]
            pss_bytes,
            #[cfg(target_os = "linux")]
            vanta_memory_detail,
        );
        let db_size = db_size_at(&crate::db::db_path());
        Some(ResourceUsage {
            cpu_percent,
            memory_bytes: memory_breakdown.total(),
            memory_kind,
            memory_breakdown,
            db_size,
        })
    }
}

fn suffix_path(path: &std::path::Path, suffix: &str) -> std::path::PathBuf {
    let mut os = path.as_os_str().to_os_string();
    os.push(suffix);
    std::path::PathBuf::from(os)
}

fn db_size_at(path: &std::path::Path) -> Option<DbSize> {
    let main_bytes = std::fs::metadata(path).ok()?.len();
    let wal_bytes = std::fs::metadata(suffix_path(path, "-wal")).map(|m| m.len()).unwrap_or(0);
    let shm_bytes = std::fs::metadata(suffix_path(path, "-shm")).map(|m| m.len()).unwrap_or(0);
    Some(DbSize {
        total_bytes: main_bytes.saturating_add(wal_bytes).saturating_add(shm_bytes),
        main_bytes,
        wal_bytes,
        shm_bytes,
    })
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
    processes: impl Iterator<Item = (Pid, String, u64)>,
    root: Pid,
    #[cfg(target_os = "linux")] pss_for: impl Fn(Pid) -> Option<u64>,
    #[cfg(target_os = "linux")] vanta_detail_for: impl Fn(Pid) -> Option<VantaMemoryDetail>,
) -> (MemoryBreakdown, MemoryKind) {
    let processes: Vec<(Pid, String, u64)> = processes.collect();
    let mut rss = MemoryBreakdown::default();
    #[cfg(target_os = "linux")]
    let mut pss = Some(MemoryBreakdown::default());

    for (pid, _, rss_bytes) in &processes {
        let is_vanta = *pid == root;
        rss.add(is_vanta, *rss_bytes);
        #[cfg(target_os = "linux")]
        if *rss_bytes > 0 {
            pss = pss.and_then(|mut breakdown| {
                breakdown.add(is_vanta, pss_for(*pid)?);
                Some(breakdown)
            });
        }
    }

    #[cfg(target_os = "linux")]
    if let Some(breakdown) = pss.filter(|breakdown| breakdown.total() > 0) {
        let mut webview: Vec<_> = processes
            .iter()
            .filter(|(pid, _, rss_bytes)| *pid != root && *rss_bytes > 0)
            .map(|(pid, name, _)| WebviewMemory {
                name: webview_label(name),
                bytes: pss_for(*pid).unwrap_or(0),
            })
            .collect();
        webview.sort_by(|a, b| b.bytes.cmp(&a.bytes));
        let memory_breakdown = MemoryBreakdown {
            vanta_bytes: breakdown.vanta_bytes,
            webview_bytes: breakdown.webview_bytes,
            detail: Some(MemoryDetail {
                vanta: vanta_detail_for(root),
                webview,
            }),
        };
        return (memory_breakdown, MemoryKind::Pss);
    }
    (rss, MemoryKind::Rss)
}

/// Nama proses dari comm dipotong 15 karakter di Linux.
#[cfg(target_os = "linux")]
fn webview_label(name: &str) -> String {
    match name {
        "WebKitWebProces" | "WebKitWebProcess" => "WebProcess",
        "WebKitNetworkPr" | "WebKitNetworkProcess" => "NetworkProcess",
        _ => name,
    }
    .to_string()
}

/// Pecahan PSS proses utama: binari, library bersama, dan sisanya (heap + alokasi anonim).
#[cfg(target_os = "linux")]
fn vanta_memory_detail(pid: Pid) -> Option<VantaMemoryDetail> {
    let exe = std::fs::read_link(format!("/proc/{pid}/exe")).ok()?;
    let exe = exe.to_string_lossy().into_owned();
    let report = std::fs::read_to_string(format!("/proc/{pid}/smaps")).ok()?;
    let mut detail = VantaMemoryDetail {
        binary_bytes: 0,
        libraries_bytes: 0,
        heap_bytes: 0,
    };
    let mut path = "";
    for line in report.lines() {
        if let Some(rest) = line.strip_prefix("Pss:") {
            let kib: u64 = rest.split_whitespace().next()?.parse().ok()?;
            let bytes = kib * 1024;
            if path == exe {
                detail.binary_bytes += bytes;
            } else if path.contains(".so") {
                detail.libraries_bytes += bytes;
            } else {
                detail.heap_bytes += bytes;
            }
        } else if line.as_bytes().first().is_some_and(|c| c.is_ascii_hexdigit()) {
            path = line
                .split_whitespace()
                .nth(5)
                .unwrap_or("")
                .trim_end_matches(" (deleted)");
        }
    }
    Some(detail)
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
            (root, "vanta".to_string(), 80),
            (webview, "WebKitWebProces".to_string(), 50),
            (other_webview, "WebKitNetworkPr".to_string(), 35),
            (empty_webview, "WebKitWebProces".to_string(), 0),
        ];

        let (breakdown, kind) = memory_usage(processes.into_iter(), root, |pid| {
            assert_ne!(pid, empty_webview);
            Some(match pid {
                p if p == root => 60,
                p if p == webview => 25,
                _ => 15,
            })
        }, |_| {
            Some(VantaMemoryDetail {
                binary_bytes: 10,
                libraries_bytes: 20,
                heap_bytes: 30,
            })
        });

        assert_eq!(kind, MemoryKind::Pss);
        assert_eq!(breakdown.vanta_bytes, 60);
        assert_eq!(breakdown.webview_bytes, 40);
        assert_eq!(breakdown.total(), 100);
        assert_eq!(
            breakdown.detail,
            Some(MemoryDetail {
                vanta: Some(VantaMemoryDetail {
                    binary_bytes: 10,
                    libraries_bytes: 20,
                    heap_bytes: 30,
                }),
                webview: vec![
                    WebviewMemory { name: "WebProcess".into(), bytes: 25 },
                    WebviewMemory { name: "NetworkProcess".into(), bytes: 15 },
                ],
            })
        );
    }

    #[test]
    fn memory_usage_uses_rss_for_both_groups_when_pss_is_unavailable() {
        let root = Pid::from_u32(1);
        let webview = Pid::from_u32(2);
        let other_webview = Pid::from_u32(3);
        let processes = [
            (root, "vanta".to_string(), 80),
            (webview, "WebKitWebProces".to_string(), 50),
            (other_webview, "WebKitNetworkPr".to_string(), 35),
        ];

        let (breakdown, kind) = memory_usage(
            processes.into_iter(),
            root,
            #[cfg(target_os = "linux")]
            |pid| (pid == root).then_some(60),
            #[cfg(target_os = "linux")]
            |_| None,
        );

        assert_eq!(kind, MemoryKind::Rss);
        assert_eq!(breakdown.vanta_bytes, 80);
        assert_eq!(breakdown.webview_bytes, 85);
        assert_eq!(breakdown.total(), 165);
        assert_eq!(breakdown.detail, None);
    }

    #[test]
    fn memory_usage_reports_zero_for_absent_webviews() {
        let root = Pid::from_u32(1);
        let (breakdown, kind) = memory_usage(
            [(root, "vanta".to_string(), 80)].into_iter(),
            root,
            #[cfg(target_os = "linux")]
            |_| Some(0),
            #[cfg(target_os = "linux")]
            |_| None,
        );

        assert_eq!(kind, MemoryKind::Rss);
        assert_eq!(breakdown.vanta_bytes, 80);
        assert_eq!(breakdown.webview_bytes, 0);
        assert_eq!(breakdown.total(), 80);
        assert_eq!(breakdown.detail, None);
    }

    #[test]
    fn db_size_at_sums_main_wal_and_shm_files() {
        let dir = std::env::temp_dir().join(format!(
            "vanta-db-size-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let db = dir.join("vanta.db");
        std::fs::write(&db, vec![0u8; 4096]).unwrap();
        std::fs::write(suffix_path(&db, "-wal"), vec![0u8; 1024]).unwrap();
        std::fs::write(suffix_path(&db, "-shm"), vec![0u8; 256]).unwrap();

        let size = db_size_at(&db);
        let _ = std::fs::remove_dir_all(&dir);

        assert_eq!(
            size,
            Some(DbSize {
                total_bytes: 5376,
                main_bytes: 4096,
                wal_bytes: 1024,
                shm_bytes: 256,
            })
        );
    }

    #[test]
    fn db_size_at_returns_none_when_db_file_missing() {
        let path = std::env::temp_dir().join(format!(
            "vanta-db-size-missing-{}.db",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&path);
        assert_eq!(db_size_at(&path), None);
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
    if let Some(db) = db_size_at(&crate::db::db_path()) {
        out["dbSize"] = serde_json::json!({
            "totalMiB": mib(db.total_bytes),
            "mainMiB": mib(db.main_bytes),
            "walMiB": mib(db.wal_bytes),
            "shmMiB": mib(db.shm_bytes),
        });
    }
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
