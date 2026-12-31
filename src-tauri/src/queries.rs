//! Consultas sobre un subárbol con tamaños ya filtrados: top de archivos y estadísticas por
//! extensión. Las carpetas con tamaño 0 se podan (no contienen nada que cumpla el filtro).

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use scan_core::{ExtId, NodeId, Tree};

/// Recorre los archivos con tamaño > 0 bajo `root` (o `root` si es un archivo).
pub fn walk_files(tree: &Tree, sizes: &[u64], root: NodeId, mut f: impl FnMut(NodeId, u64)) {
    let mut pila = vec![root];
    while let Some(id) = pila.pop() {
        let s = sizes[id as usize];
        if s == 0 {
            continue;
        }
        if tree.is_dir(id) {
            pila.extend_from_slice(tree.children(id));
        } else {
            f(id, s);
        }
    }
}

/// Los `n` archivos mayores bajo `root`, de mayor a menor (empates por id).
pub fn top_files(tree: &Tree, sizes: &[u64], root: NodeId, n: usize) -> Vec<(NodeId, u64)> {
    if n == 0 {
        return Vec::new();
    }
    // montículo mínimo: la cima es el menor de los n guardados
    let mut heap: BinaryHeap<Reverse<(u64, Reverse<NodeId>)>> = BinaryHeap::with_capacity(n + 1);
    walk_files(tree, sizes, root, |id, s| {
        let item = Reverse((s, Reverse(id)));
        if heap.len() < n {
            heap.push(item);
        } else if let Some(min) = heap.peek() {
            if item < *min {
                // `Reverse` invierte el orden: item < min  <=>  (s, id) mejor que el peor
                heap.pop();
                heap.push(item);
            }
        }
    });
    let mut v: Vec<(NodeId, u64)> =
        heap.into_iter().map(|Reverse((s, Reverse(id)))| (id, s)).collect();
    v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    v
}

/// (extensión, tamaño, cantidad) por extensión, mayor tamaño primero.
pub fn ext_stats(tree: &Tree, sizes: &[u64], root: NodeId, n: usize) -> Vec<(ExtId, u64, u64)> {
    let mut acc: Vec<(u64, u64)> = vec![(0, 0); tree.ext_count().max(1)];
    walk_files(tree, sizes, root, |id, s| {
        let e = tree.ext(id) as usize;
        if e < acc.len() {
            acc[e].0 += s;
            acc[e].1 += 1;
        }
    });
    let mut v: Vec<(ExtId, u64, u64)> = acc
        .into_iter()
        .enumerate()
        .filter(|(_, (_, c))| *c > 0)
        .map(|(e, (s, c))| (e as ExtId, s, c))
        .collect();
    v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    v.truncate(n);
    v
}
