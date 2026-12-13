//! A test's crash dumps (`--crash-dump`; [`crate::crashdump`]): the process's last filter for a
//! fault no one handled, which writes a dump with the system's own dump writer and a line in the
//! host's log, then hands the fault on to the filter there before it. And a test's crash: the
//! system's error reporting kept from showing anything, for this process only, then a fault.

use std::ffi::c_void;
use std::os::windows::ffi::OsStrExt as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};

use windows_sys::Win32::Foundation::{CloseHandle, GENERIC_WRITE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Storage::FileSystem::{CreateFileW, CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL};
use windows_sys::Win32::System::Diagnostics::Debug::{
    AddVectoredExceptionHandler, RemoveVectoredExceptionHandler, SetErrorMode,
    SetUnhandledExceptionFilter, EXCEPTION_POINTERS, LPTOP_LEVEL_EXCEPTION_FILTER,
    SEM_NOGPFAULTERRORBOX,
};
use windows_sys::Win32::System::ErrorReporting::{WerSetFlags, WER_FAULT_REPORTING_NO_UI};
use windows_sys::Win32::System::LibraryLoader::{
    GetModuleFileNameW, GetModuleHandleExW, GetProcAddress, LoadLibraryW,
    GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
};
use windows_sys::Win32::System::SystemInformation::{GetLocalTime, GetSystemDirectoryW};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, GetCurrentProcessId, GetCurrentThreadId,
};

use crate::crashdump::{describe, file_name, DUMP_FLAGS};

/// The folder dumps go to, once the filter is set.
static DIR: OnceLock<PathBuf> = OnceLock::new();
/// The filter there before the host's, handed every fault on.
static PREVIOUS: AtomicUsize = AtomicUsize::new(0);
/// A fault is being written already: a second one, inside the writing, is only handed on.
static WRITING: AtomicBool = AtomicBool::new(false);

/// What a fault hands the dump writer, as the system's dump writer takes it.
#[repr(C)]
struct DumpFault {
    thread: u32,
    pointers: *const EXCEPTION_POINTERS,
    pointers_are_the_callers: i32,
}

/// The system's dump writer.
type WriteDump = unsafe extern "system" fn(
    *mut c_void,
    u32,
    *mut c_void,
    u32,
    *const DumpFault,
    *const c_void,
    *const c_void,
) -> i32;

fn wide(p: &Path) -> Vec<u16> {
    p.as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

/// The system's own dump writer, from the system's folder by its full path: the client's folder
/// holds an older copy of the library, which a plain load would find first.
fn dump_writer() -> Result<WriteDump, String> {
    let mut dir = [0u16; 260];
    // SAFETY: fills the buffer it is given, up to its length.
    let n = unsafe { GetSystemDirectoryW(dir.as_mut_ptr(), 260) } as usize;
    if n == 0 || n >= dir.len() {
        return Err("the system's folder was not found".to_owned());
    }
    let path = PathBuf::from(String::from_utf16_lossy(&dir[..n])).join("dbghelp.dll");
    // SAFETY: a library of the system's, loaded by its full path.
    let library = unsafe { LoadLibraryW(wide(&path).as_ptr()) };
    if library.is_null() {
        return Err(format!("{} did not load", path.display()));
    }
    // SAFETY: the library just loaded, and a name that ends in a zero.
    let write = unsafe { GetProcAddress(library, c"MiniDumpWriteDump".as_ptr().cast()) }
        .ok_or_else(|| "the system's dump writer was not found".to_owned())?;
    // SAFETY: the dump writer's own shape, as its library publishes it.
    Ok(unsafe { std::mem::transmute::<unsafe extern "system" fn() -> isize, WriteDump>(write) })
}

/// Write a dump of the process for the fault `pointers` (none for no fault) into `dir`; where
/// it went.
///
/// # Errors
/// The folder, the file or the system's dump writer failed.
fn write_dump(dir: &Path, pointers: *const EXCEPTION_POINTERS) -> Result<PathBuf, String> {
    let _ = std::fs::create_dir_all(dir);
    // SAFETY: fills the structure it is given.
    let t = unsafe {
        let mut t = std::mem::zeroed::<windows_sys::Win32::Foundation::SYSTEMTIME>();
        GetLocalTime(&mut t);
        t
    };
    // SAFETY: no arguments.
    let pid = unsafe { GetCurrentProcessId() };
    let path = dir.join(file_name(
        (t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond),
        pid,
    ));
    let write = dump_writer()?;
    // SAFETY: a new file at a path that ends in a zero, for writing only.
    let file = unsafe {
        CreateFileW(
            wide(&path).as_ptr(),
            GENERIC_WRITE,
            0,
            std::ptr::null(),
            CREATE_ALWAYS,
            FILE_ATTRIBUTE_NORMAL,
            std::ptr::null_mut(),
        )
    };
    if file == INVALID_HANDLE_VALUE {
        return Err(format!("{} could not be made", path.display()));
    }
    let fault = DumpFault {
        // SAFETY: no arguments.
        thread: unsafe { GetCurrentThreadId() },
        pointers,
        pointers_are_the_callers: 0,
    };
    // SAFETY: the system's dump writer on this process, into the file just made, with the fault
    // as the system handed it, or none.
    let written = unsafe {
        write(
            GetCurrentProcess(),
            pid,
            file,
            DUMP_FLAGS,
            if pointers.is_null() {
                std::ptr::null()
            } else {
                &raw const fault
            },
            std::ptr::null(),
            std::ptr::null(),
        )
    };
    // SAFETY: the file just made, closed once.
    unsafe { CloseHandle(file) };
    if written == 0 {
        return Err(format!("{} was not written", path.display()));
    }
    Ok(path)
}

/// The module loaded where `at` is: its base and its file's name.
fn module_at(at: usize) -> Option<(usize, String)> {
    let mut module = std::ptr::null_mut();
    // SAFETY: asks which module holds an address, without holding the module.
    let found = unsafe {
        GetModuleHandleExW(
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
            at as *const u16,
            &mut module,
        )
    };
    if found == 0 || module.is_null() {
        return None;
    }
    let mut name = [0u16; 260];
    // SAFETY: fills the buffer it is given, up to its length.
    let n = unsafe { GetModuleFileNameW(module, name.as_mut_ptr(), 260) } as usize;
    let full = String::from_utf16_lossy(&name[..n.min(name.len())]);
    let file = full.rsplit('\\').next().unwrap_or(&full).to_owned();
    Some((module as usize, file))
}

/// The fault `pointers` holds, as the host's log says it.
fn said(pointers: *const EXCEPTION_POINTERS) -> String {
    if pointers.is_null() {
        return "crash: a fault the system gave no account of".to_owned();
    }
    // SAFETY: the fault as the system handed it: its record, while the filter runs.
    let r = unsafe { &*(*pointers).ExceptionRecord };
    let at = r.ExceptionAddress as usize;
    let n = (r.NumberParameters as usize).min(r.ExceptionInformation.len());
    let module = module_at(at);
    describe(
        r.ExceptionCode.cast_unsigned(),
        &r.ExceptionInformation[..n],
        at,
        module.as_ref().map(|(b, n)| (*b, n.as_str())),
    )
}

/// The host's filter: the dump and the line, once, then the fault handed on.
unsafe extern "system" fn filter(pointers: *const EXCEPTION_POINTERS) -> i32 {
    if !WRITING.swap(true, Ordering::SeqCst) {
        if let Some(dir) = DIR.get() {
            let line = match write_dump(dir, pointers) {
                Ok(p) => format!(
                    "{}; the dump: {}",
                    said(pointers),
                    p.file_name()
                        .map_or_else(String::new, |f| f.to_string_lossy().into_owned())
                ),
                Err(why) => format!("{}; no dump: {why}", said(pointers)),
            };
            if let Some(path) = super::LOG.get() {
                super::log(path, &line);
            }
        }
    }
    let previous = PREVIOUS.load(Ordering::SeqCst);
    if previous == 0 || previous == filter as *const () as usize {
        return 0;
    }
    // SAFETY: the filter that was there before the host's, as the system keeps them.
    unsafe {
        let previous: unsafe extern "system" fn(*const EXCEPTION_POINTERS) -> i32 =
            std::mem::transmute(previous);
        previous(pointers)
    }
}

/// Set the host's filter (and keep the one it replaces), its dumps going to `dir`; older dumps
/// there removed so the newest are kept. Answers the line for the host's log.
pub fn set(dir: &Path) -> String {
    let _ = DIR.set(dir.to_path_buf());
    let names: Vec<String> = std::fs::read_dir(dir)
        .map(|d| {
            d.filter_map(Result::ok)
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    for old in crate::crashdump::to_remove(&names) {
        let _ = std::fs::remove_file(dir.join(old));
    }
    let ours: LPTOP_LEVEL_EXCEPTION_FILTER = Some(filter);
    // SAFETY: sets the process's last filter; the one it replaces is kept to hand faults on to.
    let before = unsafe { SetUnhandledExceptionFilter(ours) };
    PREVIOUS.store(before.map_or(0, |f| f as usize), Ordering::SeqCst);
    format!("crash dump: on, dumps go to {}", dir.display())
}

/// At the first frame: the host's filter set again if something the client loaded replaced it,
/// handing faults on to that one; a line for the host's log when it was replaced.
pub fn set_again() -> Option<String> {
    DIR.get()?;
    let ours: LPTOP_LEVEL_EXCEPTION_FILTER = Some(filter);
    // SAFETY: sets the process's last filter again; the one it replaces is kept.
    let now = unsafe { SetUnhandledExceptionFilter(ours) };
    let now = now.map_or(0, |f| f as usize);
    if now == filter as *const () as usize {
        return None;
    }
    PREVIOUS.store(now, Ordering::SeqCst);
    Some(
        "crash dump: another filter was set before the first frame; the host's is set again, and hands faults on to it"
            .to_owned(),
    )
}

/// Keep the system's error reporting from showing anything for a fault, for this process only:
/// no box, no report window.
pub fn quiet() {
    // SAFETY: this process's own error mode and reporting flags.
    unsafe {
        SetErrorMode(SEM_NOGPFAULTERRORBOX);
        WerSetFlags(WER_FAULT_REPORTING_NO_UI);
    }
}

/// A read of the address zero: six bytes, `mov eax, [0]`.
macro_rules! fault {
    () => {
        // SAFETY: a read of the address zero, which faults, on purpose; whoever handles the fault
        // either ends the process or steps over these six bytes.
        unsafe {
            core::arch::asm!(".byte 0x8B, 0x05, 0x00, 0x00, 0x00, 0x00", out("eax") _);
        }
    };
}

/// A test's crash, at once: the system kept quiet, then a fault on this thread.
pub fn crash_now() {
    quiet();
    fault!();
}

/// The thread rehearsing a fault, and what its dump came to.
static REHEARSING: AtomicU32 = AtomicU32::new(0);
static REHEARSAL: Mutex<Option<Result<PathBuf, String>>> = Mutex::new(None);
static REHEARSAL_DIR: Mutex<Option<PathBuf>> = Mutex::new(None);

/// The rehearsal's handler: on its own thread's fault, the dump written as the host's filter
/// writes it, and the fault stepped over.
unsafe extern "system" fn rehearsed(pointers: *mut EXCEPTION_POINTERS) -> i32 {
    // SAFETY: no arguments.
    if REHEARSING.load(Ordering::SeqCst) != unsafe { GetCurrentThreadId() } {
        return 0;
    }
    REHEARSING.store(0, Ordering::SeqCst);
    let dir = REHEARSAL_DIR.lock().ok().and_then(|d| d.clone());
    let result = dir.map_or_else(|| Err("no folder".to_owned()), |d| write_dump(&d, pointers));
    if let Ok(mut r) = REHEARSAL.lock() {
        *r = Some(result);
    }
    // SAFETY: the faulting thread's registers, as the system handed them: on past the six bytes.
    unsafe { (*(*pointers).ContextRecord).Eip += 6 };
    -1
}

/// A rehearsal of a crash, for a test: on a thread of its own, a fault the host makes and
/// handles itself, its dump written into `dir` as the host's filter writes one; where it went.
///
/// # Errors
/// The dump was not written.
pub fn rehearse(dir: &Path) -> Result<PathBuf, String> {
    if let Ok(mut d) = REHEARSAL_DIR.lock() {
        *d = Some(dir.to_path_buf());
    }
    std::thread::spawn(|| {
        // SAFETY: a handler of this process's faults, first in line, taken away again below.
        let handler = unsafe { AddVectoredExceptionHandler(1, Some(rehearsed)) };
        // SAFETY: no arguments.
        REHEARSING.store(unsafe { GetCurrentThreadId() }, Ordering::SeqCst);
        fault!();
        // SAFETY: the handler added above.
        unsafe { RemoveVectoredExceptionHandler(handler) };
    })
    .join()
    .map_err(|_| "the rehearsal's thread failed".to_owned())?;
    REHEARSAL
        .lock()
        .ok()
        .and_then(|mut r| r.take())
        .unwrap_or_else(|| Err("no fault was seen".to_owned()))
}
