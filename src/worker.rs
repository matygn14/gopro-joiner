//! Hilos de trabajo en segundo plano que envían eventos de progreso a la UI.
//!
//! Se usa un canal `mpsc`. La UI consulta el canal cada fotograma con `try_recv`
//! y pide `request_repaint()` para actualizarse.

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};
use std::thread;

use crate::ffmpeg;

/// Tipos de eventos que emite un hilo de trabajo.
#[derive(Debug, Clone)]
pub enum WorkerEvent {
    /// Progreso de la unión de videos (porcentaje, texto de estado).
    JoinProgress(f32, String),
    /// Descarga e instalación de FFmpeg (texto de estado).
    FfStatus(String),
    /// FFmpeg ya instalado y seleccionado (ruta, versión).
    FfInstalled(String, String),
    /// Prompt: la UI debe mostrar un diálogo de "¿querés instalar/actualizar?".
    FfPrompt(String),
    /// Error de FFmpeg o de la unión.
    Error(String),
    /// Éxito de la unión (ruta final, advertencias).
    Success(String, Vec<String>),
}

/// Handle para lanzar un hilo de trabajo y recibir sus eventos.
/// Cada método `start_*` devuelve el receptor que la UI debe consultar.
pub struct Worker;

impl Worker {
    /// Arranca un hilo que ejecuta la unión de videos. Devuelve el receptor de eventos.
    pub fn start_join(
        ffmpeg: String,
        files: Vec<PathBuf>,
        output: PathBuf,
        keep_meta: bool,
    ) -> (Receiver<WorkerEvent>, std::thread::JoinHandle<()>) {
        let (tx, rx) = channel();
        let handle = thread::spawn(move || {
            let progress = |percent: f32, text: String| {
                let _ = tx.send(WorkerEvent::JoinProgress(percent, text));
            };
            match ffmpeg::join(&ffmpeg, &files, &output, keep_meta, &progress) {
                Ok(warnings) => {
                    let _ =
                        tx.send(WorkerEvent::Success(
                            output.to_string_lossy().to_string(),
                            warnings,
                        ));
                }
                Err(e) => {
                    let _ = tx.send(WorkerEvent::Error(e));
                }
            }
        });
        (rx, handle)
    }

    /// Arranca un hilo que verifica FFmpeg y ofrece instalar/actualizar si hace falta.
    pub fn start_ffmpeg_check(
        ffmpeg: String,
        manual: bool,
    ) -> (Receiver<WorkerEvent>, std::thread::JoinHandle<()>) {
        let (tx, rx) = channel();
        let handle = thread::spawn(move || {
            match ffmpeg::check_ffmpeg(&ffmpeg, manual) {
                Ok((prompt, ok_text)) => {
                    if let Some(prompt) = prompt {
                        let _ = tx.send(WorkerEvent::FfPrompt(prompt));
                    } else {
                        let _ = tx.send(WorkerEvent::Success(ok_text, Vec::new()));
                    }
                }
                Err(e) => {
                    let _ = tx.send(WorkerEvent::Error(e));
                }
            }
        });
        (rx, handle)
    }

    /// Arranca un hilo que instala FFmpeg. Devuelve el receptor de eventos.
    pub fn start_ffmpeg_install() -> (Receiver<WorkerEvent>, std::thread::JoinHandle<()>) {
        let (tx, rx) = channel();
        let handle = thread::spawn(move || {
            let progress = |text: String| {
                let _ = tx.send(WorkerEvent::FfStatus(text));
            };
            match ffmpeg::install_ffmpeg(&progress) {
                Ok(path) => {
                    let info = ffmpeg::get_info(&path.to_string_lossy());
                    let version_text = info
                        .as_ref()
                        .map(|i| i.version_text())
                        .unwrap_or_else(|| "desconocida".to_string());
                    let _ = tx.send(WorkerEvent::FfInstalled(
                        path.to_string_lossy().to_string(),
                        version_text,
                    ));
                }
                Err(e) => {
                    let _ = tx.send(WorkerEvent::Error(e));
                }
            }
        });
        (rx, handle)
    }
}

/// Devuelve los eventos pendientes sin bloquear.
pub fn poll_events(rx: &Receiver<WorkerEvent>) -> Vec<WorkerEvent> {
    let mut events = Vec::new();
    loop {
        match rx.try_recv() {
            Ok(e) => events.push(e),
            Err(_) => break,
        }
    }
    events
}
