#![cfg(windows)]

pub const RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";

use crate::shortcuts::{HotkeyPreferences, ShortcutBinding, ShortcutConfig};
use std::path::Path;
use windows::core::{w, Error, Result};
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegGetValueW, RegSetValueExW, HKEY_CURRENT_USER,
    KEY_QUERY_VALUE, KEY_SET_VALUE, REG_OPTION_NON_VOLATILE, REG_SZ, RRF_RT_REG_DWORD,
    RRF_RT_REG_SZ,
};

fn key() -> Result<windows::Win32::System::Registry::HKEY> {
    let mut handle = windows::Win32::System::Registry::HKEY::default();
    let status = unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run"),
            0,
            None,
            REG_OPTION_NON_VOLATILE,
            KEY_QUERY_VALUE | KEY_SET_VALUE,
            None,
            &mut handle,
            None,
        )
    };
    if status.0 != 0 {
        return Err(Error::from_win32());
    }
    Ok(handle)
}

pub fn set_enabled(executable: &Path, enabled: bool) -> Result<()> {
    let handle = key()?;
    let result = if enabled {
        let value = format!("\"{}\"", executable.display());
        let mut bytes = value
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect::<Vec<_>>();
        bytes.extend_from_slice(&[0, 0]);
        unsafe { RegSetValueExW(handle, w!("LeagueReadyHotkeys"), 0, REG_SZ, Some(&bytes)) }
    } else {
        unsafe { RegDeleteValueW(handle, w!("LeagueReadyHotkeys")) }
    };
    unsafe {
        let _ = RegCloseKey(handle);
    }
    if result.0 != 0 && !(result.0 == 2 && !enabled) {
        return Err(Error::from_win32());
    }
    Ok(())
}

pub fn is_enabled() -> Result<bool> {
    let handle = key()?;
    let mut size = 0u32;
    let status = unsafe {
        RegGetValueW(
            handle,
            None,
            w!("LeagueReadyHotkeys"),
            RRF_RT_REG_SZ,
            None,
            None,
            Some(&mut size),
        )
    };
    unsafe {
        let _ = RegCloseKey(handle);
    }
    Ok(status.0 == 0)
}

pub fn is_dark_mode() -> bool {
    let mut handle = windows::Win32::System::Registry::HKEY::default();
    let opened = unsafe {
        windows::Win32::System::Registry::RegOpenKeyExW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            0,
            KEY_QUERY_VALUE,
            &mut handle,
        )
    };
    if opened.0 != 0 {
        return false;
    }
    let mut value = 1u32;
    let mut size = std::mem::size_of::<u32>() as u32;
    let status = unsafe {
        RegGetValueW(
            handle,
            None,
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some((&mut value as *mut u32).cast()),
            Some(&mut size),
        )
    };
    unsafe {
        let _ = RegCloseKey(handle);
    }
    status.0 == 0 && value == 0
}

pub fn notifications_enabled() -> Result<bool> {
    let mut handle = windows::Win32::System::Registry::HKEY::default();
    let status = unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            w!("Software\\LeagueReadyHotkeys"),
            0,
            None,
            REG_OPTION_NON_VOLATILE,
            KEY_QUERY_VALUE | KEY_SET_VALUE,
            None,
            &mut handle,
            None,
        )
    };
    if status.0 != 0 {
        return Err(Error::from_win32());
    }
    let mut value = 1u32;
    let mut size = 4u32;
    let read = unsafe {
        RegGetValueW(
            handle,
            None,
            w!("NotificationsEnabled"),
            RRF_RT_REG_DWORD,
            None,
            Some((&mut value as *mut u32).cast()),
            Some(&mut size),
        )
    };
    unsafe {
        let _ = RegCloseKey(handle);
    }
    Ok(read.0 != 0 || value != 0)
}

pub fn set_notifications_enabled(enabled: bool) -> Result<()> {
    let mut handle = windows::Win32::System::Registry::HKEY::default();
    let status = unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            w!("Software\\LeagueReadyHotkeys"),
            0,
            None,
            REG_OPTION_NON_VOLATILE,
            KEY_QUERY_VALUE | KEY_SET_VALUE,
            None,
            &mut handle,
            None,
        )
    };
    if status.0 != 0 {
        return Err(Error::from_win32());
    }
    let value = if enabled { 1u32 } else { 0u32 };
    let result = unsafe {
        RegSetValueExW(
            handle,
            w!("NotificationsEnabled"),
            0,
            windows::Win32::System::Registry::REG_DWORD,
            Some(&value.to_ne_bytes()),
        )
    };
    unsafe {
        let _ = RegCloseKey(handle);
    }
    if result.0 != 0 {
        Err(Error::from_win32())
    } else {
        Ok(())
    }
}

pub fn load_shortcuts() -> ShortcutConfig {
    let mut handle = windows::Win32::System::Registry::HKEY::default();
    let status = unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            w!("Software\\LeagueReadyHotkeys"),
            0,
            None,
            REG_OPTION_NON_VOLATILE,
            KEY_QUERY_VALUE | KEY_SET_VALUE,
            None,
            &mut handle,
            None,
        )
    };
    if status.0 != 0 {
        return ShortcutConfig::default();
    }
    let read = |name| -> Option<String> {
        let mut buffer = [0u16; 16];
        let mut size = (buffer.len() * 2) as u32;
        let status = unsafe {
            RegGetValueW(
                handle,
                None,
                name,
                RRF_RT_REG_SZ,
                None,
                Some(buffer.as_mut_ptr().cast()),
                Some(&mut size),
            )
        };
        if status.0 != 0 {
            return None;
        }
        Some(
            String::from_utf16_lossy(&buffer[..size as usize / 2])
                .trim_end_matches('\0')
                .to_owned(),
        )
    };
    let accept = read(w!("AcceptShortcut"));
    let decline = read(w!("DeclineShortcut"));
    unsafe {
        let _ = RegCloseKey(handle);
    }
    match (accept, decline) {
        (Some(a), Some(d)) => ShortcutConfig::parse(&a, &d).unwrap_or_default(),
        _ => ShortcutConfig::default(),
    }
}

pub fn save_shortcuts(config: ShortcutConfig) -> Result<()> {
    let mut handle = windows::Win32::System::Registry::HKEY::default();
    let status = unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            w!("Software\\LeagueReadyHotkeys"),
            0,
            None,
            REG_OPTION_NON_VOLATILE,
            KEY_QUERY_VALUE | KEY_SET_VALUE,
            None,
            &mut handle,
            None,
        )
    };
    if status.0 != 0 {
        return Err(Error::from_win32());
    }
    let names = [
        (w!("AcceptShortcut"), format!("{:?}", config.accept)),
        (w!("DeclineShortcut"), format!("{:?}", config.decline)),
    ];
    for (name, value) in names {
        let bytes = value
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .chain([0, 0])
            .collect::<Vec<_>>();
        let status = unsafe { RegSetValueExW(handle, name, 0, REG_SZ, Some(&bytes)) };
        if status.0 != 0 {
            unsafe {
                let _ = RegCloseKey(handle);
            }
            return Err(Error::from_win32());
        }
    }
    unsafe {
        let _ = RegCloseKey(handle);
    }
    Ok(())
}

pub fn load_bindings() -> (ShortcutBinding, ShortcutBinding) {
    let prefs = load_preferences().unwrap_or_else(|_| defaults());
    (prefs.accept, prefs.decline)
}
pub(super) fn defaults() -> HotkeyPreferences {
    HotkeyPreferences::from_ready(
        ShortcutBinding::parse("F1").unwrap(),
        ShortcutBinding::parse("F2").unwrap(),
    )
}

type Key = windows::Win32::System::Registry::HKEY;
fn with_settings<T>(action: impl FnOnce(Key) -> Result<T>) -> Result<T> {
    let mut handle = Key::default();
    unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            w!("Software\\LeagueReadyHotkeys"),
            0,
            None,
            REG_OPTION_NON_VOLATILE,
            KEY_QUERY_VALUE | KEY_SET_VALUE,
            None,
            &mut handle,
            None,
        )
        .ok()?;
    }
    let result = action(handle);
    unsafe {
        let _ = RegCloseKey(handle);
    }
    result
}

fn read_string(handle: Key, name: windows::core::PCWSTR) -> Result<Option<String>> {
    let mut size = 0;
    let status = unsafe {
        RegGetValueW(
            handle,
            None,
            name,
            RRF_RT_REG_SZ,
            None,
            None,
            Some(&mut size),
        )
    };
    if status == windows::Win32::Foundation::ERROR_FILE_NOT_FOUND {
        return Ok(None);
    }
    status.ok()?;
    let mut buffer = vec![0u16; (size as usize).div_ceil(2)];
    unsafe {
        RegGetValueW(
            handle,
            None,
            name,
            RRF_RT_REG_SZ,
            None,
            Some(buffer.as_mut_ptr().cast()),
            Some(&mut size),
        )
        .ok()?;
    }
    Ok(Some(
        String::from_utf16_lossy(&buffer)
            .trim_end_matches('\0')
            .to_owned(),
    ))
}

fn invalid(message: impl ToString) -> Error {
    Error::new(
        windows::Win32::Foundation::E_INVALIDARG,
        message.to_string(),
    )
}

fn read_preferences(handle: Key) -> Result<HotkeyPreferences> {
    if let Some(json) = read_string(handle, w!("HotkeysV2"))? {
        return serde_json::from_str(&json).map_err(invalid);
    }
    let mut prefs = defaults();
    if let (Some(a), Some(d)) = (
        read_string(handle, w!("AcceptBinding"))?,
        read_string(handle, w!("DeclineBinding"))?,
    ) {
        if let (Ok(a), Ok(d)) = (ShortcutBinding::parse(&a), ShortcutBinding::parse(&d)) {
            if a != d {
                prefs = HotkeyPreferences::from_ready(a, d);
            }
        }
    }
    Ok(prefs)
}
pub fn load_preferences() -> Result<HotkeyPreferences> {
    with_settings(read_preferences)
}

// Store the entire draft in a single registry value so failed saves cannot mix versions.
fn write_preferences(handle: Key, prefs: &HotkeyPreferences) -> Result<()> {
    prefs.validate().map_err(invalid)?;
    let json = serde_json::to_string(prefs).map_err(invalid)?;
    let bytes = json
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .chain([0, 0])
        .collect::<Vec<_>>();
    unsafe { RegSetValueExW(handle, w!("HotkeysV2"), 0, REG_SZ, Some(&bytes)).ok() }
}
pub fn save_preferences(prefs: &HotkeyPreferences) -> Result<()> {
    with_settings(|handle| write_preferences(handle, prefs))
}
pub fn save_bindings(accept: &str, decline: &str) -> Result<()> {
    let mut prefs = load_preferences()?;
    prefs.accept = ShortcutBinding::parse(accept).map_err(invalid)?;
    prefs.decline = ShortcutBinding::parse(decline).map_err(invalid)?;
    save_preferences(&prefs)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn five_empty_slots_share_defaults() {
        let p = defaults();
        assert_eq!(p.accept.canonical(), "F1");
        assert_eq!(p.decline.canonical(), "F2");
        for (i, slot) in p.slots.iter().enumerate() {
            assert_eq!(slot.select.canonical(), format!("Ctrl+{}", i + 1));
            assert_eq!(slot.select, slot.confirm);
            assert!(slot.pick.is_empty() && slot.ban.is_empty());
        }
        assert!(p.validate().is_ok());
    }

    #[test]
    fn same_slot_and_separate_contexts_can_share_but_other_slots_cannot() {
        let mut p = defaults();
        p.slots[0].confirm = p.accept.clone();
        assert!(p.validate().is_ok());
        p.slots[1].select = p.accept.clone();
        assert!(p.validate().is_err());
        p.slots[1].select = ShortcutBinding::parse("Ctrl+Alt+C").unwrap();
        p.slots[4].confirm = ShortcutBinding::parse("alt+ctrl+c").unwrap();
        assert!(p.validate().is_err());
        p.slots[4].confirm = ShortcutBinding::parse("Mouse4").unwrap();
        p.slots[1].select = ShortcutBinding::parse("Ctrl+Mouse4").unwrap();
        assert!(p.validate().is_err());
    }

    #[test]
    fn registry_migration_and_reopen() -> Result<()> {
        use windows::core::HSTRING;
        use windows::Win32::System::Registry::{RegDeleteKeyW, REG_OPTION_VOLATILE};
        let path = HSTRING::from(format!(
            "Software\\LeagueReadyHotkeysTest-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let mut handle = Key::default();
        unsafe {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                &path,
                0,
                None,
                REG_OPTION_VOLATILE,
                KEY_QUERY_VALUE | KEY_SET_VALUE,
                None,
                &mut handle,
                None,
            )
            .ok()?;
        }
        assert_eq!(read_preferences(handle)?, defaults());
        for (name, value) in [
            (w!("AcceptBinding"), "Ctrl+K"),
            (w!("DeclineBinding"), "Mouse5"),
        ] {
            let bytes = value
                .encode_utf16()
                .flat_map(u16::to_le_bytes)
                .chain([0, 0])
                .collect::<Vec<_>>();
            unsafe {
                RegSetValueExW(handle, name, 0, REG_SZ, Some(&bytes)).ok()?;
            }
        }
        let mut p = read_preferences(handle)?;
        assert_eq!(p.accept.canonical(), "Ctrl+K");
        assert_eq!(p.decline.canonical(), "MOUSE5");
        p.slots[0].pick = "Kai'Sa".into();
        p.slots[0].pick_id = Some(145);
        p.slots[0].ban_id = Some(897);
        p.slots[0].ban = "K'Sante".into();
        p.slots[4].confirm = ShortcutBinding::parse("Ctrl+F5").unwrap();
        p.slots[4].ban = "Nunu & Willump".into();
        write_preferences(handle, &p)?;
        unsafe {
            RegCloseKey(handle).ok()?;
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                &path,
                0,
                None,
                REG_OPTION_VOLATILE,
                KEY_QUERY_VALUE | KEY_SET_VALUE,
                None,
                &mut handle,
                None,
            )
            .ok()?;
        }
        let mut invalid = p.clone();
        invalid.decline = invalid.accept.clone();
        assert!(write_preferences(handle, &invalid).is_err());
        assert_eq!(read_preferences(handle)?, p);
        unsafe {
            RegCloseKey(handle).ok()?;
            RegDeleteKeyW(HKEY_CURRENT_USER, &path).ok()?;
        }
        Ok(())
    }

    #[test]
    fn startup_key_is_stable() {
        assert!(super::RUN_KEY.ends_with("\\Run"));
    }
}
