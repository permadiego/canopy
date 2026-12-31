//! Motor MFT: lee la Master File Table de un volumen NTFS directamente (`\\?\Volume{..}`).
//!
//! 1. FSCTL_GET_NTFS_VOLUME_DATA → tamaño de registro, de clúster y LCN de la MFT.
//! 2. Registro 0 ($MFT): lista de runs de $DATA (con $ATTRIBUTE_LIST si está fragmentada)
//!    y $BITMAP para saltar registros libres.
//! 3. Varios hilos leen tramos grandes y los analizan a la vez (fixups, atributos).
//! 4. Se fusionan registros de extensión con su registro base y se crean los nodos.
//!
//! Tamaños: flujo $DATA sin nombre → lógico = tamaño de datos (residente: longitud del
//! valor), asignado = AllocatedSize (o TotalAllocated si está comprimido/disperso; 0 si es
//! residente). Flujos con nombre: solo suman al asignado (clústeres reales de sus runs);
//! no cambian el lógico. Metarchivos ($MFT, $Extend\..): lógico = max(lógico, asignado).
//! El índice propio de las carpetas no se cuenta (igual que en el recorrido).
//!
//! Diagnóstico por variables de entorno: CANOPY_SCAN_DEBUG=1 (tiempos por fase en stderr),
//! CANOPY_MFT_THREADS (6), CANOPY_MFT_CHUNK_KB (4096), CANOPY_MFT_UNBUFFERED (1).

use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};

use parking_lot::Mutex;
use windows_sys::Win32::Foundation::{ERROR_IO_PENDING, GENERIC_READ, WAIT_OBJECT_0, WAIT_TIMEOUT};
use windows_sys::Win32::Storage::FileSystem::{ReadFile, FILE_FLAG_NO_BUFFERING, FILE_FLAG_OVERLAPPED};
use windows_sys::Win32::System::Ioctl::{FSCTL_GET_NTFS_VOLUME_DATA, NTFS_VOLUME_DATA_BUFFER};
use windows_sys::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
use windows_sys::Win32::System::IO::{CancelIoEx, DeviceIoControl, GetOverlappedResult, OVERLAPPED};

use crate::tree::{self, Raw, F_DIR};
use crate::win::{self, Handle};
use crate::{flags, Phase, Progress, ScanCtx, ScanError, ScanMode, Tree, NO_NODE};

const ROOT_REC: u32 = 5;
const EXTEND_REC: u32 = 11;
const AT_STANDARD_INFORMATION: u32 = 0x10;
const AT_ATTRIBUTE_LIST: u32 = 0x20;
const AT_FILE_NAME: u32 = 0x30;
const AT_DATA: u32 = 0x80;
const AT_BITMAP: u32 = 0xB0;
const AT_REPARSE_POINT: u32 = 0xC0;
const AT_END: u32 = 0xFFFF_FFFF;
const NS_DOS: u8 = 2;
const TAG_NAME_SURROGATE: u32 = 0x2000_0000;
const FILE_ATTRIBUTE_HIDDEN: u32 = 2;
const FILE_ATTRIBUTE_SYSTEM: u32 = 4;
/// Huecos de registros libres menores que esto se leen igualmente.
const GAP_RECS: u32 = 64;

fn err(s: &str) -> ScanError {
    ScanError::Other(format!("MFT: {s}"))
}

// ---------------------------------------------------------------- E/S

struct AlignedBuf {
    ptr: *mut u8,
    len: usize,
}

impl AlignedBuf {
    fn new(len: usize) -> AlignedBuf {
        let layout = std::alloc::Layout::from_size_align(len.max(4096), 4096).unwrap();
        let ptr = unsafe { std::alloc::alloc_zeroed(layout) };
        assert!(!ptr.is_null());
        AlignedBuf { ptr, len: len.max(4096) }
    }
    fn slice(&mut self, n: usize) -> &mut [u8] {
        unsafe { std::slice::from_raw_parts_mut(self.ptr, n.min(self.len)) }
    }
}

impl Drop for AlignedBuf {
    fn drop(&mut self) {
        let layout = std::alloc::Layout::from_size_align(self.len, 4096).unwrap();
        unsafe { std::alloc::dealloc(self.ptr, layout) };
    }
}

/// Un solo handle asíncrono para todo el escaneo: NTFS cobra ~0,7 s en la primera lectura
/// DASD de cada handle (medido en este equipo), así que los hilos lo comparten.
fn open_volume(dev: &[u16], unbuffered: bool) -> Result<Handle, ScanError> {
    let mut fl = FILE_FLAG_OVERLAPPED;
    if unbuffered {
        fl |= FILE_FLAG_NO_BUFFERING;
    }
    Ok(win::open(&win::wide_z(dev), GENERIC_READ, fl)?)
}

/// Evento propio de cada hilo para esperar sus lecturas.
struct Event(Handle);

impl Event {
    fn new() -> Result<Event, ScanError> {
        let h = unsafe { CreateEventW(std::ptr::null(), 1, 0, std::ptr::null()) };
        if h.is_null() {
            return Err(ScanError::Io(std::io::Error::last_os_error()));
        }
        Ok(Event(Handle(h)))
    }
}

/// Primera lectura del handle (la que cuesta ~0,7 s): se puede cancelar. Si se cancela con
/// la E/S aún en curso, el búfer y el OVERLAPPED se abandonan a propósito (el kernel todavía
/// puede escribir en ellos).
fn prime_read(h: Handle, off: u64, len: usize, cancel: &AtomicBool) -> Result<Handle, ScanError> {
    struct Pending {
        ov: OVERLAPPED,
        buf: AlignedBuf,
        ev: Event,
        h: Handle,
    }
    unsafe impl Send for Pending {}
    let mut p = Box::new(Pending { ov: unsafe { std::mem::zeroed() }, buf: AlignedBuf::new(len), ev: Event::new()?, h });
    p.ov.Anonymous.Anonymous.Offset = off as u32;
    p.ov.Anonymous.Anonymous.OffsetHigh = (off >> 32) as u32;
    p.ov.hEvent = p.ev.0 .0;
    let ptr = p.buf.ptr;
    let ok = unsafe { ReadFile(p.h.0, ptr, len as u32, std::ptr::null_mut(), &mut p.ov) };
    if ok == 0 && win::last_error() != ERROR_IO_PENDING {
        return Err(ScanError::Io(std::io::Error::last_os_error()));
    }
    loop {
        let w = unsafe { WaitForSingleObject(p.ev.0 .0, 25) };
        if w == WAIT_OBJECT_0 {
            break;
        }
        if w != WAIT_TIMEOUT {
            return Err(ScanError::Io(std::io::Error::last_os_error()));
        }
        if cancel.load(Ordering::Relaxed) {
            // Cerrar el handle con la lectura pendiente bloquea: lo hace otro hilo cuando
            // la E/S termine.
            unsafe { CancelIoEx(p.h.0, &p.ov) };
            std::thread::spawn(move || {
                let mut got = 0u32;
                unsafe { GetOverlappedResult(p.h.0, &p.ov, &mut got, 1) };
                drop(p);
            });
            return Err(ScanError::Cancelled);
        }
    }
    let mut got = 0u32;
    if unsafe { GetOverlappedResult(p.h.0, &p.ov, &mut got, 1) } == 0 {
        return Err(ScanError::Io(std::io::Error::last_os_error()));
    }
    Ok(p.h)
}

/// Lectura posicionada de `buf.len()` bytes en `off` (handle asíncrono, espera el final).
fn read_at(h: &Handle, ev: &Event, off: u64, buf: &mut [u8]) -> Result<(), ScanError> {
    let mut done = 0usize;
    while done < buf.len() {
        let pos = off + done as u64;
        let mut ov: OVERLAPPED = unsafe { std::mem::zeroed() };
        ov.Anonymous.Anonymous.Offset = pos as u32;
        ov.Anonymous.Anonymous.OffsetHigh = (pos >> 32) as u32;
        ov.hEvent = ev.0 .0;
        let want = (buf.len() - done).min(64 << 20) as u32;
        let mut got = 0u32;
        let ok = unsafe { ReadFile(h.0, buf[done..].as_mut_ptr(), want, std::ptr::null_mut(), &mut ov) };
        if ok == 0 && win::last_error() != ERROR_IO_PENDING {
            return Err(ScanError::Io(std::io::Error::last_os_error()));
        }
        if unsafe { GetOverlappedResult(h.0, &ov, &mut got, 1) } == 0 {
            return Err(ScanError::Io(std::io::Error::last_os_error()));
        }
        if got == 0 {
            return Err(err("lectura corta"));
        }
        done += got as usize;
    }
    Ok(())
}

// ---------------------------------------------------------------- utilidades binarias

#[inline]
fn u16_at(b: &[u8], o: usize) -> u16 {
    u16::from_le_bytes([b[o], b[o + 1]])
}
#[inline]
fn u32_at(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}
#[inline]
fn u64_at(b: &[u8], o: usize) -> u64 {
    u64::from_le_bytes(b[o..o + 8].try_into().unwrap())
}

/// Aplica el update sequence array. false = registro roto.
fn fixup(rec: &mut [u8]) -> bool {
    let n = rec.len();
    if n < 48 {
        return false;
    }
    let usa_off = u16_at(rec, 4) as usize;
    let usa_cnt = u16_at(rec, 6) as usize;
    if usa_cnt == 0 || usa_off + 2 * usa_cnt > n || (usa_cnt - 1) * 512 > n {
        return false;
    }
    let usn = [rec[usa_off], rec[usa_off + 1]];
    for i in 1..usa_cnt {
        let p = i * 512 - 2;
        if rec[p] != usn[0] || rec[p + 1] != usn[1] {
            return false;
        }
        rec[p] = rec[usa_off + 2 * i];
        rec[p + 1] = rec[usa_off + 2 * i + 1];
    }
    true
}

#[derive(Clone, Copy, Debug)]
struct Run {
    vcn: u64,
    /// -1 = disperso.
    lcn: i64,
    len: u64,
}

fn decode_runs(b: &[u8], start_vcn: u64) -> Option<Vec<Run>> {
    let mut out = Vec::new();
    let (mut pos, mut lcn, mut vcn) = (0usize, 0i64, start_vcn);
    while pos < b.len() {
        let h = b[pos];
        if h == 0 {
            break;
        }
        let ls = (h & 0xF) as usize;
        let os = (h >> 4) as usize;
        pos += 1;
        if ls == 0 || ls > 8 || os > 8 || pos + ls + os > b.len() {
            return None;
        }
        let mut len = 0u64;
        for i in 0..ls {
            len |= (b[pos + i] as u64) << (8 * i);
        }
        pos += ls;
        if os == 0 {
            out.push(Run { vcn, lcn: -1, len });
        } else {
            let mut off = 0i64;
            for i in 0..os {
                off |= (b[pos + i] as i64) << (8 * i);
            }
            let sh = 64 - 8 * os as u32;
            off = (off << sh) >> sh;
            lcn += off;
            out.push(Run { vcn, lcn, len });
        }
        pos += os;
        vcn += len;
    }
    Some(out)
}

/// Clústeres reales (no dispersos) de una lista de runs.
fn runs_clusters(b: &[u8]) -> u64 {
    let (mut pos, mut total) = (0usize, 0u64);
    while pos < b.len() {
        let h = b[pos];
        if h == 0 {
            break;
        }
        let ls = (h & 0xF) as usize;
        let os = (h >> 4) as usize;
        pos += 1;
        if ls == 0 || ls > 8 || os > 8 || pos + ls + os > b.len() {
            break;
        }
        if os != 0 {
            let mut len = 0u64;
            for i in 0..ls {
                len |= (b[pos + i] as u64) << (8 * i);
            }
            total += len;
        }
        pos += ls + os;
    }
    total
}

/// Recorre los atributos de un registro ya corregido: (tipo, &atributo).
fn attrs(rec: &[u8]) -> impl Iterator<Item = (u32, &[u8])> {
    let used = (u32_at(rec, 0x18) as usize).min(rec.len());
    let mut p = u16_at(rec, 0x14) as usize;
    std::iter::from_fn(move || {
        if p + 16 > used {
            return None;
        }
        let t = u32_at(rec, p);
        if t == AT_END {
            return None;
        }
        let len = u32_at(rec, p + 4) as usize;
        if len < 16 || p + len > used {
            return None;
        }
        let a = &rec[p..p + len];
        p += len;
        Some((t, a))
    })
}

fn attr_name_len(a: &[u8]) -> u8 {
    a[9]
}

/// Valor de un atributo residente.
fn resident_value(a: &[u8]) -> Option<&[u8]> {
    if a[8] != 0 || a.len() < 24 {
        return None;
    }
    let vlen = u32_at(a, 0x10) as usize;
    let voff = u16_at(a, 0x14) as usize;
    a.get(voff..voff + vlen)
}

/// Runs de un atributo no residente (vcn inicial, runs).
fn nonresident_runs(a: &[u8]) -> Option<Vec<Run>> {
    if a[8] == 0 || a.len() < 0x40 {
        return None;
    }
    let start_vcn = u64_at(a, 0x10);
    let mp = u16_at(a, 0x20) as usize;
    decode_runs(a.get(mp..)?, start_vcn)
}

// ---------------------------------------------------------------- volumen

struct Volume {
    h: Handle,
    /// Evento para las lecturas del hilo principal.
    ev: Event,
    cluster: u64,
    rec_size: usize,
    /// Runs de $MFT:$DATA ordenados por VCN.
    runs: Vec<Run>,
    total_recs: u32,
    bitmap: Option<Vec<u8>>,
}

impl Volume {
    fn rec_offset(&self, rec: u64) -> Option<u64> {
        let byte = rec * self.rec_size as u64;
        let vcn = byte / self.cluster;
        let r = self.runs.iter().find(|r| vcn >= r.vcn && vcn < r.vcn + r.len)?;
        if r.lcn < 0 {
            return None;
        }
        Some(r.lcn as u64 * self.cluster + (byte - r.vcn * self.cluster))
    }

    fn read_record(&self, rec: u64) -> Result<Vec<u8>, ScanError> {
        let off = self.rec_offset(rec).ok_or_else(|| err("registro fuera de los runs"))?;
        let mut b = AlignedBuf::new(self.rec_size);
        let s = b.slice(self.rec_size);
        read_at(&self.h, &self.ev, off, s)?;
        let mut v = s.to_vec();
        if &v[0..4] != b"FILE" || !fixup(&mut v) {
            return Err(err("registro de $MFT inválido"));
        }
        Ok(v)
    }

    /// Lee el contenido completo de un atributo no residente (pequeño: bitmap, lista).
    fn read_nonresident(&self, runs: &[Run], size: u64) -> Result<Vec<u8>, ScanError> {
        let mut out = Vec::with_capacity(size as usize);
        for r in runs {
            if out.len() as u64 >= size {
                break;
            }
            let bytes = (r.len * self.cluster) as usize;
            if r.lcn < 0 {
                out.resize(out.len() + bytes, 0);
            } else {
                let mut b = AlignedBuf::new(bytes);
                let s = b.slice(bytes);
                read_at(&self.h, &self.ev, r.lcn as u64 * self.cluster, s)?;
                out.extend_from_slice(s);
            }
        }
        out.truncate(size as usize);
        Ok(out)
    }
}

fn open_ntfs(dev: &[u16], serial: u32, unbuffered: bool, cancel: &AtomicBool) -> Result<Volume, ScanError> {
    let h = open_volume(dev, unbuffered)?;
    let mut vd: NTFS_VOLUME_DATA_BUFFER = unsafe { std::mem::zeroed() };
    let mut ret = 0u32;
    let ev = Event::new()?;
    let mut ov: OVERLAPPED = unsafe { std::mem::zeroed() };
    ov.hEvent = ev.0 .0;
    let ok = unsafe {
        DeviceIoControl(
            h.0,
            FSCTL_GET_NTFS_VOLUME_DATA,
            std::ptr::null(),
            0,
            &mut vd as *mut _ as *mut _,
            std::mem::size_of::<NTFS_VOLUME_DATA_BUFFER>() as u32,
            std::ptr::null_mut(),
            &mut ov,
        )
    };
    if (ok == 0 && win::last_error() != ERROR_IO_PENDING) || unsafe { GetOverlappedResult(h.0, &ov, &mut ret, 1) } == 0 {
        return Err(ScanError::Io(std::io::Error::last_os_error()));
    }
    if vd.VolumeSerialNumber as u32 != serial {
        return Err(err("el número de serie no coincide"));
    }
    let cluster = vd.BytesPerCluster as u64;
    let rec_size = vd.BytesPerFileRecordSegment as usize;
    if cluster == 0 || !(512..=65536).contains(&rec_size) || !rec_size.is_multiple_of(512) {
        return Err(err("geometría no soportada"));
    }
    let h = prime_read(h, vd.MftStartLcn as u64 * cluster, rec_size, cancel)?;
    let mut vol = Volume {
        h,
        ev,
        cluster,
        rec_size,
        runs: vec![Run { vcn: 0, lcn: vd.MftStartLcn, len: (rec_size as u64).div_ceil(cluster).max(1) * 16 }],
        total_recs: 0,
        bitmap: None,
    };

    // Registro 0: $MFT.
    let r0 = vol.read_record(0)?;
    let mut data_ext: Vec<Vec<Run>> = Vec::new();
    let mut data_size = 0u64;
    let mut bitmap_attr: Option<(Vec<Run>, u64, Option<Vec<u8>>)> = None;
    let mut list: Option<Vec<u8>> = None;
    for (t, a) in attrs(&r0) {
        match t {
            AT_DATA if attr_name_len(a) == 0 => {
                let runs = nonresident_runs(a).ok_or_else(|| err("$MFT:$DATA residente"))?;
                if u64_at(a, 0x10) == 0 {
                    data_size = u64_at(a, 0x30);
                }
                data_ext.push(runs);
            }
            AT_BITMAP if attr_name_len(a) == 0 => {
                if let Some(v) = resident_value(a) {
                    bitmap_attr = Some((Vec::new(), v.len() as u64, Some(v.to_vec())));
                } else if let Some(runs) = nonresident_runs(a) {
                    bitmap_attr = Some((runs, u64_at(a, 0x30), None));
                }
            }
            AT_ATTRIBUTE_LIST => {
                if let Some(v) = resident_value(a) {
                    list = Some(v.to_vec());
                } else if let Some(runs) = nonresident_runs(a) {
                    // Se lee con los runs provisionales: está fuera de la MFT.
                    list = Some(vol.read_nonresident(&runs, u64_at(a, 0x30))?);
                }
            }
            _ => {}
        }
    }
    let first: Vec<Run> = data_ext.concat();
    if first.is_empty() {
        return Err(err("sin runs de $DATA"));
    }
    vol.runs = first;

    // $MFT fragmentada: extensiones de $DATA en otros registros.
    if let Some(list) = list {
        let mut p = 0usize;
        let mut ext_recs: Vec<u64> = Vec::new();
        while p + 0x1A <= list.len() {
            let t = u32_at(&list, p);
            let len = u16_at(&list, p + 4) as usize;
            if len == 0 {
                break;
            }
            let rec = u64_at(&list, p + 0x10) & 0xFFFF_FFFF_FFFF;
            if (t == AT_DATA || t == AT_BITMAP) && rec != 0 && !ext_recs.contains(&rec) {
                ext_recs.push(rec);
            }
            p += len;
        }
        let mut extra: Vec<Run> = Vec::new();
        if std::env::var_os("CANOPY_SCAN_DEBUG").is_some() {
            eprintln!("mft: lista de atributos de $MFT: registros {ext_recs:?}");
        }
        for rec in ext_recs {
            let r = vol.read_record(rec)?;
            for (t, a) in attrs(&r) {
                if t == AT_DATA && attr_name_len(a) == 0 {
                    if let Some(runs) = nonresident_runs(a) {
                        if u64_at(a, 0x10) == 0 {
                            data_size = u64_at(a, 0x30);
                        }
                        extra.extend(runs);
                    }
                } else if t == AT_BITMAP && attr_name_len(a) == 0 && bitmap_attr.is_none() {
                    if let Some(runs) = nonresident_runs(a) {
                        bitmap_attr = Some((runs, u64_at(a, 0x30), None));
                    }
                }
            }
        }
        vol.runs.extend(extra);
        vol.runs.sort_by_key(|r| r.vcn);
        vol.runs.dedup_by_key(|r| r.vcn);
    }
    let mut valid = vd.MftValidDataLength.max(0) as u64;
    if data_size > 0 {
        valid = valid.min(data_size);
    }
    vol.total_recs = (valid / rec_size as u64).min(u32::MAX as u64 - 1) as u32;

    if let Some((runs, size, resident)) = bitmap_attr {
        vol.bitmap = match resident {
            Some(v) => Some(v),
            None => vol.read_nonresident(&runs, size).ok(),
        };
    }
    Ok(vol)
}

// ---------------------------------------------------------------- tramos y análisis

#[derive(Clone, Copy)]
struct Chunk {
    disk_off: u64,
    first_rec: u32,
    nrecs: u32,
}

fn make_chunks(vol: &Volume, chunk_recs: u32) -> Result<Vec<Chunk>, ScanError> {
    let rs = vol.rec_size as u64;
    let used = |r: u32| -> bool {
        match &vol.bitmap {
            Some(b) => b.get((r / 8) as usize).is_none_or(|&x| x & (1 << (r % 8)) != 0),
            None => true,
        }
    };
    let mut out = Vec::new();
    for run in &vol.runs {
        let b0 = run.vcn * vol.cluster;
        let b1 = (run.vcn + run.len) * vol.cluster;
        if !b0.is_multiple_of(rs) || !b1.is_multiple_of(rs) {
            return Err(err("runs no alineados a registros"));
        }
        let ra = (b0 / rs) as u32;
        let rb = ((b1 / rs) as u32).min(vol.total_recs);
        if run.lcn < 0 || ra >= rb {
            continue;
        }
        let base = run.lcn as u64 * vol.cluster;
        let mut r = ra;
        while r < rb {
            while r < rb && !used(r) {
                r += 1;
            }
            if r >= rb {
                break;
            }
            let s = r;
            let mut last = r;
            while r < rb && r - s < chunk_recs {
                if used(r) {
                    last = r;
                } else if r - last > GAP_RECS {
                    break;
                }
                r += 1;
            }
            out.push(Chunk { disk_off: base + (s - ra) as u64 * rs, first_rec: s, nrecs: last - s + 1 });
            r = last + 1;
        }
    }
    Ok(out)
}

const R_INUSE: u8 = 1;
const R_DIR: u8 = 2;
const R_LONG: u8 = 4;

/// Datos por número de registro (registros base). Los hilos escriben índices disjuntos.
#[derive(Clone, Copy, Default)]
struct RecInfo {
    logical: u64,
    alloc: u64,
    named: u64,
    mtime: i64,
    tag: u32,
    si_attrs: u32,
    seq: u16,
    links: u16,
    fl: u8,
}

/// Aportación de un registro de extensión a su registro base.
struct ExtOut {
    base: u32,
    base_seq: u16,
    has_data: bool,
    has_long: bool,
    logical: u64,
    alloc: u64,
    named: u64,
    tag: u32,
}

struct NameOut {
    parent: u64,
    /// Registro base al que pertenece.
    owner: u32,
    /// Índice en `ChunkOut::exts` si viene de un registro de extensión; u32::MAX si no.
    ext: u32,
    off: u32,
    len: u16,
    ns: u8,
}

#[derive(Default)]
struct ChunkOut {
    exts: Vec<ExtOut>,
    names: Vec<NameOut>,
    arena: String,
    bad: u64,
    files: u64,
    dirs: u64,
    bytes: u64,
}

/// Puntero a la tabla compartida; cada registro lo escribe un único hilo.
struct TabPtr(*mut RecInfo, usize);
unsafe impl Sync for TabPtr {}
unsafe impl Send for TabPtr {}

fn push_name(out: &mut ChunkOut, v: &[u8], owner: u32, ext: u32) {
    let parent = u64_at(v, 0);
    let nlen = v[0x40] as usize;
    let ns = v[0x41];
    let Some(raw) = v.get(0x42..0x42 + 2 * nlen) else { return };
    let off = out.arena.len();
    out.arena.extend(
        char::decode_utf16(raw.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes([c[0], c[1]])))
            .map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER)),
    );
    out.names.push(NameOut { parent, owner, ext, off: off as u32, len: (out.arena.len() - off) as u16, ns });
}

fn parse_record(rec: &mut [u8], rec_no: u32, cluster: u64, tab: &TabPtr, out: &mut ChunkOut) {
    if &rec[0..4] != b"FILE" {
        return;
    }
    let hdr_flags = u16_at(rec, 0x16);
    if hdr_flags & 1 == 0 {
        return;
    }
    if !fixup(rec) {
        out.bad += 1;
        return;
    }
    let base_ref = u64_at(rec, 0x20);
    let is_ext = base_ref != 0;
    let owner = if is_ext { (base_ref & 0xFFFF_FFFF_FFFF) as u32 } else { rec_no };
    let ext_idx = if is_ext { out.exts.len() as u32 } else { u32::MAX };
    let name_start = out.names.len();
    let dir = hdr_flags & 2 != 0;
    let (mut mtime, mut si_attrs, mut tag) = (0i64, 0u32, 0u32);
    let (mut has_data, mut logical, mut alloc, mut named) = (false, 0u64, 0u64, 0u64);
    let mut has_long = false;
    let mut dos: Option<usize> = None;
    for (t, a) in attrs(rec) {
        match t {
            AT_STANDARD_INFORMATION => {
                if let Some(v) = resident_value(a) {
                    if v.len() >= 0x24 {
                        mtime = win::filetime_to_unix(u64_at(v, 8) as i64);
                        si_attrs = u32_at(v, 0x20);
                    }
                }
            }
            AT_FILE_NAME => {
                if let Some(v) = resident_value(a) {
                    if v.len() >= 0x42 {
                        if v[0x41] == NS_DOS {
                            if dos.is_none() {
                                dos = Some(a.as_ptr() as usize - rec.as_ptr() as usize);
                            }
                        } else {
                            has_long = true;
                            push_name(out, v, owner, ext_idx);
                        }
                    }
                }
            }
            AT_DATA => {
                let unnamed = attr_name_len(a) == 0;
                if a[8] == 0 {
                    if unnamed {
                        if let Some(v) = resident_value(a) {
                            has_data = true;
                            logical = v.len() as u64;
                            alloc = 0;
                        }
                    }
                } else if a.len() >= 0x40 {
                    if unnamed {
                        if u64_at(a, 0x10) == 0 {
                            let fl = u16_at(a, 0x0C);
                            let mp = u16_at(a, 0x20);
                            has_data = true;
                            logical = u64_at(a, 0x30);
                            alloc = if fl & 0x8001 != 0 && mp >= 0x48 && a.len() >= 0x48 {
                                u64_at(a, 0x40)
                            } else {
                                u64_at(a, 0x28)
                            };
                        }
                    } else {
                        let mp = u16_at(a, 0x20) as usize;
                        if let Some(b) = a.get(mp..) {
                            named += runs_clusters(b) * cluster;
                        }
                    }
                }
            }
            AT_REPARSE_POINT => {
                tag = match resident_value(a) {
                    Some(v) if v.len() >= 4 => u32_at(v, 0),
                    _ => 0,
                };
            }
            _ => {}
        }
    }
    if !has_long {
        if let Some(p) = dos {
            if let Some(v) = resident_value(&rec[p..]) {
                push_name(out, v, owner, ext_idx);
            }
        }
    }
    if is_ext {
        out.exts.push(ExtOut {
            base: owner,
            base_seq: (base_ref >> 48) as u16,
            has_data,
            has_long,
            logical,
            alloc,
            named,
            tag,
        });
        return;
    }
    if (rec_no as usize) < tab.1 {
        let info = RecInfo {
            logical: if has_data { logical } else { 0 },
            alloc: if has_data { alloc } else { 0 },
            named,
            mtime,
            tag,
            si_attrs,
            seq: u16_at(rec, 0x10),
            links: 0,
            fl: R_INUSE | if dir { R_DIR } else { 0 } | if has_long { R_LONG } else { 0 },
        };
        // SAFETY: cada número de registro pertenece a un solo tramo y a un solo hilo.
        unsafe { *tab.0.add(rec_no as usize) = info };
    }
    if out.names.len() > name_start {
        if dir {
            out.dirs += 1;
        } else {
            out.files += 1;
            out.bytes += logical;
        }
    }
}

/// Busca `full` ("X:\a\b") componente a componente desde la raíz del volumen, sin distinguir
/// mayúsculas. None si la ruta no es de letra de unidad del mismo volumen, falta un
/// componente o cruza un punto de reparación.
fn resolve_by_name(full: &[u16], dev: &[u16], raw: &Raw, dir_node: &[u32]) -> Option<u32> {
    let s = String::from_utf16(full).ok()?;
    let b = s.as_bytes();
    if b.len() < 3 || b[1] != b':' || b[2] != b'\\' {
        return None;
    }
    let drive: Vec<u16> = s[..3].encode_utf16().collect();
    if win::dir_identity(&drive).ok()?.volume_device != dev {
        return None;
    }
    let mut cur = *dir_node.get(ROOT_REC as usize)?;
    for comp in s[3..].split('\\').filter(|c| !c.is_empty()) {
        let want = comp.to_lowercase();
        let found = (0..raw.len()).find(|&i| {
            raw.parent[i] == cur && raw.flags[i] & F_DIR != 0 && {
                let off = raw.name_off[i] as usize;
                let nm = &raw.arena[off..off + raw.name_len[i] as usize];
                nm.to_lowercase() == want
            }
        })?;
        if raw.flags[found] & flags::REPARSE != 0 {
            return None;
        }
        cur = found as u32;
    }
    Some(cur)
}

// ---------------------------------------------------------------- escaneo

fn env_num(name: &str, def: usize) -> usize {
    std::env::var(name).ok().and_then(|v| v.parse().ok()).unwrap_or(def)
}

pub(crate) fn scan(ctx: &ScanCtx) -> Result<Tree, ScanError> {
    let dbg = std::env::var_os("CANOPY_SCAN_DEBUG").is_some();
    let lap = |what: &str| {
        if dbg {
            eprintln!("mft: {what:<10} {:>6} ms", ctx.t0.elapsed().as_millis());
        }
    };
    let id = win::dir_identity(&ctx.full)?;
    if !id.is_dir {
        return Err(ScanError::BadPath(ctx.root_name.clone()));
    }
    if id.fs_name != "NTFS" {
        return Err(err("no es NTFS"));
    }
    let root_rec = (id.frn & 0xFFFF_FFFF_FFFF) as u32;
    let full_volume = root_rec == ROOT_REC;
    let unbuffered = env_num("CANOPY_MFT_UNBUFFERED", 1) != 0;
    let vol = open_ntfs(&id.volume_device, id.serial, unbuffered, ctx.cancel)?;
    lap("open");
    if ctx.cancelled() {
        return Err(ScanError::Cancelled);
    }

    let chunk_bytes = env_num("CANOPY_MFT_CHUNK_KB", 4096) * 1024;
    let chunk_recs = (chunk_bytes / vol.rec_size).max(16) as u32;
    let chunks = make_chunks(&vol, chunk_recs)?;
    let total_bytes: u64 = chunks.iter().map(|c| c.nrecs as u64 * vol.rec_size as u64).sum();
    let nthreads = env_num("CANOPY_MFT_THREADS", 6).clamp(1, 32);
    let total = vol.total_recs as usize;
    let mut tab = vec![RecInfo::default(); total];
    let tabp = TabPtr(tab.as_mut_ptr(), tab.len());

    // Lectura + análisis en paralelo sobre el mismo handle asíncrono.
    let next = AtomicUsize::new(0);
    let done_bytes = AtomicU64::new(0);
    let (pf, pd, pb) = (AtomicU64::new(0), AtomicU64::new(0), AtomicU64::new(0));
    let results: Mutex<Vec<Option<ChunkOut>>> = Mutex::new((0..chunks.len()).map(|_| None).collect());
    let failure: Mutex<Option<ScanError>> = Mutex::new(None);
    (ctx.progress)(&Progress { phase: Phase::ReadingMft, files: 0, dirs: 0, bytes: 0, fraction: 0.0 });
    std::thread::scope(|s| {
        for _ in 0..nthreads {
            s.spawn(|| {
                let ev = match Event::new() {
                    Ok(ev) => ev,
                    Err(e) => {
                        *failure.lock() = Some(e);
                        return;
                    }
                };
                let mut buf = AlignedBuf::new(chunk_recs as usize * vol.rec_size);
                loop {
                    if ctx.cancelled() || failure.lock().is_some() {
                        return;
                    }
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some(c) = chunks.get(i).copied() else { return };
                    let n = c.nrecs as usize * vol.rec_size;
                    let b = buf.slice(n);
                    if let Err(e) = read_at(&vol.h, &ev, c.disk_off, b) {
                        *failure.lock() = Some(e);
                        return;
                    }
                    let mut out = ChunkOut {
                        names: Vec::with_capacity(c.nrecs as usize),
                        arena: String::with_capacity(c.nrecs as usize * 16),
                        ..Default::default()
                    };
                    for (k, rec) in b.chunks_exact_mut(vol.rec_size).enumerate() {
                        parse_record(rec, c.first_rec + k as u32, vol.cluster, &tabp, &mut out);
                    }
                    out.names.shrink_to_fit();
                    let db = done_bytes.fetch_add(n as u64, Ordering::Relaxed) + n as u64;
                    let f = pf.fetch_add(out.files, Ordering::Relaxed) + out.files;
                    let d = pd.fetch_add(out.dirs, Ordering::Relaxed) + out.dirs;
                    let by = pb.fetch_add(out.bytes, Ordering::Relaxed) + out.bytes;
                    results.lock()[i] = Some(out);
                    (ctx.progress)(&Progress {
                        phase: Phase::ReadingMft,
                        files: f,
                        dirs: d,
                        bytes: by,
                        fraction: (db as f64 / total_bytes.max(1) as f64) as f32,
                    });
                }
            });
        }
    });
    if ctx.cancelled() {
        return Err(ScanError::Cancelled);
    }
    if let Some(e) = failure.into_inner() {
        return Err(e);
    }
    let outs: Vec<ChunkOut> = results.into_inner().into_iter().map(|o| o.unwrap_or_default()).collect();
    lap("read");
    if dbg {
        eprintln!("mft: {} tramos, {} MB, {} registros, {nthreads} hilos", chunks.len(), total_bytes >> 20, total);
    }
    (ctx.progress)(&Progress {
        phase: Phase::Building,
        files: pf.load(Ordering::Relaxed),
        dirs: pd.load(Ordering::Relaxed),
        bytes: pb.load(Ordering::Relaxed),
        fraction: -1.0,
    });

    // Registros de extensión → su registro base (si sigue vivo con la misma secuencia).
    let ext_ok = |tab: &[RecInfo], base: u32, seq: u16| -> bool {
        (base as usize) < tab.len() && tab[base as usize].fl & R_INUSE != 0 && tab[base as usize].seq == seq
    };
    let mut errors = 0u64;
    for o in &outs {
        if full_volume {
            errors += o.bad;
        }
        for e in &o.exts {
            if !ext_ok(&tab, e.base, e.base_seq) {
                continue;
            }
            let t = &mut tab[e.base as usize];
            if e.has_long {
                t.fl |= R_LONG;
            }
            if e.tag != 0 {
                t.tag = e.tag;
            }
            if e.has_data {
                t.logical = e.logical;
                t.alloc = e.alloc;
            }
            t.named += e.named;
        }
    }
    if ctx.cancelled() {
        return Err(ScanError::Cancelled);
    }
    lap("merge");

    // Nodos: uno por nombre (carpetas: solo el primero). Padre provisional = registro.
    let est: usize = outs.iter().map(|o| o.names.len()).sum();
    let arena_est: usize = outs.iter().map(|o| o.arena.len()).sum();
    let mut raw = Raw::with_capacity(est, arena_est);
    let mut node_rec: Vec<u32> = Vec::with_capacity(est);
    let mut pseq: Vec<u16> = Vec::with_capacity(est);
    let mut dir_node = vec![NO_NODE; total];
    for pass_ext in [false, true] {
        for o in &outs {
            for nm in &o.names {
                if (nm.ext != u32::MAX) != pass_ext {
                    continue;
                }
                if pass_ext {
                    let e = &o.exts[nm.ext as usize];
                    if !ext_ok(&tab, e.base, e.base_seq) {
                        continue;
                    }
                }
                let rec = nm.owner as usize;
                if rec >= total {
                    continue;
                }
                let t = tab[rec];
                if t.fl & R_INUSE == 0 || (nm.ns == NS_DOS && t.fl & R_LONG != 0) {
                    continue;
                }
                let is_dir = t.fl & R_DIR != 0;
                if is_dir && dir_node[rec] != NO_NODE {
                    continue;
                }
                let name = &o.arena[nm.off as usize..nm.off as usize + nm.len as usize];
                let mut fl = if is_dir { F_DIR } else { 0 };
                if t.si_attrs & FILE_ATTRIBUTE_HIDDEN != 0 {
                    fl |= flags::HIDDEN;
                }
                if t.si_attrs & FILE_ATTRIBUTE_SYSTEM != 0 {
                    fl |= flags::SYSTEM;
                }
                if t.tag & TAG_NAME_SURROGATE != 0 {
                    fl |= flags::REPARSE;
                }
                let (lg, al) = if is_dir { (0, 0) } else { (t.logical, t.alloc + t.named) };
                let parent = (nm.parent & 0xFFFF_FFFF_FFFF).min(u32::MAX as u64 - 1) as u32;
                let nid = raw.push(parent, name, lg, al, t.mtime, fl);
                node_rec.push(rec as u32);
                pseq.push((nm.parent >> 48) as u16);
                if is_dir {
                    dir_node[rec] = nid;
                } else {
                    tab[rec].links = tab[rec].links.saturating_add(1);
                }
            }
        }
    }
    drop(outs);
    if ctx.cancelled() {
        return Err(ScanError::Cancelled);
    }
    lap("nodes");

    // Resolver padres, hard links y metarchivos.
    let n = raw.len();
    raw.link = vec![NO_NODE; n];
    let mut orphans = 0u64;
    for i in 0..n {
        let p = raw.parent[i] as usize;
        let ok = p < total
            && tab[p].fl & (R_INUSE | R_DIR) == (R_INUSE | R_DIR)
            && (pseq[i] == 0 || tab[p].seq == pseq[i])
            && dir_node[p] != NO_NODE;
        if ok {
            raw.parent[i] = dir_node[p];
        } else {
            raw.parent[i] = NO_NODE;
            orphans += 1;
        }
        let rec = node_rec[i] as usize;
        if raw.flags[i] & F_DIR == 0 && tab[rec].links > 1 {
            raw.link[i] = rec as u32;
        }
    }
    drop(tab);
    // Metarchivos: registros < 16 y todo lo que cuelga de $Extend.
    let is_meta = |mut i: usize, raw: &Raw| -> bool {
        for _ in 0..16 {
            let rec = node_rec[i];
            if (rec < 16 && rec != ROOT_REC) || rec == EXTEND_REC {
                return true;
            }
            let p = raw.parent[i];
            if p == NO_NODE || node_rec[p as usize] == ROOT_REC {
                return false;
            }
            i = p as usize;
        }
        false
    };
    for i in 0..n {
        let first = raw.name_off[i] as usize;
        if raw.arena.as_bytes().get(first) == Some(&b'$') && is_meta(i, &raw) && raw.alloc[i] > raw.logical[i] {
            raw.logical[i] = raw.alloc[i];
        }
    }
    if full_volume {
        errors += orphans;
    }
    // Raíz: por nombre desde la raíz del volumen (lo que pidió el usuario, aunque el proceso
    // esté virtualizado, p. ej. bindflt de MSIX); si no se puede (unión, punto de montaje,
    // otro volumen), el FRN del handle abierto.
    let by_name = if full_volume { None } else { resolve_by_name(&ctx.full, &id.volume_device, &raw, &dir_node) };
    let root = by_name.unwrap_or_else(|| dir_node.get(root_rec as usize).copied().unwrap_or(NO_NODE));
    if root == NO_NODE {
        return Err(err("carpeta raíz no encontrada en la MFT"));
    }
    if dbg {
        let kids = raw.parent.iter().filter(|&&p| p == root).count();
        let off = raw.name_off[root as usize] as usize;
        eprintln!(
            "mft: raíz frn={:#x} registro {root_rec} nodo {root} nombre {:?} hijos {kids} huérfanos {orphans}",
            id.frn,
            &raw.arena[off..off + raw.name_len[root as usize] as usize]
        );
    }
    drop(dir_node);
    drop(node_rec);
    drop(pseq);
    lap("parents");
    let t = tree::finish(
        raw,
        tree::FinishArgs {
            root,
            root_name: ctx.root_name.clone(),
            root_path: ctx.root_path(),
            mode: ScanMode::Mft,
            errors,
            t0: ctx.t0,
            progress: ctx.progress,
            cancel: ctx.cancel,
        },
    );
    lap("finish");
    t
}
