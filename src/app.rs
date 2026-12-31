//! Interfaz de la aplicación (egui) y su estado.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Receiver;
use std::thread::JoinHandle;

use eframe::egui;

use crate::worker::{Worker, WorkerEvent};

const APP_TITLE: &str = "Unir videos GoPro con FFmpeg";

/// Diálogo de confirmación pendiente.
enum Confirm {
    /// Instalar o actualizar FFmpeg automáticamente.
    InstallFfmpeg,
    /// Sobrescribir el destino y reintentar la unión.
    Overwrite { output: PathBuf, files: Vec<PathBuf> },
}

pub struct GoProJoinerApp {
    // Campos de texto.
    folder_var: String,
    ffmpeg_var: String,
    output_var: String,
    status: String,

    // Estado de análisis.
    groups: BTreeMap<String, Vec<PathBuf>>,
    selected: Option<usize>,
    keep_meta: bool,
    progress: f32,

    // Hilos de trabajo.
    join_rx: Option<(Receiver<WorkerEvent>, JoinHandle<()>)>,
    ff_rx: Option<(Receiver<WorkerEvent>, JoinHandle<()>)>,
    join_running: bool,
    ff_busy: bool,

    // Diálogos pendientes (se muestran una sola vez, vía .take()).
    dialog: Option<(String, String)>,
    confirm: Option<(String, String, Confirm)>,
}

impl GoProJoinerApp {
    pub fn new() -> Self {
        let local_exe = crate::ffmpeg::local_ffmpeg_exe();
        let ffmpeg_var = if local_exe.is_file() {
            local_exe.to_string_lossy().to_string()
        } else {
            String::new()
        };

        let mut this = Self {
            folder_var: String::new(),
            ffmpeg_var,
            output_var: String::new(),
            status: "Elegí la carpeta donde están los videos.".to_string(),
            groups: BTreeMap::new(),
            selected: None,
            keep_meta: true,
            progress: 0.0,
            join_rx: None,
            ff_rx: None,
            join_running: false,
            ff_busy: false,
            dialog: None,
            confirm: None,
        };

        // FFmpeg incluido: si no hay uno instalado, se descarga solo al arrancar.
        if !crate::ffmpeg::local_ffmpeg_exe().is_file() {
            this.status = "No hay FFmpeg instalado todavía. Descargando la versión incluida...".to_string();
            this.start_ffmpeg_install();
        }

        this
    }

    fn selected_files(&self) -> Vec<PathBuf> {
        self.selected
            .and_then(|i| self.groups.keys().nth(i))
            .map(|k| self.groups[k].clone())
            .unwrap_or_default()
    }

    // ------------------------------------------------------------------
    // Acciones
    // ------------------------------------------------------------------

    fn choose_folder(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .set_title("Elegí la carpeta con los videos GoPro")
            .pick_folder()
        {
            self.folder_var = path.to_string_lossy().to_string();
            self.scan_folder();
        }
    }

    fn scan_folder(&mut self) {
        let folder = Path::new(&self.folder_var);
        if !folder.is_dir() {
            self.dialog = Some((
                "Carpeta inválida".to_string(),
                "La carpeta seleccionada no existe.".to_string(),
            ));
            return;
        }
        self.groups = crate::gopro::scan_gopro_folder(folder);

        if self.groups.is_empty() {
            self.selected = None;
            self.status = "No encontré nombres con el formato GOPR#### / GP01####.".to_string();
            self.dialog = Some((
                "No se detectaron capítulos".to_string(),
                "No encontré archivos con el patrón habitual de HERO5, por ejemplo \
                 GOPR0001.MP4, GP010001.MP4 y GP020001.MP4.\n\n\
                 Comprobá que seleccionaste la carpeta correcta y que los nombres \
                 no fueron modificados."
                    .to_string(),
            ));
            return;
        }

        self.selected = Some(0);
        self.update_default_output();
        let n = self.groups.len();
        self.status =
            format!("Detecté {n} grabación(es). Seleccioná una para ver sus segmentos.");
    }

    fn update_default_output(&mut self) {
        let key = match self.selected.and_then(|i| self.groups.keys().nth(i)).cloned() {
            Some(k) => k,
            None => return,
        };
        let files = &self.groups[&key];
        let total_mb: u64 = files
            .iter()
            .map(|p| p.metadata().map(|m| m.len()).unwrap_or(0))
            .sum::<u64>()
            / (1024 * 1024);
        let output = Path::new(&self.folder_var).join(format!("GoPro_{key}_unido.mp4"));
        self.output_var = output.to_string_lossy().to_string();
        self.status =
            format!("{} segmento(s), tamaño total aproximado: {total_mb} MB.", files.len());
    }

    fn choose_ffmpeg(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("FFmpeg", &["ffmpeg.exe", "ffmpeg"])
            .pick_file()
        {
            self.ffmpeg_var = path.to_string_lossy().to_string();
        }
    }

    fn choose_output(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .set_file_name("GoPro_unido.mp4")
            .add_filter("Video MP4", &["mp4"])
            .save_file()
        {
            self.output_var = path.to_string_lossy().to_string();
        }
    }

    fn check_ffmpeg_manual(&mut self) {
        if self.join_running || self.ff_busy {
            return;
        }
        self.ff_busy = true;
        self.progress = 0.0;
        self.status = "Verificando la versión de FFmpeg...".to_string();
        let ffmpeg_path = self.ffmpeg_var.trim().to_string();
        let (rx, handle) = Worker::start_ffmpeg_check(ffmpeg_path, true);
        self.ff_rx = Some((rx, handle));
    }

    fn start_ffmpeg_install(&mut self) {
        if self.join_running || self.ff_busy {
            return;
        }
        self.ff_busy = true;
        self.progress = 0.0;
        self.status = "Preparando la descarga de FFmpeg...".to_string();
        let (rx, handle) = Worker::start_ffmpeg_install();
        self.ff_rx = Some((rx, handle));
    }

    fn start_join(&mut self) {
        if self.join_running || self.ff_busy {
            return;
        }
        let files = self.selected_files();
        if files.is_empty() {
            self.dialog = Some((
                "No hay archivos".to_string(),
                "Analizá una carpeta y seleccioná una grabación.".to_string(),
            ));
            return;
        }

        let ffmpeg_path = self.ffmpeg_var.trim().to_string();
        if ffmpeg_path.is_empty() || !Path::new(&ffmpeg_path).is_file() {
            self.confirm = Some((
                "No encuentro FFmpeg".to_string(),
                "No encuentro FFmpeg en tu equipo.\n\n\
                 ¿Querés descargar e instalar la última versión ahora?"
                    .to_string(),
                Confirm::InstallFfmpeg,
            ));
            return;
        }

        if self.output_var.trim().is_empty() {
            self.dialog = Some((
                "Falta el destino".to_string(),
                "Elegí dónde guardar el MP4 final.".to_string(),
            ));
            return;
        }

        let mut output = PathBuf::from(self.output_var.trim());
        if output
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_lowercase())
            .as_deref()
            != Some("mp4")
        {
            output.set_extension("mp4");
            self.output_var = output.to_string_lossy().to_string();
        }

        if output.exists() {
            self.confirm = Some((
                "Sobrescribir archivo".to_string(),
                format!(
                    "El archivo ya existe:\n{}\n\n¿Querés reemplazarlo?",
                    output.to_string_lossy()
                ),
                Confirm::Overwrite { output, files },
            ));
            return;
        }

        self.do_start_join(ffmpeg_path, files, output);
    }

    fn do_start_join(&mut self, ffmpeg: String, files: Vec<PathBuf>, output: PathBuf) {
        self.join_running = true;
        self.progress = 0.0;
        self.status = "Uniendo segmentos... 0 %".to_string();
        let (rx, handle) = Worker::start_join(ffmpeg, files, output, self.keep_meta);
        self.join_rx = Some((rx, handle));
    }

    // ------------------------------------------------------------------
    // Eventos de los hilos de trabajo
    // ------------------------------------------------------------------

    fn process_events(&mut self, ctx: &egui::Context) {
        if let Some((rx, handle)) = self.join_rx.as_mut() {
            let finished = handle.is_finished();
            let events = crate::worker::poll_events(rx);
            if !events.is_empty() || finished {
                ctx.request_repaint();
            }
            for event in events {
                match event {
                    WorkerEvent::JoinProgress(percent, text) => {
                        self.progress = percent;
                        self.status = text;
                    }
                    WorkerEvent::Success(out, warnings) => {
                        self.join_running = false;
                        self.progress = 100.0;
                        self.status = "Unión finalizada correctamente.".to_string();
                        let mut msg = format!(
                            "Se creó el video unido:\n{out}\n\n\
                             La unión se hizo sin recodificar. Revisá especialmente los puntos \
                             de unión entre segmentos para comprobar si persisten los saltos."
                        );
                        if !warnings.is_empty() {
                            msg.push_str("\n\nAviso:\n");
                            msg.push_str(&warnings.join("\n\n"));
                        }
                        self.dialog = Some(("Proceso terminado".to_string(), msg));
                    }
                    WorkerEvent::Error(detail) => {
                        self.join_running = false;
                        self.status = "FFmpeg no pudo completar la unión.".to_string();
                        self.dialog = Some((
                            "Error al unir".to_string(),
                            format!(
                                "FFmpeg informó este error:\n\n{detail}\n\n\
                                 Si el error menciona diferencias en los streams, puede ser \
                                 necesario inspeccionar los archivos y usar el procedimiento \
                                 específico de GoPro Labs."
                            ),
                        ));
                    }
                    _ => {}
                }
            }
            if finished {
                self.join_running = false;
                self.join_rx = None;
            }
        }

        if let Some((rx, handle)) = self.ff_rx.as_mut() {
            let finished = handle.is_finished();
            let events = crate::worker::poll_events(rx);
            if !events.is_empty() || finished {
                ctx.request_repaint();
            }
            for event in events {
                match event {
                    WorkerEvent::FfStatus(text) => {
                        self.status = text;
                    }
                    WorkerEvent::FfPrompt(prompt) => {
                        self.ff_busy = false;
                        self.status = "FFmpeg necesita instalarse o actualizarse.".to_string();
                        self.confirm = Some((
                            "Actualizar FFmpeg".to_string(),
                            prompt,
                            Confirm::InstallFfmpeg,
                        ));
                    }
                    WorkerEvent::FfInstalled(path, version) => {
                        self.ff_busy = false;
                        self.ffmpeg_var = path.clone();
                        self.status = format!("FFmpeg {version} instalado y seleccionado.");
                        self.dialog = Some((
                            "FFmpeg instalado".to_string(),
                            format!(
                                "Se instaló FFmpeg {version} en:\n{path}\n\n\
                                 Ya quedó seleccionado en la herramienta. Tu otro FFmpeg \
                                 no fue modificado."
                            ),
                        ));
                    }
                    WorkerEvent::Error(detail) => {
                        self.ff_busy = false;
                        self.status = "No se pudo verificar o instalar FFmpeg.".to_string();
                        self.dialog = Some(("FFmpeg".to_string(), detail));
                    }
                    WorkerEvent::Success(text, _) => {
                        // Verificación de FFmpeg: todo en orden.
                        self.ff_busy = false;
                        self.status = text.clone();
                        self.dialog = Some(("FFmpeg".to_string(), text));
                    }
                    _ => {}
                }
            }
            if finished || !self.ff_busy {
                self.ff_rx = None;
            }
        }
    }

    /// Muestra los diálogos pendientes. Son diálogos nativos modales (rfd) y
    /// bloquean hasta que el usuario responde, igual que la versión en Python.
    fn show_pending_dialogs(&mut self) {
        if let Some((title, msg)) = self.dialog.take() {
            let _ = rfd::MessageDialog::new()
                .set_title(&title)
                .set_description(&msg)
                .set_buttons(rfd::MessageButtons::Ok)
                .show();
        }
        if let Some((title, question, kind)) = self.confirm.take() {
            let accepted = rfd::MessageDialog::new()
                .set_title(&title)
                .set_description(&question)
                .set_buttons(rfd::MessageButtons::YesNo)
                .show()
                == rfd::MessageDialogResult::Yes;
            if accepted {
                match kind {
                    Confirm::InstallFfmpeg => {
                        self.start_ffmpeg_install();
                    }
                    Confirm::Overwrite { output, files } => {
                        let ffmpeg = self.ffmpeg_var.trim().to_string();
                        self.do_start_join(ffmpeg, files, output);
                    }
                }
            } else {
                self.status = "Acción cancelada.".to_string();
            }
        }
    }

    // ------------------------------------------------------------------
    // UI
    // ------------------------------------------------------------------

    // Ancho exacto de un botón de texto (fórmula de egui, widgets/button.rs:254-262):
    // galley.size().x + 2 * button_padding.x. Se mide con `into_galley` sobre `&Ui`,
    // de modo que NO se avanza el cursor del layout y podemos reservar espacio.
    fn measure_button(ui: &egui::Ui, label: &str) -> f32 {
        let galley = egui::WidgetText::from(label.to_string())
            .into_galley(ui, None, f32::INFINITY, egui::TextStyle::Button);
        galley.size().x + 2.0 * ui.spacing().button_padding.x
    }

    fn draw(&mut self, ctx: &egui::Context) {
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.heading(APP_TITLE);
            ui.add_space(4.0);

            // --- Carpeta de videos ---
            ui.label("Carpeta con los videos GoPro");
            ui.horizontal(|ui| {
                // El campo de texto rellena todo el ancho libre y los botones
                // quedan pegados a la derecha. Primero se mide el ancho total
                // de los botones (sin avanzar el cursor) y ese espacio se
                // reserva restando del ancho disponible para el campo.
                let item_spacing = ui.spacing().item_spacing.x;
                let reanalizar = "Reanalizar";
                let elegir = "Elegir carpeta...";
                let buttons_total =
                    Self::measure_button(ui, reanalizar) + 2.0 * item_spacing + Self::measure_button(ui, elegir);
                let field_w = (ui.available_width() - buttons_total).max(120.0);
                ui.add_sized(
                    egui::vec2(field_w, 0.0),
                    egui::TextEdit::singleline(&mut self.folder_var)
                        .hint_text("C:\\videos\\gopro")
                        .desired_width(field_w),
                );
                if !self.folder_var.trim().is_empty() && ui.button(reanalizar).clicked() {
                    self.scan_folder();
                }
                if ui.button(elegir).clicked() {
                    self.choose_folder();
                }
            });

            // --- Grabaciones detectadas ---
            ui.add_space(8.0);
            ui.label("Grabaciones detectadas");
            if self.groups.is_empty() {
                ui.colored_label(egui::Color32::GRAY, "(sin grabaciones todavía)");
            } else {
                egui::ScrollArea::vertical()
                    .max_height(140.0)
                    .show(ui, |ui| {
                        let entries: Vec<(String, usize)> = self
                            .groups
                            .iter()
                            .map(|(key, files)| (key.clone(), files.len()))
                            .collect();
                        for (i, (key, count)) in entries.iter().enumerate() {
                            let label = format!("Grabación {key} — {count} archivo(s)");
                            if ui
                                .selectable_label(self.selected == Some(i), label)
                                .clicked()
                            {
                                self.selected = Some(i);
                                self.update_default_output();
                            }
                        }
                    });
            }

            // --- Archivos que se van a unir ---
            ui.add_space(8.0);
            ui.label("Archivos que se van a unir, en este orden");
            let files = self.selected_files();
            if files.is_empty() {
                ui.colored_label(egui::Color32::GRAY, "(seleccioná una grabación)");
            } else {
                egui::ScrollArea::vertical()
                    .max_height(140.0)
                    .show(ui, |ui| {
                        for (i, f) in files.iter().enumerate() {
                            ui.label(format!(
                                "{:02}. {}",
                                i + 1,
                                f.file_name()
                                    .unwrap_or_default()
                                    .to_string_lossy()
                            ));
                        }
                    });
            }

            // --- FFmpeg ---
            ui.add_space(8.0);
            ui.label("FFmpeg (ffmpeg.exe)");
            ui.horizontal(|ui| {
                let busy = self.join_running || self.ff_busy;
                let verificar = "Verificar / actualizar";
                let buscar = "Buscar...";
                let item_spacing = ui.spacing().item_spacing.x;
                let buttons_total =
                    Self::measure_button(ui, verificar) + 2.0 * item_spacing + Self::measure_button(ui, buscar);
                let field_w = (ui.available_width() - buttons_total).max(120.0);
                ui.add_sized(
                    egui::vec2(field_w, 0.0),
                    egui::TextEdit::singleline(&mut self.ffmpeg_var)
                        .hint_text("ruta a ffmpeg")
                        .desired_width(field_w),
                );
                if busy {
                    ui.add_enabled(false, egui::Button::new(verificar));
                } else if ui.button(verificar).clicked() {
                    self.check_ffmpeg_manual();
                }
                if ui.button(buscar).clicked() {
                    self.choose_ffmpeg();
                }
            });

            // --- Salida ---
            ui.add_space(8.0);
            ui.label("Archivo MP4 de salida");
            ui.horizontal(|ui| {
                let guardar = "Guardar como...";
                let buttons_total = Self::measure_button(ui, guardar);
                let field_w = (ui.available_width() - buttons_total).max(120.0);
                ui.add_sized(
                    egui::vec2(field_w, 0.0),
                    egui::TextEdit::singleline(&mut self.output_var)
                        .hint_text("C:\\videos\\gopro\\GoPro_0001_unido.mp4")
                        .desired_width(field_w),
                );
                if ui.button(guardar).clicked() {
                    self.choose_output();
                }
            });

            // --- Metadatos ---
            ui.add_space(4.0);
            ui.checkbox(
                &mut self.keep_meta,
                "Conservar telemetría y metadatos GoPro (método oficial de GoPro Labs con udtacopy)",
            );

            // --- Unir ---
            ui.add_space(12.0);
            let busy = self.join_running || self.ff_busy;
            let button = egui::Button::new("UNIR VIDEOS SIN PERDER CALIDAD")
                .rounding(egui::Rounding::same(3.0))
                .min_size(egui::vec2(300.0, 40.0));
            if busy {
                ui.add_enabled(false, button);
            } else if ui.add(button).clicked() {
                self.start_join();
            }

            // --- Progreso + estado ---
            ui.add_space(8.0);
            if self.join_running {
                ui.add(egui::ProgressBar::new(self.progress / 100.0));
            } else if self.ff_busy {
                // Barra indeterminada (descarga/verificación).
                let t = ctx.input(|i| i.time);
                let frac = ((t * 0.8) % 1.0) as f32;
                ui.add(egui::ProgressBar::new(0.15 + 0.7 * frac));
                ctx.request_repaint_after(std::time::Duration::from_millis(80));
            }
            ui.label(&self.status);

            ui.add_space(4.0);
            ui.add(
                egui::Label::new(
                    egui::RichText::new(
                        "La unión usa -c copy: no vuelve a comprimir el video ni reduce su \
                         calidad. Los archivos originales no se modifican. El resultado puede \
                         ocupar aproximadamente la suma del tamaño de los segmentos.",
                    )
                    .weak(),
                )
                .wrap(),
            );
        });
    }
}

impl eframe::App for GoProJoinerApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.process_events(ctx);
        self.show_pending_dialogs();
        self.draw(ctx);
    }
}
