//! Envolturas finas sobre Win32.

use std::ffi::OsString;
use std::io;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::Path;

use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, HANDLE, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Security::{GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY};
use windows_sys::Win32::Storage::FileSystem::*;
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

pub(crate) struct Handle(pub HANDLE);

impl Drop for Handle {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}

unsafe impl Send for Handle {}
unsafe impl Sync for Handle {}

pub(crate) fn last_error() -> u32 {
    unsafe { GetLastError() }
}

/// Cadena UTF-16 terminada en nulo.
pub(crate) fn wide_z(s: &[u16]) -> Vec<u16> {
    let mut v = Vec::with_capacity(s.len() + 1);
    v.extend_from_slice(s);
    v.push(0);
    v
}

pub(crate) fn to_wide(p: &Path) -> Vec<u16> {
    p.as_os_str().encode_wide().collect()
}

pub(crate) fn from_wide(w: &[u16]) -> OsString {
    OsString::from_wide(w)
}

/// Ruta absoluta (GetFullPathNameW), sin nulo final.
pub(crate) fn full_path(p: &Path) -> io::Result<Vec<u16>> {
    let z = wide_z(&to_wide(p));
    let mut buf = vec![0u16; 1024];
    loop {
        let n = unsafe {
            GetFullPathNameW(z.as_ptr(), buf.len() as u32, buf.as_mut_ptr(), std::ptr::null_mut())
        } as usize;
        if n == 0 {
            return Err(io::Error::last_os_error());
        }
        if n < buf.len() {
            buf.truncate(n);
            return Ok(buf);
        }
        buf.resize(n + 1, 0);
    }
}

/// Prefijo `\\?\` para rutas largas.
pub(crate) fn long_path(full: &[u16]) -> Vec<u16> {
    let s = String::from_utf16_lossy(full);
    if s.starts_with(r"\\?\") || s.starts_with(r"\\.\") {
        return full.to_vec();
    }
    let mut out: Vec<u16> = Vec::with_capacity(full.len() + 8);
    if let Some(rest) = s.strip_prefix(r"\\") {
        out.extend(r"\\?\UNC\".encode_utf16());
        out.extend(rest.encode_utf16());
    } else {
        out.extend(r"\\?\".encode_utf16());
        out.extend_from_slice(full);
    }
    out
}

pub(crate) fn open(path_z: &[u16], access: u32, flags: u32) -> io::Result<Handle> {
    let h = unsafe {
        CreateFileW(
            path_z.as_ptr(),
            access,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            std::ptr::null(),
            OPEN_EXISTING,
            flags,
            std::ptr::null_mut(),
        )
    };
    if h == INVALID_HANDLE_VALUE {
        Err(io::Error::last_os_error())
    } else {
        Ok(Handle(h))
    }
}

/// FILETIME (100 ns desde 1601) → segundos Unix; 0 = desconocido.
#[inline]
pub(crate) fn filetime_to_unix(ft: i64) -> i64 {
    if ft <= 0 {
        0
    } else {
        ft / 10_000_000 - 11_644_473_600
    }
}

pub(crate) fn is_elevated() -> bool {
    unsafe {
        let mut tok: HANDLE = std::ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut tok) == 0 {
            return false;
        }
        let tok = Handle(tok);
        let mut el = TOKEN_ELEVATION { TokenIsElevated: 0 };
        let mut ret = 0u32;
        let ok = GetTokenInformation(
            tok.0,
            TokenElevation,
            &mut el as *mut _ as *mut _,
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut ret,
        );
        ok != 0 && el.TokenIsElevated != 0
    }
}

/// Tamaño de clúster del volumen que contiene `full`; 0 si no se sabe.
pub(crate) fn cluster_size(full: &[u16]) -> u64 {
    let z = wide_z(full);
    let mut root = vec![0u16; full.len() + 8];
    unsafe {
        if GetVolumePathNameW(z.as_ptr(), root.as_mut_ptr(), root.len() as u32) == 0 {
            return 0;
        }
        let (mut spc, mut bps, mut free, mut total) = (0u32, 0u32, 0u32, 0u32);
        if GetDiskFreeSpaceW(root.as_ptr(), &mut spc, &mut bps, &mut free, &mut total) == 0 {
            return 0;
        }
        spc as u64 * bps as u64
    }
}

/// Datos de la carpeta raíz abierta: FRN, número de serie, sistema de archivos y
/// ruta GUID del volumen (`\\?\Volume{...}`).
pub(crate) struct DirIdentity {
    pub frn: u64,
    pub serial: u32,
    pub fs_name: String,
    pub volume_device: Vec<u16>,
    pub is_dir: bool,
}

pub(crate) fn dir_identity(full: &[u16]) -> io::Result<DirIdentity> {
    let z = wide_z(&long_path(full));
    let h = open(&z, FILE_READ_ATTRIBUTES, FILE_FLAG_BACKUP_SEMANTICS)?;
    unsafe {
        let mut info: BY_HANDLE_FILE_INFORMATION = std::mem::zeroed();
        if GetFileInformationByHandle(h.0, &mut info) == 0 {
            return Err(io::Error::last_os_error());
        }
        let frn = ((info.nFileIndexHigh as u64) << 32) | info.nFileIndexLow as u64;
        let mut fs = [0u16; 64];
        if GetVolumeInformationByHandleW(
            h.0,
            std::ptr::null_mut(),
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            fs.as_mut_ptr(),
            fs.len() as u32,
        ) == 0
        {
            return Err(io::Error::last_os_error());
        }
        let fs_len = fs.iter().position(|&c| c == 0).unwrap_or(fs.len());
        let mut buf = vec![0u16; 1024];
        let n = GetFinalPathNameByHandleW(
            h.0,
            buf.as_mut_ptr(),
            buf.len() as u32,
            FILE_NAME_NORMALIZED | VOLUME_NAME_GUID,
        ) as usize;
        if n == 0 || n >= buf.len() {
            return Err(io::Error::last_os_error());
        }
        buf.truncate(n);
        // "\\?\Volume{GUID}\resto" → "\\?\Volume{GUID}"
        let s = String::from_utf16_lossy(&buf);
        let dev = match s.find("}\\") {
            Some(i) => &s[..i + 1],
            None => s.trim_end_matches('\\'),
        };
        Ok(DirIdentity {
            frn,
            serial: info.dwVolumeSerialNumber,
            fs_name: String::from_utf16_lossy(&fs[..fs_len]),
            volume_device: dev.encode_utf16().collect(),
            is_dir: info.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY != 0,
        })
    }
}
