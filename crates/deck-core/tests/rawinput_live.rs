//! Live check: injected key presses reach the Raw Input listener.
//! `cargo test -p deck-core --test rawinput_live -- --ignored --nocapture`
//!
//! Vérification en direct : les appuis de touches injectés parviennent à l'écouteur Raw Input.
//! `cargo test -p deck-core --test rawinput_live -- --ignored --nocapture`
#![cfg(windows)]
use std::time::Duration;

use deck_core::rawinput::{InputMessage, RawInputListener, RawPayload};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP,
};

fn key(vk: u16, up: bool) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT { wVk: vk, wScan: 0, dwFlags: if up { KEYEVENTF_KEYUP } else { 0 }, time: 0, dwExtraInfo: 0 },
        },
    }
}

#[test]
#[ignore]
fn injected_keys_arrive() {
    let (_l, rx) = RawInputListener::start(|| {}).unwrap();
    std::thread::sleep(Duration::from_millis(200));
    let inputs = [key(0x83, false), key(0x83, true)]; // F20 key (down + up) / Touche F20 (appui + relâchement)
    unsafe { SendInput(2, inputs.as_ptr(), std::mem::size_of::<INPUT>() as i32) };
    let mut seen = 0;
    while let Ok(m) = rx.recv_timeout(Duration::from_millis(800)) {
        if let InputMessage::Event(e) = m {
            if let RawPayload::Keyboard { vkey, down, .. } = e.payload {
                println!("vk=0x{vkey:02X} down={down} deck={} path='{}'", e.is_deck, e.device_path);
                if vkey == 0x83 {
                    seen += 1;
                }
            }
        }
    }
    assert_eq!(seen, 2, "F20 down+up not received");
}
