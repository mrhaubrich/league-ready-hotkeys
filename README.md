# League Ready Hotkeys

A small Windows tray utility for explicit League Client ready-check actions:

- F1 accepts the active ready check.
- F2 declines the active ready check.
- Keys are captured only while a ready check is active.

The League Client API is a local, unsupported interface. The application must never log or persist the lockfile password, and it must never auto-accept a match.

## Development

Requires the stable Rust MSVC toolchain. Run `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, and `cargo test --all-targets`.

The current foundation parses an LCU lockfile and provides the Windows-only authenticated transport boundary. No credentials are written to disk or included in diagnostics.

For a real read-only connection check, run `league-ready-hotkeys.exe --check-lockfile`. It discovers the running `LeagueClientUx.exe` and adjacent lockfile automatically. An optional lockfile path can still be supplied. A `404` is expected when the client is not attached to a matchmaking queue; it confirms the LCU is reachable.

To validate live ready-check events, run `league-ready-hotkeys.exe --watch-ready-check` before queueing. It waits for the LCU event and prints the sanitized active/response state when a ready check appears.

To validate default global key registration interactively, run `league-ready-hotkeys.exe --check-hotkeys`, press F1 and F2 during the 30-second window, and confirm it prints the corresponding binding. The command temporarily captures both keys globally and releases them when it exits. For the credential-free configured-shortcut safety diagnostic, run `league-ready-hotkeys.exe --check-shortcuts`; it validates the saved pair, rejects a reserved Windows-logo-key binding, temporarily registers and releases F1/F2 plus the configured low-level hooks, and prints a pass/fail result without contacting League.

To validate endpoint routing explicitly, run `league-ready-hotkeys.exe --check-action accept` or `league-ready-hotkeys.exe --check-action decline` while a ready check is visible. The command refuses to send anything unless the live ready-check payload is active; each invocation is an explicit user action.

Startup registration can be validated with `--enable-startup`, `--check-startup`, and `--disable-startup`. These commands use only the current user's `HKCU` Run key and require no administrator rights.

Tray lifecycle can be validated with `--check-tray`; it adds the native tray icon for 30 seconds and removes it on exit.

Notification rendering can be validated without entering a queue with `--check-notification`; it displays the Slint bottom-right prompt for 30 seconds using the persisted Accept and Decline bindings. Run `league-ready-hotkeys.exe --set-bindings Ctrl+Shift+P Mouse4`, then `league-ready-hotkeys.exe --check-notification`, and confirm the Accept button shows three keycaps (`Ctrl`, `Shift`, `P`) while Decline shows an `MB4` keycap. Run `league-ready-hotkeys.exe --check-slint-notification` for the deterministic credential-free lifecycle diagnostic: it updates timer and bindings, suppresses duplicate Accept/Decline action messages, closes the child within one second, and reopens it for a second cycle without contacting League.

The notification countdown uses the LCU ready-check `timer` field. Live contract validation on 2026-08-22 confirmed that the current client reports elapsed seconds from 0 through 12 before closing the endpoint; the UI converts that authoritative value into remaining seconds and a shrinking progress bar.

Shortcut configuration can be inspected with `--check-shortcuts` and changed with `--set-shortcuts F3 F4`. F1/F2 remain the defaults until another pair is saved; duplicate or unsupported keys are rejected.

To configure shortcuts from the app, right-click the tray icon and choose `Configure hotkeys...`. Select `Accept` or `Decline`, then press the desired keyboard combination or mouse button. The pair is validated, saved per user, and reflected by the next notification without restarting the app.

The Slint Fluent-dark settings window can be validated independently with `league-ready-hotkeys.exe --check-settings`; it opens for 60 seconds with native Windows drag, minimize, maximize, and close controls. Changes remain staged until `Save changes`; `Cancel` reloads the persisted bindings.

Arbitrary binding syntax can be validated with `--check-binding Ctrl+Shift+A`, `--check-binding Alt+R`, or `--check-binding Mouse4`.

Low-level keyboard and mouse input hooks can be validated with `--check-input-hook`; press keys and mouse buttons during its 30-second diagnostic window.

Launching the executable without arguments now starts the background utility. It discovers League every two seconds, polls the ready-check state, and registers F1/F2 only while an unanswered ready check is active. Use the tray menu to exit.

## Windows x64 builds and releases

Download the portable ZIP and `SHA256SUMS.txt` from [GitHub Releases](https://github.com/mrhaubrich/league-ready-hotkeys/releases). Keep the extracted `assets\tray-icon.ico` beside the executable in its assets folder. The separate EXE is for updating an existing installation that already has this file.

In PowerShell 7, from the download directory, verify the ZIP before extracting it to a new directory.

```powershell
$zip = 'league-ready-hotkeys-windows-x64.zip'
$hash = (Get-FileHash -Algorithm SHA256 -LiteralPath $zip).Hash
if ("$hash  $zip" -notin (Get-Content SHA256SUMS.txt)) { throw 'Checksum mismatch' }
Expand-Archive -LiteralPath $zip -DestinationPath .\league-ready-hotkeys
.\league-ready-hotkeys\league-ready-hotkeys.exe --check-tray
```

Right-click the icon and choose Exit within 30 seconds. Confirm the icon disappears. Launch the extracted EXE without arguments for normal background use.

### Build locally

Install Rust via rustup and the x64 Visual Studio C++ build tools. Use the native x64 MSVC host with PowerShell 7. Exit any running copy from the build directory first.

```powershell
.\scripts\validate-release.ps1
.\scripts\test-release.ps1
```

The first command checks formatting, runs locked Clippy and tests, builds the optimized executable, checks the PE architecture, and verifies the extracted bundle. The second checks the hashes, starts an offline diagnostic outside the checkout, and tests failure handling. Outputs are under `target/dist` or the configured Cargo target directory's `dist` folder.

### Publish a version

Pull requests and pushes to main or master produce a downloadable Actions artifact named `league-ready-hotkeys-windows-x64`. Download and unpack the artifact to get the EXE, portable ZIP and SHA-256 list. These runs cannot publish releases.

Pushing a stable version tag such as `v1.2.3` runs the same Windows checks. Only after they pass, a separate job verifies both hashes and the tagged commit and publishes a GitHub Release with generated notes and all three files. Visibility follows repository access. Use a new version for each release. Prerelease tags are excluded. An existing release is never overwritten. Inspect any failed upload for a partial draft before retrying.

To publish, replace the example version with the intended unused version and run these commands at the reviewed commit.

```powershell
git tag -a v1.2.3 -m "Release v1.2.3"
git push origin refs/tags/v1.2.3
```
