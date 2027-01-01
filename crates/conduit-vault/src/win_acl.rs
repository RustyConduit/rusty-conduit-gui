//! Owner-only files on Windows.
//!
//! The DACL is protected (nothing is inherited from the parent) and holds exactly one ACE, for
//! the current user's SID: no SYSTEM, Administrators, or Everyone entry. It is set when the file
//! is created, so there is no moment at which another account can open it.

use std::ffi::{c_void, OsStr};
use std::fs;
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::FromRawHandle;
use std::path::{Path, PathBuf};
use std::ptr;

use windows_sys::Win32::Foundation::{
    CloseHandle, LocalFree, GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows_sys::Win32::Security::{
    GetTokenInformation, TokenUser, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, TOKEN_QUERY,
    TOKEN_USER,
};
use windows_sys::Win32::Storage::FileSystem::{CreateFileW, CREATE_NEW, FILE_ATTRIBUTE_NORMAL};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

/// Paths this long or longer need the `\\?\` form, which `std::fs` adds by itself but
/// `CreateFileW` does not. Just under `MAX_PATH` (260).
const LONG_PATH: usize = 248;

/// Creates `path` for writing, with full access for the current user only. It is not shared
/// while open. An existing path fails with `AlreadyExists`.
pub(crate) fn create_owner_only_file(path: &Path) -> io::Result<fs::File> {
    let mut security = SecurityAttributes::from_sddl(&owner_only_sddl()?)?;
    let name = wide(long_path(path).as_os_str());
    if name[..name.len() - 1].contains(&0) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "the path contains a NUL"));
    }
    // SAFETY: `name` is NUL-terminated and `security` is valid; both outlive the call.
    let handle = unsafe {
        CreateFileW(
            name.as_ptr(),
            GENERIC_WRITE,
            0,
            security.as_mut_ptr(),
            CREATE_NEW,
            FILE_ATTRIBUTE_NORMAL,
            ptr::null_mut(),
        )
    };
    if handle == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: `handle` is an open file handle that nothing else owns.
    Ok(unsafe { fs::File::from_raw_handle(handle) })
}

/// Full access for the current user on a file.
fn owner_only_sddl() -> io::Result<String> {
    Ok(format!("D:P(A;;FA;;;{})", current_user_sid()?))
}

/// `path`, in its `\\?\` form if it is too long for a plain one. The parent must exist.
fn long_path(path: &Path) -> PathBuf {
    if path.as_os_str().encode_wide().count() < LONG_PATH {
        return path.to_path_buf();
    }
    match (path.parent().map(fs::canonicalize), path.file_name()) {
        (Some(Ok(parent)), Some(name)) => parent.join(name),
        _ => path.to_path_buf(),
    }
}

/// A `SECURITY_ATTRIBUTES` that owns its security descriptor.
struct SecurityAttributes {
    attributes: SECURITY_ATTRIBUTES,
}

impl SecurityAttributes {
    fn from_sddl(sddl: &str) -> io::Result<Self> {
        let text = wide(OsStr::new(sddl));
        let mut descriptor: PSECURITY_DESCRIPTOR = ptr::null_mut();
        // SAFETY: `text` is NUL-terminated and outlives the call; on success the descriptor is
        // allocated with `LocalAlloc` and freed in `drop`.
        let converted = unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                text.as_ptr(),
                SDDL_REVISION_1,
                &mut descriptor,
                ptr::null_mut(),
            )
        };
        if converted == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(Self {
            attributes: SECURITY_ATTRIBUTES {
                nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
                lpSecurityDescriptor: descriptor,
                bInheritHandle: 0,
            },
        })
    }

    /// Valid for as long as `self` is.
    fn as_mut_ptr(&mut self) -> *mut SECURITY_ATTRIBUTES {
        &mut self.attributes
    }
}

impl Drop for SecurityAttributes {
    fn drop(&mut self) {
        // SAFETY: the descriptor came from `LocalAlloc` and is freed exactly once.
        unsafe { LocalFree(self.attributes.lpSecurityDescriptor) };
    }
}

/// The current process user's SID in string form (`S-1-5-21-…`).
fn current_user_sid() -> io::Result<String> {
    let mut token: HANDLE = ptr::null_mut();
    // SAFETY: the pseudo-handle from `GetCurrentProcess` needs no closing; `token` is written
    // on success and closed below.
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) } == 0 {
        return Err(io::Error::last_os_error());
    }
    let sid = token_user_sid(token);
    // SAFETY: `token` is a handle this function opened and closes exactly once.
    unsafe { CloseHandle(token) };
    sid
}

fn token_user_sid(token: HANDLE) -> io::Result<String> {
    let mut needed = 0u32;
    // SAFETY: a null buffer of length 0 only asks for the required size.
    unsafe { GetTokenInformation(token, TokenUser, ptr::null_mut(), 0, &mut needed) };
    if needed == 0 {
        return Err(io::Error::last_os_error());
    }
    // `u64` elements keep the buffer aligned for `TOKEN_USER`, which starts with a pointer.
    let mut buffer = vec![0u64; (needed as usize).div_ceil(8)];
    // SAFETY: `buffer` holds at least `needed` writable bytes.
    let read = unsafe {
        GetTokenInformation(
            token,
            TokenUser,
            buffer.as_mut_ptr().cast::<c_void>(),
            needed,
            &mut needed,
        )
    };
    if read == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: on success the buffer starts with a `TOKEN_USER` whose SID points into it.
    let sid = unsafe { (*buffer.as_ptr().cast::<TOKEN_USER>()).User.Sid };
    let mut text = ptr::null_mut();
    // SAFETY: `sid` is valid while `buffer` lives; on success `text` is a `LocalAlloc`ed,
    // NUL-terminated string that is freed below.
    if unsafe { ConvertSidToStringSidW(sid, &mut text) } == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: `text` is NUL-terminated and freed exactly once.
    let sid = unsafe {
        let value = from_wide_ptr(text);
        LocalFree(text.cast());
        value
    };
    Ok(sid)
}

fn wide(text: &OsStr) -> Vec<u16> {
    text.encode_wide().chain(std::iter::once(0)).collect()
}

/// # Safety
/// `text` must point to a NUL-terminated UTF-16 string.
unsafe fn from_wide_ptr(text: *const u16) -> String {
    let mut len = 0;
    // SAFETY: the caller guarantees a terminating NUL within the allocation.
    unsafe {
        while *text.add(len) != 0 {
            len += 1;
        }
        String::from_utf16_lossy(std::slice::from_raw_parts(text, len))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use uuid::Uuid;
    use windows_sys::Win32::Security::Authorization::{
        ConvertSecurityDescriptorToStringSecurityDescriptorW, GetNamedSecurityInfoW,
        SE_FILE_OBJECT,
    };
    use windows_sys::Win32::Security::DACL_SECURITY_INFORMATION;

    fn test_dir() -> PathBuf {
        let dir = std::env::temp_dir().join(format!("conduit-vault-acl-{}", Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// The DACL in `descriptor`, as SDDL.
    fn to_sddl(descriptor: PSECURITY_DESCRIPTOR) -> String {
        let mut text = ptr::null_mut();
        // SAFETY: `descriptor` is valid for the call; on success `text` is a `LocalAlloc`ed,
        // NUL-terminated string that is freed here.
        unsafe {
            let converted = ConvertSecurityDescriptorToStringSecurityDescriptorW(
                descriptor,
                SDDL_REVISION_1,
                DACL_SECURITY_INFORMATION,
                &mut text,
                ptr::null_mut(),
            );
            assert_ne!(converted, 0, "{}", io::Error::last_os_error());
            let value = from_wide_ptr(text);
            LocalFree(text.cast());
            value
        }
    }

    /// Checks that the DACL of `path` is protected and its only ACE is the current user's.
    fn assert_owner_only(path: &Path) {
        let name = wide(path.as_os_str());
        let mut descriptor: PSECURITY_DESCRIPTOR = ptr::null_mut();
        // SAFETY: `name` is NUL-terminated; on success `descriptor` is freed below.
        let status = unsafe {
            GetNamedSecurityInfoW(
                name.as_ptr(),
                SE_FILE_OBJECT,
                DACL_SECURITY_INFORMATION,
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
                &mut descriptor,
            )
        };
        assert_eq!(status, 0, "{}", io::Error::from_raw_os_error(status as i32));
        let actual = to_sddl(descriptor);
        // SAFETY: `descriptor` came from `LocalAlloc` and is freed exactly once.
        unsafe { LocalFree(descriptor) };
        // Compared after the same conversion, which may print the SID as an alias such as `LA`.
        let wanted = SecurityAttributes::from_sddl(&owner_only_sddl().unwrap()).unwrap();
        let wanted = to_sddl(wanted.attributes.lpSecurityDescriptor);
        assert!(actual.starts_with("D:P"), "the DACL is not protected: {actual}");
        assert_eq!(actual[actual.find('(').unwrap()..], wanted[wanted.find('(').unwrap()..]);
    }

    #[test]
    fn a_new_file_is_owner_only_and_stays_so_after_a_rename() {
        let dir = test_dir();
        let (temp, path) = (dir.join("a.tmp"), dir.join("a.bin"));
        let mut file = create_owner_only_file(&temp).unwrap();
        file.write_all(b"secret").unwrap();
        file.sync_all().unwrap();
        drop(file);
        assert_owner_only(&temp);
        fs::rename(&temp, &path).unwrap();
        assert_owner_only(&path);
        assert_eq!(fs::read(&path).unwrap(), b"secret");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_existing_file_is_not_reused() {
        let dir = test_dir();
        let path = dir.join("taken");
        fs::write(&path, b"x").unwrap();
        let error = create_owner_only_file(&path).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_path_longer_than_max_path_works() {
        let dir = test_dir();
        let deep = dir.join("d".repeat(120)).join("e".repeat(120));
        fs::create_dir_all(&deep).unwrap();
        let path = deep.join("long.bin");
        drop(create_owner_only_file(&path).unwrap());
        assert!(path.is_file());
        let _ = fs::remove_dir_all(&dir);
    }
}
