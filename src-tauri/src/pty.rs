//! PTY untuk terminal dalam aplikasi (Linux). macOS dan Windows: `pty_portable.rs`.

use std::fs::{File, OpenOptions};
use std::io::{ErrorKind, Read, Write};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, ExitStatus};
use std::sync::Arc;
use std::time::Duration;

pub struct Terminal {
    /// Sisi master PTY.
    pty: Arc<File>,
    /// pidfd `child`: siap dibaca setelah prosesnya keluar.
    exit: Arc<OwnedFd>,
    child: Child,
}

impl Terminal {
    /// Jalankan `cmd` dengan PTY baru sebagai terminal pengendalinya.
    pub fn spawn(mut cmd: Command, cols: u16, rows: u16) -> std::io::Result<Self> {
        crate::desktop::strip_webview_env(&mut cmd);
        let (pty, slave) = open_pty()?;
        set_size(&pty, cols, rows)?;
        cmd.stdin(slave.try_clone()?).stdout(slave.try_clone()?).stderr(slave);
        // Sesi sendiri + terminal pengendali: ssh membaca password dari /dev/tty, dan ikut
        // berhenti (SIGHUP) bila aplikasi mati. Sinyal yang diabaikan aplikasi tidak diwariskan;
        // kalau SIGINT ikut diabaikan, Ctrl+C tidak berfungsi.
        unsafe {
            cmd.pre_exec(|| {
                for signal in 1..32 {
                    libc::signal(signal, libc::SIG_DFL);
                }
                // WebKit membuka beberapa fd tanpa CLOEXEC; jangan ikut terbawa. Kernel lama yang
                // belum mendukungnya cukup melewati langkah ini.
                libc::syscall(libc::SYS_close_range, 3, libc::c_uint::MAX, libc::CLOSE_RANGE_CLOEXEC);
                cvt(libc::setsid())?;
                cvt(libc::ioctl(0, libc::TIOCSCTTY, 0))
            });
        }
        let mut child = cmd.spawn()?;
        let fd = unsafe { libc::syscall(libc::SYS_pidfd_open, child.id() as libc::pid_t, 0) } as libc::c_int;
        if let Err(e) = cvt(fd) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(e);
        }
        let exit = Arc::new(unsafe { OwnedFd::from_raw_fd(fd) });
        Ok(Self { pty: Arc::new(pty), exit, child })
    }

    /// PID proses di PTY ini.
    pub fn pid(&self) -> Option<u32> {
        Some(self.child.id())
    }

    pub fn echoes_input(&self) -> std::io::Result<bool> {
        let mut state = std::mem::MaybeUninit::<libc::termios>::uninit();
        unsafe {
            cvt(libc::tcgetattr(self.pty.as_raw_fd(), state.as_mut_ptr()))?;
            Ok(state.assume_init().c_lflag & libc::ECHO != 0)
        }
    }

    pub fn reader(&self) -> Reader {
        Reader { pty: self.pty.clone(), exit: self.exit.clone() }
    }

    pub fn writer(&self) -> Writer {
        Writer(self.pty.clone())
    }

    pub fn resize(&self, cols: u16, rows: u16) -> std::io::Result<()> {
        set_size(&self.pty, cols, rows)
    }

    /// Kode keluar proses yang outputnya sudah habis; None bila dihentikan paksa atau belum keluar.
    pub fn wait(&mut self) -> Option<i32> {
        self.wait_exit(2000)?.code()
    }

    /// Tunggu prosesnya keluar, paling lama sekitar `ms`.
    fn wait_exit(&mut self, ms: u64) -> Option<ExitStatus> {
        for _ in 0..ms / 20 {
            if let Ok(Some(status)) = self.child.try_wait() {
                return Some(status);
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        None
    }
}

impl Drop for Terminal {
    fn drop(&mut self) {
        // SIGHUP dulu, seperti terminal lain: shell sempat menyimpan riwayat perintahnya.
        if let Ok(None) = self.child.try_wait() {
            unsafe { libc::kill(self.child.id() as libc::pid_t, libc::SIGHUP) };
            self.wait_exit(1000);
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn cvt(r: libc::c_int) -> std::io::Result<()> {
    if r == -1 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(())
}

/// Pasangan PTY (master, slave). Keduanya O_CLOEXEC, supaya tidak terbawa ke proses lain
/// yang dijalankan aplikasi pada saat yang sama.
fn open_pty() -> std::io::Result<(File, File)> {
    let mut name = [0 as libc::c_char; 64];
    let (master, name) = unsafe {
        let fd = libc::posix_openpt(libc::O_RDWR | libc::O_NOCTTY | libc::O_CLOEXEC);
        cvt(fd)?;
        let master = File::from_raw_fd(fd);
        cvt(libc::grantpt(fd))?;
        cvt(libc::unlockpt(fd))?;
        match libc::ptsname_r(fd, name.as_mut_ptr(), name.len()) {
            0 => (master, std::ffi::CStr::from_ptr(name.as_ptr()).to_string_lossy().into_owned()),
            e => return Err(std::io::Error::from_raw_os_error(e)),
        }
    };
    let slave = OpenOptions::new().read(true).write(true).custom_flags(libc::O_NOCTTY).open(name)?;
    Ok((master, slave))
}

fn set_size(pty: &File, cols: u16, rows: u16) -> std::io::Result<()> {
    let size = libc::winsize { ws_row: rows, ws_col: cols, ws_xpixel: 0, ws_ypixel: 0 };
    cvt(unsafe { libc::ioctl(pty.as_raw_fd(), libc::TIOCSWINSZ, &size) })
}

/// Tunggu salah satu fd siap. Hasilnya false bila waktunya habis.
fn poll(fds: &mut [libc::pollfd], timeout_ms: libc::c_int) -> std::io::Result<bool> {
    loop {
        let n = unsafe { libc::poll(fds.as_mut_ptr(), fds.len() as libc::nfds_t, timeout_ms) };
        match cvt(n) {
            Err(e) if e.kind() == ErrorKind::Interrupted => {}
            r => return r.map(|()| n > 0),
        }
    }
}

/// Pembaca output. Tetap bisa dipakai setelah terminalnya ditutup.
pub struct Reader {
    pty: Arc<File>,
    exit: Arc<OwnedFd>,
}

impl Reader {
    /// Tunggu output berikutnya; kosong = sesi berakhir.
    ///
    /// PTY saja tidak cukup untuk tahu sesinya berakhir: proses latar yang dijalankan dari shell
    /// masih memegangnya setelah shell keluar.
    pub fn read(&self) -> std::io::Result<Vec<u8>> {
        let (mut pty, exit): (&File, _) = (&self.pty, &self.exit);
        let watch = |fd| libc::pollfd { fd, events: libc::POLLIN, revents: 0 };
        let mut fds = [watch(pty.as_raw_fd()), watch(exit.as_raw_fd())];
        poll(&mut fds, -1)?;
        // Sudah keluar, tetapi output terakhirnya bisa baru sampai sesaat kemudian.
        if fds[0].revents == 0 && !poll(&mut fds[..1], 100)? {
            return Ok(Vec::new());
        }
        let mut buf = vec![0; 64 * 1024];
        let n = loop {
            match pty.read(&mut buf) {
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                // Linux memberi EIO setelah semua proses menutup PTY.
                r => break r.unwrap_or(0),
            }
        };
        buf.truncate(n);
        Ok(buf)
    }
}

pub struct Writer(Arc<File>);

impl Writer {
    pub fn write(&self, data: &[u8]) -> std::io::Result<()> {
        (&*self.0).write_all(data)
    }
}
