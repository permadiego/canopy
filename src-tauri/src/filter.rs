//! Filtro del cuadro de búsqueda: parser, comparador y tamaños filtrados por nodo.
//!
//! Tokens separados por `;`, `,` o espacios. Tipos distintos se combinan con Y; varios del
//! mismo tipo con O. Para tamaño y antigüedad, los límites inferiores (`>`, `>=`) y los
//! superiores (`<`, `<=`) forman dos grupos que se combinan con Y, de modo que
//! `>1MB <5MB` es un rango (con O estricto no filtraría nada).

use rayon::prelude::*;
use scan_core::{NodeId, SizeKind, Tree};

const DIA: i64 = 86_400;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Gt,
    Ge,
    Lt,
    Le,
}

impl Op {
    fn es_inferior(self) -> bool {
        matches!(self, Op::Gt | Op::Ge)
    }
    fn cmp(self, a: u64, b: u64) -> bool {
        match self {
            Op::Gt => a > b,
            Op::Ge => a >= b,
            Op::Lt => a < b,
            Op::Le => a <= b,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Filter {
    /// Extensiones en minúsculas sin punto (pueden llevar punto interno: "tar.gz").
    pub exts: Vec<String>,
    /// Subcadenas del nombre, en minúsculas.
    pub names: Vec<String>,
    /// (operador, bytes)
    pub sizes: Vec<(Op, u64)>,
    /// (operador, segundos de antigüedad)
    pub ages: Vec<(Op, u64)>,
}

/// Datos de un archivo para evaluar el filtro.
pub struct FileInfo<'a> {
    pub name_lower: &'a str,
    pub ext: &'a str,
    pub size: u64,
    pub mtime: i64,
    pub now: i64,
}

fn err(tok: &str, motivo: &str) -> String {
    format!("filtro no válido «{tok}»: {motivo}")
}

/// Separa operador (`>=`, `<=`, `>`, `<`) y resto.
fn split_op(tok: &str) -> Option<(Op, &str)> {
    if let Some(r) = tok.strip_prefix(">=") {
        Some((Op::Ge, r))
    } else if let Some(r) = tok.strip_prefix("<=") {
        Some((Op::Le, r))
    } else if let Some(r) = tok.strip_prefix('>') {
        Some((Op::Gt, r))
    } else {
        tok.strip_prefix('<').map(|r| (Op::Lt, r))
    }
}

/// Parte "12.5abc" en (12.5, "abc"). Solo dígitos y un punto en el número.
fn split_num(s: &str) -> Option<(f64, &str)> {
    let fin = s
        .find(|c: char| !(c.is_ascii_digit() || c == '.'))
        .unwrap_or(s.len());
    let (num, resto) = s.split_at(fin);
    if num.is_empty() || !num.bytes().any(|b| b.is_ascii_digit()) {
        return None;
    }
    num.parse::<f64>().ok().map(|n| (n, resto))
}

fn parse_cmp(tok: &str, op: Op, resto: &str, f: &mut Filter) -> Result<(), String> {
    if resto.is_empty() {
        return Err(err(tok, "falta el valor"));
    }
    let (n, unidad) = split_num(resto).ok_or_else(|| err(tok, "número no válido"))?;
    if unidad.is_empty() {
        return Err(err(tok, "falta la unidad (KB, MB, GB… o d, w, m, y)"));
    }
    let unidad = unidad.to_ascii_lowercase();
    let mult_tam: Option<f64> = match unidad.as_str() {
        "b" => Some(1.0),
        "kb" => Some(1024.0),
        "mb" => Some(1024.0 * 1024.0),
        "gb" => Some(1024.0 * 1024.0 * 1024.0),
        "tb" => Some(1024.0 * 1024.0 * 1024.0 * 1024.0),
        _ => None,
    };
    if let Some(m) = mult_tam {
        f.sizes.push((op, (n * m).round() as u64));
        return Ok(());
    }
    let dias: Option<f64> = match unidad.as_str() {
        "d" => Some(1.0),
        "w" => Some(7.0),
        "m" => Some(30.0),
        "y" => Some(365.0),
        _ => None,
    };
    match dias {
        Some(d) => {
            f.ages.push((op, (n * d * DIA as f64).round() as u64));
            Ok(())
        }
        None => Err(err(tok, "unidad desconocida")),
    }
}

impl Filter {
    pub fn parse(s: &str) -> Result<Filter, String> {
        let mut f = Filter::default();
        let tokens = s
            .split(|c: char| c == ';' || c == ',' || c.is_whitespace())
            .filter(|t| !t.is_empty());
        for tok in tokens {
            if let Some((op, resto)) = split_op(tok) {
                parse_cmp(tok, op, resto, &mut f)?;
            } else if tok.starts_with("*.") || tok.starts_with('.') {
                let ext = tok.trim_start_matches('*').trim_start_matches('.');
                if ext.is_empty() {
                    return Err(err(tok, "falta la extensión"));
                }
                f.exts.push(ext.to_lowercase());
            } else {
                let nombre = tok.trim_matches('*');
                if !nombre.is_empty() {
                    f.names.push(nombre.to_lowercase());
                }
            }
        }
        Ok(f)
    }

    pub fn is_empty(&self) -> bool {
        self.exts.is_empty()
            && self.names.is_empty()
            && self.sizes.is_empty()
            && self.ages.is_empty()
    }

    pub fn matches(&self, fi: &FileInfo) -> bool {
        if !self.exts.is_empty() && !self.exts.iter().any(|e| ext_coincide(e, fi)) {
            return false;
        }
        if !self.names.is_empty() && !self.names.iter().any(|n| fi.name_lower.contains(n.as_str()))
        {
            return false;
        }
        if !grupos_cumplen(&self.sizes, fi.size) {
            return false;
        }
        if !self.ages.is_empty() {
            if fi.mtime <= 0 {
                return false; // sin fecha no se puede juzgar la antigüedad
            }
            let edad = (fi.now - fi.mtime).max(0) as u64;
            if !grupos_cumplen(&self.ages, edad) {
                return false;
            }
        }
        true
    }
}

fn ext_coincide(e: &str, fi: &FileInfo) -> bool {
    if e.contains('.') {
        // "tar.gz": sufijo del nombre
        fi.name_lower.len() > e.len() && fi.name_lower.ends_with(e) && {
            let antes = fi.name_lower.len() - e.len() - 1;
            fi.name_lower.as_bytes()[antes] == b'.'
        }
    } else {
        fi.ext == e
    }
}

/// O dentro de cada grupo (inferior/superior), Y entre grupos.
fn grupos_cumplen(lista: &[(Op, u64)], valor: u64) -> bool {
    let mut hay_inf = false;
    let mut ok_inf = false;
    let mut hay_sup = false;
    let mut ok_sup = false;
    for &(op, lim) in lista {
        if op.es_inferior() {
            hay_inf = true;
            ok_inf |= op.cmp(valor, lim);
        } else {
            hay_sup = true;
            ok_sup |= op.cmp(valor, lim);
        }
    }
    (!hay_inf || ok_inf) && (!hay_sup || ok_sup)
}

/// Tamaños y cuentas por nodo bajo un filtro y una medida.
pub struct Filtered {
    /// Archivos: su tamaño si cumplen el filtro, si no 0. Carpetas: suma de los suyos.
    pub sizes: Vec<u64>,
    /// Archivos que cumplen el filtro en el subárbol (un archivo cuenta 1).
    pub counts: Vec<u32>,
}

/// Un solo recorrido inverso agrega a las carpetas (`parent(id) < id`).
pub fn compute(tree: &Tree, kind: SizeKind, filter: &Filter, now: i64) -> Filtered {
    let n = tree.len();
    let vacio = filter.is_empty();
    let hojas: Vec<(u64, u32)> = (0..n)
        .into_par_iter()
        .map_init(String::new, |buf, i| {
            let id = i as NodeId;
            if tree.is_dir(id) || tree.is_removed(id) {
                return (0, 0);
            }
            let size = tree.size(id, kind);
            if vacio {
                return (size, 1);
            }
            buf.clear();
            buf.extend(tree.name(id).chars().flat_map(char::to_lowercase));
            let fi = FileInfo {
                name_lower: buf,
                ext: tree.ext_name(tree.ext(id)),
                size,
                mtime: tree.mtime(id),
                now,
            };
            if filter.matches(&fi) {
                (size, 1)
            } else {
                (0, 0)
            }
        })
        .collect();
    let mut sizes: Vec<u64> = hojas.iter().map(|h| h.0).collect();
    let mut counts: Vec<u32> = hojas.iter().map(|h| h.1).collect();
    for i in (1..n).rev() {
        let id = i as NodeId;
        if tree.is_removed(id) {
            continue;
        }
        let p = tree.parent(id) as usize;
        if p < n {
            sizes[p] += sizes[i];
            counts[p] += counts[i];
        }
    }
    Filtered { sizes, counts }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fi<'a>(name: &'a str, ext: &'a str, size: u64, mtime: i64, now: i64) -> FileInfo<'a> {
        FileInfo { name_lower: name, ext, size, mtime, now }
    }

    #[test]
    fn vacio() {
        let f = Filter::parse("").unwrap();
        assert!(f.is_empty());
        assert!(f.matches(&fi("a.txt", "txt", 0, 0, 0)));
        assert!(Filter::parse("  ;, ").unwrap().is_empty());
    }

    #[test]
    fn extension_con_y_sin_asterisco() {
        let f = Filter::parse("*.MP4").unwrap();
        assert_eq!(f.exts, vec!["mp4"]);
        let g = Filter::parse(".mkv").unwrap();
        assert_eq!(g.exts, vec!["mkv"]);
        assert!(f.matches(&fi("peli.mp4", "mp4", 1, 1, 1)));
        assert!(!f.matches(&fi("peli.mkv", "mkv", 1, 1, 1)));
        assert!(Filter::parse("*.").is_err());
        assert!(Filter::parse(".").is_err());
    }

    #[test]
    fn extension_compuesta() {
        let f = Filter::parse("*.tar.gz").unwrap();
        assert!(f.matches(&fi("a.tar.gz", "gz", 1, 1, 1)));
        assert!(!f.matches(&fi("a.gz", "gz", 1, 1, 1)));
        assert!(!f.matches(&fi("atar.gz", "gz", 1, 1, 1)));
    }

    #[test]
    fn tamanos() {
        let f = Filter::parse(">500MB").unwrap();
        assert_eq!(f.sizes, vec![(Op::Gt, 500 * 1024 * 1024)]);
        let f = Filter::parse(">=2gb").unwrap();
        assert_eq!(f.sizes, vec![(Op::Ge, 2u64 << 30)]);
        let f = Filter::parse("<1.5KB").unwrap();
        assert_eq!(f.sizes, vec![(Op::Lt, 1536)]);
        let f = Filter::parse("<=10b").unwrap();
        assert_eq!(f.sizes, vec![(Op::Le, 10)]);
        let f = Filter::parse(">1TB").unwrap();
        assert_eq!(f.sizes, vec![(Op::Gt, 1u64 << 40)]);
        let f = Filter::parse(">1KB").unwrap();
        assert!(f.matches(&fi("x", "", 1025, 1, 1)));
        assert!(!f.matches(&fi("x", "", 1024, 1, 1)));
    }

    #[test]
    fn antiguedad() {
        let ahora = 1_700_000_000;
        let f = Filter::parse("<6m").unwrap();
        assert_eq!(f.ages, vec![(Op::Lt, 6 * 30 * DIA as u64)]);
        let reciente = ahora - 10 * DIA;
        let viejo = ahora - 400 * DIA;
        assert!(f.matches(&fi("x", "", 1, reciente, ahora)));
        assert!(!f.matches(&fi("x", "", 1, viejo, ahora)));
        let g = Filter::parse(">1y").unwrap();
        assert!(g.matches(&fi("x", "", 1, viejo, ahora)));
        assert!(!g.matches(&fi("x", "", 1, reciente, ahora)));
        // semanas y días
        assert_eq!(Filter::parse("<2w").unwrap().ages, vec![(Op::Lt, 14 * DIA as u64)]);
        assert_eq!(Filter::parse(">=3d").unwrap().ages, vec![(Op::Ge, 3 * DIA as u64)]);
        // sin fecha: no cumple ningún filtro de antigüedad
        assert!(!g.matches(&fi("x", "", 1, 0, ahora)));
    }

    #[test]
    fn nombre() {
        let f = Filter::parse("Informe").unwrap();
        assert_eq!(f.names, vec!["informe"]);
        assert!(f.matches(&fi("mi_informe_final.docx", "docx", 1, 1, 1)));
        assert!(!f.matches(&fi("otro.docx", "docx", 1, 1, 1)));
        // asteriscos de los extremos se ignoran
        assert_eq!(Filter::parse("*foo*").unwrap().names, vec!["foo"]);
        assert!(Filter::parse("*").unwrap().is_empty());
    }

    #[test]
    fn mismo_tipo_o_y_distinto_tipo_y() {
        let f = Filter::parse("*.mp4;*.mkv").unwrap();
        assert!(f.matches(&fi("a.mp4", "mp4", 1, 1, 1)));
        assert!(f.matches(&fi("a.mkv", "mkv", 1, 1, 1)));
        assert!(!f.matches(&fi("a.avi", "avi", 1, 1, 1)));

        let f = Filter::parse("*.mp4, >1MB boda").unwrap();
        let mb2 = 2 * 1024 * 1024;
        assert!(f.matches(&fi("boda.mp4", "mp4", mb2, 1, 1)));
        assert!(!f.matches(&fi("boda.mp4", "mp4", 10, 1, 1))); // pequeño
        assert!(!f.matches(&fi("viaje.mp4", "mp4", mb2, 1, 1))); // nombre
        assert!(!f.matches(&fi("boda.mkv", "mkv", mb2, 1, 1))); // extensión
    }

    #[test]
    fn varios_tamanos_misma_direccion_o() {
        let f = Filter::parse(">1GB >10MB").unwrap();
        assert!(f.matches(&fi("x", "", 20 * 1024 * 1024, 1, 1)));
        assert!(!f.matches(&fi("x", "", 5 * 1024 * 1024, 1, 1)));
    }

    #[test]
    fn rango_de_tamano() {
        let f = Filter::parse(">1MB <5MB").unwrap();
        let mb = 1024 * 1024;
        assert!(f.matches(&fi("x", "", 3 * mb, 1, 1)));
        assert!(!f.matches(&fi("x", "", 6 * mb, 1, 1)));
        assert!(!f.matches(&fi("x", "", mb / 2, 1, 1)));
    }

    #[test]
    fn separadores_y_mayusculas() {
        let f = Filter::parse("  *.PNG ;; ,*.Jpg   >1KB ").unwrap();
        assert_eq!(f.exts, vec!["png", "jpg"]);
        assert_eq!(f.sizes.len(), 1);
    }

    #[test]
    fn invalidos() {
        assert!(Filter::parse(">abc").is_err());
        assert!(Filter::parse("<5q").is_err());
        assert!(Filter::parse(">").is_err());
        assert!(Filter::parse(">=").is_err());
        assert!(Filter::parse(">500").is_err()); // sin unidad
        assert!(Filter::parse(">1.2.3MB").is_err());
        assert!(Filter::parse(">-5MB").is_err());
        assert!(Filter::parse(">infMB").is_err());
        assert!(Filter::parse("<1e3mb").is_err());
        let e = Filter::parse(">abc").unwrap_err();
        assert!(e.contains(">abc"), "{e}");
    }
}
