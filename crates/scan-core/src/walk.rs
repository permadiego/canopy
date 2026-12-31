//! Motor de recorrido de directorios (cualquier sistema de archivos, sin permisos especiales).
//!
//! Cada carpeta se abre con FILE_LIST_DIRECTORY y se lista en bloque con
//! GetFileInformationByHandleEx(FileFullDirectoryInfo), que trae tamaño, asignado, fecha y
//! atributos sin abrir cada archivo. Las subcarpetas se recorren en paralelo (rayon).
//! Los hard links no se detectan: cada enlace cuenta su tamaño completo.

use std::cell::RefCell;
use std::sync::atomic::{AtomicU64, Ordering};

use rayon::prelude::*;
use windows_sys::Win32::Foundation::{ERROR_INVALID_PARAMETER, ERROR_NO_MORE_FILES, ERROR_NOT_SUPPORTED};
use windows_sys::Win32::Storage::FileSystem::*;

use crate::tree::{self, Raw, F_DIR};
use crate::win;
use crate::{flags, Phase, Progress, ScanCtx, ScanError, ScanMode, Tree, NO_NODE};

const BUF_BYTES: usize = 256 * 1024;
const NO_SUB: u32 = u32::MAX;
/// Bit de etiqueta de reparación "name surrogate" (unión, symlink, punto de montaje).
const TAG_NAME_SURROGATE: u32 = 0x2000_0000;

struct Entry {
    name_len: u16,
    logical: u64,
    alloc: u64,
    mtime: i64,
    flags: u8,
    sub: u32,
}

#[derive(Default)]
struct DirOut {
    names: String,
    entries: Vec<Entry>,
    subs: Vec<DirOut>,
}

struct Shared<'a> {
    ctx: &'a ScanCtx<'a>,
    files: AtomicU64,
    dirs: AtomicU64,
    bytes: AtomicU64,
    errors: AtomicU64,
    /// Tamaño de clúster (u64::MAX si no se sabe: así nunca se anula el asignado).
    cluster: u64,
}

thread_local! {
    static BUF: RefCell<Vec<u64>> = RefCell::new(vec![0u64; BUF_BYTES / 8]);
}

pub(crate) fn scan(ctx: &ScanCtx) -> Result<Tree, ScanError> {
    (ctx.progress)(&Progress { phase: Phase::Walking, files: 0, dirs: 0, bytes: 0, fraction: -1.0 });
    let mut root_path = win::long_path(&ctx.full);
    while root_path.len() > 7 && root_path.last() == Some(&(b'\\' as u16)) && !is_drive_root(&root_path) {
        root_path.pop();
    }
    let attrs = unsafe { GetFileAttributesW(win::wide_z(&root_path).as_ptr()) };
    if attrs == INVALID_FILE_ATTRIBUTES {
        return Err(ScanError::Io(std::io::Error::last_os_error()));
    }
    if attrs & FILE_ATTRIBUTE_DIRECTORY == 0 {
        return Err(ScanError::BadPath(ctx.root_name.clone()));
    }

    let sh = Shared {
        ctx,
        files: AtomicU64::new(0),
        dirs: AtomicU64::new(0),
        bytes: AtomicU64::new(0),
        errors: AtomicU64::new(0),
        cluster: match win::cluster_size(&ctx.full) {
            0 => u64::MAX,
            c => c,
        },
    };
    let threads = if ctx.opts.threads > 0 {
        ctx.opts.threads
    } else {
        std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4) * 2
    };
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(threads)
        .stack_size(16 << 20)
        .build()
        .map_err(|e| ScanError::Other(e.to_string()))?;

    // La raíz tiene que poder abrirse; si no, es un error del escaneo entero.
    win::open(&win::wide_z(&root_path), FILE_LIST_DIRECTORY, FILE_FLAG_BACKUP_SEMANTICS)?;
    let (root, root_err) = pool.install(|| walk_dir(&sh, &root_path));
    if ctx.cancelled() {
        return Err(ScanError::Cancelled);
    }
    let mut root_flags = F_DIR;
    if root_err.is_some() {
        root_flags |= flags::UNREADABLE;
        sh.errors.fetch_add(1, Ordering::Relaxed);
    }

    // Aplanar a nodos en bruto (DFS con pila explícita).
    let n_est = (sh.files.load(Ordering::Relaxed) + sh.dirs.load(Ordering::Relaxed) + 1) as usize;
    let mut raw = Raw::with_capacity(n_est, n_est * 16);
    let root_id = raw.push(NO_NODE, "", 0, 0, 0, root_flags);
    let mut stack = vec![(root, root_id)];
    let mut pending: Vec<(u32, u32)> = Vec::new();
    while let Some((mut d, pid)) = stack.pop() {
        let mut off = 0usize;
        pending.clear();
        for e in &d.entries {
            let nm = &d.names[off..off + e.name_len as usize];
            off += e.name_len as usize;
            let id = raw.push(pid, nm, e.logical, e.alloc, e.mtime, e.flags);
            if e.sub != NO_SUB {
                pending.push((e.sub, id));
            }
        }
        for &(si, id) in &pending {
            stack.push((std::mem::take(&mut d.subs[si as usize]), id));
        }
    }
    if ctx.cancelled() {
        return Err(ScanError::Cancelled);
    }
    tree::finish(
        raw,
        tree::FinishArgs {
            root: root_id,
            root_name: ctx.root_name.clone(),
            root_path: ctx.root_path(),
            mode: ScanMode::Walk,
            errors: sh.errors.load(Ordering::Relaxed),
            t0: ctx.t0,
            progress: ctx.progress,
            cancel: ctx.cancel,
        },
    )
}

fn is_drive_root(p: &[u16]) -> bool {
    // "\\?\C:\"
    p.len() == 7 && p[5] == b':' as u16
}

/// Lista `path` y recorre sus subcarpetas. Devuelve el contenido y, si no se pudo abrir o
/// leer, el código de error.
fn walk_dir(sh: &Shared, path: &[u16]) -> (DirOut, Option<u32>) {
    let mut out = DirOut::default();
    if sh.ctx.cancelled() {
        return (out, None);
    }
    let z = win::wide_z(path);
    let h = match win::open(&z, FILE_LIST_DIRECTORY, FILE_FLAG_BACKUP_SEMANTICS) {
        Ok(h) => h,
        Err(e) => return (out, Some(e.raw_os_error().unwrap_or(0) as u32)),
    };
    let mut err = None;
    let mut subs_paths: Vec<Vec<u16>> = Vec::new();
    let (mut nfiles, mut nbytes) = (0u64, 0u64);
    BUF.with(|b| {
        let mut b = b.borrow_mut();
        let buf = b.as_mut_ptr() as *mut u8;
        let mut class = FileFullDirectoryInfo;
        let mut name16: Vec<u16> = Vec::with_capacity(260);
        loop {
            if sh.ctx.cancelled() {
                break;
            }
            let ok = unsafe { GetFileInformationByHandleEx(h.0, class, buf as *mut _, BUF_BYTES as u32) };
            if ok == 0 {
                let e = win::last_error();
                if e == ERROR_NO_MORE_FILES {
                    break;
                }
                if class == FileFullDirectoryInfo && (e == ERROR_INVALID_PARAMETER || e == ERROR_NOT_SUPPORTED) {
                    // Algunos sistemas de archivos no aceptan esta clase.
                    class = FileIdBothDirectoryInfo;
                    continue;
                }
                err = Some(e);
                break;
            }
            let bytes = unsafe { std::slice::from_raw_parts(buf, BUF_BYTES) };
            let name_at = if class == FileFullDirectoryInfo { 68 } else { 104 };
            let mut pos = 0usize;
            loop {
                let rec = &bytes[pos..];
                let next = rd32(rec, 0) as usize;
                let attrs = rd32(rec, 56);
                let name_bytes = rd32(rec, 60) as usize;
                name16.clear();
                name16.extend(
                    rec[name_at..name_at + name_bytes].as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes([c[0], c[1]])),
                );
                let is_dot = name16 == [b'.' as u16] || name16 == [b'.' as u16, b'.' as u16];
                if !is_dot {
                    let mtime = win::filetime_to_unix(rd64(rec, 24) as i64);
                    let mut fl = 0u8;
                    if attrs & FILE_ATTRIBUTE_HIDDEN != 0 {
                        fl |= flags::HIDDEN;
                    }
                    if attrs & FILE_ATTRIBUTE_SYSTEM != 0 {
                        fl |= flags::SYSTEM;
                    }
                    let surrogate =
                        attrs & FILE_ATTRIBUTE_REPARSE_POINT != 0 && rd32(rec, 64) & TAG_NAME_SURROGATE != 0;
                    if surrogate {
                        fl |= flags::REPARSE;
                    }
                    let before = out.names.len();
                    out.names.extend(
                        char::decode_utf16(name16.iter().copied()).map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER)),
                    );
                    let name_len = (out.names.len() - before) as u16;
                    let is_dir = attrs & FILE_ATTRIBUTE_DIRECTORY != 0;
                    let (logical, mut alloc) = if is_dir { (0, 0) } else { (rd64(rec, 40), rd64(rec, 48)) };
                    // NTFS da a los archivos residentes (datos dentro del registro MFT)
                    // AllocationSize = tamaño redondeado a 8; como el motor MFT, se cuenta 0.
                    if alloc < sh.cluster && alloc % sh.cluster != 0 {
                        alloc = 0;
                    }
                    let mut sub = NO_SUB;
                    if is_dir {
                        fl |= F_DIR;
                        if !surrogate {
                            sub = subs_paths.len() as u32;
                            let mut p = Vec::with_capacity(path.len() + 1 + name16.len());
                            p.extend_from_slice(path);
                            if p.last() != Some(&(b'\\' as u16)) {
                                p.push(b'\\' as u16);
                            }
                            p.extend_from_slice(&name16);
                            subs_paths.push(p);
                        }
                    } else {
                        nfiles += 1;
                        nbytes += logical;
                    }
                    out.entries.push(Entry { name_len, logical, alloc, mtime, flags: fl, sub });
                }
                if next == 0 {
                    break;
                }
                pos += next;
            }
        }
    });
    drop(h);

    let ndirs = subs_paths.len() as u64;
    sh.files.fetch_add(nfiles, Ordering::Relaxed);
    sh.bytes.fetch_add(nbytes, Ordering::Relaxed);
    let d = sh.dirs.fetch_add(ndirs, Ordering::Relaxed) + ndirs;
    if ndirs > 0 && (d & !63) != ((d - ndirs) & !63) {
        (sh.ctx.progress)(&Progress {
            phase: Phase::Walking,
            files: sh.files.load(Ordering::Relaxed),
            dirs: d,
            bytes: sh.bytes.load(Ordering::Relaxed),
            fraction: -1.0,
        });
    }
    // Subcarpetas en paralelo (también si la lista quedó incompleta); las ilegibles se
    // marcan en su entrada.
    let results: Vec<(DirOut, Option<u32>)> = subs_paths.par_iter().map(|p| walk_dir(sh, p)).collect();
    let mut subs = Vec::with_capacity(results.len());
    let mut bad = Vec::new();
    for (i, (d, e)) in results.into_iter().enumerate() {
        if e.is_some() {
            bad.push(i as u32);
        }
        subs.push(d);
    }
    if !bad.is_empty() {
        for e in out.entries.iter_mut() {
            if e.sub != NO_SUB && bad.binary_search(&e.sub).is_ok() {
                e.flags |= flags::UNREADABLE;
                sh.errors.fetch_add(1, Ordering::Relaxed);
            }
        }
    }
    out.subs = subs;
    (out, err)
}

#[inline]
fn rd32(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}

#[inline]
fn rd64(b: &[u8], o: usize) -> u64 {
    u64::from_le_bytes(b[o..o + 8].try_into().unwrap())
}
