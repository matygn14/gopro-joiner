//! Utilidades de FFmpeg: detección de versión, instalación y unión de videos.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

use reqwest::blocking::Client;
use sha2::{Digest, Sha256};

/// URL de la última versión estable de FFmpeg (gyan.dev para Windows).
const FFMPEG_VERSION_URL: &str = "https://www.gyan.dev/ffmpeg/builds/release-version";
const FFMPEG_ZIP_URL: &str = "https://www.gyan.dev/ffmpeg/builds/ffmpeg-release-essentials.zip";
const FFMPEG_SHA_URL: &str = "https://www.gyan.dev/ffmpeg/builds/ffmpeg-release-essentials.zip.sha256";

/// Carpeta de instalación local de FFmpeg (en LOCALAPPDATA, sin permisos de admin).
pub fn local_ffmpeg_dir() -> PathBuf {
    let base = std::env::var("LOCALAPPDATA").unwrap_or_else(|_| {
        std::env::var("HOME").unwrap_or_else(|_| ".".to_string())
    });
    Path::new(&base).join("GoProJoiner").join("ffmpeg")
}

pub fn local_ffmpeg_exe() -> PathBuf {
    local_ffmpeg_dir().join("bin").join("ffmpeg.exe")
}

/// Información de la versión de FFmpeg y soporte del demuxer `concat`.
#[derive(Debug, Clone)]
pub struct FfmpegInfo {
    pub version: Option<(u32, u32, u32)>,
    pub line: String,
    pub has_concat: bool,
}

impl FfmpegInfo {
    pub fn version_text(&self) -> String {
        match self.version {
            Some((a, b, c)) => format!("{a}.{b}.{c}"),
            None => {
                let trimmed = self.line.trim();
                if trimmed.is_empty() {
                    "desconocida".to_string()
                } else {
                    trimmed.to_string()
                }
            }
        }
    }
}

/// Ejecuta un comando y devuelve la salida, usando `CREATE_NO_WINDOW` en Windows.
pub fn run_quiet(cmd: &[&str], timeout: Duration) -> Option<Output> {
    let mut command = Command::new(cmd[0]);
    command.args(&cmd[1..]);
    command.stdout(Stdio::piped()).stderr(Stdio::piped());

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }

    let mut child = command.spawn().ok()?;

    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {}
            Err(_) => {
                let _ = child.kill();
                return None;
            }
        }
        if start.elapsed() > timeout {
            let _ = child.kill();
            let _ = child.wait();
            return None;
        }
        std::thread::sleep(Duration::from_millis(30));
    };

    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    if let Some(mut s) = child.stdout.take() {
        let _ = s.read_to_end(&mut stdout);
    }
    if let Some(mut s) = child.stderr.take() {
        let _ = s.read_to_end(&mut stderr);
    }

    Some(Output {
        status,
        stdout,
        stderr,
    })
}

/// Obtiene información de FFmpeg. Devuelve `None` si no existe o no funciona.
pub fn get_info(ffmpeg: &str) -> Option<FfmpegInfo> {
    let output = run_quiet(&[ffmpeg, "-version"], Duration::from_secs(20))?;
    if !output.status.success() {
        return None;
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let first_line = stdout.lines().next().unwrap_or("").to_string();

    let version = parse_version(&first_line);

    let demuxers = run_quiet(&[ffmpeg, "-hide_banner", "-demuxers"], Duration::from_secs(20));
    let has_concat = demuxers
        .map(|o| {
            let text = String::from_utf8_lossy(&o.stdout);
            text.lines().any(|line| {
                let l = line.trim();
                // Busca una línea que contenga "concat" como demuxer.
                l.split_whitespace().any(|tok| tok == "concat")
            })
        })
        .unwrap_or(false);

    Some(FfmpegInfo {
        version,
        line: first_line,
        has_concat,
    })
}

/// Parsea un texto "7.1.1" o "ffmpeg version 7.1.1 ..." a una tupla (7, 1, 1).
pub fn parse_version(text: &str) -> Option<(u32, u32, u32)> {
    let mut nums = Vec::new();
    let mut current = String::new();
    let mut in_number = false;
    let mut found = false;

    for ch in text.chars() {
        if ch.is_ascii_digit() {
            current.push(ch);
            in_number = true;
        } else if in_number {
            found = true;
            nums.push(current.clone());
            current.clear();
            in_number = false;
            if nums.len() >= 3 {
                break;
            }
        }
    }
    if in_number {
        nums.push(current);
    }

    if nums.len() >= 3 && found {
        let a: u32 = nums[0].parse().ok()?;
        let b: u32 = nums[1].parse().ok()?;
        let c: u32 = nums[2].parse().ok()?;
        Some((a, b, c))
    } else {
        None
    }
}

/// Consulta la última versión estable publicada en gyan.dev.
pub fn fetch_latest_version() -> Option<(u32, u32, u32)> {
    let client = Client::builder()
        .user_agent("GoProJoiner/1.0")
        .timeout(Duration::from_secs(15))
        .build()
        .ok()?;
    let resp = client.get(FFMPEG_VERSION_URL).send().ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let text = resp.text().ok()?;
    parse_version(&text)
}

/// Descarga e instala FFmpeg en la carpeta del usuario. Devuelve la ruta a ffmpeg.exe.
pub fn install_ffmpeg(progress_cb: &dyn Fn(String)) -> Result<PathBuf, String> {
    if !cfg!(windows) {
        return Err(
            "La instalación automática solo está disponible en Windows.\n\
             Instalá FFmpeg con el gestor de paquetes de tu sistema."
                .to_string(),
        );
    }

    let dir = local_ffmpeg_dir();
    std::fs::create_dir_all(&dir).map_err(|e| format!("No pude crear la carpeta de FFmpeg: {e}"))?;

    let tmp_zip = dir.join("ffmpeg_download.zip");
    let extract_dir = dir.join("_extract");

    let client = Client::builder()
        .user_agent("GoProJoiner/1.0")
        .timeout(Duration::from_secs(30))
        .build()
        .map_err(|e| e.to_string())?;

    let result = (|| -> Result<(), String> {
        // 1) Hash esperado (opcional).
        let expected_hash = client
            .get(FFMPEG_SHA_URL)
            .send()
            .ok()
            .filter(|r| r.status().is_success())
            .and_then(|r| r.text().ok())
            .and_then(|t| t.split_whitespace().next().map(|s| s.to_lowercase()));

        // 2) Descarga con progreso.
        progress_cb("Descargando FFmpeg... 0 %".to_string());
        let mut response = client
            .get(FFMPEG_ZIP_URL)
            .send()
            .map_err(|e| format!("No pude descargar FFmpeg: {e}"))?;
        let total: u64 = response
            .headers()
            .get(reqwest::header::CONTENT_LENGTH)
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.parse().ok())
            .unwrap_or(0);

        let mut file = std::fs::File::create(&tmp_zip)
            .map_err(|e| format!("No pude crear el archivo temporal: {e}"))?;
        let mut hasher = Sha256::new();
        let mut downloaded: u64 = 0;
        let mut last_percent: i64 = -1;

        let mut buffer = [0u8; 256 * 1024];
        loop {
            let n = response
                .read(&mut buffer)
                .map_err(|e| format!("Error de descarga: {e}"))?;
            if n == 0 {
                break;
            }
            file.write_all(&buffer[..n])
                .map_err(|e| format!("Error al escribir: {e}"))?;
            hasher.update(&buffer[..n]);
            downloaded += n as u64;
            if total > 0 {
                let percent = (downloaded * 100 / total) as i64;
                if percent != last_percent {
                    last_percent = percent;
                    progress_cb(format!(
                        "Descargando FFmpeg... {percent} % ({:.0} de {:.0} MB)",
                        downloaded as f64 / 1048576.0,
                        total as f64 / 1048576.0
                    ));
                }
            }
        }
        file.flush().ok();

        // Verificación de hash.
        if let Some(expected) = expected_hash {
            let actual = hex_lower(&hasher.finalize());
            if actual != expected {
                return Err("La descarga está dañada (SHA-256 no coincide). Probá de nuevo.".to_string());
            }
        }

        // 3) Descompresión.
        progress_cb("Descomprimiendo FFmpeg...".to_string());
        if extract_dir.exists() {
            std::fs::remove_dir_all(&extract_dir).ok();
        }
        let zip_file = std::fs::File::open(&tmp_zip)
            .map_err(|e| format!("No pude abrir el zip: {e}"))?;
        let mut archive = zip::ZipArchive::new(zip_file)
            .map_err(|e| format!("No pude leer el zip: {e}"))?;
        archive
            .extract(&extract_dir)
            .map_err(|e| format!("No pude descomprimir: {e}"))?;

        // Buscar ffmpeg.exe dentro del contenido extraído.
        let mut found = None;
        for entry in walk_dir(&extract_dir) {
            if entry.file_name().map(|n| n == "ffmpeg.exe").unwrap_or(false) {
                found = Some(entry);
                break;
            }
        }
        let found = found.ok_or_else(|| "No encontré ffmpeg.exe en el archivo descargado.".to_string())?;

        // 4) Reemplazar instalación anterior.
        let bin_dst = dir.join("bin");
        if bin_dst.exists() {
            std::fs::remove_dir_all(&bin_dst)
                .map_err(|_| "No pude reemplazar la instalación anterior de FFmpeg.".to_string())?;
        }
        let parent = found.parent().unwrap_or(Path::new("."));
        std::fs::rename(parent, &bin_dst)
            .map_err(|err| format!("No pude mover la instalación a {}: {err}", bin_dst.display()))?;

        Ok(())
    })();

    let _ = std::fs::remove_dir_all(&extract_dir);
    let _ = std::fs::remove_file(&tmp_zip);

    result?;

    let exe = local_ffmpeg_exe();
    if !exe.is_file() {
        return Err("La instalación terminó pero no encuentro ffmpeg.exe.".to_string());
    }
    Ok(exe)
}

/// Genera el texto de un archivo de lista concat de FFmpeg.
pub fn ffmpeg_concat_quote(path: &Path, relative: bool) -> String {
    let value = if relative {
        path.file_name().unwrap_or_default().to_string_lossy().to_string()
    } else {
        path.to_string_lossy().replace('\\', "/")
    };
    // Escapa comillas simples: ' -> '\''
    let escaped = value.replace('\'', r"'\''");
    format!("file '{escaped}'\n")
}

/// Escribe la lista concat. Intenta rutas relativas en la carpeta de los videos
/// (compatible con FFmpeg viejo); si no puede, usa rutas absolutas en temp.
/// Devuelve (ruta_lista, es_relativa).
pub fn write_concat_list(files: &[PathBuf], folder: &Path) -> (PathBuf, bool) {
    // Intentar en la carpeta de los videos con rutas relativas.
    let mut content_rel = String::new();
    for f in files {
        content_rel.push_str(&ffmpeg_concat_quote(f, true));
    }
    let tmp_rel = folder.join(format!("_concat_{}.txt", std::process::id()));
    match std::fs::write(&tmp_rel, content_rel) {
        Ok(_) => return (tmp_rel, true),
        Err(_) => {
            let _ = std::fs::remove_file(&tmp_rel);
        }
    }

    // Fallback: temp con rutas absolutas.
    let mut content_abs = String::new();
    for f in files {
        content_abs.push_str(&ffmpeg_concat_quote(f, false));
    }
    let tmp_abs = std::env::temp_dir().join(format!("_concat_{}.txt", std::process::id()));
    let _ = std::fs::write(&tmp_abs, content_abs);
    (tmp_abs, false)
}

/// Lee el primer capítulo y devuelve los índices (video, audio, gpmd) a copiar.
/// gpmd es el stream de telemetría GoPro. Cualquiera puede ser `None`.
pub fn detect_streams(ffmpeg: &str, first_file: &Path) -> (Option<usize>, Option<usize>, Option<usize>) {
    let output = run_quiet(
        &[ffmpeg, "-hide_banner", "-i", &first_file.to_string_lossy()],
        Duration::from_secs(30),
    );
    let Some(output) = output else {
        return (None, None, None);
    };

    let stderr = String::from_utf8_lossy(&output.stderr).to_string();
    let mut video = None;
    let mut audio = None;
    let mut gpmd = None;

    for line in stderr.lines() {
        // Stream #0:1(und): Video: ... / Stream #0:2: Audio: ... / Data: ...
        let Some(idx) = line.find("Stream #0:") else {
            continue;
        };
        let rest = &line[idx + "Stream #0:".len()..];
        let index_str: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
        let Ok(index) = index_str.parse::<usize>() else {
            continue;
        };

        let lower = line.to_lowercase();
        if lower.contains(": video:") && video.is_none() {
            video = Some(index);
        } else if lower.contains(": audio:") && audio.is_none() {
            audio = Some(index);
        } else if lower.contains(": data:") && lower.contains("gpmd") && gpmd.is_none() {
            gpmd = Some(index);
        }
    }

    (video, audio, gpmd)
}

/// Concatena los archivos usando `-c copy` (sin recompresión).
/// Devuelve las advertencias generadas.
pub fn join(
    ffmpeg: &str,
    files: &[PathBuf],
    output: &Path,
    keep_meta: bool,
    progress_cb: &dyn Fn(f32, String),
) -> Result<Vec<String>, String> {
    let mut warnings = Vec::new();
    let temp_output = output.with_file_name(format!("_{}_uniendo.mp4", output_stem(output)));

    // Paso 0: preparar udtacopy si se pide.
    let udtacopy = if keep_meta {
        let found = crate::udtacopy::find();
        if found.is_none() {
            progress_cb(0.0, "Descargando udtacopy de GoPro Labs...".to_string());
            match crate::udtacopy::download() {
                Ok(path) => Some(path),
                Err(e) => {
                    warnings.push(format!("{e}\nSe unió el video sin restaurar los metadatos GoPro."));
                    None
                }
            }
        } else {
            found
        }
    } else {
        None
    };

    // Paso 1: detectar streams.
    let (video_i, audio_i, gpmd_i) = detect_streams(ffmpeg, &files[0]);

    let mut attempts: Vec<(&str, Vec<String>)> = Vec::new();
    if keep_meta {
        if let Some(v) = video_i {
            let mut maps = vec!["-map".to_string(), format!("0:{v}")];
            if let Some(a) = audio_i {
                maps.push("-map".to_string());
                maps.push(format!("0:{a}"));
            }
            if let Some(g) = gpmd_i {
                maps.push("-map".to_string());
                maps.push(format!("0:{g}"));
            }
            attempts.push(("con telemetría", maps));
        }
    }
    attempts.push((
        "solo video y audio",
        vec![
            "-map".to_string(),
            "0:v".to_string(),
            "-map".to_string(),
            "0:a?".to_string(),
        ],
    ));

    // Paso 2: unir.
    let list_path = {
        let folder = files[0].parent().unwrap_or(Path::new("."));
        write_concat_list(files, folder)
    };
    let (list_path, is_relative) = list_path;

    let total_bytes: u64 = files.iter().map(|p| p.metadata().map(|m| m.len()).unwrap_or(0)).sum::<u64>().max(1);

    let mut joined = false;
    let mut last_error = String::new();
    let mut used_meta = false;

    for (label, map_args) in &attempts {
        let cmd = build_join_command(
            ffmpeg,
            &list_path,
            map_args,
            &temp_output,
            !is_relative,
        );
        match run_join_with_progress(&cmd, &temp_output, total_bytes, progress_cb) {
            Ok(()) => {
                joined = true;
                used_meta = *label == "con telemetría";
                break;
            }
            Err(e) => {
                last_error = e;
                // Si falló con -safe 0 y había rutas absolutas, reintentar con -safe 0.
                if !is_relative && last_error.contains("safe") {
                    let cmd = build_join_command(ffmpeg, &list_path, map_args, &temp_output, true);
                    if let Ok(()) = run_join_with_progress(&cmd, &temp_output, total_bytes, progress_cb) {
                        joined = true;
                        used_meta = *label == "con telemetría";
                        break;
                    }
                }
            }
        }
    }

    if !joined {
        let _ = std::fs::remove_file(&list_path);
        return Err(last_error);
    }

    if !used_meta && keep_meta {
        warnings.push(
            "No se pudo copiar la telemetría GoPro (GPS, giroscopio): \
             el video unido contiene solo video y audio."
                .to_string(),
        );
    }

    // Paso 3: restaurar metadatos con udtacopy.
    if let Some(udtacopy_path) = udtacopy {
        progress_cb(99.0, "Copiando metadatos GoPro con udtacopy...".to_string());
        match crate::udtacopy::restore(&udtacopy_path, &files[0], &temp_output) {
            Ok(()) => {}
            Err(e) => {
                warnings.push(format!("udtacopy no pudo restaurar los metadatos GoPro: {e}"));
            }
        }
    }

    // Paso 4: mover al destino final.
    std::fs::rename(&temp_output, output)
        .map_err(|e| format!("No pude mover el video al destino: {e}"))?;

    let _ = std::fs::remove_file(&list_path);
    Ok(warnings)
}

fn output_stem(output: &Path) -> String {
    output
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "video".to_string())
}

fn build_join_command(
    ffmpeg: &str,
    list_path: &Path,
    map_args: &[String],
    temp_output: &Path,
    use_safe_flag: bool,
) -> Vec<String> {
    let mut cmd = vec![
        ffmpeg.to_string(),
        "-hide_banner".to_string(),
        "-nostats".to_string(),
        "-y".to_string(),
        "-f".to_string(),
        "concat".to_string(),
    ];
    if use_safe_flag {
        cmd.push("-safe".to_string());
        cmd.push("0".to_string());
    }
    cmd.push("-i".to_string());
    cmd.push(list_path.to_string_lossy().to_string());
    cmd.extend(map_args.iter().cloned());
    cmd.push("-c".to_string());
    cmd.push("copy".to_string());
    cmd.push(temp_output.to_string_lossy().to_string());
    cmd
}

fn run_join_with_progress(
    cmd: &[String],
    temp_output: &Path,
    total_bytes: u64,
    progress_cb: &dyn Fn(f32, String),
) -> Result<(), String> {
    let mut command = Command::new(&cmd[0]);
    command.args(&cmd[1..]);
    command.stdout(Stdio::null());
    command.stderr(Stdio::piped());

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        command.creation_flags(CREATE_NO_WINDOW);
    }

    let mut child = command
        .spawn()
        .map_err(|e| format!("No pude iniciar FFmpeg: {e}"))?;

    let start = Instant::now();
    loop {
        if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
            // Leer stderr restante.
            let mut stderr = String::new();
            if let Some(mut s) = child.stderr.take() {
                let _ = s.read_to_string(&mut stderr);
            }
            if status.success() {
                return Ok(());
            }
            return Err(stderr);
        }

        std::thread::sleep(Duration::from_millis(500));
        let done = std::fs::metadata(temp_output).map(|m| m.len()).unwrap_or(0);
        let percent = ((done as f64 * 100.0 / total_bytes as f64) as f32).min(99.0);
        let elapsed = start.elapsed().as_secs_f64();

        let mut text = if percent >= 98.0 {
            "Finalizando...".to_string()
        } else {
            let mut t = format!(
                "Uniendo segmentos... {:.0} % ({:.2} de {:.2} GB)",
                percent,
                done as f64 / 1073741824.0,
                total_bytes as f64 / 1073741824.0
            );
            if percent >= 2.0 && elapsed > 3.0 {
                let remaining = elapsed * (100.0 - percent as f64) / percent as f64;
                t.push_str(&format!(" — faltan unos {}", format_duration(remaining)));
            }
            t
        };
        if text.is_empty() {
            text = "Uniendo...".to_string();
        }
        progress_cb(percent, text);
    }
}

/// Formatea una duración en segundos como "1 h 02 min", "5 min 03 s", "42 s".
pub fn format_duration(seconds: f64) -> String {
    let total = seconds.max(0.0) as u64;
    let h = total / 3600;
    let m = (total % 3600) / 60;
    let s = total % 60;
    if h > 0 {
        format!("{h} h {m:02} min")
    } else if m > 0 {
        format!("{m} min {s:02} s")
    } else {
        format!("{s} s")
    }
}

/// Resultado de verificar la versión de FFmpeg:
/// - `Ok(Some(razon))` → hay que ofrecer instalar/actualizar (con el motivo).
/// - `Ok(None)` → está bien (el texto `texto_ok` va separado).
pub fn check_ffmpeg(ffmpeg: &str, manual: bool) -> Result<(Option<String>, String), String> {
    let _ = manual;
    let exists = !ffmpeg.is_empty();
    let info = exists.then(|| get_info(ffmpeg)).flatten();
    let latest = fetch_latest_version();

    match info {
        None => {
            let mut reason = "No encontré un FFmpeg que funcione en tu equipo.".to_string();
            if latest.is_none() {
                reason.push_str(
                    "\n\n(No pude consultar la última versión; revisá tu conexión a internet.)",
                );
            }
            Ok((
                Some(reason + "\n\n¿Querés descargar e instalar la última versión ahora?"),
                "FFmpeg necesita instalarse o actualizarse.".to_string(),
            ))
        }
        Some(info) => {
            if !info.has_concat {
                let prompt = format!(
                    "Tu FFmpeg no incluye el módulo necesario para unir videos (concat).\n\
                     Versión detectada: {}\n\n¿Querés descargar e instalar la última versión ahora?",
                    info.version_text()
                );
                return Ok((
                    Some(prompt),
                    "FFmpeg necesita instalarse o actualizarse.".to_string(),
                ));
            }
            if let (Some(latest_v), Some(cur_v)) = (latest, info.version) {
                if cur_v < latest_v {
                    let prompt = format!(
                        "Tenés FFmpeg {} y la última versión es {}.\n\n\
                         ¿Querés descargar e instalar la última versión ahora?\n\
                         (Se instala en tu carpeta de usuario y no toca tu FFmpeg actual.)",
                        format_version(cur_v),
                        format_version(latest_v)
                    );
                    return Ok((
                        Some(prompt),
                        "FFmpeg necesita instalarse o actualizarse.".to_string(),
                    ));
                }
            }
            // OK
            let text = match (info.version, latest) {
                (None, _) => {
                    "Tu FFmpeg funciona y soporta la unión de videos, \
                     pero es una compilación de desarrollo y no puedo comparar su versión."
                        .to_string()
                }
                (Some(v), None) => {
                    format!(
                        "FFmpeg {} funciona correctamente, pero no pude consultar cuál es la última versión (¿sin internet?).",
                        format_version(v)
                    )
                }
                (Some(v), Some(_)) => format!(
                    "FFmpeg {} está actualizado.",
                    format_version(v)
                ),
            };
            Ok((None, text))
        }
    }
}

/// Formatea una versión (a,b,c) como "a.b.c".
fn format_version(v: (u32, u32, u32)) -> String {
    format!("{}.{}.{}", v.0, v.1, v.2)
}

/// Convierte un hash a minúsculas hex.
fn hex_lower(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Recorre un directorio recursivamente (sin dependencias externas).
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_versions() {
        assert_eq!(parse_version("7.1.1"), Some((7, 1, 1)));
        assert_eq!(parse_version("ffmpeg version 6.1.1-full_build"), Some((6, 1, 1)));
        assert_eq!(parse_version("abc"), None);
        assert_eq!(parse_version(""), None);
    }

    #[test]
    fn formats_durations() {
        assert_eq!(format_duration(42.0), "42 s");
        assert_eq!(format_duration(65.0), "1 min 05 s");
        assert_eq!(format_duration(3725.0), "1 h 02 min");
    }
}
