//! treemap: layout squarified anidado, con cabecera y marco por carpeta.
//!
//! CONTRATO PÚBLICO: lo usa `src-tauri`. No cambiar firmas ni semántica sin actualizar
//! CONTRACT.md.

mod engine;

/// Vista mínima de un árbol. Los ids son índices arbitrarios (u32).
pub trait TreeView {
    /// Tamaño a usar para el área (ya filtrado / según la medida elegida). 0 = no se dibuja.
    fn size(&self, id: u32) -> u64;
    fn is_dir(&self, id: u32) -> bool;
    /// Hijos en cualquier orden (el layout ordena por `size` descendente).
    fn children(&self, id: u32) -> &[u32];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Kind {
    /// Archivo.
    File = 0,
    /// Carpeta abierta: sus hijos se dibujan dentro (en rects posteriores).
    Dir = 1,
    /// Agregado de elementos demasiado pequeños de una carpeta. `id` = esa carpeta.
    Rest = 2,
    /// Carpeta cerrada (profundidad máxima o demasiado pequeña para abrirla).
    DirLeaf = 3,
}

#[derive(Clone, Copy, Debug)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub id: u32,
    /// Hijos de la raíz de la vista = 1.
    pub depth: u16,
    pub kind: Kind,
    /// Solo `Dir`: se reservó una franja superior de `header_h` para el nombre.
    pub header: bool,
    /// Solo `Rest`: elementos agregados y su tamaño total.
    pub rest_count: u32,
    pub rest_size: u64,
}

#[derive(Clone, Debug)]
pub struct Params {
    /// Área en píxeles CSS.
    pub width: f32,
    pub height: f32,
    /// Profundidad máxima abierta; carpetas en `depth == max_depth` salen como DirLeaf.
    pub max_depth: u16,
    /// Alto de la cabecera de carpeta.
    pub header_h: f32,
    /// Una carpeta lleva cabecera solo si w >= header_min_w y h >= header_min_h.
    pub header_min_w: f32,
    pub header_min_h: f32,
    /// Margen interior de una carpeta (izquierda, derecha, abajo; también arriba si no
    /// tiene cabecera).
    pub pad: f32,
    /// Separación entre hermanos: cada celda se recorta `gap` por la derecha y por abajo
    /// (si queda >= 1 px).
    pub gap: f32,
    /// Si el interior de una carpeta es más estrecho o bajo que esto, sale como DirLeaf.
    pub min_open: f32,
    /// Hijos cuya área quedaría por debajo de esto (px²) se agrupan en un único Rest (si es
    /// uno solo sale como él mismo). Ningún rect emitido mide menos de 1 px² tras el gap: los
    /// menores (incluido ese pequeño aislado) se descartan.
    pub min_item_area: f32,
    /// Tope de seguridad de rects emitidos. Es un tope blando: se rebasa como mucho por los
    /// hijos de la última carpeta expandida.
    pub max_rects: usize,
}

impl Default for Params {
    fn default() -> Self {
        Params {
            width: 1200.0,
            height: 800.0,
            max_depth: 8,
            header_h: 18.0,
            header_min_w: 56.0,
            header_min_h: 36.0,
            pad: 2.0,
            gap: 1.0,
            min_open: 10.0,
            min_item_area: 24.0,
            max_rects: 80_000,
        }
    }
}

/// Layout de los hijos de `root` en (0, 0, width, height). La raíz no se emite. No se emite
/// ningún rect de menos de 1 px² (tras el gap).
/// Salida en preorden: cada carpeta va antes que su contenido (pintar en orden = correcto,
/// y el último rect que contiene un punto es el más profundo).
pub fn layout<V: TreeView + ?Sized>(view: &V, root: u32, p: &Params) -> Vec<Rect> {
    engine::run(view, root, p)
}
