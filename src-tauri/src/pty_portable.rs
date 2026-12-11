//! PTY untuk terminal dalam aplikasi (macOS dan Windows), dengan antarmuka yang sama seperti `pty.rs`.
//!
//! ConPTY tidak menutup output saat prosesnya keluar, dan macOS tidak punya pidfd. Jadi satu
//! thread membaca output dan satu lagi menunggu prosesnya; keduanya mengirim ke channel yang sama.

use portable_pty::{native_pty_system, ChildKiller, CommandBuilder, ExitStatus, MasterPty, PtySize};
use std::io::{Error, ErrorKind, Read, Write};
use std::process::Command;
use std::sync::mpsc::{channel, sync_channel, Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::Duration;

struct Output {
    /// Potongan output, atau None saat prosesnya keluar. Kapasitasnya satu, jadi output besar
    /// menahan prosesnya, bukan menumpuk di memori.
    chunks: Receiver<Option<Vec<u8>>>,
    exited: bool,
}

pub struct Terminal {
    output: Arc<Mutex<Output>>,
    writer: Writer,
    exit: Receiver<ExitStatus>,
    killer: Box<dyn ChildKiller + Send + Sync>,
    #[cfg(unix)]
    pid: Option<u32>,
    /// Kosong setelah prosesnya keluar.
    master: Arc<Mutex<Option<Box<dyn MasterPty + Send>>>>,
}

fn size(cols: u16, rows: u16) -> PtySize {
    PtySize { rows, cols, pixel_width: 0, pixel_height: 0 }
}

impl Terminal {
    /// Jalankan `cmd` dengan PTY baru sebagai terminal pengendalinya.
    pub fn spawn(cmd: Command, cols: u16, rows: u16) -> std::io::Result<Self> {
        let mut builder = CommandBuilder::new(cmd.get_program());
        builder.args(cmd.get_args());
        if let Some(dir) = cmd.get_current_dir() {
            builder.cwd(dir);
        }
        for (key, value) in cmd.get_envs() {
            match value {
                Some(value) => builder.env(key, value),
                None => builder.env_remove(key),
            }
        }
        let pair = native_pty_system().openpty(size(cols, rows)).map_err(Error::other)?;
        let mut reader = pair.master.try_clone_reader().map_err(Error::other)?;
        let writer = pair.master.take_writer().map_err(Error::other)?;
        let mut child = pair.slave.spawn_command(builder).map_err(Error::other)?;
        let killer = child.clone_killer();
        #[cfg(unix)]
        let pid = child.process_id();
        drop(pair.slave); // di Windows ikut menahan ConPTY
        let master = Arc::new(Mutex::new(Some(pair.master)));

        let (chunk_tx, chunks) = sync_channel(1);
        let (exit_tx, exit) = channel();
        let (exited, open_master) = (chunk_tx.clone(), master.clone());
        std::thread::spawn(move || {
            let mut buf = vec![0; 64 * 1024];
            loop {
                match reader.read(&mut buf) {
                    Err(e) if e.kind() == ErrorKind::Interrupted => {}
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        // Windows: outputnya tetap dikuras, supaya penutupan ConPTY tidak macet.
                        if chunk_tx.send(Some(buf[..n].to_vec())).is_err() && cfg!(unix) {
                            break;
                        }
                    }
                }
            }
        });
        std::thread::spawn(move || {
            if let Ok(status) = child.wait() {
                let _ = exit_tx.send(status);
            }
            drop(exit_tx);
            // Menutup ConPTY mengirim sisa outputnya. Lock-nya dilepas dulu.
            let closed = open_master.lock().unwrap().take();
            drop(closed);
            let _ = exited.send(None);
        });
        Ok(Self {
            output: Arc::new(Mutex::new(Output { chunks, exited: false })),
            writer: Writer(Arc::new(Mutex::new(writer))),
            exit,
            killer,
            #[cfg(unix)]
            pid,
            master,
        })
    }

    /// PID proses di PTY ini; tidak tersedia di Windows.
    pub fn pid(&self) -> Option<u32> {
        #[cfg(unix)]
        return self.pid;
        #[cfg(not(unix))]
        None
    }

    #[cfg(unix)]
    pub fn echoes_input(&self) -> std::io::Result<bool> {
        let master = self.master.lock().unwrap();
        let state = master.as_ref().and_then(|m| m.get_termios()).ok_or_else(|| Error::other("termios"))?;
        Ok(state.local_flags.bits() & libc::ECHO != 0)
    }

    pub fn reader(&self) -> Reader {
        Reader(self.output.clone())
    }

    pub fn writer(&self) -> Writer {
        self.writer.clone()
    }

    pub fn resize(&self, cols: u16, rows: u16) -> std::io::Result<()> {
        let master = self.master.lock().unwrap();
        master.as_ref().map_or(Ok(()), |m| m.resize(size(cols, rows))).map_err(Error::other)
    }

    /// Kode keluar proses yang outputnya sudah habis; None bila dihentikan paksa atau belum keluar.
    pub fn wait(&mut self) -> Option<i32> {
        let status = self.exit.recv_timeout(Duration::from_secs(2)).ok()?;
        status.signal().is_none().then(|| status.exit_code() as i32)
    }

    fn exited(&self, ms: u64) -> bool {
        !matches!(self.exit.recv_timeout(Duration::from_millis(ms)), Err(RecvTimeoutError::Timeout))
    }
}

impl Drop for Terminal {
    fn drop(&mut self) {
        if self.exited(0) {
            return;
        }
        // macOS: SIGHUP dulu, supaya shell sempat menyimpan riwayat perintahnya.
        let _ = self.killer.kill();
        if self.exited(1000) {
            return;
        }
        #[cfg(unix)]
        if let Some(pid) = self.pid {
            unsafe { libc::kill(pid as libc::pid_t, libc::SIGKILL) };
            // Harus sudah mati sebelum `writer` ditutup: portable-pty lalu mengirim Enter + Ctrl+D.
            self.exited(1000);
        }
    }
}

/// Pembaca output. Tetap bisa dipakai setelah terminalnya ditutup.
pub struct Reader(Arc<Mutex<Output>>);

impl Reader {
    /// Tunggu output berikutnya; kosong = sesi berakhir.
    pub fn read(&self) -> std::io::Result<Vec<u8>> {
        let mut out = self.0.lock().unwrap();
        loop {
            // Sudah keluar, tetapi output terakhirnya bisa baru sampai sesaat kemudian.
            let chunk = if out.exited {
                out.chunks.recv_timeout(Duration::from_millis(100)).ok()
            } else {
                out.chunks.recv().ok()
            };
            match chunk {
                Some(Some(data)) => return Ok(data),
                Some(None) => out.exited = true,
                None => return Ok(Vec::new()),
            }
        }
    }
}

#[derive(Clone)]
pub struct Writer(Arc<Mutex<Box<dyn Write + Send>>>);

impl Writer {
    pub fn write(&self, data: &[u8]) -> std::io::Result<()> {
        self.0.lock().unwrap().write_all(data)
    }
}
