//! The access list that lets in this account alone, given to a folder or a file as it is made: a
//! protected list (nothing inherited from the folder above) with one entry, full control for the
//! account's user.

use std::os::windows::ffi::OsStrExt as _;
use std::os::windows::io::{AsRawHandle as _, FromRawHandle as _, OwnedHandle};
use std::path::Path;

use windows_sys::Win32::Foundation::{
    LocalFree, ERROR_ALREADY_EXISTS, GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Security::Authorization::{
    ConvertSecurityDescriptorToStringSecurityDescriptorW, ConvertSidToStringSidW,
    ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows_sys::Win32::Security::{
    GetFileSecurityW, GetTokenInformation, SetFileSecurityW, TokenUser, DACL_SECURITY_INFORMATION,
    PROTECTED_DACL_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, TOKEN_QUERY,
    TOKEN_USER,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateDirectoryW, CreateFileW, CREATE_NEW, FILE_ATTRIBUTE_NORMAL,
};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

/// `path` as the system's wide text, ended by a zero.
fn wide(path: &Path) -> Vec<u16> {
    path.as_os_str().encode_wide().chain([0]).collect()
}

/// The wide text at `text`, ended by a zero, which the system allocated: read and freed.
fn take_local_text(text: *mut u16) -> String {
    if text.is_null() {
        return String::new();
    }
    let mut len = 0;
    // SAFETY: the system wrote a text ended by a zero at `text`; it is read up to that zero.
    while unsafe { *text.add(len) } != 0 {
        len += 1;
    }
    // SAFETY: `len` units were read above, all within the text.
    let units = unsafe { std::slice::from_raw_parts(text, len) };
    let out = String::from_utf16_lossy(units);
    // SAFETY: the text was allocated by the system with `LocalAlloc`, and is freed once.
    unsafe { LocalFree(text.cast()) };
    out
}

/// This account's user, as the descriptor language writes it.
fn user_sid() -> std::io::Result<String> {
    let mut token: HANDLE = std::ptr::null_mut();
    // SAFETY: the current process's pseudo-handle needs no closing; on success the token's handle
    // is written to `token`.
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) } == 0 {
        return Err(std::io::Error::last_os_error());
    }
    // SAFETY: the handle was just opened for this process, and is owned (and closed) from here.
    let token = unsafe { OwnedHandle::from_raw_handle(token) };
    let mut len = 0u32;
    // SAFETY: with no buffer the call only says how long the user's record is.
    unsafe {
        GetTokenInformation(
            token.as_raw_handle(),
            TokenUser,
            std::ptr::null_mut(),
            0,
            &mut len,
        )
    };
    // Eight-byte units, so the record is aligned as it is laid out.
    let mut buf = vec![0u64; (len as usize).div_ceil(8).max(1)];
    // SAFETY: the buffer is at least `len` bytes long.
    if unsafe {
        GetTokenInformation(
            token.as_raw_handle(),
            TokenUser,
            buf.as_mut_ptr().cast(),
            len,
            &mut len,
        )
    } == 0
    {
        return Err(std::io::Error::last_os_error());
    }
    // SAFETY: the call wrote a `TOKEN_USER` at the buffer's start, aligned for it, and the user's
    // identifier it points to lies within the buffer, which lives to the end of this function.
    let user = unsafe { &*buf.as_ptr().cast::<TOKEN_USER>() };
    let mut text: *mut u16 = std::ptr::null_mut();
    // SAFETY: the identifier is valid (above); the text is written to `text` and freed below.
    if unsafe { ConvertSidToStringSidW(user.User.Sid, &mut text) } == 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(take_local_text(text))
}

/// A security descriptor made from the descriptor language, freed when dropped.
struct Descriptor(PSECURITY_DESCRIPTOR);

impl Descriptor {
    fn new(sddl: &str) -> std::io::Result<Self> {
        let text: Vec<u16> = sddl.encode_utf16().chain([0]).collect();
        let mut sd: PSECURITY_DESCRIPTOR = std::ptr::null_mut();
        // SAFETY: `text` is ended by a zero; on success the descriptor is written to `sd`, and
        // freed by `Drop`.
        if unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                text.as_ptr(),
                SDDL_REVISION_1,
                &mut sd,
                std::ptr::null_mut(),
            )
        } == 0
        {
            return Err(std::io::Error::last_os_error());
        }
        Ok(Self(sd))
    }

    fn attributes(&self) -> SECURITY_ATTRIBUTES {
        SECURITY_ATTRIBUTES {
            nLength: u32::try_from(std::mem::size_of::<SECURITY_ATTRIBUTES>()).unwrap_or(0),
            lpSecurityDescriptor: self.0,
            bInheritHandle: 0,
        }
    }
}

impl Drop for Descriptor {
    fn drop(&mut self) {
        // SAFETY: the descriptor was allocated by the system with `LocalAlloc`, and is freed once.
        unsafe { LocalFree(self.0) };
    }
}

impl std::fmt::Debug for Descriptor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Descriptor")
    }
}

/// Make the folder `dir` with this account's access alone; a folder already there is given the
/// same access list.
pub fn create_dir(dir: &Path) -> std::io::Result<()> {
    let sd = Descriptor::new(&format!("D:P(A;OICI;FA;;;{})", user_sid()?))?;
    let attrs = sd.attributes();
    let path = wide(dir);
    // SAFETY: the path is ended by a zero, and the attributes and their descriptor live through
    // the call.
    if unsafe { CreateDirectoryW(path.as_ptr(), &attrs) } != 0 {
        return Ok(());
    }
    let e = std::io::Error::last_os_error();
    if e.raw_os_error() != i32::try_from(ERROR_ALREADY_EXISTS).ok() {
        return Err(e);
    }
    let meta = std::fs::symlink_metadata(dir)?;
    if !meta.is_dir() || meta.file_type().is_symlink() {
        return Err(std::io::Error::other("not a folder"));
    }
    // SAFETY: as above; the descriptor replaces the folder's access list, protected.
    if unsafe {
        SetFileSecurityW(
            path.as_ptr(),
            DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION,
            sd.0,
        )
    } == 0
    {
        return Err(std::io::Error::last_os_error());
    }
    Ok(())
}

/// Make a new file at `path` with this account's access alone, open for writing.
pub fn create_file(path: &Path) -> std::io::Result<std::fs::File> {
    let sd = Descriptor::new(&format!("D:P(A;;FA;;;{})", user_sid()?))?;
    let attrs = sd.attributes();
    let path = wide(path);
    // SAFETY: the path is ended by a zero, and the attributes and their descriptor live through
    // the call; no template file.
    let handle = unsafe {
        CreateFileW(
            path.as_ptr(),
            GENERIC_WRITE,
            0,
            &attrs,
            CREATE_NEW,
            FILE_ATTRIBUTE_NORMAL,
            std::ptr::null_mut(),
        )
    };
    if handle == INVALID_HANDLE_VALUE {
        return Err(std::io::Error::last_os_error());
    }
    // SAFETY: the handle was just opened, and is owned (and closed) by the file from here.
    Ok(std::fs::File::from(unsafe {
        OwnedHandle::from_raw_handle(handle)
    }))
}

/// The access list of `path` in the descriptor language, and this account's user.
pub fn access_list(path: &Path) -> std::io::Result<(String, String)> {
    let path = wide(path);
    let mut need = 0u32;
    // SAFETY: with no buffer the call only says how long the descriptor is.
    unsafe {
        GetFileSecurityW(
            path.as_ptr(),
            DACL_SECURITY_INFORMATION,
            std::ptr::null_mut(),
            0,
            &mut need,
        )
    };
    let mut buf = vec![0u64; (need as usize).div_ceil(8).max(1)];
    // SAFETY: the buffer is at least `need` bytes long, aligned for a descriptor.
    if unsafe {
        GetFileSecurityW(
            path.as_ptr(),
            DACL_SECURITY_INFORMATION,
            buf.as_mut_ptr().cast(),
            need,
            &mut need,
        )
    } == 0
    {
        return Err(std::io::Error::last_os_error());
    }
    let mut text: *mut u16 = std::ptr::null_mut();
    // SAFETY: the buffer holds the descriptor written above; the text is freed below.
    if unsafe {
        ConvertSecurityDescriptorToStringSecurityDescriptorW(
            buf.as_mut_ptr().cast(),
            SDDL_REVISION_1,
            DACL_SECURITY_INFORMATION,
            &mut text,
            std::ptr::null_mut(),
        )
    } == 0
    {
        return Err(std::io::Error::last_os_error());
    }
    Ok((take_local_text(text), user_sid()?))
}
