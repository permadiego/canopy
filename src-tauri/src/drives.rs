//! Lista de unidades lógicas.

use serde::Serialize;
use windows_sys::Win32::Storage::FileSystem::{
    GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives, GetVolumeInformationW,
};
use windows_sys::Win32::System::Diagnostics::Debug::{SetErrorMode, SEM_FAILCRITICALERRORS};

use crate::winutil::wide;

const DRIVE_REMOVABLE: u32 = 2;
const DRIVE_FIXED: u32 = 3;
const DRIVE_REMOTE: u32 = 4;
const DRIVE_CDROM: u32 = 5;
const DRIVE_NO_ROOT_DIR: u32 = 1;

#[derive(Serialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Drive {
    pub path: String,
    pub label: String,
    pub fs: String,
    pub total: u64,
    pub free: u64,
    pub kind: &'static str,
}

fn from_wide(b: &[u16]) -> String {
    let n = b.iter().position(|&c| c == 0).unwrap_or(b.len());
    String::from_utf16_lossy(&b[..n])
}

/// Evita los diálogos del sistema "no hay disco en la unidad".
pub fn silence_critical_errors() {
    // SAFETY: llamada sin punteros.
    unsafe {
        SetErrorMode(SEM_FAILCRITICALERRORS);
    }
}

pub fn list() -> Vec<Drive> {
    // SAFETY: llamada sin punteros.
    let mascara = unsafe { GetLogicalDrives() };
    let mut out = Vec::new();
    for i in 0..26u32 {
        if mascara & (1 << i) == 0 {
            continue;
        }
        let ruta = format!("{}:\\", (b'A' + i as u8) as char);
        let w = wide(&ruta);
        // SAFETY: `w` es una cadena nula válida.
        let tipo = unsafe { GetDriveTypeW(w.as_ptr()) };
        if tipo == DRIVE_NO_ROOT_DIR {
            continue;
        }
        let kind = match tipo {
            DRIVE_FIXED => "fixed",
            DRIVE_REMOVABLE => "removable",
            DRIVE_REMOTE => "network",
            DRIVE_CDROM => "cdrom",
            _ => "other",
        };

        let mut etiqueta = [0u16; 261];
        let mut fs = [0u16; 261];
        // SAFETY: búferes con la longitud indicada; los demás parámetros son opcionales.
        let ok = unsafe {
            GetVolumeInformationW(
                w.as_ptr(),
                etiqueta.as_mut_ptr(),
                etiqueta.len() as u32,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                fs.as_mut_ptr(),
                fs.len() as u32,
            )
        } != 0;

        let (mut libre, mut total, mut libre_total) = (0u64, 0u64, 0u64);
        // SAFETY: punteros a variables locales válidas.
        let ok_esp =
            unsafe { GetDiskFreeSpaceExW(w.as_ptr(), &mut libre, &mut total, &mut libre_total) }
                != 0;

        out.push(Drive {
            path: ruta,
            label: if ok { from_wide(&etiqueta) } else { String::new() },
            fs: if ok { from_wide(&fs) } else { String::new() },
            total: if ok_esp { total } else { 0 },
            free: if ok_esp { libre } else { 0 },
            kind,
        });
    }
    out
}
