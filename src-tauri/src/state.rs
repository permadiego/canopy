//! Estado compartido de la aplicación.
//!
//! Orden de bloqueos: primero el árbol (`tree`), después la caché. La caché solo se vacía con
//! el bloqueo de escritura del árbol tomado, así que una entrada nunca es de otro árbol.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;

use parking_lot::{Mutex, RwLock};
use scan_core::{SizeKind, Tree};

use crate::filter::{self, Filter, Filtered};

pub const SIN_ESCANEO: &str = "no hay ningún escaneo cargado";
const MAX_CACHE: usize = 8;

#[derive(Default)]
pub struct AppState {
    pub tree: RwLock<Option<Tree>>,
    pub scanning: AtomicBool,
    pub cancel: AtomicBool,
    /// Sube cada vez que el árbol se reemplaza (escaneo nuevo).
    pub generation: AtomicU64,
    cache: Mutex<HashMap<(String, SizeKind), Arc<Filtered>>>,
}

pub type Shared = Arc<AppState>;

pub fn now_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

impl AppState {
    /// Ejecuta `f` con el árbol bajo bloqueo de lectura.
    pub fn with_tree<T>(&self, f: impl FnOnce(&Tree) -> Result<T, String>) -> Result<T, String> {
        let g = self.tree.read();
        let t = g.as_ref().ok_or(SIN_ESCANEO)?;
        f(t)
    }

    /// Tamaños filtrados (con caché). El llamador debe tener el árbol bajo bloqueo de lectura.
    pub fn filtered(
        &self,
        tree: &Tree,
        kind: SizeKind,
        filtro: &str,
    ) -> Result<Arc<Filtered>, String> {
        let clave = (filtro.trim().to_lowercase(), kind);
        if let Some(f) = self.cache.lock().get(&clave) {
            return Ok(f.clone());
        }
        let parsed = Filter::parse(&clave.0)?;
        let calculado = Arc::new(filter::compute(tree, kind, &parsed, now_secs()));
        let mut c = self.cache.lock();
        if c.len() >= MAX_CACHE {
            c.clear();
        }
        c.insert(clave, calculado.clone());
        Ok(calculado)
    }

    /// Vacía la caché. Llamar con el bloqueo de escritura del árbol tomado.
    pub fn invalidate(&self) {
        self.cache.lock().clear();
    }

    /// Reemplaza el árbol (escaneo terminado).
    pub fn set_tree(&self, tree: Tree) {
        let mut g = self.tree.write();
        *g = Some(tree);
        self.generation.fetch_add(1, Ordering::SeqCst);
        self.invalidate();
    }
}

/// Marca "escaneando" y la suelta al salir, también si el hilo entra en pánico.
pub struct ScanGuard<'a>(&'a AppState);

impl<'a> ScanGuard<'a> {
    pub fn try_new(s: &'a AppState) -> Option<Self> {
        s.scanning
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .ok()?;
        s.cancel.store(false, Ordering::SeqCst);
        Some(ScanGuard(s))
    }
}

impl Drop for ScanGuard<'_> {
    fn drop(&mut self) {
        self.0.scanning.store(false, Ordering::SeqCst);
    }
}
