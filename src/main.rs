#[cfg(windows)]
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mode = args.get(1).map(String::as_str);
    if mode == Some("--notification-child") {
        if let Err(error) = league_ready_hotkeys::windows::notification::run_child_process() {
            eprintln!("could not run Slint notification child: {error}");
            std::process::exit(1);
        }
        return;
    }
    if mode == Some("--settings-window") {
        let owner = args
            .get(2)
            .and_then(|value| value.parse::<usize>().ok())
            .unwrap_or(0);
        if let Err(error) = league_ready_hotkeys::windows::settings::run_window_process(owner) {
            eprintln!("could not run Slint settings window: {error}");
            std::process::exit(1);
        }
        return;
    }
    if mode == Some("--check-hotkeys") {
        run_hotkey_diagnostic();
        return;
    }
    if mode == Some("--check-tray") {
        run_tray_diagnostic();
        return;
    }
    if mode == Some("--check-notification") {
        run_notification_preview();
        return;
    }
    if mode == Some("--check-slint-notification") {
        run_notification_diagnostic();
        return;
    }
    if mode == Some("--check-settings") {
        run_settings_diagnostic();
        return;
    }
    if mode == Some("--check-shortcuts") {
        run_shortcut_diagnostic();
        return;
    }
    if mode == Some("--check-lcu-worker") {
        run_lcu_worker_diagnostic();
        return;
    }
    if mode == Some("--check-lcu-cache") {
        run_lcu_cache_diagnostic();
        return;
    }
    if mode == Some("--set-shortcuts") {
        let config = league_ready_hotkeys::shortcuts::ShortcutConfig::parse(
            args.get(2).map(String::as_str).unwrap_or_default(),
            args.get(3).map(String::as_str).unwrap_or_default(),
        )
        .unwrap_or_else(|error| {
            eprintln!("invalid shortcuts: {error}");
            std::process::exit(2);
        });
        if let Err(error) = league_ready_hotkeys::windows::startup::save_shortcuts(config) {
            eprintln!("could not save shortcuts: {error}");
            std::process::exit(1);
        }
        println!(
            "shortcuts saved: accept={:?} decline={:?}",
            config.accept, config.decline
        );
        return;
    }
    if mode == Some("--check-binding") {
        let value = args.get(2).map(String::as_str).unwrap_or_default();
        match league_ready_hotkeys::shortcuts::ShortcutBinding::parse(value) {
            Ok(binding) => println!(
                "valid binding: modifiers={:?} input={}",
                binding.modifiers, binding.input
            ),
            Err(error) => {
                eprintln!("invalid binding: {error}");
                std::process::exit(2);
            }
        }
        return;
    }
    if mode == Some("--check-bindings") {
        let (accept, decline) = league_ready_hotkeys::windows::startup::load_bindings();
        println!(
            "bindings loaded: accept={:?}+{} decline={:?}+{}",
            accept.modifiers, accept.input, decline.modifiers, decline.input
        );
        return;
    }
    if mode == Some("--set-bindings") {
        let accept = args.get(2).map(String::as_str).unwrap_or_default();
        let decline = args.get(3).map(String::as_str).unwrap_or_default();
        let _ =
            league_ready_hotkeys::shortcuts::ShortcutBinding::parse(accept).unwrap_or_else(|e| {
                eprintln!("invalid accept binding: {e}");
                std::process::exit(2);
            });
        let _ =
            league_ready_hotkeys::shortcuts::ShortcutBinding::parse(decline).unwrap_or_else(|e| {
                eprintln!("invalid decline binding: {e}");
                std::process::exit(2);
            });
        league_ready_hotkeys::windows::startup::save_bindings(accept, decline).unwrap_or_else(
            |e| {
                eprintln!("could not save bindings: {e}");
                std::process::exit(1);
            },
        );
        println!("bindings saved: accept={accept} decline={decline}");
        return;
    }
    if mode == Some("--check-input-hook") {
        league_ready_hotkeys::windows::input_hooks::run_diagnostic();
        return;
    }
    if matches!(
        mode,
        Some("--check-startup") | Some("--enable-startup") | Some("--disable-startup")
    ) {
        let executable = std::env::current_exe().expect("current executable path");
        let result = match mode {
            Some("--check-startup") => league_ready_hotkeys::windows::startup::is_enabled(),
            Some("--enable-startup") => {
                league_ready_hotkeys::windows::startup::set_enabled(&executable, true).map(|_| true)
            }
            Some("--disable-startup") => {
                league_ready_hotkeys::windows::startup::set_enabled(&executable, false)
                    .map(|_| false)
            }
            _ => unreachable!(),
        };
        match result {
            Ok(enabled) => println!("startup enabled: {enabled}"),
            Err(error) => {
                eprintln!("startup registry operation failed: {error}");
                std::process::exit(1);
            }
        }
        return;
    }
    if mode.is_none() {
        run_background();
        return;
    }
    if !matches!(
        mode,
        Some("--check-lockfile") | Some("--watch-ready-check") | Some("--check-action")
    ) {
        println!("use --check-lockfile, --watch-ready-check, or --check-action accept|decline");
        return;
    }
    let action = if mode == Some("--check-action") {
        args.get(2).map(String::as_str)
    } else {
        None
    };
    if mode == Some("--check-action") && !matches!(action, Some("accept") | Some("decline")) {
        eprintln!("usage: --check-action accept|decline");
        std::process::exit(2);
    }
    let path_arg = if action.is_some() {
        args.get(3)
    } else {
        args.get(2)
    };
    let path = path_arg.cloned().or_else(|| {
        league_ready_hotkeys::lcu::discover_lockfile()
            .ok()
            .map(|path| path.to_string_lossy().into_owned())
    });
    let Some(path) = path else {
        eprintln!("LeagueClientUx.exe is not running or its lockfile is unavailable");
        std::process::exit(1);
    };
    let contents = match std::fs::read_to_string(&path) {
        Ok(contents) => contents,
        Err(error) => {
            eprintln!("could not read lockfile: {error}");
            std::process::exit(1);
        }
    };
    let credentials = match league_ready_hotkeys::lcu::parse_lockfile(&contents) {
        Ok(credentials) => credentials,
        Err(error) => {
            eprintln!("invalid lockfile: {error}");
            std::process::exit(1);
        }
    };
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("create diagnostic runtime");
    let result = runtime.block_on(async {
        let client = league_ready_hotkeys::lcu::transport::LcuClient::new(&credentials)
            .map_err(|error| error.to_string())?;
        if mode == Some("--watch-ready-check") {
            let event = client.next_ready_check_event_with_retry(5).await.map_err(|error| error.to_string())?;
            return Ok(Some(serde_json::json!({"active": event.active, "response": format!("{:?}", event.response)})));
        }
        let ready = client.ready_check().await.map_err(|error| error.to_string())?;
        if let Some(action) = action {
            let state = ready.ok_or_else(|| "no active ready check".to_owned())?;
            if !state.active { return Err("ready check is not active or already answered".to_owned()); }
            match action { "accept" => client.accept().await, "decline" => client.decline().await, _ => unreachable!() }
                .map_err(|error| error.to_string())?;
            return Ok(Some(serde_json::json!({"action": action, "sent": true})));
        }
        Ok(ready.map(|state| serde_json::json!({
            "active": state.active,
            "response": format!("{:?}", state.response),
            "timer": state.timer
        })))
    });
    match result {
        Ok(Some(payload)) if action.is_some() => {
            println!("LCU action sent successfully: {payload}")
        }
        Ok(Some(payload)) => println!("LCU reachable; ready-check response: {payload}"),
        Ok(None) => println!("LCU reachable; no active ready check (HTTP 404)"),
        Err(error) => {
            eprintln!("LCU request failed: {error}");
            std::process::exit(1);
        }
    }
}

#[cfg(windows)]
fn wait_for_background_message(timeout: std::time::Duration) -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{
        MsgWaitForMultipleObjectsEx, MWMO_INPUTAVAILABLE, QS_ALLINPUT,
    };
    let millis = timeout
        .as_nanos()
        .div_ceil(1_000_000)
        .min(u32::MAX as u128 - 1) as u32;
    // INPUTAVAILABLE also observes messages seen by a previous queue probe.
    let result =
        unsafe { MsgWaitForMultipleObjectsEx(None, millis, QS_ALLINPUT, MWMO_INPUTAVAILABLE) };
    result != windows::Win32::Foundation::WAIT_FAILED
}

#[cfg(all(test, windows))]
#[test]
fn queued_message_wakes_even_after_peek() {
    use windows::Win32::UI::WindowsAndMessaging::{
        PeekMessageW, PostThreadMessageW, MSG, PM_NOREMOVE, PM_REMOVE, WM_APP,
    };
    let mut msg = MSG::default();
    unsafe {
        let _ = PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE);
        PostThreadMessageW(
            windows::Win32::System::Threading::GetCurrentThreadId(),
            WM_APP + 80,
            None,
            None,
        )
        .unwrap();
        assert!(PeekMessageW(&mut msg, None, WM_APP + 80, WM_APP + 80, PM_NOREMOVE).as_bool());
    }
    let start = std::time::Instant::now();
    assert!(wait_for_background_message(std::time::Duration::from_secs(
        2
    )));
    assert!(start.elapsed() < std::time::Duration::from_secs(1));
    assert!(unsafe { PeekMessageW(&mut msg, None, WM_APP + 80, WM_APP + 80, PM_REMOVE) }.as_bool());
}

#[cfg(windows)]
fn run_background() {
    use std::time::{Duration, Instant};
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, DispatchMessageW, PeekMessageW, PostMessageW,
        RegisterClassW, CS_HREDRAW, CS_VREDRAW, HWND_MESSAGE, MSG, PM_REMOVE, WM_APP, WM_HOTKEY,
        WM_RBUTTONUP, WNDCLASSW, WS_OVERLAPPED,
    };
    let class_name = windows::core::w!("LeagueReadyHotkeysBackgroundWindow");
    unsafe {
        let _ = RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(tray_wnd_proc),
            hInstance: Default::default(),
            lpszClassName: class_name,
            style: CS_HREDRAW | CS_VREDRAW,
            ..Default::default()
        });
    }
    let owner = unsafe {
        CreateWindowExW(
            Default::default(),
            class_name,
            windows::core::w!("League Ready Hotkeys"),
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
    .unwrap_or_else(|error| {
        eprintln!("could not create background window: {error}");
        std::process::exit(1);
    });
    let icon_path = tray_icon_path();
    let mut tray = league_ready_hotkeys::windows::tray::TrayIcon::with_icon(owner, &icon_path)
        .unwrap_or_else(|error| {
            eprintln!("could not load tray icon: {error}");
            std::process::exit(1);
        });
    if !tray.add() {
        eprintln!("could not add tray icon");
        std::process::exit(1);
    }
    let mut hotkeys = league_ready_hotkeys::windows::hotkeys::HotkeyManager::new(owner);
    let shortcut_config = league_ready_hotkeys::windows::startup::load_shortcuts();
    let (accept_binding, decline_binding) = league_ready_hotkeys::windows::startup::load_bindings();
    let notification = league_ready_hotkeys::windows::notification::ReadyCheckNotification::new(
        owner,
        &accept_binding,
        &decline_binding,
    )
    .unwrap_or_else(|error| {
        eprintln!("could not create notification: {error}");
        std::process::exit(1);
    });
    let mut settings_window: Option<league_ready_hotkeys::windows::settings::HotkeySettings> = None;
    let mut menu_session: Option<league_ready_hotkeys::windows::tray::MenuSession> = None;
    const LCU_WORKER_MESSAGE: u32 = WM_APP + 5;
    league_ready_hotkeys::windows::input_hooks::set_wake_owner(owner);
    let owner_address = owner.0 as usize;
    let mut worker = league_ready_hotkeys::lcu::background::LcuWorker::spawn(move || {
        let owner = HWND(owner_address as *mut std::ffi::c_void);
        unsafe {
            let _ = PostMessageW(owner, LCU_WORKER_MESSAGE, None, None);
        }
    });
    let mut action_gate = league_ready_hotkeys::app::ActionGate::default();
    let mut active = false;
    let mut observed_ready = false;
    let mut custom_hooks_active = false;
    let mut poll_in_flight = false;
    let mut ready_generation = 0_u64;
    let mut pending_action: Option<u64> = None;
    let mut next_poll = Instant::now();
    println!(
        "League Ready Hotkeys running in background; F1/F2 activate only during a ready check"
    );
    'background: loop {
        let mut message = MSG::default();
        while unsafe { PeekMessageW(&mut message, HWND(std::ptr::null_mut()), 0, 0, PM_REMOVE) }
            .as_bool()
        {
            if message.message == WM_APP + 1
                && message.lParam.0 as u32 == WM_RBUTTONUP
                && menu_session.is_none()
            {
                let startup_enabled =
                    league_ready_hotkeys::windows::startup::is_enabled().unwrap_or(false);
                menu_session = league_ready_hotkeys::windows::tray::MenuSession::open(
                    owner,
                    startup_enabled,
                    league_ready_hotkeys::windows::startup::notifications_enabled().unwrap_or(true),
                );
            }
            if message.message == league_ready_hotkeys::windows::tray::MENU_RESULT {
                drop(menu_session.take());
                let command = message.wParam.0 as u32;
                if command == league_ready_hotkeys::windows::tray::MENU_EXIT {
                    break 'background;
                }
                if command == league_ready_hotkeys::windows::tray::MENU_STARTUP {
                    if let Ok(enabled) = league_ready_hotkeys::windows::startup::is_enabled() {
                        let executable = std::env::current_exe().expect("current executable path");
                        let _ = league_ready_hotkeys::windows::startup::set_enabled(
                            &executable,
                            !enabled,
                        );
                    }
                }
                if command == league_ready_hotkeys::windows::tray::MENU_NOTIFICATIONS {
                    if let Ok(enabled) =
                        league_ready_hotkeys::windows::startup::notifications_enabled()
                    {
                        let _ = league_ready_hotkeys::windows::startup::set_notifications_enabled(
                            !enabled,
                        );
                    }
                }
                if command == league_ready_hotkeys::windows::tray::MENU_CONFIGURE_HOTKEYS {
                    if active {
                        league_ready_hotkeys::windows::input_hooks::uninstall();
                        custom_hooks_active = false;
                    }
                    if let Some(window) = settings_window.as_ref() {
                        window.show();
                    } else {
                        match league_ready_hotkeys::windows::settings::HotkeySettings::new(owner) {
                            Ok(window) => settings_window = Some(window),
                            Err(error) => eprintln!("could not create hotkey settings: {error}"),
                        }
                    }
                }
            }
            if message.message == league_ready_hotkeys::windows::settings::SETTINGS_UPDATED {
                let (accept, decline) = league_ready_hotkeys::windows::startup::load_bindings();
                notification.update_bindings(&accept, &decline);
                if active {
                    custom_hooks_active = league_ready_hotkeys::windows::input_hooks::install();
                }
            }
            if message.message == league_ready_hotkeys::windows::settings::SETTINGS_CLOSED {
                settings_window = None;
            }
            if message.message == WM_APP + 2 {
                break 'background;
            }
            if message.message == WM_HOTKEY && active {
                let action = match message.wParam.0 as i32 {
                    league_ready_hotkeys::windows::hotkeys::ACCEPT_HOTKEY_ID => {
                        Some(league_ready_hotkeys::app::HotkeyAction::Accept)
                    }
                    league_ready_hotkeys::windows::hotkeys::DECLINE_HOTKEY_ID => {
                        Some(league_ready_hotkeys::app::HotkeyAction::Decline)
                    }
                    _ => None,
                };
                if let Some(action) = action {
                    submit_background_action(
                        action,
                        ready_generation,
                        &worker,
                        &mut action_gate,
                        &mut pending_action,
                        &mut active,
                        &mut hotkeys,
                        &mut custom_hooks_active,
                        &notification,
                    );
                }
            }
            unsafe {
                DispatchMessageW(&message);
            }
        }
        while let Some(event) = worker.try_recv() {
            match event {
                league_ready_hotkeys::lcu::background::WorkerEvent::PollFinished { ready } => {
                    poll_in_flight = false;
                    let ready = ready.filter(|state| state.active);
                    if let Some(state) = ready.as_ref() {
                        notification.set_timer(state.timer);
                    }
                    if ready.is_some() {
                        if !observed_ready {
                            ready_generation = ready_generation.wrapping_add(1).max(1);
                            action_gate.update_ready_check(true);
                        }
                        observed_ready = true;
                        if pending_action.is_none() && !active {
                            set_ready_controls(
                                true,
                                &mut active,
                                &mut hotkeys,
                                shortcut_config,
                                &mut custom_hooks_active,
                                &notification,
                            );
                        }
                    } else {
                        observed_ready = false;
                        pending_action = None;
                        action_gate.update_ready_check(false);
                        set_ready_controls(
                            false,
                            &mut active,
                            &mut hotkeys,
                            shortcut_config,
                            &mut custom_hooks_active,
                            &notification,
                        );
                    }
                }
                league_ready_hotkeys::lcu::background::WorkerEvent::ReadyCheckEvent { ready } => {
                    let ready = ready.active.then_some(ready);
                    if let Some(state) = ready.as_ref() {
                        notification.set_timer(state.timer);
                    }
                    if ready.is_some() {
                        if !observed_ready {
                            ready_generation = ready_generation.wrapping_add(1).max(1);
                            action_gate.update_ready_check(true);
                        }
                        observed_ready = true;
                        if pending_action.is_none() && !active {
                            set_ready_controls(
                                true,
                                &mut active,
                                &mut hotkeys,
                                shortcut_config,
                                &mut custom_hooks_active,
                                &notification,
                            );
                        }
                    } else {
                        observed_ready = false;
                        pending_action = None;
                        action_gate.update_ready_check(false);
                        set_ready_controls(
                            false,
                            &mut active,
                            &mut hotkeys,
                            shortcut_config,
                            &mut custom_hooks_active,
                            &notification,
                        );
                    }
                }
                league_ready_hotkeys::lcu::background::WorkerEvent::ActionFinished {
                    request_id,
                    succeeded,
                } => {
                    if pending_action == Some(request_id) {
                        next_poll = Instant::now();
                        if !succeeded {
                            eprintln!("explicit LCU action failed");
                            pending_action = None;
                            observed_ready = false;
                            action_gate.update_ready_check(false);
                        }
                    }
                }
            }
        }
        if let Some(requested) = notification.take_action().filter(|_| active) {
            submit_background_action(
                requested,
                ready_generation,
                &worker,
                &mut action_gate,
                &mut pending_action,
                &mut active,
                &mut hotkeys,
                &mut custom_hooks_active,
                &notification,
            );
        }
        if active && custom_hooks_active {
            if let Some(action) = league_ready_hotkeys::windows::input_hooks::take_action() {
                submit_background_action(
                    action,
                    ready_generation,
                    &worker,
                    &mut action_gate,
                    &mut pending_action,
                    &mut active,
                    &mut hotkeys,
                    &mut custom_hooks_active,
                    &notification,
                );
            }
        }
        if !poll_in_flight && Instant::now() >= next_poll {
            next_poll = Instant::now() + Duration::from_secs(2);
            poll_in_flight = worker.request_poll();
            if !poll_in_flight {
                observed_ready = false;
                pending_action = None;
                action_gate.update_ready_check(false);
                set_ready_controls(
                    false,
                    &mut active,
                    &mut hotkeys,
                    shortcut_config,
                    &mut custom_hooks_active,
                    &notification,
                );
            }
        }
        // While a poll is outstanding the previous deadline can already be
        // past. Its completion posts a message; bound recovery if posting fails.
        let timeout = if poll_in_flight {
            Duration::from_secs(2)
        } else {
            next_poll.saturating_duration_since(Instant::now())
        };
        if !wait_for_background_message(timeout) {
            break 'background;
        }
    }
    drop(menu_session);
    set_ready_controls(
        false,
        &mut active,
        &mut hotkeys,
        shortcut_config,
        &mut custom_hooks_active,
        &notification,
    );
    action_gate.update_ready_check(false);
    tray.remove();
    league_ready_hotkeys::windows::input_hooks::set_wake_owner(HWND::default());
    drop(notification);
    worker.shutdown();
    unsafe {
        let _ = DestroyWindow(owner);
    }
    println!("background utility stopped");
}

#[cfg(windows)]
#[allow(clippy::too_many_arguments)]
fn submit_background_action(
    action: league_ready_hotkeys::app::HotkeyAction,
    ready_generation: u64,
    worker: &league_ready_hotkeys::lcu::background::LcuWorker,
    action_gate: &mut league_ready_hotkeys::app::ActionGate,
    pending_action: &mut Option<u64>,
    active: &mut bool,
    hotkeys: &mut league_ready_hotkeys::windows::hotkeys::HotkeyManager,
    custom_hooks_active: &mut bool,
    notification: &league_ready_hotkeys::windows::notification::ReadyCheckNotification,
) {
    if action_gate.begin(action).is_none() {
        return;
    }
    if worker.request_action(ready_generation, action) {
        *pending_action = Some(ready_generation);
        set_ready_controls(
            false,
            active,
            hotkeys,
            league_ready_hotkeys::shortcuts::ShortcutConfig::default(),
            custom_hooks_active,
            notification,
        );
    } else {
        action_gate.update_ready_check(false);
        *pending_action = None;
        set_ready_controls(
            false,
            active,
            hotkeys,
            league_ready_hotkeys::shortcuts::ShortcutConfig::default(),
            custom_hooks_active,
            notification,
        );
    }
}

#[cfg(windows)]
fn set_ready_controls(
    enabled: bool,
    active: &mut bool,
    hotkeys: &mut league_ready_hotkeys::windows::hotkeys::HotkeyManager,
    shortcut_config: league_ready_hotkeys::shortcuts::ShortcutConfig,
    custom_hooks_active: &mut bool,
    notification: &league_ready_hotkeys::windows::notification::ReadyCheckNotification,
) {
    if enabled == *active {
        return;
    }
    *active = enabled;
    let _ = hotkeys.set_enabled_with_config(enabled, shortcut_config);
    if enabled {
        *custom_hooks_active = league_ready_hotkeys::windows::input_hooks::install();
    } else {
        league_ready_hotkeys::windows::input_hooks::uninstall();
        *custom_hooks_active = false;
    }
    notification.set_active(
        enabled && league_ready_hotkeys::windows::startup::notifications_enabled().unwrap_or(true),
    );
}

#[cfg(windows)]
fn run_lcu_worker_diagnostic() {
    match league_ready_hotkeys::lcu::background::run_stalled_transport_diagnostic() {
        Ok(result) => println!(
            "LCU worker diagnostic passed: submission={}us stalled-response={}ms caller-progress-iterations={}",
            result.submission_latency.as_micros(),
            result.response_latency.as_millis(),
            result.ui_iterations
        ),
        Err(error) => {
            eprintln!("LCU worker diagnostic failed: {error}");
            std::process::exit(1);
        }
    }
}

#[cfg(windows)]
fn run_lcu_cache_diagnostic() {
    match league_ready_hotkeys::lcu::background::run_cache_diagnostic() {
        Ok(result) => println!(
            "LCU cache diagnostic passed: client-builds={} cache-reuses={}",
            result.client_builds, result.cache_reuses
        ),
        Err(error) => {
            eprintln!("LCU cache diagnostic failed: {error}");
            std::process::exit(1);
        }
    }
}

#[cfg(windows)]
fn run_notification_diagnostic() {
    use std::time::{Duration, Instant};
    use windows::Win32::Foundation::HWND;
    let (accept_binding, decline_binding) = league_ready_hotkeys::windows::startup::load_bindings();
    let notification = league_ready_hotkeys::windows::notification::ReadyCheckNotification::new(
        HWND(std::ptr::null_mut()),
        &accept_binding,
        &decline_binding,
    )
    .unwrap_or_else(|error| {
        eprintln!("could not create notification: {error}");
        std::process::exit(1);
    });
    for expected in [
        league_ready_hotkeys::app::HotkeyAction::Accept,
        league_ready_hotkeys::app::HotkeyAction::Decline,
    ] {
        notification.set_timer(0.0);
        notification.set_active(true);
        println!(
            "Slint notification opened for {expected:?}; exercising timer, binding update, and action IPC without League"
        );
        let started = Instant::now();
        let deadline = started + Duration::from_secs(10);
        let mut updated_bindings = false;
        let mut requested_action = false;
        let received = loop {
            let elapsed = started.elapsed().as_secs_f32();
            notification.set_timer(elapsed);
            if !updated_bindings && elapsed >= 2.0 {
                notification.update_bindings(&accept_binding, &decline_binding);
                updated_bindings = true;
            }
            if !requested_action && elapsed >= 3.0 {
                notification.request_diagnostic_action(expected);
                notification.request_diagnostic_action(expected);
                requested_action = true;
            }
            if let Some(action) = notification.take_action() {
                break Some(action);
            }
            if Instant::now() >= deadline {
                break None;
            }
            std::thread::sleep(Duration::from_millis(25));
        };
        notification.set_active(false);
        if notification
            .wait_for_diagnostic_stop()
            .is_none_or(|duration| duration > Duration::from_secs(1))
        {
            eprintln!("notification child exceeded the one-second shutdown bound");
            std::process::exit(1);
        }
        if received != Some(expected) {
            eprintln!("expected {expected:?}, received {received:?}");
            std::process::exit(1);
        }
        println!("received exactly one {expected:?}; child stopped cleanly");
        std::thread::sleep(Duration::from_millis(250));
    }
    println!("Slint notification diagnostic passed: update, Accept, close, reopen, Decline, close");
}

#[cfg(windows)]
fn run_notification_preview() {
    use std::time::{Duration, Instant};
    use windows::Win32::Foundation::HWND;

    let (accept, decline) = league_ready_hotkeys::windows::startup::load_bindings();
    let notification = league_ready_hotkeys::windows::notification::ReadyCheckNotification::new(
        HWND(std::ptr::null_mut()),
        &accept,
        &decline,
    )
    .unwrap_or_else(|error| {
        eprintln!("could not create notification preview: {error}");
        std::process::exit(1);
    });
    notification.set_active(true);
    println!("Slint notification preview active for 30 seconds; no League action will be sent");
    let started = Instant::now();
    while started.elapsed() < Duration::from_secs(30) {
        notification.set_timer(started.elapsed().as_secs_f32());
        std::thread::sleep(Duration::from_millis(100));
    }
    notification.set_active(false);
    println!("Slint notification preview complete; child stopped");
}

#[cfg(windows)]
fn run_settings_diagnostic() {
    use std::time::{Duration, Instant};
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, DispatchMessageW, PeekMessageW, RegisterClassW, CS_HREDRAW,
        CS_VREDRAW, HWND_MESSAGE, MSG, PM_REMOVE, WNDCLASSW, WS_OVERLAPPED,
    };
    let class_name = windows::core::w!("LeagueReadyHotkeysSettingsDiagnostic");
    unsafe {
        let _ = RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(tray_wnd_proc),
            hInstance: Default::default(),
            lpszClassName: class_name,
            style: CS_HREDRAW | CS_VREDRAW,
            ..Default::default()
        });
    }
    let owner = unsafe {
        CreateWindowExW(
            Default::default(),
            class_name,
            windows::core::w!("League Ready Hotkeys"),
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
    .unwrap_or_else(|error| {
        eprintln!("could not create settings diagnostic owner: {error}");
        std::process::exit(1);
    });
    let settings = league_ready_hotkeys::windows::settings::HotkeySettings::new(owner)
        .unwrap_or_else(|error| {
            eprintln!("could not create settings window: {error}");
            std::process::exit(1);
        });
    println!("settings diagnostic active for 60 seconds");
    let deadline = Instant::now() + Duration::from_secs(60);
    while Instant::now() < deadline {
        let mut message = MSG::default();
        while unsafe { PeekMessageW(&mut message, HWND(std::ptr::null_mut()), 0, 0, PM_REMOVE) }
            .as_bool()
        {
            unsafe {
                DispatchMessageW(&message);
            }
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    drop(settings);
    unsafe {
        let _ = DestroyWindow(owner);
    }
    println!("settings diagnostic complete");
}

#[cfg(windows)]
fn tray_icon_path() -> std::path::PathBuf {
    let relative = std::path::Path::new("assets\\tray-icon.ico");
    let mut candidates = vec![relative.to_path_buf()];
    if let Ok(executable) = std::env::current_exe() {
        if let Some(bin_dir) = executable.parent() {
            candidates.push(bin_dir.join(relative));
            if let Some(project_dir) = bin_dir.parent().and_then(|p| p.parent()) {
                candidates.push(project_dir.join(relative));
            }
        }
    }
    candidates
        .into_iter()
        .find(|path| path.is_file())
        .unwrap_or_else(|| relative.to_path_buf())
}

#[cfg(windows)]
fn run_hotkey_diagnostic() {
    use std::time::{Duration, Instant};
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{PeekMessageW, MSG, PM_REMOVE, WM_HOTKEY};
    let mut manager =
        league_ready_hotkeys::windows::hotkeys::HotkeyManager::new(HWND(std::ptr::null_mut()));
    if let Err(error) = manager.set_enabled(true) {
        eprintln!("could not register F1/F2: {error}");
        std::process::exit(1);
    }
    println!("F1/F2 diagnostic active for 30 seconds; press either key (they are temporarily captured globally)");
    let deadline = Instant::now() + Duration::from_secs(30);
    while Instant::now() < deadline {
        let mut message = MSG::default();
        while unsafe { PeekMessageW(&mut message, HWND(std::ptr::null_mut()), 0, 0, PM_REMOVE) }
            .as_bool()
        {
            if message.message == WM_HOTKEY {
                match message.wParam.0 as i32 {
                    league_ready_hotkeys::windows::hotkeys::ACCEPT_HOTKEY_ID => {
                        println!("received F1 (accept binding)")
                    }
                    league_ready_hotkeys::windows::hotkeys::DECLINE_HOTKEY_ID => {
                        println!("received F2 (decline binding)")
                    }
                    _ => println!("received unknown hotkey id {}", message.wParam.0),
                }
            }
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    println!("F1/F2 diagnostic complete; bindings released");
}

#[cfg(windows)]
fn run_shortcut_diagnostic() {
    use windows::Win32::Foundation::HWND;

    let (accept, decline) = league_ready_hotkeys::windows::startup::load_bindings();
    if league_ready_hotkeys::shortcuts::ShortcutBindings::new(accept.clone(), decline.clone())
        .is_err()
    {
        eprintln!("configured bindings collide; diagnostic refused to register them");
        std::process::exit(1);
    }
    if league_ready_hotkeys::shortcuts::ShortcutBinding::parse("Win+F3").is_ok() {
        eprintln!("reserved-key validation failed");
        std::process::exit(1);
    }

    let mut manager =
        league_ready_hotkeys::windows::hotkeys::HotkeyManager::new(HWND(std::ptr::null_mut()));
    if let Err(error) = manager.set_enabled(true) {
        eprintln!("could not register temporary F1/F2 diagnostic bindings: {error}");
        std::process::exit(1);
    }
    if !manager.is_enabled() {
        eprintln!("registration state did not become active");
        std::process::exit(1);
    }
    if let Err(error) = manager.set_enabled(false) {
        eprintln!("could not release temporary diagnostic bindings: {error}");
        std::process::exit(1);
    }
    if manager.is_enabled() {
        eprintln!("cleanup state remained active");
        std::process::exit(1);
    }
    let hook_types = league_ready_hotkeys::windows::input_hooks::check_registration_lifecycle()
        .unwrap_or_else(|error| {
            eprintln!("configured input hook diagnostic failed: {error}");
            std::process::exit(1);
        });
    println!(
        "shortcut diagnostic passed: accept={} decline={}; reserved Win bindings rejected; configured hooks keyboard={} mouse={} replaced and released",
        accept.canonical(),
        decline.canonical(),
        hook_types.0,
        hook_types.1
    );
}

#[cfg(windows)]
fn run_tray_diagnostic() {
    use std::time::{Duration, Instant};
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, PeekMessageW, RegisterClassW, CS_HREDRAW, CS_VREDRAW,
        HWND_MESSAGE, MSG, PM_REMOVE, WM_APP, WM_RBUTTONUP, WNDCLASSW, WS_OVERLAPPED,
    };
    let class_name = windows::core::w!("LeagueReadyHotkeysTrayWindow");
    unsafe {
        let _ = RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(tray_wnd_proc),
            hInstance: Default::default(),
            lpszClassName: class_name,
            style: CS_HREDRAW | CS_VREDRAW,
            ..Default::default()
        });
    }
    let owner = unsafe {
        CreateWindowExW(
            Default::default(),
            class_name,
            windows::core::w!("League Ready Hotkeys"),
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
    .unwrap_or_else(|error| {
        eprintln!("could not create tray message window: {error}");
        std::process::exit(1);
    });
    let icon_path = std::path::Path::new("assets\\tray-icon.ico");
    let mut tray = league_ready_hotkeys::windows::tray::TrayIcon::with_icon(owner, icon_path)
        .unwrap_or_else(|error| {
            eprintln!("could not load tray icon: {error}");
            std::process::exit(1);
        });
    if !tray.add() {
        eprintln!("could not add tray icon");
        std::process::exit(1);
    }
    println!("tray icon active for 30 seconds; right-click it to open the menu");
    let deadline = Instant::now() + Duration::from_secs(30);
    'tray: while Instant::now() < deadline {
        let mut message = MSG::default();
        while unsafe { PeekMessageW(&mut message, HWND(std::ptr::null_mut()), 0, 0, PM_REMOVE) }
            .as_bool()
        {
            if message.message == WM_APP + 2 {
                break 'tray;
            }
            if message.message == WM_APP + 1 {
                println!(
                    "tray callback received: event={} expected={}",
                    message.lParam.0, WM_RBUTTONUP
                );
                if message.lParam.0 as u32 == WM_RBUTTONUP
                    && tray.show_menu(
                        league_ready_hotkeys::windows::startup::is_enabled().unwrap_or(false),
                        league_ready_hotkeys::windows::startup::notifications_enabled()
                            .unwrap_or(true),
                    ) == league_ready_hotkeys::windows::tray::MENU_EXIT
                {
                    break 'tray;
                }
            }
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    tray.remove();
    unsafe {
        let _ = DestroyWindow(owner);
    }
    println!("tray icon removed");
}

#[cfg(windows)]
unsafe extern "system" fn tray_wnd_proc(
    hwnd: windows::Win32::Foundation::HWND,
    message: u32,
    wparam: windows::Win32::Foundation::WPARAM,
    lparam: windows::Win32::Foundation::LPARAM,
) -> windows::Win32::Foundation::LRESULT {
    if message == league_ready_hotkeys::windows::tray::TRAY_MESSAGE {
        let _ = windows::Win32::UI::WindowsAndMessaging::PostMessageW(
            hwnd,
            windows::Win32::UI::WindowsAndMessaging::WM_APP + 1,
            wparam,
            lparam,
        );
    }
    windows::Win32::UI::WindowsAndMessaging::DefWindowProcW(hwnd, message, wparam, lparam)
}

#[cfg(not(windows))]
fn main() {
    eprintln!("league-ready-hotkeys is supported on Windows only");
}
