//! The start itself, on Windows: the client started suspended, the host library loaded into it,
//! its `start` called with the settings, and the client let go. It works the same from a 64-bit
//! program (the launcher) as from a 32-bit one (the starter): every address in the client is read
//! from the client.
//!
//! 1. The client is started suspended, and its one thread, the main one, noted.
//! 2. A thread that does nothing runs in it first, so that the client's loader starts it up and
//!    maps the system's 32-bit libraries.
//! 3. The system's library loader is found in the client's own 32-bit `kernel32.dll`, from the
//!    export table in the client's memory (following it to the library it is forwarded to, if it
//!    is).
//! 4. The host library is loaded into the client by a thread at the loader, and found among the
//!    client's modules; `start` is at the offset its file's export table names.
//! 5. `start` runs on a thread of the client's with the settings, and the main thread is let go.

use std::ffi::c_void;
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::{Child, Command};

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, HMODULE, WAIT_OBJECT_0};
use windows_sys::Win32::System::Diagnostics::Debug::{ReadProcessMemory, WriteProcessMemory};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Thread32First, Thread32Next, TH32CS_SNAPTHREAD, THREADENTRY32,
};
use windows_sys::Win32::System::Memory::{
    VirtualAllocEx, VirtualFreeEx, VirtualProtectEx, MEM_COMMIT, MEM_RELEASE, MEM_RESERVE,
    PAGE_EXECUTE_READ, PAGE_READWRITE,
};
use windows_sys::Win32::System::ProcessStatus::{
    EnumProcessModulesEx, GetModuleBaseNameW, LIST_MODULES_32BIT,
};
use windows_sys::Win32::System::Threading::{
    CreateRemoteThread, GetExitCodeThread, OpenThread, ResumeThread, WaitForSingleObject,
    CREATE_SUSPENDED, INFINITE, THREAD_SUSPEND_RESUME,
};

use crate::pe::{self, Exported, Image};
use crate::settings::HostSettings;

/// A thread's start that does nothing and returns: `xor eax, eax`, then `ret 4`.
const NOTHING: [u8; 5] = [0x33, 0xC0, 0xC2, 0x04, 0x00];

/// The client, started with the host in it.
#[derive(Debug)]
pub struct Started {
    /// The client's process, running.
    pub child: Child,
    /// What the host's `start` answered: 0 when its hooks are in, anything else when the client
    /// runs without them (the host's log says why).
    pub answer: u32,
}

/// The client `command` started with the host library `host` in it, handed `settings`. The
/// command is started suspended (its creation flags are the start's).
///
/// # Errors
/// What went wrong, in words: the client didn't start, or the host didn't load into it. Once the
/// client has started, it is ended again first, so it never runs half started.
pub fn start(
    command: &mut Command,
    host: &Path,
    settings: &HostSettings,
) -> Result<Started, String> {
    let host = std::fs::canonicalize(host).map_err(|e| format!("{}: {e}", host.display()))?;
    let bytes = std::fs::read(&host).map_err(|e| format!("{}: {e}", host.display()))?;
    let offset = pe::start_offset(&bytes).map_err(|e| format!("{}: {e}", host.display()))?;
    let mut child = command
        .creation_flags(CREATE_SUSPENDED)
        .spawn()
        .map_err(|e| format!("the client did not start: {e}"))?;
    match load(&child, &host, offset, settings) {
        Ok(answer) => Ok(Started { child, answer }),
        Err(why) => {
            let _ = child.kill();
            let _ = child.wait();
            Err(why)
        }
    }
}

/// A handle closed when dropped.
struct Owned(HANDLE);

impl Drop for Owned {
    fn drop(&mut self) {
        // SAFETY: a handle this module opened, closed once.
        unsafe { CloseHandle(self.0) };
    }
}

/// Memory of the client's, let go when dropped.
struct Lent {
    process: HANDLE,
    at: *mut c_void,
}

impl Drop for Lent {
    fn drop(&mut self) {
        // SAFETY: memory `copy_in` allocated in the client, freed once.
        unsafe { VirtualFreeEx(self.process, self.at, 0, MEM_RELEASE) };
    }
}

/// The suspended client's host loaded and started: `start`'s answer, with the client let go.
fn load(child: &Child, host: &Path, offset: u32, settings: &HostSettings) -> Result<u32, String> {
    let process = child.as_raw_handle() as HANDLE;
    let main = main_thread(child.id())?;
    // The loader starts the client up on the first thread that runs in it.
    let nothing = copy_in(process, &NOTHING, true)?;
    run_in(process, nothing.at as usize, std::ptr::null_mut())?;
    drop(nothing);
    let load_library = loader(process)?;
    let path = copy_in(
        process,
        wide_bytes(&wide(&host.to_string_lossy())).as_slice(),
        false,
    )?;
    if run_in(process, load_library, path.at)? == 0 {
        return Err(format!("{} did not load into the client", host.display()));
    }
    let name = host
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let base = module(process, &name)?
        .ok_or_else(|| format!("{name} is not among the client's modules"))?;
    let text = copy_in(
        process,
        wide_bytes(&wide(&settings.to_text())).as_slice(),
        false,
    )?;
    let answer = run_in(process, base + offset as usize, text.at)?;
    // SAFETY: the client's main thread, held since it was made.
    if unsafe { ResumeThread(main.0) } == u32::MAX {
        return Err("the client could not be let go".to_owned());
    }
    Ok(answer)
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

fn wide_bytes(w: &[u16]) -> Vec<u8> {
    w.iter().flat_map(|c| c.to_le_bytes()).collect()
}

/// The suspended process `pid`'s one thread, its main one, opened to be let go.
fn main_thread(pid: u32) -> Result<Owned, String> {
    // SAFETY: a snapshot of the system's threads, walked with a structure of the size it says,
    // and closed.
    let id = unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0);
        if snap.is_null() || snap as isize == -1 {
            return Err("the client's threads could not be listed".to_owned());
        }
        let snap = Owned(snap);
        let mut entry: THREADENTRY32 = std::mem::zeroed();
        entry.dwSize = u32::try_from(std::mem::size_of::<THREADENTRY32>()).unwrap_or(0);
        let mut found = None;
        let mut more = Thread32First(snap.0, &mut entry) != 0;
        while more {
            if entry.th32OwnerProcessID == pid {
                found = Some(entry.th32ThreadID);
                break;
            }
            more = Thread32Next(snap.0, &mut entry) != 0;
        }
        found.ok_or("the client has no thread")?
    };
    // SAFETY: opens the thread just listed, to resume it.
    let thread = unsafe { OpenThread(THREAD_SUSPEND_RESUME, 0, id) };
    if thread.is_null() {
        return Err("the client's main thread could not be opened".to_owned());
    }
    Ok(Owned(thread))
}

/// `bytes` copied into the client's memory, below four gigabytes where its 32-bit code reaches
/// them; `code` makes them runnable.
fn copy_in(process: HANDLE, bytes: &[u8], code: bool) -> Result<Lent, String> {
    // SAFETY: memory of the client's for the copy, then the copy itself; the memory is the
    // `Lent`'s from here on.
    unsafe {
        let at = VirtualAllocEx(
            process,
            std::ptr::null(),
            bytes.len(),
            MEM_COMMIT | MEM_RESERVE,
            PAGE_READWRITE,
        );
        if at.is_null() {
            return Err("no memory in the client".to_owned());
        }
        let lent = Lent { process, at };
        if u32::try_from(at as usize).is_err() {
            return Err("the client's memory is out of its own reach".to_owned());
        }
        let mut written = 0;
        if WriteProcessMemory(
            process,
            at,
            bytes.as_ptr().cast(),
            bytes.len(),
            &mut written,
        ) == 0
            || written != bytes.len()
        {
            return Err("the client's memory could not be written".to_owned());
        }
        let mut old = 0;
        if code && VirtualProtectEx(process, at, bytes.len(), PAGE_EXECUTE_READ, &mut old) == 0 {
            return Err("the client's memory could not be made runnable".to_owned());
        }
        Ok(lent)
    }
}

/// `function(argument)` run on a thread of the client's, waited for: its exit code.
fn run_in(process: HANDLE, function: usize, argument: *mut c_void) -> Result<u32, String> {
    // SAFETY: `function` is a function of the client's 32-bit code taking one pointer, as a
    // thread's start does; the thread is waited for and its handle closed.
    unsafe {
        let thread = CreateRemoteThread(
            process,
            std::ptr::null(),
            0,
            Some(std::mem::transmute::<
                usize,
                unsafe extern "system" fn(*mut c_void) -> u32,
            >(function)),
            argument,
            0,
            std::ptr::null_mut(),
        );
        if thread.is_null() {
            return Err("no thread could be started in the client".to_owned());
        }
        let thread = Owned(thread);
        let waited = WaitForSingleObject(thread.0, INFINITE);
        let mut code = 0;
        let got = GetExitCodeThread(thread.0, &mut code);
        if waited != WAIT_OBJECT_0 || got == 0 {
            return Err("the client's thread did not finish".to_owned());
        }
        Ok(code)
    }
}

/// The base of the client's 32-bit module called `name` (letter case aside), if it has one.
fn module(process: HANDLE, name: &str) -> Result<Option<usize>, String> {
    let mut modules: Vec<HMODULE> = vec![std::ptr::null_mut(); 512];
    let mut needed = 0u32;
    // SAFETY: the list filled into room of the size given, and each module's name into its own.
    unsafe {
        loop {
            let room = u32::try_from(modules.len() * std::mem::size_of::<HMODULE>())
                .map_err(|e| e.to_string())?;
            if EnumProcessModulesEx(
                process,
                modules.as_mut_ptr(),
                room,
                &mut needed,
                LIST_MODULES_32BIT,
            ) == 0
            {
                return Err("the client's modules could not be listed".to_owned());
            }
            if needed <= room {
                break;
            }
            modules.resize(
                needed as usize / std::mem::size_of::<HMODULE>() + 16,
                std::ptr::null_mut(),
            );
        }
        let count = needed as usize / std::mem::size_of::<HMODULE>();
        for &m in &modules[..count] {
            let mut buf = [0u16; 260];
            let n = GetModuleBaseNameW(process, m, buf.as_mut_ptr(), 260) as usize;
            if String::from_utf16_lossy(&buf[..n.min(260)]).eq_ignore_ascii_case(name) {
                return Ok(Some(m as usize));
            }
        }
    }
    Ok(None)
}

/// A module of the client's, read in its memory.
struct Remote {
    process: HANDLE,
    base: usize,
}

impl Image for Remote {
    fn read(&self, rva: u32, len: usize) -> Option<Vec<u8>> {
        let mut buf = vec![0u8; len];
        let mut read = 0;
        // SAFETY: reads the client's memory into a buffer of `len` bytes.
        let ok = unsafe {
            ReadProcessMemory(
                self.process,
                (self.base + rva as usize) as *const c_void,
                buf.as_mut_ptr().cast(),
                len,
                &mut read,
            )
        };
        (ok != 0 && read == len).then_some(buf)
    }
}

/// The system's library loader (`LoadLibraryW`) in the client: its 32-bit `kernel32.dll`'s, or
/// the library that one forwards it to.
fn loader(process: HANDLE) -> Result<usize, String> {
    let (mut library, mut function) = ("kernel32".to_owned(), "LoadLibraryW".to_owned());
    // A forwarder is followed at most twice.
    for _ in 0..3 {
        let name = format!("{library}.dll");
        let base =
            module(process, &name)?.ok_or_else(|| format!("the client has no 32-bit {name}"))?;
        match pe::find_export(&Remote { process, base }, &function)
            .map_err(|e| format!("{name}: {e}"))?
        {
            Exported::At(rva) => return Ok(base + rva as usize),
            Exported::Forwarded {
                library: l,
                function: f,
            } => (library, function) = (l, f),
        }
    }
    Err("the system's library loader was not found in the client".to_owned())
}
