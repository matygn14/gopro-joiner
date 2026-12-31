use winres::WindowsResource;

fn main() {
    #[cfg(target_os = "windows")]
    {
        let mut res = WindowsResource::new();
        res.set_icon("icon.ico");
        // También podemos setear la compañía y el producto si queremos
        // res.set_company("Matthew Gross");
        // res.set_product("GoPro Joiner");
        res.compile().expect("Failed to compile Windows resource");
    }
}