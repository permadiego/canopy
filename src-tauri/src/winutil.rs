//! Utilidades de Windows: abrir, mostrar en el Explorador, relanzar como administrador.

use std::os::windows::ffi::OsStrExt;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::ptr::null;

use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

/// Cadena UTF-16 terminada en nulo.
pub fn wide(s: impl AsRef<std::ffi::OsStr>) -> Vec<u16> {
    s.as_ref().encode_wide().chain(std::iter::once(0)).collect()
}

/// ShellExecuteW devuelve un valor > 32 si tuvo éxito.
fn shell_execute(verbo: &str, archivo: &Path) -> Result<(), isize> {
    let verbo = wide(verbo);
    let archivo = wide(archivo);
    // SAFETY: los búferes son cadenas nulas válidas que viven durante la llamada.
    let r = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verbo.as_ptr(),
            archivo.as_ptr(),
            null(),
            null(),
            SW_SHOWNORMAL,
        )
    } as isize;
    if r > 32 {
        Ok(())
    } else {
        Err(r)
    }
}

/// Abre con la aplicación predeterminada.
pub fn open(path: &Path) -> Result<(), String> {
    shell_execute("open", path)
        .map_err(|c| format!("no se pudo abrir «{}» (código {c})", path.display()))
}

/// Abre el Explorador con el elemento seleccionado.
pub fn reveal(path: &Path) -> Result<(), String> {
    // raw_arg: Explorador exige `/select,"ruta"` tal cual, sin el escapado de Command
    std::process::Command::new("explorer.exe")
        .raw_arg(format!("/select,\"{}\"", path.display()))
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("no se pudo abrir el Explorador: {e}"))
}

/// Lanza este mismo ejecutable con el verbo "runas" (aviso UAC). No cierra la app actual.
pub fn run_as_admin() -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| format!("no se encontró el ejecutable: {e}"))?;
    shell_execute("runas", &exe).map_err(|c| {
        if c == 5 {
            // SE_ERR_ACCESSDENIED: el usuario rechazó el aviso de UAC
            "no se concedieron permisos de administrador".to_string()
        } else {
            format!("no se pudo relanzar como administrador (código {c})")
        }
    })
}
