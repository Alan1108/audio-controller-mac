# Project context

Background for anyone (human or AI assistant) picking up this repo. For installing and using the app, see `README.md`.

## What this is

A personal macOS menu bar audio utility written in Rust with native AppKit (`objc2`). It does:

- output and input device switching
- system volume and mute
- per-app volume (0–150%)
- media controls (play/pause/next/previous, no Now Playing display)
- global hotkeys

Target: Apple Silicon, macOS 14.2+ (process taps). Developed on macOS 27. Built with cargo for personal use; not signed or notarized (ad-hoc signature only).

## Layout

```
crates/audio-core/   Core Audio layer, no UI
  prop.rs            typed AudioObjectGet/SetPropertyData helpers
  device.rs          list/find devices, default device get/set
  volume.rs          volume + mute (VirtualMainVolume, per-channel fallback)
  listener.rs        property-change events (devices, defaults, volume, processes)
  process.rs         audio-producing processes, helpers grouped under their app
  tap.rs             per-app volume via process taps + private aggregate device
crates/media-keys/   synthetic media key events (needs Accessibility)
crates/app/          menu bar app, binary `audioctl-bar`
  main.rs            startup, 50 ms timer (drains audio events + hotkeys)
  state.rs           single main-thread AppState; visible_apps filter
  menu.rs            NSMenu rebuilt in menuNeedsUpdate:, handler class
  slider_view.rs     custom-view rows (sliders, mute, media buttons)
  status_item.rs     status item with the embedded template icon
  config.rs          ~/Library/Application Support/AudioController/config.toml
  hotkeys.rs         global-hotkey wrapper
assets/              logo sources (icon.svg, menubar.svg, banner.html)
bundle/              Info.plist, AppIcon.icns
scripts/bundle.sh    build + wrap in AudioController.app + ad-hoc codesign (--install)
scripts/make-dmg.sh  package the app as target/AudioController-<version>.dmg
docs/banner.png      README banner
```

## Commands

```sh
cargo build --workspace
cargo test --workspace
cargo clippy --workspace --all-targets
scripts/bundle.sh [--install]            # --install quits a running copy first
cargo run -p audio-core --example probe -- list
```

## Design decisions

- **UI is native AppKit via `objc2`**, not Tauri or egui, so the menu looks like the built-in Sound menu. Rows with sliders are custom `NSMenuItem.view`s; target/action lives on a `define_class!` object (`ACHandler`).
- **Core Audio listener callbacks only enqueue events.** The main-thread timer drains them, so AppKit is never touched off the main thread. Cost: up to 50 ms latency.
- **Per-app volume uses Core Audio process taps**, muted at the source, with a private aggregate device (default output as main sub-device) and an IOProc that scales the samples. A tap exists only while an app's gain is not 100%, and is torn down when it returns to 100%.
- **The Apps list shows only apps currently outputting audio, plus apps that already have a gain applied** (`state::visible_apps`). Core Audio otherwise lists every daemon that ever opened an audio session.
- **The app must run as a `.app` bundle.** The System Audio Recording permission reads `NSAudioCaptureUsageDescription` from `Info.plist`. A bare binary works for everything except per-app volume.
- **Global hotkeys use Carbon `RegisterEventHotKey`** (via the `global-hotkey` crate), so they need no Accessibility permission. Media keys do.
- **The menu bar icon is a fixed template image**, dimmed while muted. It does not change with volume level.
- **Call boost**: a call is detected when a configured call app's process reports `IsRunningInput` (the listener watches it). While active, every other app that is outputting audio gets `own gain × boost` (max 1.5), via the same taps. The slider shows the user's own gain, never the boosted value; `config.app_volumes` stores the user's gain.
- **App settings are saved to disk when the menu closes and on quit**, not on every slider move.

## Permissions

| Feature | Permission |
| --- | --- |
| Per-app volume | System Audio Recording |
| Media keys | Accessibility (requested on first media action) |
| Hotkeys | none |

## Status

Implemented and compiling; unit tests pass (pure logic only). Verified on real hardware: device listing, the menu opening with the expected content, the app list filter, app startup. **Not verified end to end:** call boost (needs a real call), per-app taps with real audio, media keys, hotkeys, live device plug/unplug updates, Launch at Login.

Known gaps:
- The menu is not refreshed while it is open (it rebuilds on the next open).
- Clicking mute or a media button inside the menu does not close it.
- Electron-style helper processes whose bundle id ends in `-helper` are not grouped under their parent app.
- If the System Audio Recording permission is denied, a tapped app can go silent instead of reporting an error.

## Conventions

- Commit messages end with a `Co-Authored-By` trailer when Claude authored the change.
- Logo sources live in `assets/`; rendered outputs are committed (`docs/banner.png`, `bundle/AppIcon.icns`, `crates/app/assets/menubar.png`).
- `objc2-*` crates gate APIs behind per-class cargo features; there is no `all` feature. Check the crate's `Cargo.toml` for the feature names.
