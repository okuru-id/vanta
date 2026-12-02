//! Jalankan program VPN dari helper: nilai outputnya, dan hentikan baik-baik bila diminta.

use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

/// Berapa lama program diberi waktu membereskan route dan logout sebelum dimatikan paksa.
const STOP_TIMEOUT: Duration = Duration::from_secs(10);

/// Yang harus dilakukan setelah satu baris output.
#[derive(Debug, PartialEq)]
pub enum Verdict {
    Continue,
    Up,
    Fatal(String),
}

enum Msg {
    Line(String),
    Probe(Verdict),
}

fn read_lines(stream: impl Read + Send + 'static, tx: Sender<Msg>) {
    std::thread::spawn(move || {
        let mut reader = BufReader::new(stream);
        let mut buf = Vec::new();
        // Bukan lines(): satu byte non-UTF-8 tidak boleh menghentikan pembacaan.
        while reader.read_until(b'\n', &mut buf).is_ok_and(|n| n > 0) {
            if tx.send(Msg::Line(String::from_utf8_lossy(&buf).trim_end().to_string())).is_err() {
                return;
            }
            buf.clear();
        }
    });
}

/// Jalankan `cmd` dengan `input` di stdin sampai selesai atau `stop` menyala.
///
/// `on_line` menilai tiap baris output. Hasilnya kode keluar, atau pesan bila berhenti karena
/// `Verdict::Fatal`. `interrupt` meminta program berhenti baik-baik. `probe` dijalankan di thread
/// lain untuk memastikan tunnel jalan bila itu tidak terlihat dari output.
#[allow(clippy::too_many_arguments)]
pub fn supervise(
    mut cmd: Command,
    input: &[u8],
    started: &str,
    up: &str,
    stop: &AtomicBool,
    interrupt: impl Fn(&Child),
    probe: Option<Box<dyn FnOnce() -> Verdict + Send>>,
    mut on_line: impl FnMut(&str) -> Verdict,
) -> Result<i32, String> {
    let program = cmd.get_program().to_string_lossy().into_owned();
    let mut child = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("gagal menjalankan {program}: {e}"))?;
    let (tx, rx) = channel();
    read_lines(child.stdout.take().unwrap(), tx.clone());
    read_lines(child.stderr.take().unwrap(), tx.clone());
    // Program yang langsung mati menutup stdin; penyebabnya ada di outputnya.
    let _ = child.stdin.take().unwrap().write_all(input);
    eprintln!("{started}");
    if let Some(probe) = probe {
        std::thread::spawn(move || tx.send(Msg::Probe(probe())));
    } else {
        drop(tx);
    }

    let (mut is_up, mut error) = (false, None);
    let mut deadline: Option<Instant> = None;
    let mut open = true;
    let code = loop {
        let verdict = match rx.recv_timeout(Duration::from_millis(200)) {
            Ok(Msg::Line(line)) => on_line(&line),
            Ok(Msg::Probe(v)) => v,
            Err(RecvTimeoutError::Timeout) => Verdict::Continue,
            Err(RecvTimeoutError::Disconnected) => {
                open = false;
                std::thread::sleep(Duration::from_millis(100));
                Verdict::Continue
            }
        };
        match verdict {
            Verdict::Up if !is_up && deadline.is_none() => {
                is_up = true;
                eprintln!("{up}");
            }
            Verdict::Fatal(e) if error.is_none() && deadline.is_none() => error = Some(e),
            _ => {}
        }
        if deadline.is_none() && (error.is_some() || stop.load(Ordering::SeqCst)) {
            interrupt(&child);
            deadline = Some(Instant::now() + STOP_TIMEOUT);
        }
        if deadline.is_some_and(|d| Instant::now() > d) {
            let _ = child.kill();
        }
        match child.try_wait() {
            // Output terakhir biasanya berisi penyebabnya, jadi habiskan dulu.
            Ok(Some(status)) => {
                while let Some(Msg::Line(line)) = open.then(|| rx.recv_timeout(Duration::from_millis(300)).ok()).flatten() {
                    if let (Verdict::Fatal(e), None) = (on_line(&line), &error) {
                        error = Some(e);
                    }
                }
                break status.code().unwrap_or(1);
            }
            Ok(None) => {}
            Err(e) => return Err(e.to_string()),
        }
    };
    if stop.load(Ordering::SeqCst) {
        return Ok(0);
    }
    error.map_or(Ok(code), Err)
}
