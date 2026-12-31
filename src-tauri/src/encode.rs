//! Codificación binaria de `get_layout` (little-endian). Formato en CONTRACT.md.

pub const MAGIC: u32 = 0x5950_4E43; // "CNPY"
pub const VERSION: u32 = 1;
pub const HEADER_LEN: usize = 32;
pub const RECT_LEN: usize = 40;

pub const KIND_FILE: u8 = 0;
pub const KIND_DIR: u8 = 1;
pub const KIND_REST: u8 = 2;
pub const KIND_DIRLEAF: u8 = 3;

pub const FLAG_HEADER: u8 = 1;
pub const FLAG_HARDLINK: u8 = 2;
pub const FLAG_UNREADABLE: u8 = 4;

pub const AGE_UNKNOWN: u16 = 65535;

/// Un rect listo para escribir.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RectRec {
    pub size: f64,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub id: u32,
    pub count: u32,
    pub depth: u16,
    pub kind: u8,
    pub category: u8,
    pub age_days: u16,
    pub flags: u8,
}

/// Días desde `mtime` (segundos Unix) hasta `now`; 65535 si se desconoce.
pub fn age_days(mtime: i64, now: i64) -> u16 {
    if mtime <= 0 {
        return AGE_UNKNOWN;
    }
    let dias = (now - mtime).max(0) / 86_400;
    dias.min(65_534) as u16
}

/// `labels`: (índice de rect, nombre).
pub fn encode(
    root_size: f64,
    layout_us: u32,
    rects: &[RectRec],
    labels: &[(u32, &str)],
) -> Vec<u8> {
    let lab_bytes: usize = labels.iter().map(|(_, s)| 6 + s.len().min(u16::MAX as usize)).sum();
    let mut b = Vec::with_capacity(HEADER_LEN + rects.len() * RECT_LEN + lab_bytes);
    b.extend_from_slice(&MAGIC.to_le_bytes());
    b.extend_from_slice(&VERSION.to_le_bytes());
    b.extend_from_slice(&(rects.len() as u32).to_le_bytes());
    b.extend_from_slice(&(labels.len() as u32).to_le_bytes());
    b.extend_from_slice(&root_size.to_le_bytes());
    b.extend_from_slice(&layout_us.to_le_bytes());
    b.extend_from_slice(&0u32.to_le_bytes());
    for r in rects {
        b.extend_from_slice(&r.size.to_le_bytes());
        b.extend_from_slice(&r.x.to_le_bytes());
        b.extend_from_slice(&r.y.to_le_bytes());
        b.extend_from_slice(&r.w.to_le_bytes());
        b.extend_from_slice(&r.h.to_le_bytes());
        b.extend_from_slice(&r.id.to_le_bytes());
        b.extend_from_slice(&r.count.to_le_bytes());
        b.extend_from_slice(&r.depth.to_le_bytes());
        b.push(r.kind);
        b.push(r.category);
        b.extend_from_slice(&r.age_days.to_le_bytes());
        b.push(r.flags);
        b.push(0);
    }
    for &(idx, nombre) in labels {
        let bytes = nombre.as_bytes();
        let n = bytes.len().min(u16::MAX as usize);
        b.extend_from_slice(&idx.to_le_bytes());
        b.extend_from_slice(&(n as u16).to_le_bytes());
        b.extend_from_slice(&bytes[..n]);
    }
    b
}

/// Reescribe `layout_us` en la cabecera ya codificada.
pub fn set_layout_us(buf: &mut [u8], us: u32) {
    buf[24..28].copy_from_slice(&us.to_le_bytes());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn u16_at(b: &[u8], o: usize) -> u16 {
        u16::from_le_bytes(b[o..o + 2].try_into().unwrap())
    }
    fn u32_at(b: &[u8], o: usize) -> u32 {
        u32::from_le_bytes(b[o..o + 4].try_into().unwrap())
    }
    fn f32_at(b: &[u8], o: usize) -> f32 {
        f32::from_le_bytes(b[o..o + 4].try_into().unwrap())
    }
    fn f64_at(b: &[u8], o: usize) -> f64 {
        f64::from_le_bytes(b[o..o + 8].try_into().unwrap())
    }

    fn muestra() -> Vec<RectRec> {
        vec![
            RectRec {
                size: 1234.0,
                x: 1.5,
                y: 2.5,
                w: 300.25,
                h: 200.75,
                id: 7,
                count: 42,
                depth: 1,
                kind: KIND_DIR,
                category: 255,
                age_days: 30,
                flags: FLAG_HEADER,
            },
            RectRec {
                size: 99.0,
                x: 3.0,
                y: 20.0,
                w: 100.0,
                h: 50.0,
                id: 9,
                count: 1,
                depth: 2,
                kind: KIND_FILE,
                category: 3,
                age_days: AGE_UNKNOWN,
                flags: FLAG_HARDLINK | FLAG_UNREADABLE,
            },
            RectRec {
                size: 5e12,
                x: 0.0,
                y: 0.0,
                w: 1.0,
                h: 1.0,
                id: 7,
                count: 1000,
                depth: 2,
                kind: KIND_REST,
                category: 255,
                age_days: AGE_UNKNOWN,
                flags: 0,
            },
        ]
    }

    #[test]
    fn ida_y_vuelta() {
        let rects = muestra();
        let labels = [(0u32, "Carpeta ñ"), (1u32, "foto.png")];
        let b = encode(6.5e12, 777, &rects, &labels);

        let etiquetas_len = (6 + "Carpeta ñ".len()) + (6 + "foto.png".len());
        assert_eq!(b.len(), HEADER_LEN + 3 * RECT_LEN + etiquetas_len);

        // cabecera
        assert_eq!(u32_at(&b, 0), 0x5950_4E43);
        assert_eq!(&b[0..4], b"CNPY");
        assert_eq!(u32_at(&b, 4), 1);
        assert_eq!(u32_at(&b, 8), 3);
        assert_eq!(u32_at(&b, 12), 2);
        assert_eq!(f64_at(&b, 16), 6.5e12);
        assert_eq!(u32_at(&b, 24), 777);
        assert_eq!(u32_at(&b, 28), 0);

        // rects
        for (i, r) in rects.iter().enumerate() {
            let o = HEADER_LEN + i * RECT_LEN;
            assert_eq!(f64_at(&b, o), r.size);
            assert_eq!(f32_at(&b, o + 8), r.x);
            assert_eq!(f32_at(&b, o + 12), r.y);
            assert_eq!(f32_at(&b, o + 16), r.w);
            assert_eq!(f32_at(&b, o + 20), r.h);
            assert_eq!(u32_at(&b, o + 24), r.id);
            assert_eq!(u32_at(&b, o + 28), r.count);
            assert_eq!(u16_at(&b, o + 32), r.depth);
            assert_eq!(b[o + 34], r.kind);
            assert_eq!(b[o + 35], r.category);
            assert_eq!(u16_at(&b, o + 36), r.age_days);
            assert_eq!(b[o + 38], r.flags);
            assert_eq!(b[o + 39], 0);
        }

        // etiquetas, sin alineación
        let mut o = HEADER_LEN + 3 * RECT_LEN;
        let mut leidas = Vec::new();
        for _ in 0..2 {
            let idx = u32_at(&b, o);
            let n = u16_at(&b, o + 4) as usize;
            let s = std::str::from_utf8(&b[o + 6..o + 6 + n]).unwrap().to_string();
            leidas.push((idx, s));
            o += 6 + n;
        }
        assert_eq!(o, b.len());
        assert_eq!(leidas, vec![(0, "Carpeta ñ".to_string()), (1, "foto.png".to_string())]);
    }

    #[test]
    fn sin_rects_ni_etiquetas() {
        let b = encode(0.0, 0, &[], &[]);
        assert_eq!(b.len(), HEADER_LEN);
        assert_eq!(u32_at(&b, 8), 0);
    }

    #[test]
    fn parchea_layout_us() {
        let mut b = encode(1.0, 0, &[], &[]);
        set_layout_us(&mut b, 123_456);
        assert_eq!(u32_at(&b, 24), 123_456);
        assert_eq!(f64_at(&b, 16), 1.0);
    }

    #[test]
    fn edad() {
        let ahora = 2_000_000_000;
        assert_eq!(age_days(0, ahora), AGE_UNKNOWN);
        assert_eq!(age_days(-5, ahora), AGE_UNKNOWN);
        assert_eq!(age_days(ahora, ahora), 0);
        assert_eq!(age_days(ahora - 86_400 * 3 - 10, ahora), 3);
        assert_eq!(age_days(ahora + 1000, ahora), 0); // fecha futura
        assert_eq!(age_days(1, 10_000_000_000), 65_534); // tope
    }
}
