#![cfg(windows)]

use std::os::windows::ffi::OsStrExt;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyIcon, DestroyMenu, GetCursorPos, LoadImageW,
    SetForegroundWindow, TrackPopupMenu, HICON, IMAGE_ICON, LR_DEFAULTSIZE, LR_LOADFROMFILE,
    MF_CHECKED, MF_SEPARATOR, MF_STRING, TPM_RETURNCMD, TPM_RIGHTBUTTON, WM_USER,
};

pub const TRAY_ID: u32 = 1;
pub const TRAY_MESSAGE: u32 = WM_USER + 1;
pub const MENU_EXIT: u32 = 1;
pub const MENU_STARTUP: u32 = 2;
pub const MENU_NOTIFICATIONS: u32 = 3;
pub const MENU_CONFIGURE_HOTKEYS: u32 = 4;
pub const MENU_RESULT: u32 = windows::Win32::UI::WindowsAndMessaging::WM_APP + 6;
const MENU_CANCEL: u32 = windows::Win32::UI::WindowsAndMessaging::WM_APP + 7;

/// Runs the native popup menu on its own message thread so the owner can
/// continue processing ready-check events while TrackPopupMenu is active.
pub struct MenuSession {
    stopping: Arc<AtomicBool>,
    window: Arc<AtomicIsize>,
    thread: Option<JoinHandle<()>>,
}

impl MenuSession {
    pub fn open(owner: HWND, startup: bool, notifications: bool) -> Option<Self> {
        use windows::Win32::Foundation::{LPARAM, WPARAM};
        use windows::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, PostMessageW, RegisterClassW, WNDCLASSW, WS_POPUP,
        };
        let stopping = Arc::new(AtomicBool::new(false));
        let window = Arc::new(AtomicIsize::new(0));
        let thread_stopping = Arc::clone(&stopping);
        let thread_window = Arc::clone(&window);
        let owner = owner.0 as usize;
        let thread = thread::Builder::new()
            .name("tray-menu".to_owned())
            .spawn(move || {
                let class = windows::core::w!("LeagueReadyHotkeysMenuWindow");
                unsafe {
                    let _ = RegisterClassW(&WNDCLASSW {
                        lpfnWndProc: Some(menu_window_proc),
                        lpszClassName: class,
                        ..Default::default()
                    });
                }
                let hwnd = unsafe {
                    CreateWindowExW(
                        Default::default(),
                        class,
                        windows::core::w!(""),
                        WS_POPUP,
                        0,
                        0,
                        0,
                        0,
                        None,
                        None,
                        None,
                        None,
                    )
                };
                let command = match hwnd {
                    Ok(hwnd) => {
                        thread_window.store(hwnd.0 as isize, Ordering::Release);
                        let command = if thread_stopping.load(Ordering::Acquire) {
                            0
                        } else {
                            TrayIcon::new(hwnd).show_menu(startup, notifications)
                        };
                        thread_window.store(0, Ordering::Release);
                        unsafe {
                            let _ = DestroyWindow(hwnd);
                        }
                        command
                    }
                    Err(_) => 0,
                };
                let owner = HWND(owner as *mut std::ffi::c_void);
                unsafe {
                    let _ = PostMessageW(owner, MENU_RESULT, WPARAM(command as usize), LPARAM(0));
                }
            })
            .ok()?;
        Some(Self {
            stopping,
            window,
            thread: Some(thread),
        })
    }
}

unsafe extern "system" fn menu_window_proc(
    hwnd: HWND,
    message: u32,
    wparam: windows::Win32::Foundation::WPARAM,
    lparam: windows::Win32::Foundation::LPARAM,
) -> windows::Win32::Foundation::LRESULT {
    use windows::Win32::UI::WindowsAndMessaging::{DefWindowProcW, EndMenu};
    if message == MENU_CANCEL {
        let _ = EndMenu();
        return windows::Win32::Foundation::LRESULT(0);
    }
    DefWindowProcW(hwnd, message, wparam, lparam)
}

impl Drop for MenuSession {
    fn drop(&mut self) {
        use windows::Win32::Foundation::{LPARAM, WPARAM};
        use windows::Win32::UI::WindowsAndMessaging::PostMessageW;
        self.stopping.store(true, Ordering::Release);
        let hwnd = self.window.load(Ordering::Acquire);
        if hwnd != 0 {
            unsafe {
                let _ = PostMessageW(
                    HWND(hwnd as *mut std::ffi::c_void),
                    MENU_CANCEL,
                    WPARAM(0),
                    LPARAM(0),
                );
            }
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

pub struct TrayIcon {
    data: NOTIFYICONDATAW,
    added: bool,
    owned_icon: Option<HICON>,
}

impl TrayIcon {
    pub fn new(hwnd: HWND) -> Self {
        let mut data = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: TRAY_ID,
            uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
            uCallbackMessage: TRAY_MESSAGE,
            ..Default::default()
        };
        let tip: Vec<u16> = "League Ready Hotkeys\0".encode_utf16().collect();
        data.szTip[..tip.len()].copy_from_slice(&tip);
        Self {
            data,
            added: false,
            owned_icon: None,
        }
    }

    pub fn with_icon(hwnd: HWND, path: &std::path::Path) -> windows::core::Result<Self> {
        let mut tray = Self::new(hwnd);
        let path: Vec<u16> = path
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let handle = unsafe {
            LoadImageW(
                None,
                windows::core::PCWSTR(path.as_ptr()),
                IMAGE_ICON,
                0,
                0,
                LR_LOADFROMFILE | LR_DEFAULTSIZE,
            )?
        };
        let icon = HICON(handle.0);
        tray.data.hIcon = icon;
        tray.owned_icon = Some(icon);
        Ok(tray)
    }

    pub fn add(&mut self) -> bool {
        if self.added {
            return true;
        }
        // Clean up a stale shell entry left by an interrupted diagnostic/process exit.
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &self.data);
        }
        self.added = unsafe { Shell_NotifyIconW(NIM_ADD, &self.data) }.as_bool();
        self.added
    }

    pub fn remove(&mut self) {
        if self.added {
            unsafe {
                let _ = Shell_NotifyIconW(NIM_DELETE, &self.data);
            }
            self.added = false;
        }
    }

    pub fn show_menu(&self, startup_enabled: bool, notifications_enabled: bool) -> u32 {
        let menu = unsafe { CreatePopupMenu().expect("create tray menu") };
        unsafe {
            let flags = if startup_enabled {
                MF_STRING | MF_CHECKED
            } else {
                MF_STRING
            };
            let _ = AppendMenuW(
                menu,
                flags,
                MENU_STARTUP as usize,
                windows::core::w!("Start with Windows"),
            );
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
            let flags = if notifications_enabled {
                MF_STRING | MF_CHECKED
            } else {
                MF_STRING
            };
            let _ = AppendMenuW(
                menu,
                flags,
                MENU_NOTIFICATIONS as usize,
                windows::core::w!("Notifications"),
            );
            let _ = AppendMenuW(
                menu,
                MF_STRING,
                MENU_CONFIGURE_HOTKEYS as usize,
                windows::core::w!("Configure hotkeys..."),
            );
            let _ = AppendMenuW(
                menu,
                MF_STRING,
                MENU_EXIT as usize,
                windows::core::w!("Exit"),
            );
        }
        let mut point = windows::Win32::Foundation::POINT::default();
        unsafe {
            let _ = GetCursorPos(&mut point);
            let _ = SetForegroundWindow(self.data.hWnd);
        }
        let command = unsafe {
            TrackPopupMenu(
                menu,
                TPM_RIGHTBUTTON | TPM_RETURNCMD,
                point.x,
                point.y,
                0,
                self.data.hWnd,
                None,
            )
        };
        unsafe {
            let _ = DestroyMenu(menu);
        }
        command.0 as u32
    }
}

impl Drop for TrayIcon {
    fn drop(&mut self) {
        self.remove();
        if let Some(icon) = self.owned_icon.take() {
            unsafe {
                let _ = DestroyIcon(icon);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tray_identity_is_stable() {
        assert_eq!(TRAY_ID, 1);
        assert_ne!(MENU_CONFIGURE_HOTKEYS, MENU_EXIT);
        assert_ne!(MENU_RESULT, MENU_CANCEL);
    }

    #[test]
    #[ignore = "interactive Windows desktop required; dismiss the popup after the test"]
    fn menu_does_not_block_owner_messages() {
        use std::time::{Duration, Instant};
        use windows::Win32::Foundation::{LPARAM, WPARAM};
        use windows::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, PeekMessageW, PostMessageW, HWND_MESSAGE, MSG,
            PM_REMOVE, WM_APP, WS_OVERLAPPED,
        };
        let owner = unsafe {
            CreateWindowExW(
                Default::default(),
                windows::core::w!("STATIC"),
                windows::core::w!(""),
                WS_OVERLAPPED,
                0,
                0,
                0,
                0,
                HWND_MESSAGE,
                None,
                None,
                None,
            )
        }
        .unwrap();
        let session = MenuSession::open(owner, false, true).unwrap();
        let deadline = Instant::now() + Duration::from_secs(3);
        while session.window.load(Ordering::Acquire) == 0 && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(10));
        }
        assert_ne!(session.window.load(Ordering::Acquire), 0);
        unsafe {
            PostMessageW(owner, WM_APP + 8, WPARAM(1), LPARAM(0)).unwrap();
        }
        let mut message = MSG::default();
        assert!(
            unsafe { PeekMessageW(&mut message, owner, WM_APP + 8, WM_APP + 8, PM_REMOVE) }
                .as_bool()
        );
        assert_eq!(message.wParam.0, 1);
        let started = Instant::now();
        drop(session);
        assert!(started.elapsed() < Duration::from_secs(2));
        unsafe {
            let _ = DestroyWindow(owner);
        }
    }
}
