//! Punto de entrada: lanza la ventana de la aplicación con eframe.

mod app;
mod ffmpeg;
mod gopro;
mod udtacopy;
mod worker;

fn load_icon() -> Option<egui::IconData> {
    // Carga icon.png desde el directorio del ejecutable o del proyecto (cargo run).
    let exe_dir = std::env::current_exe().ok()?;
    let candidates = [
        exe_dir.parent().unwrap_or(&exe_dir).join("icon.png"),
        std::path::PathBuf::from("icon.png"),
    ];
    for path in candidates {
        if let Ok(bytes) = std::fs::read(&path) {
            if let Ok(img) = image::load_from_memory(&bytes) {
                let img = img.to_rgba8();
                let (w, h) = img.dimensions();
                return Some(egui::IconData {
                    rgba: img.into_raw(),
                    width: w,
                    height: h,
                });
            }
        }
    }
    None
}

fn main() -> eframe::Result {
    let icon = load_icon();

    let mut options = eframe::NativeOptions::default();
    options.viewport = egui::ViewportBuilder::default()
        .with_title("Unir videos GoPro")
        .with_inner_size(egui::vec2(560.0, 640.0));
    if let Some(icon) = icon {
        options.viewport = options.viewport.with_icon(icon);
    }

    eframe::run_native(
        "Unir videos GoPro",
        options,
        Box::new(|cc| {
            cc.egui_ctx.set_theme(egui::Theme::Dark);
            Ok(Box::new(app::GoProJoinerApp::new()))
        }),
    )
}
