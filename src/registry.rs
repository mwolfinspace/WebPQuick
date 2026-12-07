#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegistryStatus {
    NotInstalled,
    Installed,
    PathChanged, // Installed, but .exe was moved to a different folder
}

#[cfg(windows)]
mod platform {
    use super::RegistryStatus;
    use std::env;
    use std::io;
    use winreg::enums::*;
    use winreg::RegKey;

    const KEY_NAME: &str = "WebPQuickConvert";
    const IMAGE_SHELL_PATH: &str = r"Software\Classes\SystemFileAssociations\image\shell\WebPQuickConvert";
    const DIR_SHELL_PATH: &str = r"Software\Classes\Directory\shell\WebPQuickConvert";

    // Legacy per-extension keys cleaned up to guarantee zero duplicate entries
    const LEGACY_EXTS: &[&str] = &[
        ".png", ".jpg", ".jpeg", ".bmp", ".tiff", ".tif", ".gif", ".ico", ".tga", ".webp",
    ];

    fn current_expected_command() -> io::Result<(String, String)> {
        let exe = env::current_exe()?;
        let exe_str = exe.to_string_lossy().to_string();
        let cmd = format!("\"{}\" --convert \"%1\"", exe_str);
        Ok((exe_str, cmd))
    }

    pub fn get_status() -> RegistryStatus {
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let Ok(key) = hkcu.open_subkey(IMAGE_SHELL_PATH) else {
            return RegistryStatus::NotInstalled;
        };
        let Ok(cmd_key) = key.open_subkey("command") else {
            return RegistryStatus::PathChanged;
        };
        let Ok(saved_cmd) = cmd_key.get_value::<String, _>("") else {
            return RegistryStatus::PathChanged;
        };
        match current_expected_command() {
            Ok((_, expected)) if saved_cmd == expected => RegistryStatus::Installed,
            _ => RegistryStatus::PathChanged,
        }
    }

    fn cleanup_legacy_keys(hkcu: &RegKey) {
        for ext in LEGACY_EXTS {
            let legacy_path = format!(
                r"Software\Classes\SystemFileAssociations\{}\shell\{}",
                ext, KEY_NAME
            );
            let _ = hkcu.delete_subkey_all(&legacy_path);
        }
    }

    fn ensure_webp_perceived_image(hkcu: &RegKey) {
        let hkcr = RegKey::predef(HKEY_CLASSES_ROOT);
        let already_image = hkcr
            .open_subkey(".webp")
            .and_then(|k| k.get_value::<String, _>("PerceivedType"))
            .map(|v| v.eq_ignore_ascii_case("image"))
            .unwrap_or(false);

        if !already_image {
            if let Ok((key, _)) = hkcu.create_subkey(r"Software\Classes\.webp") {
                let _ = key.set_value("PerceivedType", &"image");
            }
        }
    }

    fn write_verb(hkcu: &RegKey, path: &str, label: &str, exe_str: &str, cmd: &str, multi: bool) -> io::Result<()> {
        // Duplicate check: skip write if identical command already exists
        if let Ok(existing) = hkcu.open_subkey(path) {
            if let Ok(cmd_key) = existing.open_subkey("command") {
                if let Ok(val) = cmd_key.get_value::<String, _>("") {
                    if val == cmd {
                        return Ok(());
                    }
                }
            }
        }

        let (key, _) = hkcu.create_subkey(path)?;
        key.set_value("", &label)?;
        key.set_value("Icon", &format!("\"{}\",0", exe_str))?;
        if multi {
            key.set_value("MultiSelectModel", &"Player")?;
        }

        let (cmd_key, _) = key.create_subkey("command")?;
        cmd_key.set_value("", &cmd)?;
        Ok(())
    }

    pub fn register_context_menu() -> io::Result<()> {
        let (exe_str, cmd) = current_expected_command()?;
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);

        cleanup_legacy_keys(&hkcu);
        ensure_webp_perceived_image(&hkcu);

        write_verb(
            &hkcu,
            IMAGE_SHELL_PATH,
            "Convert with WebPQuick (WebP / PNG)",
            &exe_str,
            &cmd,
            true,
        )?;
        write_verb(
            &hkcu,
            DIR_SHELL_PATH,
            "Convert Images in Folder (WebPQuick)",
            &exe_str,
            &cmd,
            false,
        )?;

        Ok(())
    }

    pub fn unregister_context_menu() -> io::Result<()> {
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        cleanup_legacy_keys(&hkcu);
        let _ = hkcu.delete_subkey_all(IMAGE_SHELL_PATH);
        let _ = hkcu.delete_subkey_all(DIR_SHELL_PATH);
        Ok(())
    }
}

#[cfg(not(windows))]
mod platform {
    use super::RegistryStatus;
    use std::io;

    pub fn get_status() -> RegistryStatus {
        RegistryStatus::NotInstalled
    }

    pub fn register_context_menu() -> io::Result<()> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "Windows Registry integration is only available on Windows.",
        ))
    }

    pub fn unregister_context_menu() -> io::Result<()> {
        Ok(())
    }
}

pub use platform::{get_status, register_context_menu, unregister_context_menu};
