//! `cargo run -p deck-core --example probe`: list the deck's HID collections and their caps.
//!
//! `cargo run -p deck-core --example probe` : liste les collections HID du deck et leurs capacités.
fn main() -> anyhow::Result<()> {
    let mut api = deck_core::device::new_api()?;
    let cols = deck_core::device::enumerate(&mut api)?;
    if cols.is_empty() {
        println!("Deck 1189:8840 introuvable.");
    }
    for c in cols {
        println!(
            "MI_{:02} page 0x{:04X} usage 0x{:04X} {:<28} '{}' / '{}'",
            c.interface, c.usage_page, c.usage, c.describe_usage(), c.manufacturer, c.product
        );
        println!("   {}", c.path);
        match c.caps {
            Ok(k) => println!(
                "   in {} / out {} / feature {} octets, report IDs sortie {:?}",
                k.input_len, k.output_len, k.feature_len, k.output_report_ids
            ),
            Err(e) => println!("   caps: {e}"),
        }
    }
    Ok(())
}
