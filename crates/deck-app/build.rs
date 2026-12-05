//! Embeds the icon and the version information into Deck.exe on Windows.
//!
//! Intègre l'icône et les informations de version dans Deck.exe sous Windows.

fn main() {
    println!("cargo:rerun-if-changed=assets/deck.ico");
    #[cfg(windows)]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/deck.ico");
        res.set("FileDescription", "Deck");
        res.set("ProductName", "Deck");
        res.set("OriginalFilename", "Deck.exe");
        if let Err(e) = res.compile() {
            println!("cargo:warning=icône non intégrée : {e}");
        }
    }
}
