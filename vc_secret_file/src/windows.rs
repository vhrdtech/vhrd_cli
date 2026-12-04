//! The Windows calls: DPAPI, the process token and a file's security descriptor. The crate's only unsafe code.

use std::ffi::c_void;
use std::fs::File;
use std::io;
use std::os::windows::io::AsRawHandle;
use std::ptr;

use windows_sys::Win32::Foundation::{CloseHandle, ERROR_SUCCESS, HANDLE, LocalFree};
use windows_sys::Win32::Security::Authorization::{
    ConvertStringSecurityDescriptorToSecurityDescriptorW, GetSecurityInfo, SDDL_REVISION_1,
    SE_FILE_OBJECT, SetSecurityInfo,
};
use windows_sys::Win32::Security::Cryptography::{
    CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
};
use windows_sys::Win32::Security::{
    ACL, DACL_SECURITY_INFORMATION, GetLengthSid, GetSecurityDescriptorDacl, GetTokenInformation,
    IsValidSid, OWNER_SECURITY_INFORMATION, PROTECTED_DACL_SECURITY_INFORMATION,
    PSECURITY_DESCRIPTOR, PSID, TOKEN_QUERY, TOKEN_USER, TokenUser,
};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use zeroize::{Zeroize, Zeroizing};

use crate::Sid;

/// The largest token user information, in bytes: a `TOKEN_USER` and a SID of 15 sub-authorities fit many times over.
const TOKEN_USER_LEN_MAX: u32 = 1024;

/// Seals `plain` with DPAPI in the user's scope, so only this Windows user on this PC opens it.
///
/// `description` is stored in the blob in the clear: a name, never a secret. No dialog is ever shown.
///
/// # Errors
///
/// The OS's error when DPAPI refuses, or `InvalidInput` when `plain` is 4 GiB or more.
pub fn seal(plain: &[u8], description: &str) -> io::Result<Vec<u8>> {
    let input = blob_of(plain)?;
    let description: Vec<u16> = description.encode_utf16().chain([0]).collect();
    let mut output = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: ptr::null_mut(),
    };
    // SAFETY: `input` points into `plain` and `description` is NUL-terminated, both alive for the call, which only
    // reads them; no entropy, reserved or prompt pointers; `output` is written by the call.
    let ok = unsafe {
        CryptProtectData(
            &input,
            description.as_ptr(),
            ptr::null(),
            ptr::null(),
            ptr::null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
    };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: on success `output` holds a LocalAlloc'd buffer of `cbData` bytes that this function owns.
    let sealed = unsafe { take_blob(output, false) };
    Ok(sealed.to_vec())
}

/// Opens bytes sealed by [`seal`] for this Windows user on this PC.
///
/// The bytes come back in a buffer wiped on drop; DPAPI's own buffer is wiped before it is freed. No dialog is ever
/// shown.
///
/// # Errors
///
/// The OS's error when the bytes are not a DPAPI blob, were sealed for another user or PC, or were changed.
pub fn unseal(sealed: &[u8]) -> io::Result<Zeroizing<Vec<u8>>> {
    let input = blob_of(sealed)?;
    let mut output = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: ptr::null_mut(),
    };
    // SAFETY: `input` points into `sealed`, alive for the call, which only reads it; the description is not asked
    // for; no entropy, reserved or prompt pointers; `output` is written by the call.
    let ok = unsafe {
        CryptUnprotectData(
            &input,
            ptr::null_mut(),
            ptr::null(),
            ptr::null(),
            ptr::null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
    };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: on success `output` holds a LocalAlloc'd buffer of `cbData` bytes that this function owns.
    Ok(unsafe { take_blob(output, true) })
}

/// Sets the owner of the open `file` to this process's user, and its access list to one entry: that user, full
/// access. The list is protected, so nothing is inherited from the folder.
///
/// The file must be opened with `WRITE_DAC` and `WRITE_OWNER` access. Call it before the file is written, so no
/// other account could read what it holds.
///
/// # Errors
///
/// The OS's error when the process's token or the file's security does not read or write.
pub fn restrict_to_owner(file: &File) -> io::Result<()> {
    let user = Sid::of_process()?;
    // owner-only, protected: D:P(A;;FA;;;S-1-5-21-...)
    let sddl: Vec<u16> = format!("D:P(A;;FA;;;{user})")
        .encode_utf16()
        .chain([0])
        .collect();
    let mut descriptor: PSECURITY_DESCRIPTOR = ptr::null_mut();
    // SAFETY: `sddl` is NUL-terminated and alive for the call; `descriptor` is written by it, the size is not asked.
    let ok = unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            sddl.as_ptr(),
            SDDL_REVISION_1,
            &mut descriptor,
            ptr::null_mut(),
        )
    };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    let descriptor = Local(descriptor);
    let mut present = 0;
    let mut defaulted = 0;
    let mut dacl: *mut ACL = ptr::null_mut();
    // SAFETY: `descriptor` is a valid descriptor until `Local` frees it at the end of this function; `dacl` then
    // points into it.
    let ok =
        unsafe { GetSecurityDescriptorDacl(descriptor.0, &mut present, &mut dacl, &mut defaulted) };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    if present == 0 || dacl.is_null() {
        return Err(io::Error::other(
            "the owner-only descriptor holds no access list",
        ));
    }
    let mut owner = user.as_bytes().to_vec();
    let what = OWNER_SECURITY_INFORMATION
        | DACL_SECURITY_INFORMATION
        | PROTECTED_DACL_SECURITY_INFORMATION;
    // SAFETY: the handle is the open file's; `owner` holds a valid SID (checked by `Sid`) and `dacl` a valid list,
    // both alive for the call, which copies them.
    let status = unsafe {
        SetSecurityInfo(
            file.as_raw_handle() as HANDLE,
            SE_FILE_OBJECT,
            what,
            owner.as_mut_ptr().cast::<c_void>(),
            ptr::null_mut(),
            dacl,
            ptr::null(),
        )
    };
    if status != ERROR_SUCCESS {
        return Err(io::Error::from_raw_os_error(status as i32));
    }
    Ok(())
}

impl Sid {
    /// The user this process runs as: the user of its token, the same whether it runs elevated or not.
    ///
    /// # Errors
    ///
    /// The OS's error when the token does not read.
    pub fn of_process() -> io::Result<Self> {
        let mut token: HANDLE = ptr::null_mut();
        // SAFETY: the pseudo handle of the current process needs no closing; `token` is written by the call.
        let ok = unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        let token = Handle(token);
        // u64 words, so the buffer is aligned for TOKEN_USER and its pointer
        let mut buf = vec![0u64; TOKEN_USER_LEN_MAX as usize / 8];
        let mut len = 0;
        // SAFETY: `buf` is writable for `TOKEN_USER_LEN_MAX` bytes; `len` is written by the call.
        let ok = unsafe {
            GetTokenInformation(
                token.0,
                TokenUser,
                buf.as_mut_ptr().cast::<c_void>(),
                TOKEN_USER_LEN_MAX,
                &mut len,
            )
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: on success `buf` begins with a TOKEN_USER whose SID pointer points into `buf`, alive here.
        let sid = unsafe { (*buf.as_ptr().cast::<TOKEN_USER>()).User.Sid };
        // SAFETY: `sid` points into `buf`, which outlives the copy.
        unsafe { sid_from(sid) }
    }

    /// The owner of the open `file`, from its security descriptor.
    ///
    /// The file must be opened with `READ_CONTROL` access, which a file opened for reading has.
    ///
    /// # Errors
    ///
    /// The OS's error when the descriptor does not read.
    pub fn owner_of(file: &File) -> io::Result<Self> {
        let mut owner: PSID = ptr::null_mut();
        let mut descriptor: PSECURITY_DESCRIPTOR = ptr::null_mut();
        // SAFETY: the handle is the open file's; `owner` and `descriptor` are written by the call, the other outputs
        // are not asked for.
        let status = unsafe {
            GetSecurityInfo(
                file.as_raw_handle() as HANDLE,
                SE_FILE_OBJECT,
                OWNER_SECURITY_INFORMATION,
                &mut owner,
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
                &mut descriptor,
            )
        };
        if status != ERROR_SUCCESS {
            return Err(io::Error::from_raw_os_error(status as i32));
        }
        let descriptor = Local(descriptor);
        if owner.is_null() {
            return Err(io::Error::other(
                "the file's security descriptor names no owner",
            ));
        }
        // SAFETY: `owner` points into `descriptor`, freed only when `descriptor` drops after the copy.
        let sid = unsafe { sid_from(owner) };
        drop(descriptor);
        sid
    }
}

/// A copy of the SID at `sid`.
///
/// # Safety
///
/// `sid` points to memory that holds a SID or garbage and stays valid for the call.
unsafe fn sid_from(sid: PSID) -> io::Result<Sid> {
    // SAFETY: the caller keeps `sid` valid; IsValidSid only reads it.
    if unsafe { IsValidSid(sid) } == 0 {
        return Err(io::Error::other("the OS gave an invalid SID"));
    }
    // SAFETY: a valid SID of this length, as GetLengthSid says, is readable at `sid`.
    let bytes = unsafe {
        let len = GetLengthSid(sid) as usize;
        std::slice::from_raw_parts(sid.cast::<u8>(), len)
    };
    Sid::from_bytes(bytes).map_err(io::Error::other)
}

/// A DPAPI blob that points at `bytes`, for a call that only reads it.
fn blob_of(bytes: &[u8]) -> io::Result<CRYPT_INTEGER_BLOB> {
    let len = u32::try_from(bytes.len())
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "4 GiB or more"))?;
    Ok(CRYPT_INTEGER_BLOB {
        cbData: len,
        pbData: bytes.as_ptr().cast_mut(),
    })
}

/// The bytes of a blob DPAPI allocated, copied into a buffer wiped on drop; DPAPI's buffer is wiped when `wipe` says
/// so, then freed.
///
/// # Safety
///
/// `blob` is DPAPI's output of a successful call: `cbData` bytes at `pbData`, allocated by LocalAlloc and owned by
/// the caller.
unsafe fn take_blob(blob: CRYPT_INTEGER_BLOB, wipe: bool) -> Zeroizing<Vec<u8>> {
    let owned = Local(blob.pbData.cast::<c_void>());
    if blob.pbData.is_null() {
        return Zeroizing::new(Vec::new());
    }
    // SAFETY: the caller's contract: `cbData` bytes at `pbData`, owned here until `owned` frees them.
    let bytes = unsafe { std::slice::from_raw_parts_mut(blob.pbData, blob.cbData as usize) };
    let copy = Zeroizing::new(bytes.to_vec());
    if wipe {
        bytes.zeroize();
    }
    drop(owned);
    copy
}

/// Memory Windows allocated with LocalAlloc, freed on drop.
struct Local(*mut c_void);

impl Drop for Local {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: the pointer came from a Windows call that hands its LocalAlloc'd buffer to the caller, and is
            // freed once.
            unsafe { LocalFree(self.0) };
        }
    }
}

/// A kernel handle, closed on drop.
struct Handle(HANDLE);

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: a handle opened by this crate and closed once.
        unsafe { CloseHandle(self.0) };
    }
}
