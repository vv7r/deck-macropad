//! "Launch an application": open an executable, script, file, folder, or URL natively on
//! Windows, Linux, and macOS.
//!
//! « Lancer une application » : ouvre nativement un exécutable, un script, un fichier, un dossier
//! ou une URL sous Windows, Linux et macOS.

use std::path::Path;

use anyhow::{bail, Result};

#[cfg(windows)]
pub fn open(path: &Path, args: &str) -> Result<()> {
    use windows::core::{w, PCWSTR};
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    let wide = |s: &str| -> Vec<u16> { s.encode_utf16().chain(std::iter::once(0)).collect() };
    let target = path.to_string_lossy().into_owned();
    if target.trim().is_empty() {
        bail!("aucune application choisie");
    }
    let file = wide(&target);
    let params = wide(args);
    let dir = path.parent().filter(|d| d.is_dir()).map(|d| wide(&d.to_string_lossy()));
    let r = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            PCWSTR(file.as_ptr()),
            if args.trim().is_empty() { PCWSTR::null() } else { PCWSTR(params.as_ptr()) },
            dir.as_ref().map_or(PCWSTR::null(), |d| PCWSTR(d.as_ptr())),
            SW_SHOWNORMAL,
        )
    };
    if (r.0 as isize) <= 32 {
        bail!("impossible d'ouvrir « {target} » (code {})", r.0 as isize);
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn open(path: &Path, args: &str) -> Result<()> {
    use std::process::{Command, Stdio};

    let target = path.to_string_lossy().into_owned();
    let trimmed = target.trim();
    if trimmed.is_empty() {
        bail!("aucune application choisie");
    }
    let split_args: Vec<&str> = args.split_whitespace().collect();
    let is_url = trimmed.starts_with("http://") || trimmed.starts_with("https://") || trimmed.contains("://");

    #[cfg(target_os = "macos")]
    {
        if !is_url && trimmed.ends_with(".app") {
            let mut cmd = Command::new("open");
            cmd.arg("-a").arg(trimmed);
            if !split_args.is_empty() {
                cmd.arg("--args").args(&split_args);
            }
            cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn()?;
            return Ok(());
        }
        if is_url || (split_args.is_empty() && path.exists() && !is_executable_file(path)) {
            Command::new("open")
                .arg(trimmed)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()?;
            return Ok(());
        }
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        if is_url || (split_args.is_empty() && path.exists() && !is_executable_file(path)) {
            Command::new("xdg-open")
                .arg(trimmed)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()?;
            return Ok(());
        }
    }

    let mut cmd = Command::new(trimmed);
    cmd.args(&split_args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    if let Some(dir) = path.parent().filter(|d| d.is_dir()) {
        cmd.current_dir(dir);
    }
    cmd.spawn()?;
    Ok(())
}

#[cfg(unix)]
fn is_executable_file(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    path.metadata().map(|m| m.is_file() && (m.permissions().mode() & 0o111 != 0)).unwrap_or(false)
}
