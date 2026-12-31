//! Comandos IPC (contrato en CONTRACT.md). Todos son `async` y el trabajo pesado va a
//! `spawn_blocking` para no bloquear el hilo principal de Tauri.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicU8, Ordering};
use std::time::Instant;

use scan_core::{NodeId, Phase, Progress, ScanOptions, SizeKind, Tree};
use serde::{Deserialize, Serialize};
use tauri::ipc::{Channel, Response};
use tauri::State;
use treemap::{Kind, Params, TreeView};

use crate::categories::{self, NINGUNA};
use crate::drives::{self, Drive};
use crate::encode::{self, RectRec};
use crate::export::{self, ExportFormat};
use crate::queries;
use crate::state::{now_secs, ScanGuard, Shared};
use crate::winutil;

const NODO_INVALIDO: &str = "nodo no válido (el escaneo cambió)";

/// Ejecuta `f` en el pool de hilos bloqueantes.
async fn blocking<T, F>(f: F) -> Result<T, String>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T, String> + Send + 'static,
{
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| format!("error interno: {e}"))?
}

fn check(tree: &Tree, id: NodeId) -> Result<(), String> {
    if (id as usize) < tree.len() && !tree.is_removed(id) {
        Ok(())
    } else {
        Err(NODO_INVALIDO.to_string())
    }
}

fn path_string(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

/// ¿El archivo cuelga directamente de la raíz de una unidad ("C:\")?
fn en_raiz_volumen(tree: &Tree, id: NodeId) -> bool {
    tree.parent(id) == tree.root() && tree.root_path().parent().is_none()
}

fn categoria_archivo(tree: &Tree, id: NodeId) -> u8 {
    categories::category(tree.name(id), tree.ext_name(tree.ext(id)), en_raiz_volumen(tree, id))
}

// ---------------------------------------------------------------- unidades y permisos

#[tauri::command]
pub async fn list_drives() -> Result<Vec<Drive>, String> {
    blocking(|| Ok(drives::list())).await
}

#[tauri::command]
pub async fn is_admin() -> bool {
    scan_core::is_elevated()
}

#[tauri::command]
pub async fn relaunch_admin(app: tauri::AppHandle) -> Result<(), String> {
    if scan_core::is_elevated() {
        return Ok(());
    }
    blocking(winutil::run_as_admin).await?;
    app.exit(0);
    Ok(())
}

// ---------------------------------------------------------------- escaneo

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct ScanOpts {
    pub force_walk: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanSummary {
    pub root: NodeId,
    pub path: String,
    pub mode: scan_core::ScanMode,
    pub files: u64,
    pub dirs: u64,
    pub logical: u64,
    pub allocated: u64,
    pub errors: u64,
    pub elapsed_ms: u64,
}

fn fase_id(p: Phase) -> u8 {
    match p {
        Phase::Starting => 0,
        Phase::ReadingMft => 1,
        Phase::Walking => 2,
        Phase::Building => 3,
        Phase::Done => 4,
    }
}

fn run_scan(
    st: &Shared,
    path: String,
    opts: ScanOpts,
    canal: Channel<Progress>,
) -> Result<ScanSummary, String> {
    let ruta = path.trim();
    if ruta.is_empty() {
        return Err("indica una carpeta o unidad que escanear".into());
    }
    let _guard =
        ScanGuard::try_new(st).ok_or_else(|| "ya hay un escaneo en curso".to_string())?;

    // progreso: ~10/s, y siempre al cambiar de fase
    let t0 = Instant::now();
    let ultimo_ms = AtomicU64::new(0);
    let ultima_fase = AtomicU8::new(u8::MAX);
    let cb = |p: &Progress| {
        let ms = t0.elapsed().as_millis() as u64;
        let f = fase_id(p.phase);
        let cambio = ultima_fase.swap(f, Ordering::Relaxed) != f;
        let prev = ultimo_ms.load(Ordering::Relaxed);
        let toca = ms >= prev + 100
            && ultimo_ms
                .compare_exchange(prev, ms, Ordering::Relaxed, Ordering::Relaxed)
                .is_ok();
        if cambio || toca {
            let _ = canal.send(p.clone());
        }
    };

    let o = ScanOptions { force_walk: opts.force_walk, threads: 0 };
    let tree = scan_core::scan(Path::new(ruta), &o, &cb, &st.cancel).map_err(|e| e.to_string())?;

    let s = tree.stats().clone();
    let resumen = ScanSummary {
        root: tree.root(),
        path: path_string(tree.root_path()),
        mode: s.mode,
        files: s.files,
        dirs: s.dirs,
        logical: s.logical,
        allocated: s.allocated,
        errors: s.errors,
        elapsed_ms: s.elapsed_ms,
    };
    st.set_tree(tree);
    let _ = canal.send(Progress {
        phase: Phase::Done,
        files: s.files,
        dirs: s.dirs,
        bytes: s.logical,
        fraction: 1.0,
    });
    Ok(resumen)
}

#[tauri::command]
pub async fn start_scan(
    state: State<'_, Shared>,
    path: String,
    opts: ScanOpts,
    on_progress: Channel<Progress>,
) -> Result<ScanSummary, String> {
    let st = state.inner().clone();
    blocking(move || run_scan(&st, path, opts, on_progress)).await
}

#[tauri::command]
pub async fn cancel_scan(state: State<'_, Shared>) -> Result<(), String> {
    if state.scanning.load(Ordering::SeqCst) {
        state.cancel.store(true, Ordering::SeqCst);
    }
    Ok(())
}

// ---------------------------------------------------------------- layout

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LayoutArgs {
    pub root: NodeId,
    pub width: f32,
    pub height: f32,
    pub max_depth: u32,
    pub size_kind: SizeKind,
    pub filter: String,
}

/// Vista del árbol con los tamaños filtrados, para `treemap`.
struct Vista<'a> {
    tree: &'a Tree,
    sizes: &'a [u64],
}

impl TreeView for Vista<'_> {
    fn size(&self, id: u32) -> u64 {
        self.sizes[id as usize]
    }
    fn is_dir(&self, id: u32) -> bool {
        self.tree.is_dir(id)
    }
    fn children(&self, id: u32) -> &[u32] {
        self.tree.children(id)
    }
}

fn dim(v: f32) -> f32 {
    if v.is_finite() {
        v.clamp(1.0, 16_384.0)
    } else {
        1.0
    }
}

pub(crate) fn layout_bytes(st: &Shared, tree: &Tree, a: &LayoutArgs) -> Result<Vec<u8>, String> {
    check(tree, a.root)?;
    let t0 = Instant::now();
    let f = st.filtered(tree, a.size_kind, &a.filter)?;
    let vista = Vista { tree, sizes: &f.sizes };
    let p = Params {
        width: dim(a.width),
        height: dim(a.height),
        max_depth: a.max_depth.clamp(1, 64) as u16,
        ..Params::default()
    };
    let rects = treemap::layout(&vista, a.root, &p);

    let ahora = now_secs();
    let mut recs: Vec<RectRec> = Vec::with_capacity(rects.len());
    let mut etiquetas: Vec<(u32, &str)> = Vec::new();
    for (i, r) in rects.iter().enumerate() {
        let idx = r.id as usize;
        let rec = match r.kind {
            Kind::Rest => RectRec {
                size: r.rest_size as f64,
                x: r.x,
                y: r.y,
                w: r.w,
                h: r.h,
                id: r.id,
                count: r.rest_count,
                depth: r.depth,
                kind: encode::KIND_REST,
                category: NINGUNA,
                age_days: encode::AGE_UNKNOWN,
                flags: 0,
            },
            k => {
                let es_archivo = k == Kind::File;
                let tf = tree.flags(r.id);
                let mut flags = 0u8;
                if r.header {
                    flags |= encode::FLAG_HEADER;
                }
                if tf & scan_core::flags::HARDLINK_DUP != 0 {
                    flags |= encode::FLAG_HARDLINK;
                }
                if tf & scan_core::flags::UNREADABLE != 0 {
                    flags |= encode::FLAG_UNREADABLE;
                }
                RectRec {
                    size: f.sizes[idx] as f64,
                    x: r.x,
                    y: r.y,
                    w: r.w,
                    h: r.h,
                    id: r.id,
                    count: if es_archivo { 1 } else { f.counts[idx] },
                    depth: r.depth,
                    kind: match k {
                        Kind::File => encode::KIND_FILE,
                        Kind::Dir => encode::KIND_DIR,
                        _ => encode::KIND_DIRLEAF,
                    },
                    category: if es_archivo { categoria_archivo(tree, r.id) } else { NINGUNA },
                    age_days: encode::age_days(tree.mtime(r.id), ahora),
                    flags,
                }
            }
        };
        let con_etiqueta = match r.kind {
            Kind::Dir => r.header,
            Kind::File | Kind::DirLeaf => r.w >= 40.0 && r.h >= 14.0,
            Kind::Rest => false,
        };
        if con_etiqueta {
            etiquetas.push((i as u32, tree.name(r.id)));
        }
        recs.push(rec);
    }
    let raiz = f.sizes[a.root as usize] as f64;
    let mut bytes = encode::encode(raiz, 0, &recs, &etiquetas);
    encode::set_layout_us(&mut bytes, t0.elapsed().as_micros().min(u32::MAX as u128) as u32);
    Ok(bytes)
}

#[tauri::command]
pub async fn get_layout(state: State<'_, Shared>, args: LayoutArgs) -> Result<Response, String> {
    let st = state.inner().clone();
    let bytes = blocking(move || st.with_tree(|t| layout_bytes(&st, t, &args))).await?;
    Ok(Response::new(bytes))
}

// ---------------------------------------------------------------- información de nodos

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NodeInfo {
    pub id: NodeId,
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    pub size: u64,
    pub logical: u64,
    pub allocated: u64,
    pub files: u64,
    pub dirs: u64,
    pub mtime: i64,
    pub parent: i64,
    pub parent_size: u64,
    pub ext: String,
    pub category: u8,
    pub hardlink: bool,
    pub unreadable: bool,
    pub reparse: bool,
}

#[tauri::command]
pub async fn node_info(
    state: State<'_, Shared>,
    id: NodeId,
    size_kind: SizeKind,
    filter: String,
) -> Result<NodeInfo, String> {
    let st = state.inner().clone();
    blocking(move || {
        st.with_tree(|t| {
            check(t, id)?;
            let f = st.filtered(t, size_kind, &filter)?;
            let es_dir = t.is_dir(id);
            let padre = t.parent(id);
            let size = f.sizes[id as usize];
            let fl = t.flags(id);
            Ok(NodeInfo {
                id,
                name: t.name(id).to_string(),
                path: path_string(&t.path(id)),
                is_dir: es_dir,
                size,
                logical: t.size(id, SizeKind::Logical),
                allocated: t.size(id, SizeKind::Allocated),
                files: t.file_count(id),
                dirs: t.dir_count(id),
                mtime: t.mtime(id),
                parent: if padre == scan_core::NO_NODE { -1 } else { i64::from(padre) },
                // en la raíz no hay padre: se devuelve su propio tamaño
                parent_size: if padre == scan_core::NO_NODE { size } else { f.sizes[padre as usize] },
                ext: t.ext_name(t.ext(id)).to_string(),
                category: if es_dir { NINGUNA } else { categoria_archivo(t, id) },
                hardlink: fl & scan_core::flags::HARDLINK_DUP != 0,
                unreadable: fl & scan_core::flags::UNREADABLE != 0,
                reparse: fl & scan_core::flags::REPARSE != 0,
            })
        })
    })
    .await
}

#[derive(Serialize)]
pub struct Ancestor {
    pub id: NodeId,
    pub name: String,
}

#[tauri::command]
pub async fn ancestors(state: State<'_, Shared>, id: NodeId) -> Result<Vec<Ancestor>, String> {
    let st = state.inner().clone();
    blocking(move || {
        st.with_tree(|t| {
            check(t, id)?;
            let mut v = Vec::new();
            let mut cur = id;
            while cur != scan_core::NO_NODE {
                v.push(Ancestor { id: cur, name: t.name(cur).to_string() });
                cur = t.parent(cur);
            }
            v.reverse();
            Ok(v)
        })
    })
    .await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileEntry {
    pub id: NodeId,
    pub name: String,
    pub path: String,
    pub size: u64,
    pub ext: String,
    pub category: u8,
    pub mtime: i64,
}

#[tauri::command]
pub async fn top_files(
    state: State<'_, Shared>,
    root: NodeId,
    n: u32,
    size_kind: SizeKind,
    filter: String,
) -> Result<Vec<FileEntry>, String> {
    let st = state.inner().clone();
    blocking(move || {
        st.with_tree(|t| {
            check(t, root)?;
            let f = st.filtered(t, size_kind, &filter)?;
            let top = queries::top_files(t, &f.sizes, root, n.min(10_000) as usize);
            Ok(top
                .into_iter()
                .map(|(id, size)| FileEntry {
                    id,
                    name: t.name(id).to_string(),
                    path: path_string(&t.path(id)),
                    size,
                    ext: t.ext_name(t.ext(id)).to_string(),
                    category: categoria_archivo(t, id),
                    mtime: t.mtime(id),
                })
                .collect())
        })
    })
    .await
}

#[derive(Serialize)]
pub struct ExtStat {
    pub ext: String,
    pub category: u8,
    pub size: u64,
    pub count: u64,
}

#[tauri::command]
pub async fn ext_stats(
    state: State<'_, Shared>,
    root: NodeId,
    n: u32,
    size_kind: SizeKind,
    filter: String,
) -> Result<Vec<ExtStat>, String> {
    let st = state.inner().clone();
    blocking(move || {
        st.with_tree(|t| {
            check(t, root)?;
            let f = st.filtered(t, size_kind, &filter)?;
            let v = queries::ext_stats(t, &f.sizes, root, n.min(10_000) as usize);
            Ok(v.into_iter()
                .map(|(e, size, count)| {
                    let ext = t.ext_name(e);
                    ExtStat {
                        ext: ext.to_string(),
                        category: categories::category_of_ext(ext),
                        size,
                        count,
                    }
                })
                .collect())
        })
    })
    .await
}

// ---------------------------------------------------------------- acciones sobre nodos

fn ruta_de(st: &Shared, id: NodeId) -> Result<PathBuf, String> {
    st.with_tree(|t| {
        check(t, id)?;
        Ok(t.path(id))
    })
}

#[tauri::command]
pub async fn open_node(state: State<'_, Shared>, id: NodeId) -> Result<(), String> {
    let st = state.inner().clone();
    blocking(move || winutil::open(&ruta_de(&st, id)?)).await
}

#[tauri::command]
pub async fn reveal_node(state: State<'_, Shared>, id: NodeId) -> Result<(), String> {
    let st = state.inner().clone();
    blocking(move || winutil::reveal(&ruta_de(&st, id)?)).await
}

#[derive(Serialize)]
pub struct Freed {
    pub freed: u64,
}

#[tauri::command]
pub async fn trash_node(state: State<'_, Shared>, id: NodeId) -> Result<Freed, String> {
    let st = state.inner().clone();
    blocking(move || {
        // la papelera se hace sin bloquear el árbol: puede tardar
        let (ruta, freed, gen) = st.with_tree(|t| {
            check(t, id)?;
            if id == t.root() {
                return Err("no se puede enviar a la papelera la raíz del escaneo".to_string());
            }
            Ok((t.path(id), t.size(id, SizeKind::Allocated), st.generation.load(Ordering::SeqCst)))
        })?;
        trash::delete(&ruta).map_err(|e| format!("no se pudo enviar a la papelera: {e}"))?;
        let mut g = st.tree.write();
        // si mientras tanto hubo otro escaneo, los ids ya no valen
        if st.generation.load(Ordering::SeqCst) == gen {
            if let Some(t) = g.as_mut() {
                if !t.is_removed(id) {
                    t.remove(id);
                    st.invalidate();
                }
            }
        }
        Ok(Freed { freed })
    })
    .await
}

// ---------------------------------------------------------------- exportar

#[derive(Serialize)]
pub struct ExportResult {
    pub rows: u64,
}

#[tauri::command]
pub async fn export(
    state: State<'_, Shared>,
    root: NodeId,
    path: String,
    format: ExportFormat,
    size_kind: SizeKind,
    filter: String,
) -> Result<ExportResult, String> {
    let st = state.inner().clone();
    blocking(move || {
        if path.trim().is_empty() {
            return Err("falta la ruta del archivo de exportación".to_string());
        }
        st.with_tree(|t| {
            check(t, root)?;
            let logical = st.filtered(t, SizeKind::Logical, &filter)?;
            let allocated = st.filtered(t, SizeKind::Allocated, &filter)?;
            let sel = if size_kind == SizeKind::Logical { &logical } else { &allocated };
            let rows =
                export::write_export(t, root, Path::new(&path), format, &logical, &allocated, sel)?;
            Ok(ExportResult { rows })
        })
    })
    .await
}
