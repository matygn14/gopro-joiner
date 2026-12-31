//! Punto de entrada: lanza la ventana de la aplicación con eframe.

mod app;
mod ffmpeg;
mod gopro;
mod udtacopy;
mod worker;

fn main() -> eframe::Result {
    let mut options = eframe::NativeOptions::default();
    options.viewport = egui::ViewportBuilder::default()
        .with_title("Unir videos GoPro")
        .with_inner_size(egui::vec2(560.0, 640.0));

    eframe::run_native(
        "Unir videos GoPro",
        options,
        Box::new(|cc| {
            cc.egui_ctx.set_theme(egui::Theme::Dark);
            Ok(Box::new(app::GoProJoinerApp::new()))
        }),
    )
}
