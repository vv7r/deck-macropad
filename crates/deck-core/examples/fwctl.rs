//! Test utility for the custom deck firmware (MI_00 channel, `03 FA ...` commands).
//!
//! cargo run -p deck-core --example fwctl -- info
//! cargo run -p deck-core --example fwctl -- effect <n> [speed] [brightness] [r g b]
//! cargo run -p deck-core --example fwctl -- live <r> <g> <b>        (all keys, 3 s)
//! cargo run -p deck-core --example fwctl -- save
//! cargo run -p deck-core --example fwctl -- uboot                    (reboot into update mode)
//!
//! Outil de test du firmware du deck (canal MI_00, commandes `03 FA ...`).
//!
//! cargo run -p deck-core --example fwctl -- info
//! cargo run -p deck-core --example fwctl -- effect <n> [vitesse] [luminosité] [r g b]
//! cargo run -p deck-core --example fwctl -- live <r> <g> <b>        (toutes les touches, 3 s)
//! cargo run -p deck-core --example fwctl -- save
//! cargo run -p deck-core --example fwctl -- uboot                    (redémarre en mode mise à jour)
use anyhow::{anyhow, bail, Context, Result};
use deck_core::device::{DECK_PID, DECK_VID, PROGRAM_INTERFACE};
use hidapi::HidApi;

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let num = |i: usize, d: u8| -> u8 { args.get(i).and_then(|s| s.parse().ok()).unwrap_or(d) };
    let api = HidApi::new()?;
    let info = api
        .device_list()
        .find(|d| d.vendor_id() == DECK_VID && d.product_id() == DECK_PID && d.interface_number() == PROGRAM_INTERFACE)
        .ok_or_else(|| anyhow!("deck introuvable (MI_00)"))?;
    // macOS: SET_IDLE so the firmware can answer / macOS : SET_IDLE pour que le firmware puisse répondre
    deck_core::device::enable_program_replies(info);
    let dev = info.open_device(&api).context("ouverture MI_00")?;

    let send = |payload: &[u8]| -> Result<()> {
        let mut buf = [0u8; 65];
        buf[0] = 0x03;
        buf[1..1 + payload.len()].copy_from_slice(payload);
        dev.write(&buf).context("écriture")?;
        Ok(())
    };

    match args.first().map(String::as_str).unwrap_or("info") {
        "info" => {
            send(&[0xFA, 0x20])?;
            let mut r = [0u8; 65];
            let n = dev.read_timeout(&mut r, 1000)?;
            if n == 0 {
                bail!("pas de réponse (firmware d'origine ?)");
            }
            println!("réponse ({n} o) : {:02x?}", &r[..n.min(20)]);
            if &r[3..7] == b"DKFW" {
                println!(
                    "firmware du deck v{}.{} ; effet {} vitesse {} luminosité {} couleur {:?} couche {} LED {}",
                    r[7], r[8], r[9], r[10], r[11], &r[12..15], r[15], r[16]
                );
                if (r[7], r[8]) >= (1, 5) {
                    // Effect clock, 20 ms ticks / Horloge des effets, pas de 20 ms
                    println!("horloge des effets : {} pas", u32::from_le_bytes([r[17], r[18], r[19], r[20]]));
                }
            }
        }
        "effect" => {
            let (n, sp, br) = (num(1, 3), num(2, 128), num(3, 160));
            let (r, g, b) = (num(4, 255), num(5, 0), num(6, 0));
            send(&[0xFA, 0x10, n, sp, br, r, g, b])?;
            println!("effet {n} envoyé (non enregistré ; « save » pour le garder)");
        }
        "live" => {
            let (r, g, b) = (num(1, 0), num(2, 0), num(3, 255));
            let mut p = vec![0xFA, 0x01, 0, 16];
            for _ in 0..16 {
                p.extend_from_slice(&[r, g, b]);
            }
            send(&p[..52.min(p.len())])?;
            println!("image directe envoyée (l'effet reprend dans 3 s)");
        }
        "save" => {
            send(&[0xFA, 0x11])?;
            println!("éclairage enregistré");
        }
        "uboot" => {
            send(&[0xFA, 0xF0, 0x55, 0xAA])?;
            println!("demande de redémarrage en mode mise à jour envoyée");
        }
        other => bail!("commande inconnue : {other}"),
    }
    Ok(())
}
