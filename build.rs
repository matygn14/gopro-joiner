//! Script de build para embeber el icono en el ejecutable de Windows.

fn main() {
    // Solo en Windows, embeber el icono con winres
    #[cfg(target_os = "windows")]
    {
        let mut res = winres::WindowsResource::new();
        res.set_icon("icon.ico");
        if let Err(e) = res.compile() {
            eprintln!("winres falló: {}", e);
            std::process::exit(1);
        }
    }
}