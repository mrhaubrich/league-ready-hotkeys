#![cfg(windows)]

use crate::lcu::transport::{load_champion_catalog, Champion};
use crate::shortcuts::{HotkeyPreferences, ShortcutBinding};
use crate::windows::startup::{load_preferences, save_preferences};
use slint::{CloseRequestResponse, ComponentHandle, SharedString, Timer, TimerMode};
use std::{cell::RefCell, rc::Rc, time::Duration};
use windows::core::{Error, Result};
use windows::Win32::Foundation::{E_FAIL, HWND, LPARAM, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

pub const SETTINGS_UPDATED: u32 = windows::Win32::UI::WindowsAndMessaging::WM_APP + 3;
pub const SETTINGS_CLOSED: u32 = windows::Win32::UI::WindowsAndMessaging::WM_APP + 4;

slint::slint! {
    import { Button, LineEdit, ListView, HorizontalBox, VerticalBox } from "std-widgets.slint";
    component Caption inherits Text {
        color: #b9cad6; font-size: 14px; vertical-alignment: center;
    }
    export component SettingsWindow inherits Window {
        title: "Configure hotkeys"; width: 824px; height: 584px;
        background: #07111b;
        in property<[string]> keys;
        in property<[string]> names;
        in property<string> status-message;
        in property<bool> dirty;
        in property<bool> valid;
        callback capture(int);
        in property<[string]> champions;
        in property<string> catalog-status;
        in property<bool> loading;
        in property<bool> available;
        in-out property<int> choosing: -1;
        callback choose(int,string);
        callback reload();
        callback search(string);
        callback save(); callback cancel();
        VerticalBox {
            padding: 24px; spacing: 12px;
            HorizontalLayout {
                Text { text: "Ready check"; color: #f0e6d2; font-size: 22px; font-weight: 700; }
                Caption { text: "Click a shortcut to change it"; horizontal-alignment: right; }
            }
            HorizontalLayout { spacing: 12px; height: 40px;
                Caption { text: "Accept"; }
                Button { width: 240px; text: root.keys[0]; clicked => { root.capture(0); } }
                Caption { text: "Decline"; horizontal-alignment: center; }
                Button { width: 240px; text: root.keys[1]; clicked => { root.capture(1); } }
            }
            Rectangle { height: 1px; background: #274052; }
            HorizontalLayout {
                Text { text: "Champion Select"; color: #f0e6d2; font-size: 22px; font-weight: 700; }
                Caption { text: root.catalog-status + " · Actions disabled"; color: #e4bc70; horizontal-alignment: right; }
                Button {text: "Reload"; enabled: !root.loading; clicked => { root.reload(); }}
            }
            Caption { text: "A shared key will show intent before your turn and immediately lock in or ban when eligible.\nUse separate keys to select without confirming. Click a champion slot to search."; }
            HorizontalLayout { spacing: 10px;
                Caption { width: 26px; text: "#"; horizontal-alignment: center; }
                Caption { width: 156px; text: "Pick champion"; }
                Caption { width: 156px; text: "Ban champion"; }
                Caption { text: "Select"; horizontal-alignment: center; horizontal-stretch: 1; }
                Caption { text: "Confirm"; horizontal-alignment: center; horizontal-stretch: 1; }
            }
            for i in 5: HorizontalLayout { spacing: 10px; height: 38px;
                Caption { width: 26px; text: i + 1; horizontal-alignment: center; color: #68dacc; }
                for side in 2: Button {
                    width: 156px; enabled: root.available;
                    text: root.names[i * 2 + side] == "" ? "Choose…" : root.names[i * 2 + side];
                    clicked => { root.search(""); root.choosing = i * 2 + side; }
                }
                Button { horizontal-stretch: 1; text: root.keys[i * 2 + 2]; clicked => { root.capture(i * 2 + 2); } }
                Button { horizontal-stretch: 1; text: root.keys[i * 2 + 3]; clicked => { root.capture(i * 2 + 3); } }
            }
            Rectangle { vertical-stretch: 1; }
            HorizontalBox { spacing: 10px; padding: 0px;
                Caption { text: root.status-message; color: root.valid ? #93dcd2 : #ffad92; horizontal-stretch: 1; }
                Button { text: "Cancel"; clicked => { root.cancel(); } }
                Button { text: root.dirty ? "Save changes" : "Saved"; enabled: root.dirty && root.valid; clicked => { root.save(); } }
            }
        }
        if root.choosing >= 0: Rectangle {
            background: #07111bf5;
            TouchArea {}
            VerticalLayout {
                padding-left: 180px; padding-right: 180px; padding-top: 32px; padding-bottom: 32px; spacing: 10px;
                Text { color: #f0e6d2; font-size: 21px; text: (Math.mod(root.choosing,2) == 0 ? "Pick" : "Ban") + " · Slot " + (Math.floor(root.choosing / 2) + 1); }
                query := LineEdit { placeholder-text: "Search champions"; edited(value) => {root.search(value);} }
                if root.champions.length == 0: Caption { text: "No matching champions"; }
                ListView {
                    for champion in root.champions: Button {
                        width: parent.width; height: 36px; text: champion;
                        clicked => { root.choose(root.choosing,champion); root.choosing = -1; }
                    }
                }
                HorizontalLayout { spacing: 10px;
                    Button { text: "Clear slot"; clicked => {root.choose(root.choosing,""); root.choosing = -1;} }
                    Button { text: "Back"; clicked => {root.choosing = -1;} }
                }
            }
            init => {query.focus();}
        }
    }
}

struct State {
    catalog: Vec<Champion>,
    owner: HWND,
    draft: HotkeyPreferences,
    saved: HotkeyPreferences,
    target: Option<usize>,
    previous: [bool; 256],
}
impl State {
    fn cancel(&mut self) {
        self.target = None;
        self.draft = self.saved.clone();
    }

    fn save(&mut self, persist: impl FnOnce(&HotkeyPreferences) -> Result<()>) -> Result<()> {
        persist(&self.draft)?;
        self.saved = self.draft.clone();
        Ok(())
    }
}

pub struct HotkeySettings {
    child: RefCell<std::process::Child>,
}

impl HotkeySettings {
    pub fn new(owner: HWND) -> Result<Self> {
        use std::os::windows::process::CommandExt;
        let child = std::process::Command::new(std::env::current_exe().map_err(io_error)?)
            .arg("--settings-window")
            .arg((owner.0 as usize).to_string())
            .creation_flags(0x08000000)
            .spawn()
            .map_err(io_error)?;
        Ok(Self {
            child: RefCell::new(child),
        })
    }
    pub fn show(&self) {}
}

impl Drop for HotkeySettings {
    fn drop(&mut self) {
        let child = self.child.get_mut();
        if child.try_wait().ok().flatten().is_none() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

pub fn run_window_process(owner_value: usize) -> Result<()> {
    std::env::set_var("SLINT_STYLE", "fluent-dark");
    let owner = HWND(owner_value as *mut std::ffi::c_void);
    let window = SettingsWindow::new().map_err(platform_error)?;
    let saved = load_preferences()?;
    let state = Rc::new(RefCell::new(State {
        catalog: Vec::new(),
        owner,
        draft: saved.clone(),
        saved,
        target: None,
        previous: [false; 256],
    }));
    restore(&window, &state.borrow(), "");
    let timer = Timer::default();
    wire_capture(&window, &state, &timer);
    wire_actions(&window, &state);
    wire_catalog(&window, &state);
    window.invoke_reload();
    window.window().on_close_requested(move || {
        unsafe {
            let _ = PostMessageW(owner, SETTINGS_CLOSED, WPARAM(0), LPARAM(0));
        }
        let _ = slint::quit_event_loop();
        CloseRequestResponse::HideWindow
    });
    window.show().map_err(platform_error)?;
    slint::run_event_loop().map_err(platform_error)
}

fn platform_error(error: slint::PlatformError) -> Error {
    Error::new(E_FAIL, error.to_string())
}
fn io_error(error: std::io::Error) -> Error {
    Error::new(E_FAIL, error.to_string())
}

fn wire_capture(window: &SettingsWindow, state: &Rc<RefCell<State>>, timer: &Timer) {
    let weak = window.as_weak();
    let polling = Rc::clone(state);
    timer.start(TimerMode::Repeated, Duration::from_millis(30), move || {
        let Some(window) = weak.upgrade() else { return };
        let mut state = polling.borrow_mut();
        let Some(target) = state.target else { return };
        if down(0x1b) || !settings_focused() {
            state.target = None;
            refresh(&window, &state, "Capture cancelled");
            return;
        }
        for vk in candidates() {
            let down = unsafe { GetAsyncKeyState(vk as i32) < 0 };
            let old = state.previous[vk as usize];
            state.previous[vk as usize] = down;
            if !down || old {
                continue;
            }
            let Some(value) = candidate_binding(vk) else {
                continue;
            };
            let Ok(binding) = ShortcutBinding::parse(&value) else {
                continue;
            };
            match target {
                0 => state.draft.accept = binding,
                1 => state.draft.decline = binding,
                _ => {
                    let slot = &mut state.draft.slots[(target - 2) / 2];
                    if target % 2 == 0 {
                        slot.select = binding
                    } else {
                        slot.confirm = binding
                    }
                }
            }
            state.target = None;
            refresh(&window, &state, "");
            return;
        }
    });
    let state = Rc::clone(state);
    let weak = window.as_weak();
    window.on_capture(move |target| {
        let mut state = state.borrow_mut();
        state.target = Some(target as usize);
        for vk in candidates() {
            state.previous[vk as usize] = down(vk as i32);
        }
        if let Some(w) = weak.upgrade() {
            refresh(&w, &state, "");
        }
    });
}

fn wire_catalog(window: &SettingsWindow, state: &Rc<RefCell<State>>) {
    let weak = window.as_weak();
    let data = state.clone();
    window.on_reload(move || {
        let Some(w) = weak.upgrade() else { return };
        if w.get_loading() {
            return;
        }
        w.set_loading(true);
        w.set_available(false);
        w.set_catalog_status("Loading champions…".into());
        let (tx, rx) = tokio::sync::oneshot::channel();
        std::thread::spawn(move || {
            let _ = tx.send(load_champion_catalog());
        });
        let weak = w.as_weak();
        let data = data.clone();
        slint::spawn_local(async move {
            let catalog = rx.await.ok().flatten().unwrap_or_default();
            let Some(w) = weak.upgrade() else { return };
            let mut state = data.borrow_mut();
            w.set_loading(false);
            w.set_available(!catalog.is_empty());
            w.set_catalog_status(if catalog.is_empty() {
                "Start League and reload".into()
            } else {
                format!("{} champions", catalog.len()).into()
            });
            state.catalog = catalog;
            restore(&w, &state, "");
        })
        .expect("settings event loop");
    });
    let weak = window.as_weak();
    let data = state.clone();
    window.on_search(move |query| {
        let Some(w) = weak.upgrade() else { return };
        let mut state = data.borrow_mut();
        state.target = None;
        let query = query.trim().to_lowercase();
        let matches = state
            .catalog
            .iter()
            .filter(|c| {
                c.name.to_lowercase().contains(&query) || c.alias.to_lowercase().contains(&query)
            })
            .map(|c| SharedString::from(c.name.as_str()))
            .collect::<Vec<_>>();
        w.set_champions(slint::ModelRc::new(slint::VecModel::from(matches)));
    });
    let weak = window.as_weak();
    let data = state.clone();
    window.on_choose(move |index, name| {
        let mut state = data.borrow_mut();
        let id = state
            .catalog
            .iter()
            .find(|c| c.name == name.as_str())
            .map(|c| c.id);
        if id.is_none() && !name.is_empty() {
            return;
        }
        let Some(slot) = state.draft.slots.get_mut(index as usize / 2) else {
            return;
        };
        if index % 2 == 0 {
            slot.pick = name.to_string();
            slot.pick_id = id;
        } else {
            slot.ban = name.to_string();
            slot.ban_id = id;
        }
        if let Some(w) = weak.upgrade() {
            restore(&w, &state, "");
        }
    });
}

fn wire_actions(window: &SettingsWindow, state: &Rc<RefCell<State>>) {
    let weak = window.as_weak();
    let saving = Rc::clone(state);
    window.on_save(move || {
        let Some(w) = weak.upgrade() else { return };
        let mut state = saving.borrow_mut();
        if state.target.is_some() {
            return;
        }
        if state.save(save_preferences).is_err() {
            refresh(&w, &state, "Save failed. Check registry access.");
            return;
        }
        restore(&w, &state, "Hotkeys saved");
        unsafe {
            let _ = PostMessageW(state.owner, SETTINGS_UPDATED, WPARAM(0), LPARAM(0));
        }
    });
    let weak = window.as_weak();
    let cancelling = Rc::clone(state);
    window.on_cancel(move || {
        let mut state = cancelling.borrow_mut();
        state.cancel();
        if let Some(w) = weak.upgrade() {
            restore(&w, &state, "Changes cancelled");
        }
    });
}

fn restore(window: &SettingsWindow, state: &State, message: &str) {
    let names = state
        .draft
        .slots
        .iter()
        .flat_map(|slot| [(&slot.pick, slot.pick_id), (&slot.ban, slot.ban_id)])
        .map(|(name, id)| {
            let display = state
                .catalog
                .iter()
                .find(|c| Some(c.id) == id)
                .map_or(name.as_str(), |c| c.name.as_str());
            SharedString::from(display)
        })
        .collect::<Vec<_>>();
    window.set_names(slint::ModelRc::new(slint::VecModel::from(names)));
    refresh(window, state, message);
}

fn refresh(window: &SettingsWindow, state: &State, message: &str) {
    let draft = &state.draft;
    let keys = [&draft.accept, &draft.decline]
        .into_iter()
        .chain(
            draft
                .slots
                .iter()
                .flat_map(|slot| [&slot.select, &slot.confirm]),
        )
        .enumerate()
        .map(|(i, key)| {
            if state.target == Some(i) {
                "Listening…".into()
            } else {
                SharedString::from(label(key))
            }
        })
        .collect::<Vec<_>>();
    window.set_keys(slint::ModelRc::new(slint::VecModel::from(keys)));
    let error = draft.validate().err();
    let dirty = draft != &state.saved;
    window.set_dirty(dirty);
    window.set_valid(error.is_none() && state.target.is_none());
    let status = if state.target.is_some() {
        "Press a key or mouse button. Esc cancels."
    } else if let Some(e) = &error {
        e
    } else if message.is_empty() && dirty {
        "Unsaved changes"
    } else {
        message
    };
    window.set_status_message(status.into());
}
fn label(binding: &ShortcutBinding) -> String {
    binding.canonical().replace("MOUSE", "MB")
}
fn settings_focused() -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
    let mut process = 0;
    unsafe {
        GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut process));
    }
    process == std::process::id()
}
fn down(vk: i32) -> bool {
    unsafe { GetAsyncKeyState(vk) < 0 }
}
fn candidates() -> impl Iterator<Item = u32> {
    (0x30..=0x39)
        .chain(0x41..=0x5a)
        .chain(0x70..=0x7b)
        .chain([
            0x09, 0x20, 0x21, 0x22, 0x23, 0x24, 0x25, 0x26, 0x27, 0x28, 0x2d, 0x2e, 0xba, 0xbb,
            0xbc, 0xbd, 0xbe, 0xbf, 0xc0, 0xdb, 0xdc, 0xdd, 0xde,
        ])
        .chain([1, 2, 4, 5, 6])
}
fn candidate_binding(vk: u32) -> Option<String> {
    let mods = [(0x11, "Ctrl"), (0x12, "Alt"), (0x10, "Shift")]
        .into_iter()
        .filter(|(k, _)| down(*k))
        .map(|(_, n)| n)
        .chain(if down(0x5b) || down(0x5c) {
            Some("Win")
        } else {
            None
        })
        .collect::<Vec<_>>();
    let input = match vk {
        1 => "Mouse1".into(),
        2 => "Mouse2".into(),
        4 => "Mouse3".into(),
        5 => "Mouse4".into(),
        6 => "Mouse5".into(),
        0x70..=0x7b => format!("F{}", vk - 0x6f),
        0x30..=0x39 | 0x41..=0x5a => char::from_u32(vk)?.to_string(),
        0x09 => "Tab".into(),
        0x20 => "Space".into(),
        0x21 => "PageUp".into(),
        0x22 => "PageDown".into(),
        0x23 => "End".into(),
        0x24 => "Home".into(),
        0x25 => "Left".into(),
        0x26 => "Up".into(),
        0x27 => "Right".into(),
        0x28 => "Down".into(),
        0x2d => "Insert".into(),
        0x2e => "Delete".into(),
        0xba => "Semicolon".into(),
        0xbb => "Equals".into(),
        0xbc => "Comma".into(),
        0xbd => "Minus".into(),
        0xbe => "Period".into(),
        0xbf => "Slash".into(),
        0xc0 => "Backtick".into(),
        0xdb => "LBracket".into(),
        0xdc => "Backslash".into(),
        0xdd => "RBracket".into(),
        0xde => "Quote".into(),
        _ => return None,
    };
    Some(if mods.is_empty() {
        input
    } else {
        format!("{}+{input}", mods.join("+"))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cancel_restores_last_successful_save() {
        let saved = HotkeyPreferences::from_ready(
            ShortcutBinding::parse("F1").unwrap(),
            ShortcutBinding::parse("F2").unwrap(),
        );
        let mut s = State {
            catalog: Vec::new(),
            owner: HWND::default(),
            draft: saved.clone(),
            saved,
            target: Some(3),
            previous: [false; 256],
        };
        s.draft.slots[0].pick = "Ahri".into();
        s.draft.slots[0].confirm = ShortcutBinding::parse("Ctrl+F1").unwrap();
        s.cancel();
        assert_eq!(s.draft, s.saved);
        assert!(s.target.is_none());
        s.draft.slots[4].ban = "Lux".into();
        s.save(|_| Ok(())).unwrap();
        s.draft.slots[4].ban.clear();
        assert!(s.save(|_| Err(Error::new(E_FAIL, "failed"))).is_err());
        assert_ne!(s.draft, s.saved);
        s.cancel();
        assert_eq!(s.draft.slots[4].ban, "Lux");
    }
    #[test]
    fn labels_mouse() {
        assert_eq!(label(&ShortcutBinding::parse("Mouse4").unwrap()), "MB4");
    }
    #[test]
    fn captures_inputs() {
        assert_eq!(candidate_binding(0x70).as_deref(), Some("F1"));
        assert_eq!(candidate_binding(4).as_deref(), Some("Mouse3"));
        assert_eq!(candidate_binding(5).as_deref(), Some("Mouse4"));
        assert_eq!(candidate_binding(6).as_deref(), Some("Mouse5"));
    }
}
