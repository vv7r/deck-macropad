//! Automatic start with the user session:
//! - **Windows**: `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`
//! - **Linux**: `~/.config/autostart/deck.desktop`
//! - **macOS**: `~/Library/LaunchAgents/com.deck.controller.plist`
//!
//! Démarrage automatique à l'ouverture de la session utilisateur :
//! - **Windows** : `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`
//! - **Linux** : `~/.config/autostart/deck.desktop`
//! - **macOS** : `~/Library/LaunchAgents/com.deck.controller.plist`

#[cfg(windows)]
mod imp {
    use windows::core::{w, PCWSTR};
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Registry::{
        RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY,
        HKEY_CURRENT_USER, KEY_READ, KEY_WRITE, REG_SZ,
    };

    const RUN: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
    const NAME: PCWSTR = w!("DeckController");

    fn open(access: windows::Win32::System::Registry::REG_SAM_FLAGS) -> Option<HKEY> {
        let mut key = HKEY::default();
        unsafe { (RegOpenKeyExW(HKEY_CURRENT_USER, RUN, None, access, &mut key) == ERROR_SUCCESS).then_some(key) }
    }

    pub fn is_enabled() -> bool {
        let Some(key) = open(KEY_READ) else { return false };
        let r = unsafe { RegQueryValueExW(key, NAME, None, None, None, None) };
        unsafe {
            let _ = RegCloseKey(key);
        }
        r == ERROR_SUCCESS
    }

    pub fn set(enabled: bool) -> anyhow::Result<()> {
        let key = open(KEY_WRITE).ok_or_else(|| anyhow::anyhow!("clé Run inaccessible"))?;
        let r = if enabled {
            let exe = std::env::current_exe()?;
            let cmd = format!("\"{}\" --tray", exe.display());
            let wide: Vec<u16> = cmd.encode_utf16().chain(std::iter::once(0)).collect();
            let bytes = unsafe { std::slice::from_raw_parts(wide.as_ptr() as *const u8, wide.len() * 2) };
            unsafe { RegSetValueExW(key, NAME, None, REG_SZ, Some(bytes)) }
        } else {
            unsafe { RegDeleteValueW(key, NAME) }
        };
        unsafe {
            let _ = RegCloseKey(key);
        }
        anyhow::ensure!(r == ERROR_SUCCESS, "registre : {:?}", r);
        Ok(())
    }
}

#[cfg(target_os = "linux")]
mod imp {
    use std::path::PathBuf;

    fn desktop_path() -> PathBuf {
        let base = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
            .unwrap_or_else(|| PathBuf::from("."));
        base.join("autostart").join("deck.desktop")
    }

    pub fn is_enabled() -> bool {
        desktop_path().is_file()
    }

    pub fn set(enabled: bool) -> anyhow::Result<()> {
        let path = desktop_path();
        if enabled {
            if let Some(dir) = path.parent() {
                std::fs::create_dir_all(dir)?;
            }
            let exe = std::env::current_exe()?;
            let content = format!(
                "[Desktop Entry]\nType=Application\nName=Deck\nExec=\"{}\" --tray\nTerminal=false\nX-GNOME-Autostart-enabled=true\n",
                exe.display()
            );
            std::fs::write(path, content)?;
        } else if path.exists() {
            std::fs::remove_file(path)?;
        }
        Ok(())
    }
}

#[cfg(target_os = "macos")]
mod imp {
    use std::path::PathBuf;

    fn plist_path() -> PathBuf {
        let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
        home.join("Library").join("LaunchAgents").join("com.deck.controller.plist")
    }

    pub fn is_enabled() -> bool {
        plist_path().is_file()
    }

    pub fn set(enabled: bool) -> anyhow::Result<()> {
        let path = plist_path();
        if enabled {
            if let Some(dir) = path.parent() {
                std::fs::create_dir_all(dir)?;
            }
            let exe = std::env::current_exe()?;
            let content = format!(
                concat!(
                    "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
                    "<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n",
                    "<plist version=\"1.0\">\n<dict>\n",
                    "  <key>Label</key><string>com.deck.controller</string>\n",
                    "  <key>ProgramArguments</key><array>\n",
                    "    <string>{}</string>\n",
                    "    <string>--tray</string>\n",
                    "  </array>\n",
                    "  <key>RunAtLoad</key><true/>\n",
                    "</dict>\n</plist>\n"
                ),
                exe.display()
            );
            std::fs::write(path, content)?;
        } else if path.exists() {
            std::fs::remove_file(path)?;
        }
        Ok(())
    }
}

pub use imp::{is_enabled, set};
