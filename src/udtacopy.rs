//! udtacopy: herramienta oficial de GoPro Labs que restaura los metadatos
//! GoPro (ajustes de cámara, lente, telemetría) en el video unido.
//! Ver: https://github.com/gopro/labs/blob/master/docs/control/chapters/README.md

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use reqwest::blocking::Client;

const UDTACOPY_ZIP_URL: &str =
    "https://github.com/gopro/labs/raw/master/docs/control/chapters/bin/udtacopy.zip";

pub fn local_udtacopy_dir() -> PathBuf {
    let base = std::env::var("LOCALAPPDATA")
        .unwrap_or_else(|_| std::env::var("HOME").unwrap_or_else(|_| ".".to_string()));
    Path::new(&base).join("GoProJoiner").join("udtacopy")
}

/// Busca udtacopy en la carpeta local de instalación o en el PATH.
pub fn find() -> Option<PathBuf> {
    let local = local_udtacopy_dir();
    if local.is_dir() {
        if let Some(exe) = pick_udtacopy(&local) {
            return Some(exe);
        }
    }
    which("udtacopy")
}

/// Busca un ejecutable en el PATH.
fn which(name: &str) -> Option<PathBuf> {
    let paths = std::env::var("PATH").ok()?;
    let separator = if cfg!(windows) { ';' } else { ':' };
    for dir in paths.split(separator) {
        let candidate = PathBuf::from(dir).join(name);
        if candidate.is_file() {
            return Some(candidate);
        }
        if cfg!(windows) {
            let with_ext = PathBuf::from(dir).join(format!("{name}.exe"));
            if with_ext.is_file() {
                return Some(with_ext);
            }
        }
    }
    None
}

/// Dentro de una carpeta, encuentra el binario udtacopy adecuado para el sistema.
fn pick_udtacopy(folder: &Path) -> Option<PathBuf> {
    let skip = [".zip", ".c", ".cpp", ".h", ".txt", ".md", ".sh", ".bat"];
    let mut candidates: Vec<PathBuf> = walk_dir(folder)
        .into_iter()
        .filter(|p| {
            p.is_file()
                && p.file_name()
                    .map(|n| n.to_string_lossy().to_lowercase().starts_with("udtacopy"))
                    .unwrap_or(false)
                && !p.file_name().map(|n| {
                    let name = n.to_string_lossy().to_lowercase();
                    skip.iter().any(|s| name.ends_with(s))
                }).unwrap_or(true)
        })
        .collect();

    let keywords: &[&str] = if cfg!(windows) {
        &["win"]
    } else if cfg!(target_os = "macos") {
        &["mac", "darwin", "osx"]
    } else {
        &["linux"]
    };

    candidates.sort();
    for c in &candidates {
        let rel = c.strip_prefix(folder)
            .unwrap_or(c)
            .to_string_lossy()
            .to_lowercase();
        if keywords.iter().any(|k| rel.contains(k)) {
            return Some(c.clone());
        }
    }
    candidates.into_iter().next()
}

/// Descarga udtacopy.zip desde el repositorio oficial de GoPro Labs.
pub fn download() -> Result<PathBuf, String> {
    let dir = local_udtacopy_dir();
    std::fs::create_dir_all(&dir).map_err(|e| format!("No pude crear la carpeta: {e}"))?;
    let tmp_zip = dir.join("udtacopy_download.zip");

    let client = Client::builder()
        .user_agent("GoProJoiner/1.0")
        .timeout(Duration::from_secs(30))
        .build()
        .map_err(|e| e.to_string())?;

    {
        let mut response = client
            .get(UDTACOPY_ZIP_URL)
            .send()
            .map_err(|e| format!("No pude descargar udtacopy desde GoPro Labs ({e})."))?;
        if !response.status().is_success() {
            return Err("No pude descargar udtacopy desde GoPro Labs (error de HTTP).".into());
        }
        let mut file = std::fs::File::create(&tmp_zip)
            .map_err(|e| format!("No pude crear el zip temporal: {e}"))?;
        response
            .copy_to(&mut file)
            .map_err(|e| format!("Error escribiendo udtacopy.zip: {e}"))?;
    }

    {
        let zip_file = std::fs::File::open(&tmp_zip)
            .map_err(|e| format!("No pude abrir udtacopy.zip: {e}"))?;
        let mut archive =
            zip::ZipArchive::new(zip_file).map_err(|e| format!("No pude leer udtacopy.zip: {e}"))?;
        archive.extract(&dir).map_err(|e| format!("No pude descomprimir udtacopy: {e}"))?;
    }
    let _ = std::fs::remove_file(&tmp_zip);

    let exe = pick_udtacopy(&dir)
        .ok_or_else(|| "Descargué udtacopy.zip pero no encontré la versión para este sistema.".to_string())?;

    if !cfg!(windows) {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&exe, std::fs::metadata(&exe).ok()
                .map(|m| m.permissions().with_mode(m.permissions().mode() | 0o111))
                .unwrap_or_else(|| std::fs::Permissions::from_mode(0o755)));
        }
    }
    Ok(exe)
}

/// Restaura los metadatos GoPro del `source` en el `target`.
pub fn restore(udtacopy: &Path, source: &Path, target: &Path) -> Result<(), String> {
    let mut command = Command::new(udtacopy);
    command.arg(source).arg(target);
    command.stdout(Stdio::piped()).stderr(Stdio::piped());

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }

    let output = command
        .output()
        .map_err(|e| format!("No pude ejecutar udtacopy: {e}"))?;

    if !output.status.success() {
        let detail = format!(
            "{}{}",
            String::from_utf8_lossy(&output.stderr),
            String::from_utf8_lossy(&output.stdout)
        )
        .trim()
        .to_string();
        return Err(detail);
    }
    Ok(())
}

/// Recorre un directorio recursivamente.
fn walk_dir(dir: &Path) -> Vec<PathBuf> {
    let mut result = Vec::new();
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                result.extend(walk_dir(&path));
            } else {
                result.push(path);
            }
        }
    }
    result
}
