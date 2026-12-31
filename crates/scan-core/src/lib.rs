//! scan-core: escanea una unidad o carpeta de Windows 10 y construye un árbol compacto.
//!
//! Dos motores: lectura directa de la MFT (NTFS + administrador, muy rápido) y recorrido
//! de directorios (cualquier sistema de archivos, sin permisos especiales).
//!
//! Diferencias entre motores (medidas en C:\, ver informe del agente scan-core):
//! - Hard links: la MFT cuenta el tamaño una vez (el primer enlace en orden BFS desde la
//!   raíz escaneada; los demás llevan HARDLINK_DUP). El recorrido no los detecta.
//! - Metarchivos NTFS ($MFT, $LogFile, $Extend\..): solo los ve la MFT, como hijos de la raíz.
//! - Archivos residentes (datos dentro del registro MFT): asignado 0 en los dos motores.
//! - Flujos de datos con nombre: la MFT los suma al asignado (no al lógico); el recorrido no.
//! - Archivos abiertos para escritura: el recorrido usa la copia del directorio, que NTFS
//!   actualiza con retraso; la MFT da el valor actual.
//! - Errores: en la MFT, registros rotos + huérfanos (solo al escanear el volumen entero);
//!   en el recorrido, carpetas que no se pudieron abrir/listar (UNREADABLE).
//!
//! CONTRATO PÚBLICO: las firmas de este archivo las usan `treemap`-consumidores y `src-tauri`.
//! No cambiar nombres, tipos ni semántica sin actualizar CONTRACT.md.

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::Instant;

mod mft;
mod tree;
mod walk;
mod win;

pub type NodeId = u32;
pub const NO_NODE: NodeId = u32::MAX;
/// Extensión internada. 0 = sin extensión.
pub type ExtId = u32;

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ScanMode {
    Mft,
    Walk,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SizeKind {
    /// Tamaño de los datos (EndOfFile).
    Logical,
    /// Espacio ocupado en disco (AllocationSize).
    Allocated,
}

#[derive(Clone, Debug, Default)]
pub struct ScanOptions {
    /// Usar el recorrido de directorios aunque la MFT esté disponible.
    pub force_walk: bool,
    /// Hilos para el recorrido; 0 = automático.
    pub threads: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Phase {
    Starting,
    ReadingMft,
    Walking,
    Building,
    Done,
}

#[derive(Clone, Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    pub phase: Phase,
    pub files: u64,
    pub dirs: u64,
    pub bytes: u64,
    /// 0..1 cuando se conoce (MFT), -1 si no.
    pub fraction: f32,
}

/// Bits devueltos por `Tree::flags`.
pub mod flags {
    /// Hard link cuyo tamaño ya se cuenta en otra ruta: `size()` = 0.
    pub const HARDLINK_DUP: u8 = 1;
    /// No se pudo leer (acceso denegado, etc.). En carpetas: su contenido es incompleto.
    pub const UNREADABLE: u8 = 2;
    /// Punto de reparación / unión / symlink: no se sigue.
    pub const REPARSE: u8 = 4;
    pub const HIDDEN: u8 = 8;
    pub const SYSTEM: u8 = 16;
}

#[derive(Debug, thiserror::Error)]
pub enum ScanError {
    #[error("escaneo cancelado")]
    Cancelled,
    #[error("ruta no válida: {0}")]
    BadPath(String),
    #[error("{0}")]
    Io(#[from] std::io::Error),
    #[error("{0}")]
    Other(String),
}

#[derive(Clone, Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanStats {
    pub mode: ScanMode,
    pub files: u64,
    pub dirs: u64,
    pub logical: u64,
    pub allocated: u64,
    /// Entradas que no se pudieron leer.
    pub errors: u64,
    pub elapsed_ms: u64,
}

/// ¿El proceso tiene token elevado (necesario para leer la MFT)?
pub fn is_elevated() -> bool {
    win::is_elevated()
}

/// Escanea `path` (raíz de unidad "C:\\" o cualquier carpeta).
///
/// Usa la MFT si: NTFS, proceso elevado y `!opts.force_walk`; si la lectura de la MFT falla,
/// cae al recorrido de directorios. `progress` se llama a menudo (el llamador limita la
/// frecuencia). Si `cancel` pasa a true, devuelve `ScanError::Cancelled` pronto (< 0,5 s).
pub fn scan(
    path: &Path,
    opts: &ScanOptions,
    progress: &(dyn Fn(&Progress) + Sync),
    cancel: &AtomicBool,
) -> Result<Tree, ScanError> {
    let t0 = Instant::now();
    progress(&Progress { phase: Phase::Starting, files: 0, dirs: 0, bytes: 0, fraction: -1.0 });
    if path.as_os_str().is_empty() {
        return Err(ScanError::BadPath(String::new()));
    }
    let full = win::full_path(path).map_err(|_| ScanError::BadPath(path.display().to_string()))?;
    let ctx = ScanCtx {
        full,
        root_name: path.as_os_str().to_string_lossy().into_owned(),
        opts,
        progress,
        cancel,
        t0,
    };
    let mut tree = if !opts.force_walk && is_elevated() {
        match mft::scan(&ctx) {
            Ok(t) => t,
            Err(ScanError::Cancelled) => return Err(ScanError::Cancelled),
            Err(e) => {
                if std::env::var_os("CANOPY_SCAN_DEBUG").is_some() {
                    eprintln!("scan-core: MFT falló ({e}); se usa el recorrido");
                }
                walk::scan(&ctx)?
            }
        }
    } else {
        walk::scan(&ctx)?
    };
    tree.stats.elapsed_ms = t0.elapsed().as_millis() as u64;
    let s = &tree.stats;
    progress(&Progress {
        phase: Phase::Done,
        files: s.files,
        dirs: s.dirs,
        bytes: s.logical,
        fraction: 1.0,
    });
    Ok(tree)
}

/// Contexto común a los dos motores.
pub(crate) struct ScanCtx<'a> {
    /// Ruta absoluta (UTF-16, sin nulo).
    pub full: Vec<u16>,
    /// Nombre de la raíz: la ruta tal cual la dio el llamador.
    pub root_name: String,
    pub opts: &'a ScanOptions,
    pub progress: &'a (dyn Fn(&Progress) + Sync),
    pub cancel: &'a AtomicBool,
    pub t0: Instant,
}

impl ScanCtx<'_> {
    pub fn cancelled(&self) -> bool {
        self.cancel.load(std::sync::atomic::Ordering::Relaxed)
    }
    pub fn root_path(&self) -> PathBuf {
        PathBuf::from(win::from_wide(&self.full))
    }
}

/// Árbol inmutable salvo `remove`. Invariantes:
/// - la raíz es el nodo 0;
/// - `parent(id) < id` para todo nodo que no sea la raíz (permite agregar en un solo
///   recorrido inverso de 0..len);
/// - `children(id)` está ordenado por tamaño lógico descendente.
pub struct Tree {
    // Struct-of-arrays indexado por NodeId (orden BFS; los hijos de un nodo son contiguos).
    pub(crate) root_path: PathBuf,
    pub(crate) root_name: String,
    pub(crate) stats: ScanStats,
    pub(crate) parent: Vec<u32>,
    pub(crate) name_off: Vec<u32>,
    pub(crate) name_len: Vec<u16>,
    pub(crate) names: String,
    /// Archivos: tamaño real (también en HARDLINK_DUP). Carpetas: suma del subárbol.
    pub(crate) logical: Vec<u64>,
    pub(crate) alloc: Vec<u64>,
    pub(crate) mtime: Vec<i64>,
    pub(crate) files: Vec<u32>,
    pub(crate) dirs: Vec<u32>,
    pub(crate) ext: Vec<u32>,
    /// Bits públicos + tree::F_DIR + tree::F_REMOVED.
    pub(crate) flags: Vec<u8>,
    pub(crate) kid_start: Vec<u32>,
    pub(crate) kid_len: Vec<u32>,
    pub(crate) kids: Vec<u32>,
    pub(crate) ext_names: Vec<Box<str>>,
}

impl Tree {
    pub fn root(&self) -> NodeId {
        0
    }
    /// Número de nodos (incluidos los retirados con `remove`).
    pub fn len(&self) -> usize {
        self.parent.len()
    }
    /// Nunca es vacío tras un escaneo (siempre está la raíz).
    pub fn is_empty(&self) -> bool {
        self.parent.is_empty()
    }
    pub fn root_path(&self) -> &Path {
        &self.root_path
    }
    pub fn stats(&self) -> &ScanStats {
        &self.stats
    }
    /// Nombre del nodo. Para la raíz: la ruta escaneada tal cual ("C:\\", "D:\\Juegos").
    pub fn name(&self, id: NodeId) -> &str {
        if id == 0 {
            return &self.root_name;
        }
        let i = id as usize;
        let off = self.name_off[i] as usize;
        &self.names[off..off + self.name_len[i] as usize]
    }
    /// `NO_NODE` para la raíz.
    pub fn parent(&self, id: NodeId) -> NodeId {
        self.parent[id as usize]
    }
    /// Hijos ordenados por tamaño lógico descendente. Vacío en archivos.
    pub fn children(&self, id: NodeId) -> &[NodeId] {
        let i = id as usize;
        let s = self.kid_start[i] as usize;
        &self.kids[s..s + self.kid_len[i] as usize]
    }
    pub fn is_dir(&self, id: NodeId) -> bool {
        self.flags[id as usize] & tree::F_DIR != 0
    }
    /// Carpetas: suma del subárbol. Archivos duplicados por hard link: 0.
    pub fn size(&self, id: NodeId, kind: SizeKind) -> u64 {
        if self.flags[id as usize] & flags::HARDLINK_DUP != 0 {
            0
        } else {
            self.raw_size(id, kind)
        }
    }
    /// Como `size`, pero en archivos HARDLINK_DUP devuelve el tamaño real.
    pub fn raw_size(&self, id: NodeId, kind: SizeKind) -> u64 {
        match kind {
            SizeKind::Logical => self.logical[id as usize],
            SizeKind::Allocated => self.alloc[id as usize],
        }
    }
    /// Segundos Unix de la última modificación; 0 = desconocido. Carpetas: el más reciente
    /// de su subárbol.
    pub fn mtime(&self, id: NodeId) -> i64 {
        self.mtime[id as usize]
    }
    /// Archivos en el subárbol (un archivo cuenta 1).
    pub fn file_count(&self, id: NodeId) -> u64 {
        self.files[id as usize] as u64
    }
    /// Carpetas en el subárbol, sin contar la propia.
    pub fn dir_count(&self, id: NodeId) -> u64 {
        self.dirs[id as usize] as u64
    }
    pub fn ext(&self, id: NodeId) -> ExtId {
        self.ext[id as usize]
    }
    /// Extensión en minúsculas sin punto ("mp4"); "" para 0.
    pub fn ext_name(&self, ext: ExtId) -> &str {
        &self.ext_names[ext as usize]
    }
    /// Número de extensiones distintas (ExtId válidos: 0..ext_count()).
    pub fn ext_count(&self) -> usize {
        self.ext_names.len()
    }
    /// Bits de `flags::*`.
    pub fn flags(&self, id: NodeId) -> u8 {
        self.flags[id as usize] & tree::F_PUBLIC
    }
    /// Ruta absoluta completa.
    pub fn path(&self, id: NodeId) -> PathBuf {
        let mut chain = Vec::new();
        let mut v = id;
        while v != 0 && v != NO_NODE {
            chain.push(v);
            v = self.parent[v as usize];
        }
        let mut s = self.root_path.as_os_str().to_string_lossy().into_owned();
        for &c in chain.iter().rev() {
            if !s.ends_with('\\') && !s.ends_with('/') {
                s.push('\\');
            }
            s.push_str(self.name(c));
        }
        PathBuf::from(s)
    }
    /// Quita el subárbol `id` (tras enviarlo a la papelera): lo saca de los hijos de su padre
    /// y resta tamaños, cuentas y stats de todos los ancestros. `is_removed` pasa a true.
    pub fn remove(&mut self, id: NodeId) {
        self.remove_impl(id)
    }
    pub fn is_removed(&self, id: NodeId) -> bool {
        self.flags[id as usize] & tree::F_REMOVED != 0
    }
}
