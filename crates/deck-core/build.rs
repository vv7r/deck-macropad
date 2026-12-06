//! On macOS, builds the small IOKit helper that sends SET_IDLE to the deck (src/macos_usb.c).
//!
//! Sous macOS, compile le petit utilitaire IOKit qui envoie SET_IDLE au deck (src/macos_usb.c).

fn main() {
    println!("cargo:rerun-if-changed=src/macos_usb.c");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        cc::Build::new().file("src/macos_usb.c").compile("deck_macos_usb");
        println!("cargo:rustc-link-lib=framework=IOKit");
        println!("cargo:rustc-link-lib=framework=CoreFoundation");
    }
}
