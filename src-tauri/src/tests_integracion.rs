//! Prueba de integración: escanea una carpeta temporal con el recorrido (`force_walk`) y
//! comprueba tamaños filtrados, top de archivos, extensiones, layout y exportación.
//! Necesita scan-core y treemap implementados.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use scan_core::{NodeId, ScanOptions, SizeKind, Tree};

use crate::commands::{self, LayoutArgs};
use crate::export::{self, ExportFormat};
use crate::filter::{self, Filter};
use crate::queries;
use crate::state::{now_secs, AppState};

struct Temp(PathBuf);

impl Temp {
    fn nuevo() -> Temp {
        let n = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let p = std::env::temp_dir().join(format!("canopy-test-{}-{n}", std::process::id()));
        fs::create_dir_all(&p).unwrap();
        Temp(p)
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn crear(base: &Path, rel: &str, bytes: usize) {
    let p = base.join(rel);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, vec![7u8; bytes]).unwrap();
}

fn escanear(base: &Path) -> Tree {
    let o = ScanOptions { force_walk: true, ..Default::default() };
    scan_core::scan(base, &o, &|_| {}, &AtomicBool::new(false)).expect("escaneo")
}

fn hijo(t: &Tree, padre: NodeId, nombre: &str) -> NodeId {
    *t.children(padre)
        .iter()
        .find(|&&c| t.name(c) == nombre)
        .unwrap_or_else(|| panic!("no hay «{nombre}»"))
}

/// a.txt 100, big.mp4 5000, sub/{b.mp4 3000, c.log 10, deep/d.txt 1}, empty/
fn preparar() -> (Temp, Tree) {
    let tmp = Temp::nuevo();
    crear(&tmp.0, "a.txt", 100);
    crear(&tmp.0, "big.mp4", 5000);
    crear(&tmp.0, "sub/b.mp4", 3000);
    crear(&tmp.0, "sub/c.log", 10);
    crear(&tmp.0, "sub/deep/d.txt", 1);
    fs::create_dir_all(tmp.0.join("empty")).unwrap();
    let t = escanear(&tmp.0);
    (tmp, t)
}

fn calcular(t: &Tree, filtro: &str) -> filter::Filtered {
    filter::compute(t, SizeKind::Logical, &Filter::parse(filtro).unwrap(), now_secs())
}

#[test]
fn tamanos_filtrados() {
    let (_tmp, t) = preparar();
    let sub = hijo(&t, 0, "sub");
    let vacia = hijo(&t, 0, "empty");

    let f = calcular(&t, "");
    assert_eq!(f.sizes[0], 8111);
    assert_eq!(f.sizes[sub as usize], 3011);
    assert_eq!(f.sizes[vacia as usize], 0);
    assert_eq!(f.counts[0], 5);
    // sin filtro coincide con los tamaños del propio árbol
    for id in 0..t.len() as NodeId {
        assert_eq!(f.sizes[id as usize], t.size(id, SizeKind::Logical), "nodo {id}");
    }

    let f = calcular(&t, "*.mp4");
    assert_eq!(f.sizes[0], 8000);
    assert_eq!(f.sizes[sub as usize], 3000);
    assert_eq!(f.sizes[vacia as usize], 0);
    assert_eq!(f.counts[0], 2);
    assert_eq!(f.counts[sub as usize], 1);

    let f = calcular(&t, "*.txt");
    assert_eq!(f.sizes[0], 101);
    assert_eq!(f.sizes[sub as usize], 1);
    assert_eq!(f.sizes[hijo(&t, sub, "deep") as usize], 1);

    let f = calcular(&t, ">1KB");
    assert_eq!(f.sizes[0], 8000);

    // tipos distintos: Y
    let f = calcular(&t, "*.mp4 <4KB");
    assert_eq!(f.sizes[0], 3000);

    let f = calcular(&t, "nada_que_coincida");
    assert_eq!(f.sizes[0], 0);
    assert_eq!(f.counts[0], 0);
}

#[test]
fn filtro_de_antiguedad_con_archivos_recientes() {
    let (_tmp, t) = preparar();
    // recién creados: <1d los incluye todos (si el escáner da mtime), >1y ninguno
    let f = calcular(&t, ">1y");
    assert_eq!(f.sizes[0], 0);
    let f = calcular(&t, "<1d");
    assert_eq!(f.sizes[0], 8111);
}

#[test]
fn top_y_extensiones() {
    let (_tmp, t) = preparar();
    let f = calcular(&t, "");

    let top = queries::top_files(&t, &f.sizes, 0, 3);
    let nombres: Vec<&str> = top.iter().map(|&(id, _)| t.name(id)).collect();
    assert_eq!(nombres, vec!["big.mp4", "b.mp4", "a.txt"]);
    assert_eq!(top[0].1, 5000);

    // bajo una subcarpeta
    let sub = hijo(&t, 0, "sub");
    let top = queries::top_files(&t, &f.sizes, sub, 10);
    let nombres: Vec<&str> = top.iter().map(|&(id, _)| t.name(id)).collect();
    assert_eq!(nombres, vec!["b.mp4", "c.log", "d.txt"]);

    // con filtro
    let fm = calcular(&t, "*.mp4");
    let top = queries::top_files(&t, &fm.sizes, 0, 10);
    assert_eq!(top.len(), 2);

    let ext = queries::ext_stats(&t, &f.sizes, 0, 10);
    let v: Vec<(&str, u64, u64)> =
        ext.iter().map(|&(e, s, c)| (t.ext_name(e), s, c)).collect();
    assert_eq!(v, vec![("mp4", 8000, 2), ("txt", 101, 2), ("log", 10, 1)]);

    let ext = queries::ext_stats(&t, &f.sizes, 0, 1);
    assert_eq!(ext.len(), 1);
}

#[test]
fn layout_completo() {
    let (_tmp, t) = preparar();
    let st = Arc::new(AppState::default());
    st.set_tree(t);
    let args = LayoutArgs {
        root: 0,
        width: 800.0,
        height: 600.0,
        max_depth: 8,
        size_kind: SizeKind::Logical,
        filter: String::new(),
    };
    let bytes = st.with_tree(|t| commands::layout_bytes(&st, t, &args)).unwrap();
    assert_eq!(&bytes[0..4], b"CNPY");
    let rect_count = u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize;
    let root_size = f64::from_le_bytes(bytes[16..24].try_into().unwrap());
    assert_eq!(root_size, 8111.0);
    assert!(rect_count >= 2, "rects: {rect_count}");
    assert!(bytes.len() >= 32 + rect_count * 40);

    // filtro inválido -> error en español
    let mal = LayoutArgs { filter: ">abc".into(), ..args };
    assert!(st.with_tree(|t| commands::layout_bytes(&st, t, &mal)).is_err());
}

#[test]
fn exportar_csv_y_json() {
    let (tmp, t) = preparar();
    let l = calcular(&t, "*.mp4");
    let a = filter::compute(&t, SizeKind::Allocated, &Filter::parse("*.mp4").unwrap(), now_secs());

    let csv = tmp.0.join("out.csv");
    let n = export::write_export(&t, 0, &csv, ExportFormat::Csv, &l, &a, &l).unwrap();
    // big.mp4, sub, sub/b.mp4
    assert_eq!(n, 3);
    let bytes = fs::read(&csv).unwrap();
    assert_eq!(&bytes[0..3], &[0xEF, 0xBB, 0xBF]);
    let txt = String::from_utf8(bytes[3..].to_vec()).unwrap();
    let lineas: Vec<&str> = txt.lines().collect();
    assert_eq!(lineas[0], "ruta;tipo;tamaño;en_disco;archivos;modificado");
    assert_eq!(lineas.len(), 4);
    assert!(lineas[1].ends_with("big.mp4;archivo;5000;") || lineas[1].contains(";archivo;5000;"));
    assert!(lineas[2].contains("sub;carpeta;3000;"));

    let json = tmp.0.join("out.json");
    let n = export::write_export(&t, 0, &json, ExportFormat::Json, &l, &a, &l).unwrap();
    assert_eq!(n, 3);
    let v: serde_json::Value = serde_json::from_str(&fs::read_to_string(&json).unwrap()).unwrap();
    let arr = v.as_array().unwrap();
    assert_eq!(arr.len(), 3);
    assert_eq!(arr[0]["tipo"], "archivo");
    assert_eq!(arr[0]["tamaño"], 5000);
    assert_eq!(arr[1]["tipo"], "carpeta");
}
