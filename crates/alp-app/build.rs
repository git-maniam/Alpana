//! Embeds the app icon and version information in `Alpana.exe` on Windows.

fn main() {
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("resources/Alpana.ico");
        res.set("ProductName", "Alpana");
        res.set("FileDescription", "Alpana");
        if let Err(e) = res.compile() {
            println!("cargo:warning=could not embed the Windows resources: {e}");
        }
    }
}
