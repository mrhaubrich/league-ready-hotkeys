#![cfg(windows)]

use crate::lcu::transport::{settings_catalog, Champion};
use crate::shortcuts::{HotkeyPreferences, ShortcutBinding};
use crate::windows::startup::{load_preferences, save_preferences};
use slint::{CloseRequestResponse, ComponentHandle, Model, SharedString, Timer, TimerMode};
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
        color: #cad7df; font-size: 14px; vertical-alignment: center;
    }
    export struct Choice { name:string, initial:string, row:int }
    export component SettingsWindow inherits Window {
        title: "Configure hotkeys"; width: 874px; height: 674px;
        background: #07111b;
        in property<[string]> keys;
        in property<[string]> names;
        in property<string> status-message;
        in property<bool> dirty;
        in property<bool> valid;
        callback capture(int);
        in property<[Choice]> champions;
        in property<[image]> portraits;
        callback request-portrait(int);
        in property<string> catalog-status;
        in property<bool> loading;
        in property<bool> available;
        in-out property<int> choosing: -1;
        callback choose(int,string);
        callback reload();
        callback search(string);
        in property<[string]> roles;
        in property<int> active-role;
        callback switch-role(int);
        callback transfer(bool);
        callback reset();
        callback check-release();
        callback releases();
        in property<bool> checking;
        in property<string> release-status;
        callback save(); callback cancel();
        VerticalBox {
            visible: root.choosing < 0;
            padding: 24px; spacing: 10px;
            HorizontalLayout {
                Text { text: "Ready check"; color: #f0e6d2; font-size: 22px; font-weight: 700; }
                Caption { text: "All profiles   /   Choose a button to rebind"; horizontal-alignment: right; }
            }
            HorizontalLayout { spacing: 12px; height: 40px;
                Caption { text: "Accept"; }
                Button { width: 260px; text: root.keys[0]; accessible-label: "Accept ready check " + self.text; clicked => { root.capture(0); } }
                Caption { text: "Decline"; horizontal-alignment: center; }
                Button { width: 260px; text: root.keys[1]; accessible-label: "Decline ready check " + self.text; clicked => { root.capture(1); } }
            }
            Rectangle { height: 1px; background: #274052; }
            HorizontalLayout { spacing: 14px;
                Text { text: "Champion Select"; color: #f0e6d2; font-size: 22px; font-weight: 700; }
                Caption { text: root.catalog-status + " · Actions disabled"; color: #e4bc70; horizontal-alignment: right; }
                Button {width: 105px; text: "Reload"; enabled: !root.loading; clicked => { root.reload(); }}
            }
            HorizontalLayout { spacing: 6px; height: 34px;
                for role[i] in root.roles: Button { text: role; accessible-label: role + (root.active-role == i ? " active profile" : " profile"); primary: root.active-role == i; clicked => {root.switch-role(i);} }
            }
            Rectangle { height: 50px; background: #102433; border-radius: 6px;
                Caption { x: 14px; width: parent.width - 28px; height: parent.height;
                    text: "Preview only. Shared keys would show intent before your turn and immediately lock in or ban when eligible.\nChoose separate keys for selection and confirmation. Each profile saves its own five slots."; }
            }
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
                    accessible-label: (side == 0 ? "Pick " : "Ban ") + (i + 1) + " " + self.text;
                    text: root.names[i * 2 + side] == "" ? "Choose…" : root.names[i * 2 + side];
                    clicked => { root.search(""); root.choosing = i * 2 + side; }
                }
                Button { horizontal-stretch: 1; text: root.keys[i * 2 + 2]; accessible-label: "Select slot " + (i + 1) + " " + self.text; clicked => { root.capture(i * 2 + 2); } }
                Button { horizontal-stretch: 1; text: root.keys[i * 2 + 3]; accessible-label: "Confirm slot " + (i + 1) + " " + self.text; clicked => { root.capture(i * 2 + 3); } }
            }
            Rectangle { vertical-stretch: 1; }
            HorizontalLayout { spacing: 8px;
                Button { text: "Import…"; clicked => {root.transfer(false);} }
                Button { text: "Export…"; enabled:root.valid; clicked => {root.transfer(true);} }
                Button { text: "Reset all"; clicked => {root.reset();} }
                Caption { horizontal-stretch: 1; horizontal-alignment: right; text: root.release-status; }
                Button { text: root.checking ? "Checking…" : "Check updates"; enabled: !root.checking; clicked => {root.check-release();} }
                Button { text: "Releases"; clicked => {root.releases();} }
            }
            HorizontalBox { spacing: 10px; padding: 0px;
                Caption { text: root.status-message; color: root.valid ? #93dcd2 : #ffad92; horizontal-stretch: 1; }
                Button { text: "Cancel"; clicked => { root.cancel(); } }
                Button { primary: root.dirty && root.valid; text: root.dirty ? "Save changes" : "Saved"; enabled: root.dirty && root.valid; clicked => { root.save(); } }
            }
        }
        if root.choosing >= 0: FocusScope {
            key-pressed(event) => {
                if event.text == Key.Escape { root.choosing = -1; return accept; }
                return reject;
            }
            VerticalLayout {
                padding-left: 180px; padding-right: 180px; padding-top: 32px; padding-bottom: 32px; spacing: 10px;
                Text { color: #f0e6d2; font-size: 21px; text: (Math.mod(root.choosing,2) == 0 ? "Pick" : "Ban") + " · Slot " + (Math.floor(root.choosing / 2) + 1); }
                query := LineEdit { placeholder-text: "Search by name or alias"; accessible-label: "Search champions";
                    accepted => { if root.champions.length == 1 {root.choose(root.choosing,root.champions[0].name);root.choosing = -1;} }
                    edited(value) => {root.search(value);} }
                if root.champions.length == 0: Caption { text: "No matching champions"; }
                ListView {
                    for champion in root.champions: HorizontalLayout {
                        width: parent.width; height: 44px; spacing: 8px;
                        property<int> catalog-row: champion.row;
                        init => {root.request-portrait(self.catalog-row);}
                        changed catalog-row => {root.request-portrait(self.catalog-row);}
                        Rectangle { width: 40px; height: 40px; background: #122a39; border-radius: 6px;
                            Text { text: champion.initial; color: #90e3d4; font-size: 17px; font-weight: 700;
                                horizontal-alignment: center; vertical-alignment: center; }
                            if champion.row < root.portraits.length: Image {
                                source: root.portraits[champion.row]; image-fit: contain;
                            }
                        }
                        Button { text: champion.name; horizontal-stretch: 1;
                            clicked => { root.choose(root.choosing,champion.name); root.choosing = -1; }
                        }
                    }
                }
                HorizontalLayout { spacing: 10px;
                    Button { text: "Clear slot"; clicked => {root.choose(root.choosing,""); root.choosing = -1;} }
                    Button { text: "Back (Esc)"; clicked => {root.choosing = -1;} }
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
    wire_updates(&window);
    wire_actions(&window, &state, save_preferences);
    wire_transfer(&window, &state);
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

fn wire_portraits(window: &SettingsWindow, catalog: &[Champion]) {
    wire_images(window, catalog, |requests, results| {
        crate::lcu::transport::portrait_worker(requests, |id, image| {
            let _ = results.send((id, image));
        })
    });
}

fn wire_images(
    window: &SettingsWindow,
    catalog: &[Champion],
    worker: impl FnOnce(
            std::sync::mpsc::Receiver<i32>,
            tokio::sync::mpsc::UnboundedSender<(i32, image::RgbaImage)>,
        ) + Send
        + 'static,
) {
    let ids: Vec<_> = catalog.iter().map(|c| c.id).collect();
    let portraits = Rc::new(slint::VecModel::from(vec![
        slint::Image::default();
        ids.len()
    ]));
    window.set_portraits(portraits.clone().into());
    let (send, requests) = std::sync::mpsc::channel();
    let (results, mut received) = tokio::sync::mpsc::unbounded_channel();
    std::thread::spawn(move || worker(requests, results));
    let requested = RefCell::new(std::collections::HashSet::new());
    let rows = ids.clone();
    window.on_request_portrait(move |row| {
        if let Some(&id) = rows.get(row as usize) {
            if requested.borrow_mut().insert(id) {
                let _ = send.send(id);
            }
        }
    });
    slint::spawn_local(async move {
        while let Some((id, pixels)) = received.recv().await {
            if let Some(row) = ids.iter().position(|x| *x == id) {
                let buf = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(
                    pixels.as_raw(),
                    pixels.width(),
                    pixels.height(),
                );
                portraits.set_row_data(row, slint::Image::from_rgba8(buf));
            }
        }
    })
    .expect("settings event loop");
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
            let _ = tx.send(settings_catalog());
        });
        let weak = w.as_weak();
        let data = data.clone();
        slint::spawn_local(async move {
            let (catalog, offline) = rx.await.unwrap_or_default();
            let Some(w) = weak.upgrade() else { return };
            let mut state = data.borrow_mut();
            w.set_loading(false);
            w.set_available(!catalog.is_empty());
            w.set_catalog_status(if catalog.is_empty() {
                "Start League and reload".into()
            } else {
                format!(
                    "{} {}",
                    catalog.len(),
                    if offline { "cached" } else { "champions" }
                )
                .into()
            });
            wire_portraits(&w, if offline { &[] } else { &catalog });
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
        if state.target.take().is_some() {
            refresh(&w, &state, "");
        }
        let query = query.trim().to_lowercase();
        let matches = state
            .catalog
            .iter()
            .enumerate()
            .filter(|(_, c)| {
                c.name.to_lowercase().contains(&query) || c.alias.to_lowercase().contains(&query)
            })
            .map(|(row, c)| Choice {
                initial: c.name.chars().take(1).collect::<String>().into(),
                row: row as i32,
                name: c.name.as_str().into(),
            })
            .collect::<Vec<_>>();
        // Request the first viewport even if the list reuses existing rows.
        for choice in matches.iter().take(12) {
            w.invoke_request_portrait(choice.row);
        }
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

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Backup {
    version: u8,
    settings: HotkeyPreferences,
}

fn backup_path(export: bool) -> Option<std::path::PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    use windows::core::{w, PWSTR};
    use windows::Win32::UI::Controls::Dialogs::*;
    let mut buffer = vec![0u16; 32768];
    let mut dialog = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: unsafe { windows::Win32::UI::Input::KeyboardAndMouse::GetActiveWindow() },
        lpstrFilter: w!("Hotkey settings (*.json)\0*.json\0"),
        lpstrDefExt: w!("json"),
        lpstrFile: PWSTR(buffer.as_mut_ptr()),
        nMaxFile: buffer.len() as u32,
        Flags: OFN_EXPLORER
            | OFN_PATHMUSTEXIST
            | OFN_NOCHANGEDIR
            | OFN_DONTADDTORECENT
            | if export {
                OFN_OVERWRITEPROMPT
            } else {
                OFN_FILEMUSTEXIST
            },
        ..Default::default()
    };
    // The dialog is synchronous. Both pointers remain valid until it returns.
    let ok = unsafe {
        if export {
            GetSaveFileNameW(&mut dialog)
        } else {
            GetOpenFileNameW(&mut dialog)
        }
    };
    if !ok.as_bool() {
        return None;
    }
    let len = buffer.iter().position(|v| *v == 0)?;
    Some(std::ffi::OsString::from_wide(&buffer[..len]).into())
}

fn transfer(
    path: &std::path::Path,
    export: bool,
    draft: &mut HotkeyPreferences,
) -> std::result::Result<&'static str, String> {
    if !path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("json"))
    {
        return Err("Choose a .json file.".into());
    }
    if export {
        draft.validate()?;
        let dir = path.parent().ok_or("Choose a folder.")?;
        let mut tmp =
            tempfile::NamedTempFile::new_in(dir).map_err(|_| "Cannot write to this folder.")?;
        serde_json::to_writer_pretty(
            &mut tmp,
            &Backup {
                version: 1,
                settings: draft.clone(),
            },
        )
        .map_err(|_| "Export failed.")?;
        tmp.persist(path).map_err(|_| "Cannot save this file.")?;
        Ok("Settings exported.")
    } else {
        use std::io::Read;
        let mut bytes = vec![];
        std::fs::File::open(path)
            .and_then(|file| file.take(131073).read_to_end(&mut bytes))
            .map_err(|_| "Cannot read this file.")?;
        if bytes.len() > 131072 {
            return Err("Settings file is too large.".into());
        }
        let backup: Backup =
            serde_json::from_slice(&bytes).map_err(|_| "Invalid settings file.")?;
        if backup.version != 1 {
            return Err("Unsupported backup version.".into());
        }
        backup.settings.validate()?;
        *draft = backup.settings;
        Ok("Imported. Save to apply or Cancel to undo.")
    }
}

fn wire_transfer(window: &SettingsWindow, state: &Rc<RefCell<State>>) {
    let weak = window.as_weak();
    let data = state.clone();
    window.on_reset(move || {
        let mut state = data.borrow_mut();
        state.target = None;
        state.draft = super::startup::defaults();
        if let Some(w) = weak.upgrade() {
            restore(
                &w,
                &state,
                "Defaults restored. Save to apply or Cancel to undo.",
            );
        }
    });
    let weak = window.as_weak();
    let data = state.clone();
    window.on_transfer(move |export| {
        let Some(w) = weak.upgrade() else { return };
        data.borrow_mut().target = None;
        let Some(path) = backup_path(export) else {
            refresh(&w, &data.borrow(), "");
            return;
        };
        let mut state = data.borrow_mut();
        match transfer(&path, export, &mut state.draft) {
            Ok(msg) => restore(&w, &state, msg),
            Err(err) => refresh(&w, &state, &err),
        }
    });
}

fn installed_version() -> &'static str {
    option_env!("GITHUB_REF")
        .and_then(|r| r.strip_prefix("refs/tags/v"))
        .unwrap_or(env!("CARGO_PKG_VERSION"))
}
fn compare_release(local: &str, remote: &str) -> Option<String> {
    let current = semver::Version::parse(local).ok()?;
    let latest = semver::Version::parse(remote.strip_prefix('v').unwrap_or(remote)).ok()?;
    Some(if latest > current {
        format!("v{latest} available")
    } else {
        format!("v{current} · Up to date")
    })
}

fn check_release() -> Option<String> {
    #[derive(serde::Deserialize)]
    struct Release {
        tag_name: String,
    }
    // GitHub never receives LCU credentials, settings or account identifiers.
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .ok()?
        .block_on(async {
            let response = reqwest::Client::builder()
                .timeout(Duration::from_secs(8))
                .redirect(reqwest::redirect::Policy::none())
                .build()
                .ok()?
                .get("https://api.github.com/repos/mrhaubrich/league-ready-hotkeys/releases/latest")
                .header(reqwest::header::USER_AGENT, "league-ready-hotkeys")
                .send()
                .await
                .ok()?;
            if response.status() == reqwest::StatusCode::NOT_FOUND {
                return Some("No published release".into());
            }
            let release = response
                .error_for_status()
                .ok()?
                .json::<Release>()
                .await
                .ok()?;
            compare_release(installed_version(), &release.tag_name)
        })
}

fn wire_updates(window: &SettingsWindow) {
    window.set_release_status(format!("v{}", installed_version()).into());
    let weak = window.as_weak();
    window.on_check_release(move || {
        let Some(w) = weak.upgrade() else { return };
        if w.get_checking() {
            return;
        }
        w.set_checking(true);
        let (tx, rx) = tokio::sync::oneshot::channel();
        std::thread::spawn(move || {
            let _ = tx.send(check_release());
        });
        let weak = w.as_weak();
        slint::spawn_local(async move {
            let status = rx
                .await
                .ok()
                .flatten()
                .unwrap_or_else(|| "Check failed · Retry".into());
            if let Some(w) = weak.upgrade() {
                w.set_checking(false);
                w.set_release_status(status.into());
            }
        })
        .expect("settings event loop");
    });
    window.on_releases(|| {
        use windows::core::w;
        use windows::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
        unsafe {
            ShellExecuteW(
                None,
                w!("open"),
                w!("https://github.com/mrhaubrich/league-ready-hotkeys/releases"),
                None,
                None,
                SW_SHOWNORMAL,
            );
        }
    });
}

fn wire_actions(
    window: &SettingsWindow,
    state: &Rc<RefCell<State>>,
    persist: impl Fn(&HotkeyPreferences) -> Result<()> + 'static,
) {
    let weak = window.as_weak();
    let data = state.clone();
    window.set_roles(slint::ModelRc::new(slint::VecModel::from(
        HotkeyPreferences::ROLES.map(SharedString::from).to_vec(),
    )));
    window.on_switch_role(move |index| {
        let mut state = data.borrow_mut();
        state.target = None;
        state.draft.switch_role(index as usize);
        if let Some(w) = weak.upgrade() {
            restore(&w, &state, "");
        }
    });
    let weak = window.as_weak();
    let saving = Rc::clone(state);
    window.on_save(move || {
        let Some(w) = weak.upgrade() else { return };
        let mut state = saving.borrow_mut();
        if state.target.is_some() || state.draft.validate().is_err() {
            return;
        }
        if state.save(&persist).is_err() {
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
    window.set_active_role(state.draft.active_role as i32);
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
    window.set_status_message(
        if status.is_empty() {
            "Tab to navigate · Enter to choose"
        } else {
            status
        }
        .into(),
    );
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
    #[test]
    fn backup_roundtrip_and_bad_import() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("backup.json");
        let mut draft = super::super::startup::defaults();
        draft.slots[0].pick = "Lux".into();
        transfer(&path, true, &mut draft).unwrap();
        draft.slots[0].pick.clear();
        transfer(&path, false, &mut draft).unwrap();
        assert_eq!(draft.slots[0].pick, "Lux");
        let mut bad = draft.clone();
        bad.decline = bad.accept.clone();
        std::fs::write(
            &path,
            serde_json::to_vec(&Backup {
                version: 1,
                settings: bad,
            })
            .unwrap(),
        )
        .unwrap();
        let original = draft.clone();
        assert!(transfer(&path, false, &mut draft).is_err());
        assert_eq!(draft, original);
    }
    #[test]
    fn version_check_is_numeric() {
        assert_eq!(
            compare_release("1.9.0", "v1.10.0").unwrap(),
            "v1.10.0 available"
        );
        assert!(compare_release("2.0.0", "v1.10.0")
            .unwrap()
            .contains("Up to date"));
        assert!(compare_release("1.0.0", "unexpected").is_none());
    }
    #[test]
    #[ignore = "requires GitHub access"]
    fn github_release_check() {
        println!("{}", check_release().expect("GitHub unavailable"));
    }

    #[test]
    #[ignore = "Interactive Windows UI. Run scripts/test-settings.ps1"]
    fn settings_ui_regression() {
        std::env::set_var("SLINT_STYLE", "fluent-dark");
        std::env::set_var("SLINT_BACKEND", "winit-software");
        let screenshots = std::env::var_os("LRH_CAPTURE_SETTINGS").is_some();
        let w = SettingsWindow::new().unwrap();
        let saved = super::super::startup::defaults();
        let persisted = Rc::new(RefCell::new(saved.clone()));
        let output = persisted.clone();
        let (catalog, offline) = if screenshots {
            settings_catalog()
        } else {
            (
                ["Ahri", "Lux", "Olaf"]
                    .iter()
                    .enumerate()
                    .map(|(i, name)| Champion {
                        id: i as i32 + 1,
                        name: name.to_string(),
                        alias: name.to_string(),
                    })
                    .collect(),
                true,
            )
        };
        assert!(
            !catalog.is_empty(),
            "Open League once to populate the local catalog."
        );
        let data = Rc::new(RefCell::new(State {
            catalog,
            owner: HWND::default(),
            draft: saved.clone(),
            saved,
            target: None,
            previous: [false; 256],
        }));
        wire_actions(&w, &data, move |prefs| {
            *output.borrow_mut() = prefs.clone();
            Ok(())
        });
        wire_updates(&w);
        wire_catalog(&w, &data);
        wire_transfer(&w, &data);
        restore(&w, &data.borrow(), "");
        w.set_available(true);
        w.set_catalog_status(
            format!(
                "{} {}",
                data.borrow().catalog.len(),
                if offline { "cached" } else { "champions" }
            )
            .into(),
        );
        assert_eq!(w.get_keys().row_count(), 12);
        assert_eq!(w.get_roles().row_count(), 6);
        assert_eq!(w.get_names().row_count(), 10);
        w.invoke_switch_role(3);
        w.invoke_search("ahR".into());
        assert_eq!(w.get_champions().row_data(0).unwrap().name, "Ahri");
        w.invoke_search("zzznomatch".into());
        assert_eq!(w.get_champions().row_count(), 0);
        w.invoke_choose(0, "Ahri".into());
        w.invoke_choose(1, "Lux".into());
        assert!(w.get_dirty());
        assert_eq!(w.get_names().row_data(1).unwrap(), "Lux");
        w.invoke_switch_role(1);
        assert_eq!(w.get_names().row_data(0).unwrap(), "");
        w.invoke_switch_role(3);
        assert_eq!(w.get_names().row_data(0).unwrap(), "Ahri");
        let key = data.borrow().draft.slots[1].confirm.clone();
        data.borrow_mut().draft.slots[0].confirm = key;
        refresh(&w, &data.borrow(), "");
        assert!(!w.get_valid());
        w.invoke_save();
        assert_eq!(persisted.borrow().active_role, 0);
        w.invoke_cancel();
        assert!(!w.get_dirty());
        assert!(w.get_valid());
        w.invoke_switch_role(3);
        w.invoke_choose(0, "Ahri".into());
        w.invoke_choose(1, "Lux".into());
        w.invoke_save();
        assert_eq!(persisted.borrow().active_role, 3);
        w.invoke_reset();
        assert!(w.get_dirty());
        w.invoke_cancel();
        assert_eq!(w.get_names().row_data(0).unwrap(), "Ahri");
        if screenshots && !offline {
            wire_portraits(&w, &data.borrow().catalog);
        } else if !screenshots {
            wire_images(&w, &data.borrow().catalog, |requests, results| {
                for id in requests {
                    let _ = results.send((id, image::RgbaImage::new(id as u32, 1)));
                }
            });
        }
        w.show().unwrap();
        let weak = w.as_weak();
        Timer::single_shot(Duration::from_millis(550), move || {
            let w = weak.unwrap();
            if screenshots {
                restore(&w, &data.borrow(), "");
                capture_ui(&w, "settings.png");
            }
            w.invoke_search("".into());
            w.set_choosing(2);
        });
        let weak = w.as_weak();
        Timer::single_shot(Duration::from_millis(2200), move || {
            let w = weak.unwrap();
            if screenshots {
                capture_ui(&w, "picker.png");
            }
            slint::quit_event_loop().unwrap();
        });
        slint::run_event_loop().unwrap();
        assert_eq!(w.get_choosing(), 2);
        if !screenshots {
            for i in 0..3 {
                assert_eq!(
                    w.get_portraits().row_data(i).unwrap().size().width,
                    i as u32 + 1
                );
            }
        }
        if screenshots && !offline {
            assert!(w.get_portraits().row_data(0).unwrap().size().width > 0);
        }
    }

    fn capture_ui(w: &SettingsWindow, name: &str) {
        let img = w.window().take_snapshot().unwrap();
        image::save_buffer(
            std::path::Path::new("target").join(name),
            img.as_bytes(),
            img.width(),
            img.height(),
            image::ColorType::Rgba8,
        )
        .unwrap();
    }
}
