//! Detección y agrupación de videos GoPro.
//!
//! Patrón de nombres (HERO5): `GOPR0001.MP4` es el capítulo inicial;
//! `GP010001.MP4` es el capítulo 1; `GP020001.MP4` el capítulo 2, etc.
//! Los últimos cuatro dígitos identifican la grabación.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Coincide con `GOPR####` (capítulo 0) o `GP######` (capítulo N).
pub fn parse_gopro_name(stem: &str) -> Option<(u32, String)> {
    let upper = stem.to_uppercase();

    if let Some(rest) = upper.strip_prefix("GOPR") {
        // GOPR + 4 dígitos = capítulo inicial (0)
        if rest.len() == 4 && rest.chars().all(|c| c.is_ascii_digit()) {
            return Some((0, rest.to_string()));
        }
    }

    if let Some(rest) = upper.strip_prefix("GP") {
        // GP + 2 dígitos de capítulo + 4 dígitos de grabación
        if rest.len() == 6 {
            let chapter = &rest[0..2];
            let recording = &rest[2..6];
            if chapter.chars().all(|c| c.is_ascii_digit())
                && recording.chars().all(|c| c.is_ascii_digit())
            {
                let chapter_num: u32 = chapter.parse().ok()?;
                return Some((chapter_num, recording.to_string()));
            }
        }
    }

    None
}

/// Escanea una carpeta y agrupa los archivos GoPro por ID de grabación.
/// Devuelve un mapa `recording_id -> lista de archivos ordenados por capítulo`.
pub fn scan_gopro_folder(folder: &Path) -> BTreeMap<String, Vec<PathBuf>> {
    let mut groups: BTreeMap<String, Vec<(u32, PathBuf)>> = BTreeMap::new();

    let Ok(entries) = std::fs::read_dir(folder) else {
        return BTreeMap::new();
    };

    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_lowercase();
        if ext != "mp4" && ext != "mov" {
            continue;
        }
        let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        if let Some((chapter, recording_id)) = parse_gopro_name(stem) {
            groups
                .entry(recording_id)
                .or_default()
                .push((chapter, path));
        }
    }

    // Ordenar por capítulo y devolver solo las rutas.
    groups
        .into_iter()
        .map(|(recording_id, mut items)| {
            items.sort_by(|a, b| {
                a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1))
            });
            (recording_id, items.into_iter().map(|(_, p)| p).collect())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn parses_initial_chapter() {
        let parsed = parse_gopro_name("GOPR0001");
        assert_eq!(parsed, Some((0, "0001".to_string())));
    }

    #[test]
    fn parses_named_chapter() {
        let parsed = parse_gopro_name("GP010001");
        assert_eq!(parsed, Some((1, "0001".to_string())));
    }

    #[test]
    fn parses_second_chapter() {
        let parsed = parse_gopro_name("GP020001");
        assert_eq!(parsed, Some((2, "0001".to_string())));
    }

    #[test]
    fn ignores_non_gopro_names() {
        assert_eq!(parse_gopro_name("IMG_1234"), None);
        assert_eq!(parse_gopro_name("video_normal"), None);
        assert_eq!(parse_gopro_name("GOPR123"), None); // pocos dígitos
        assert_eq!(parse_gopro_name("GP1234"), None); // formato inválido
    }

    #[test]
    fn scans_and_groups() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path();

        fs::write(folder.join("GOPR0001.MP4"), b"a").unwrap();
        fs::write(folder.join("GP010001.MP4"), b"b").unwrap();
        fs::write(folder.join("GP020001.MP4"), b"c").unwrap();
        fs::write(folder.join("GOPR0002.MP4"), b"d").unwrap();
        fs::write(folder.join("no_es_gopro.txt"), b"e").unwrap();

        let groups = scan_gopro_folder(folder);
        assert_eq!(groups.len(), 2);

        let rec1 = &groups["0001"];
        assert_eq!(rec1.len(), 3);
        assert_eq!(rec1[0].file_name().unwrap().to_str().unwrap(), "GOPR0001.MP4");
        assert_eq!(rec1[1].file_name().unwrap().to_str().unwrap(), "GP010001.MP4");
        assert_eq!(rec1[2].file_name().unwrap().to_str().unwrap(), "GP020001.MP4");

        let rec2 = &groups["0002"];
        assert_eq!(rec2.len(), 1);
    }
}
