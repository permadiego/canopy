//! Exportación a CSV (UTF-8 con BOM, `;`) y JSON (matriz plana).
//!
//! Filas: los nodos bajo la raíz (la raíz no se incluye) con tamaño > 0 según medida y
//! filtro, en preorden con los hijos en el orden del árbol (mayor primero).

use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::Path;

use scan_core::{NodeId, Tree};
use serde::{Deserialize, Serialize};

use crate::filter::Filtered;

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ExportFormat {
    Csv,
    Json,
}

#[derive(Serialize)]
struct FilaJson<'a> {
    ruta: &'a str,
    tipo: &'static str,
    #[serde(rename = "tamaño")]
    tamano: u64,
    en_disco: u64,
    archivos: u32,
    modificado: Option<String>,
}

/// Fecha UTC ISO-8601 ("2024-05-01T12:34:56Z"); None si se desconoce.
pub fn iso8601(secs: i64) -> Option<String> {
    if secs <= 0 {
        return None;
    }
    let dias = secs.div_euclid(86_400);
    let resto = secs.rem_euclid(86_400);
    // días desde 1970-01-01 -> fecha civil (algoritmo de Howard Hinnant)
    let z = dias + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    Some(format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        resto / 3600,
        resto % 3600 / 60,
        resto % 60
    ))
}

fn csv_campo(s: &str, out: &mut String) {
    if s.contains([';', '"', '\n', '\r']) {
        out.push('"');
        out.push_str(&s.replace('"', "\"\""));
        out.push('"');
    } else {
        out.push_str(s);
    }
}

/// Escribe el archivo y devuelve el número de filas. `logical`/`allocated` son los tamaños
/// filtrados de las dos medidas; `sel` decide qué nodos entran (tamaño > 0).
pub fn write_export(
    tree: &Tree,
    root: NodeId,
    path: &Path,
    format: ExportFormat,
    logical: &Filtered,
    allocated: &Filtered,
    sel: &Filtered,
) -> Result<u64, String> {
    let io = |e: std::io::Error| format!("no se pudo escribir «{}»: {e}", path.display());
    let mut w = BufWriter::new(File::create(path).map_err(io)?);
    match format {
        ExportFormat::Csv => {
            w.write_all("\u{FEFF}ruta;tipo;tamaño;en_disco;archivos;modificado\r\n".as_bytes())
                .map_err(io)?;
        }
        ExportFormat::Json => w.write_all(b"[").map_err(io)?,
    }

    let mut filas: u64 = 0;
    let mut linea = String::new();
    // pila (id, ruta); se apilan los hijos en orden inverso para salir en preorden
    let mut pila: Vec<(NodeId, std::path::PathBuf)> = Vec::new();
    let raiz = tree.path(root);
    for &h in tree.children(root).iter().rev() {
        pila.push((h, raiz.join(tree.name(h))));
    }
    while let Some((id, ruta)) = pila.pop() {
        let i = id as usize;
        if sel.sizes[i] == 0 {
            continue;
        }
        let es_dir = tree.is_dir(id);
        if es_dir {
            for &h in tree.children(id).iter().rev() {
                pila.push((h, ruta.join(tree.name(h))));
            }
        }
        let ruta_s = ruta.to_string_lossy();
        let tipo = if es_dir { "carpeta" } else { "archivo" };
        let archivos = if es_dir { sel.counts[i] } else { 1 };
        let mod_s = iso8601(tree.mtime(id));
        match format {
            ExportFormat::Csv => {
                linea.clear();
                csv_campo(&ruta_s, &mut linea);
                linea.push(';');
                linea.push_str(tipo);
                linea.push(';');
                linea.push_str(&logical.sizes[i].to_string());
                linea.push(';');
                linea.push_str(&allocated.sizes[i].to_string());
                linea.push(';');
                linea.push_str(&archivos.to_string());
                linea.push(';');
                linea.push_str(mod_s.as_deref().unwrap_or(""));
                linea.push_str("\r\n");
                w.write_all(linea.as_bytes()).map_err(io)?;
            }
            ExportFormat::Json => {
                w.write_all(if filas == 0 { b"\n" } else { b",\n" }).map_err(io)?;
                let fila = FilaJson {
                    ruta: &ruta_s,
                    tipo,
                    tamano: logical.sizes[i],
                    en_disco: allocated.sizes[i],
                    archivos,
                    modificado: mod_s,
                };
                serde_json::to_writer(&mut w, &fila)
                    .map_err(|e| format!("no se pudo escribir «{}»: {e}", path.display()))?;
            }
        }
        filas += 1;
    }
    if format == ExportFormat::Json {
        w.write_all(b"\n]\n").map_err(io)?;
    }
    w.flush().map_err(io)?;
    Ok(filas)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fechas_iso() {
        assert_eq!(iso8601(0), None);
        assert_eq!(iso8601(1).as_deref(), Some("1970-01-01T00:00:01Z"));
        assert_eq!(iso8601(86_400).as_deref(), Some("1970-01-02T00:00:00Z"));
        // 2000-02-29T12:00:00Z (año bisiesto)
        assert_eq!(iso8601(951_825_600).as_deref(), Some("2000-02-29T12:00:00Z"));
        // 2024-12-31T23:59:59Z
        assert_eq!(iso8601(1_735_689_599).as_deref(), Some("2024-12-31T23:59:59Z"));
        // 2023-11-14T22:13:20Z
        assert_eq!(iso8601(1_700_000_000).as_deref(), Some("2023-11-14T22:13:20Z"));
    }

    #[test]
    fn campos_csv() {
        let mut s = String::new();
        csv_campo("C:\\a b\\c.txt", &mut s);
        assert_eq!(s, "C:\\a b\\c.txt");
        s.clear();
        csv_campo("a;b", &mut s);
        assert_eq!(s, "\"a;b\"");
        s.clear();
        csv_campo("di\"jo", &mut s);
        assert_eq!(s, "\"di\"\"jo\"");
    }
}
