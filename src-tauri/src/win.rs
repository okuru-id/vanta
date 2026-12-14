//! Pembungkus Win32 untuk helper admin: naik ke admin (UAC), named pipe, dan status service.

use std::ffi::{c_void, OsStr, OsString};
use std::fs::File;
use std::io::{Error, Result};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, IntoRawHandle, OwnedHandle};
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use windows_sys::core::PWSTR;
use windows_sys::Win32::Foundation::{LocalFree, ERROR_PIPE_CONNECTED, HANDLE, HWND, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWCP_DONOTROUND, DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE, DWMWA_WINDOW_CORNER_PREFERENCE,
};
use windows_sys::Win32::Security::Authorization::{
    ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows_sys::Win32::Security::SECURITY_ATTRIBUTES;
use windows_sys::Win32::Storage::FileSystem::{
    CreateDirectoryW, FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_INBOUND, PIPE_ACCESS_OUTBOUND, SECURITY_IDENTIFICATION,
};
use windows_sys::Win32::System::Com::CoTaskMemFree;
use windows_sys::Win32::System::Console::{
    AttachConsole, FreeConsole, GenerateConsoleCtrlEvent, GetStdHandle, SetConsoleCtrlHandler, SetStdHandle, CTRL_C_EVENT,
    STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE,
};
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation, SetInformationJobObject,
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
};
use windows_sys::Win32::System::Pipes::{ConnectNamedPipe, CreateNamedPipeW, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE};
use windows_sys::Win32::System::Services::{
    CloseServiceHandle, OpenSCManagerW, OpenServiceW, QueryServiceStatus, SC_MANAGER_CONNECT, SERVICE_QUERY_STATUS,
    SERVICE_STATUS,
};
use windows_sys::Win32::System::SystemInformation::GetSystemWindowsDirectoryW;
use windows_sys::Win32::System::Threading::{
    CreateEventW, GetCurrentProcess, GetExitCodeProcess, SetEvent, WaitForSingleObject, INFINITE,
};
use windows_sys::Win32::UI::Shell::{
    FOLDERID_ProgramFiles, SHGetKnownFolderPath, ShellExecuteExW, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS,
    SHELLEXECUTEINFOW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, SW_HIDE};

pub use windows_sys::Win32::System::Services::{SERVICE_RUNNING, SERVICE_START_PENDING, SERVICE_STOP_PENDING};

fn wide(s: impl AsRef<OsStr>) -> Vec<u16> {
    s.as_ref().encode_wide().chain([0]).collect()
}

fn check(ok: i32) -> Result<()> {
    if ok == 0 {
        Err(Error::last_os_error())
    } else {
        Ok(())
    }
}

// Kedua folder diambil dari Windows, bukan dari environment yang bisa diubah user.

pub fn windows_dir() -> PathBuf {
    let mut buf = [0u16; 260];
    let n = unsafe { GetSystemWindowsDirectoryW(buf.as_mut_ptr(), buf.len() as u32) } as usize;
    if n == 0 || n > buf.len() {
        return PathBuf::from(r"C:\Windows");
    }
    OsString::from_wide(&buf[..n]).into()
}

pub fn program_files() -> PathBuf {
    let mut raw: PWSTR = null_mut();
    unsafe {
        let ok = SHGetKnownFolderPath(&FOLDERID_ProgramFiles, 0, null_mut(), &mut raw) == 0;
        let path = if ok {
            let len = (0..).take_while(|&i| *raw.add(i) != 0).count();
            OsString::from_wide(std::slice::from_raw_parts(raw, len)).into()
        } else {
            PathBuf::from(r"C:\Program Files")
        };
        CoTaskMemFree(raw as *const c_void);
        path
    }
}

/// Jalankan `create` dengan hak akses dari teks SDDL.
fn with_security<T>(sddl: &str, create: impl FnOnce(&SECURITY_ATTRIBUTES) -> Result<T>) -> Result<T> {
    let mut sd = null_mut();
    unsafe {
        check(ConvertStringSecurityDescriptorToSecurityDescriptorW(wide(sddl).as_ptr(), SDDL_REVISION_1, &mut sd, null_mut()))?;
        let attributes = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: sd,
            bInheritHandle: 0,
        };
        let result = create(&attributes);
        LocalFree(sd);
        result
    }
}

/// Buat folder yang isinya hanya bisa dibaca Administrators dan SYSTEM.
pub fn create_private_dir(path: &Path) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let created = with_security("D:P(A;OICI;FA;;;BA)(A;OICI;FA;;;SY)", |sa| {
        check(unsafe { CreateDirectoryW(wide(path).as_ptr(), sa) })
    });
    match created {
        Err(e) if e.kind() != std::io::ErrorKind::AlreadyExists => Err(e),
        _ => Ok(()),
    }
}

/// Buat satu ujung named pipe searah. Hanya pemiliknya dan Administrators yang bisa membukanya,
/// hanya dari komputer ini, dan gagal bila namanya sudah dipakai proses lain.
pub fn create_pipe(name: &str, outbound: bool) -> Result<File> {
    with_security("D:P(A;;GA;;;OW)(A;;GA;;;BA)", |sa| unsafe {
        let access = if outbound { PIPE_ACCESS_OUTBOUND } else { PIPE_ACCESS_INBOUND };
        let handle = CreateNamedPipeW(
            wide(name).as_ptr(),
            access | FILE_FLAG_FIRST_PIPE_INSTANCE,
            PIPE_TYPE_BYTE | PIPE_REJECT_REMOTE_CLIENTS,
            1,
            65536,
            65536,
            0,
            sa,
        );
        if handle == INVALID_HANDLE_VALUE {
            return Err(Error::last_os_error());
        }
        Ok(File::from_raw_handle(handle))
    })
}

/// Tunggu sampai helper membuka ujung satunya.
pub fn accept(pipe: &File) -> Result<()> {
    match check(unsafe { ConnectNamedPipe(pipe.as_raw_handle(), null_mut()) }) {
        Err(e) if e.raw_os_error() == Some(ERROR_PIPE_CONNECTED as i32) => Ok(()),
        other => other,
    }
}

/// Helper: pakai pipe dari jembatan sebagai stdin, stdout, dan stderr.
pub fn attach_stdio(input: &str, output: &str) -> Result<()> {
    // SECURITY_IDENTIFICATION: pemilik pipe tidak boleh bertindak atas nama helper (admin).
    let open = |name: &str, read: bool| {
        std::fs::OpenOptions::new().read(read).write(!read).security_qos_flags(SECURITY_IDENTIFICATION).open(name)
    };
    let (input, output) = (open(input, true)?, open(output, false)?);
    let copy = output.try_clone()?;
    for (id, file) in [(STD_INPUT_HANDLE, input), (STD_OUTPUT_HANDLE, output), (STD_ERROR_HANDLE, copy)] {
        // Dipakai sampai proses selesai, jadi sengaja tidak ditutup.
        check(unsafe { SetStdHandle(id, file.into_raw_handle()) })?;
    }
    Ok(())
}

/// Jalankan program sebagai admin. Dialog UAC ditampilkan; ditolak = error.
pub fn run_as_admin(exe: &Path, args: &str) -> Result<OwnedHandle> {
    let (verb, file, params, dir) = (wide("runas"), wide(exe), wide(args), wide(windows_dir()));
    unsafe {
        let mut info: SHELLEXECUTEINFOW = std::mem::zeroed();
        info.cbSize = size_of::<SHELLEXECUTEINFOW>() as u32;
        info.fMask = SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC;
        // Tanpa jendela yang aktif, dialog UAC hanya muncul sebagai ikon berkedip di taskbar.
        info.hwnd = GetForegroundWindow();
        info.lpVerb = verb.as_ptr();
        info.lpFile = file.as_ptr();
        info.lpParameters = params.as_ptr();
        info.lpDirectory = dir.as_ptr();
        info.nShow = SW_HIDE;
        check(ShellExecuteExW(&mut info))?;
        if info.hProcess.is_null() {
            return Err(Error::other("proses admin tidak bisa dipantau"));
        }
        Ok(OwnedHandle::from_raw_handle(info.hProcess))
    }
}

/// Tunggu proses selesai; hasilnya kode keluar.
pub fn wait(process: &OwnedHandle) -> i32 {
    let mut code = 1u32;
    unsafe {
        WaitForSingleObject(process.as_raw_handle(), INFINITE);
        GetExitCodeProcess(process.as_raw_handle(), &mut code);
    }
    code as i32
}

/// Semua proses turunan ikut mati saat proses ini berakhir, termasuk bila dimatikan paksa.
/// Tanpa ini, sing-box yang tertinggal tetap membelokkan semua trafik.
pub fn kill_children_on_exit() -> Result<()> {
    unsafe {
        let job = CreateJobObjectW(null(), null());
        if job.is_null() {
            return Err(Error::last_os_error());
        }
        let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        check(SetInformationJobObject(
            job,
            JobObjectExtendedLimitInformation,
            &info as *const _ as *const c_void,
            size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
        ))?;
        // Handle job sengaja dibiarkan terbuka: ditutup Windows saat proses ini berakhir.
        check(AssignProcessToJobObject(job, GetCurrentProcess()))
    }
}

/// Kirim Ctrl+C ke proses yang punya konsol sendiri (CREATE_NO_WINDOW).
pub fn ctrl_c(pid: u32) {
    unsafe {
        // AttachConsole mengganti stdio dengan konsol itu. Tanpa dipulihkan, pesan berikutnya
        // (termasuk penyebab gagalnya) tidak sampai ke jembatan.
        let stdio = [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE].map(|id| (id, GetStdHandle(id)));
        FreeConsole();
        if AttachConsole(pid) != 0 {
            // Proses ini ikut menerima Ctrl+C, jadi abaikan di sini.
            SetConsoleCtrlHandler(None, 1);
            GenerateConsoleCtrlEvent(CTRL_C_EVENT, 0);
            std::thread::sleep(std::time::Duration::from_millis(100));
            FreeConsole();
        }
        for (id, handle) in stdio {
            SetStdHandle(id, handle);
        }
    }
}

/// Event bernama untuk meminta openvpn berhenti (`--service`).
pub struct Event(HANDLE);

impl Event {
    pub fn new(name: &str) -> Result<Self> {
        let handle = unsafe { CreateEventW(null(), 1, 0, wide(name).as_ptr()) };
        if handle.is_null() {
            return Err(Error::last_os_error());
        }
        Ok(Self(handle))
    }

    pub fn set(&self) {
        unsafe { SetEvent(self.0) };
    }
}

/// Matikan bingkai/garis tepi DWM bawaan Windows 11 agar sudut membulat transparan CSS
/// tidak tertutup kotak border 1px atau radius DWM yang berbeda. Di Windows 10 panggilan ini
/// aman diabaikan oleh sistem.
pub fn disable_native_window_frame(hwnd: HWND) {
    let border_none = DWMWA_COLOR_NONE;
    let corner_none = DWMWCP_DONOTROUND;
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR as u32,
            &border_none as *const _ as *const c_void,
            std::mem::size_of_val(&border_none) as u32,
        );
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE as u32,
            &corner_none as *const _ as *const c_void,
            std::mem::size_of_val(&corner_none) as u32,
        );
    }
}

/// Status service (`SERVICE_*`), atau None bila tidak ada.
pub fn service_state(name: &str) -> Option<u32> {
    unsafe {
        let manager = OpenSCManagerW(null(), null(), SC_MANAGER_CONNECT);
        if manager.is_null() {
            return None;
        }
        let service = OpenServiceW(manager, wide(name).as_ptr(), SERVICE_QUERY_STATUS);
        let mut state = None;
        if !service.is_null() {
            let mut status: SERVICE_STATUS = std::mem::zeroed();
            if QueryServiceStatus(service, &mut status) != 0 {
                state = Some(status.dwCurrentState);
            }
            CloseServiceHandle(service);
        }
        CloseServiceHandle(manager);
        state
    }
}
