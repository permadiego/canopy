//! Categorías por extensión (ids fijos, ver CONTRACT.md).

pub const SIN_EXT: u8 = 0;
pub const SISTEMA: u8 = 11;
pub const OTRO: u8 = 12;
/// Categoría de lo que no es archivo (carpetas, agregados).
pub const NINGUNA: u8 = 255;

/// Categoría según la extensión (minúsculas, sin punto). "" = sin extensión.
/// Si una extensión aparece en dos categorías de la tabla ("ts"), gana la primera.
pub fn category_of_ext(ext: &str) -> u8 {
    match ext {
        "" => SIN_EXT,
        "mp4" | "mkv" | "avi" | "mov" | "wmv" | "webm" | "m4v" | "ts" | "flv" => 1,
        "mp3" | "flac" | "wav" | "ogg" | "m4a" | "aac" | "wma" | "opus" => 2,
        "jpg" | "jpeg" | "png" | "gif" | "bmp" | "webp" | "tif" | "tiff" | "psd" | "raw"
        | "heic" | "dds" | "tga" | "svg" | "ico" => 3,
        "zip" | "rar" | "7z" | "gz" | "tar" | "xz" | "bz2" | "zst" | "cab" | "cpk" | "pak" => 4,
        "iso" | "img" | "vhd" | "vhdx" | "vmdk" | "wim" | "esd" | "bin" => 5,
        "rs" | "c" | "cpp" | "h" | "hpp" | "cs" | "java" | "py" | "js" | "go" | "lua" | "json"
        | "toml" | "yaml" | "xml" | "html" | "css" | "sh" | "bat" | "ps1" => 6,
        "pdf" | "doc" | "docx" | "xls" | "xlsx" | "ppt" | "pptx" | "txt" | "md" | "rtf" | "odt"
        | "epub" | "csv" => 7,
        "exe" | "dll" | "sys" | "msi" | "so" | "drv" | "ocx" | "efi" => 8,
        "db" | "sqlite" | "dat" | "bak" | "log" | "mdf" | "pdb" | "ldb" | "idx" | "bundle"
        | "assets" => 9,
        "tmp" | "temp" | "cache" | "crdownload" | "part" | "old" => 10,
        _ => OTRO,
    }
}

/// Categoría de un archivo. `en_raiz_volumen`: el archivo cuelga directamente de la raíz de
/// una unidad (los `$...` de NTFS solo cuentan como Sistema ahí).
pub fn category(name: &str, ext: &str, en_raiz_volumen: bool) -> u8 {
    if es_sistema(name, en_raiz_volumen) {
        return SISTEMA;
    }
    category_of_ext(ext)
}

fn es_sistema(name: &str, en_raiz_volumen: bool) -> bool {
    const FIJOS: [&str; 3] = ["pagefile.sys", "hiberfil.sys", "swapfile.sys"];
    if FIJOS.iter().any(|f| name.eq_ignore_ascii_case(f)) {
        return true;
    }
    en_raiz_volumen && name.starts_with('$')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn por_extension() {
        assert_eq!(category_of_ext(""), 0);
        assert_eq!(category_of_ext("mp4"), 1);
        assert_eq!(category_of_ext("flac"), 2);
        assert_eq!(category_of_ext("png"), 3);
        assert_eq!(category_of_ext("7z"), 4);
        assert_eq!(category_of_ext("vhdx"), 5);
        assert_eq!(category_of_ext("rs"), 6);
        assert_eq!(category_of_ext("docx"), 7);
        assert_eq!(category_of_ext("dll"), 8);
        assert_eq!(category_of_ext("sqlite"), 9);
        assert_eq!(category_of_ext("crdownload"), 10);
        assert_eq!(category_of_ext("xyz123"), 12);
    }

    #[test]
    fn ts_es_video() {
        // "ts" está en Vídeo y en Código; gana la primera de la tabla
        assert_eq!(category_of_ext("ts"), 1);
    }

    #[test]
    fn sistema_por_nombre() {
        assert_eq!(category("pagefile.sys", "sys", false), SISTEMA);
        assert_eq!(category("HIBERFIL.SYS", "sys", false), SISTEMA);
        assert_eq!(category("swapfile.sys", "sys", true), SISTEMA);
        // otros .sys son programas
        assert_eq!(category("ntfs.sys", "sys", false), 8);
    }

    #[test]
    fn dolar_solo_en_raiz() {
        assert_eq!(category("$MFT", "", true), SISTEMA);
        assert_eq!(category("$LogFile", "", true), SISTEMA);
        assert_eq!(category("$MFT", "", false), SIN_EXT);
        assert_eq!(category("notas.txt", "txt", true), 7);
    }
}
