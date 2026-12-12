<p align="center">
  <img src="docs/banner.png" alt="Audio Controller" width="100%">
</p>

# Audio Controller for macOS

A menu bar audio utility written in Rust with native AppKit (`objc2`). It sits in the menu bar and gives you:

- **Output and input device switching**, with a live list that updates when you plug in or remove devices.
- **System volume and mute** sliders for the current output and input.
- **Per-app volume** (0–150%, with per-app mute), using Core Audio process taps.
- **Media controls**: previous, play/pause and next.
- **Global hotkeys** for volume, mute, media and cycling through favourite outputs.

## Requirements

- macOS 14.2 or later. Process taps, which per-app volume uses, were added in 14.2. It is developed on Apple Silicon with macOS 27.
- Rust (stable). Install it with `brew install rustup && rustup default stable`, or from <https://rustup.rs>.
- Xcode Command Line Tools: `xcode-select --install`. They provide `codesign` and the linker.

## Install

```sh
git clone https://github.com/Alan1108/audio-controller-mac.git
cd audio-controller-mac
scripts/bundle.sh --install     # builds, creates AudioController.app, ad-hoc signs, copies to /Applications
open /Applications/AudioController.app
```

### Disk image (.dmg)

```sh
scripts/make-dmg.sh      # writes target/AudioController-<version>.dmg
```

The window has a themed background with an arrow from the app to the Applications shortcut. The layout is set through Finder, so run the script from a logged-in desktop session; macOS may ask once to let your terminal control Finder. Open the DMG and drag **Audio Controller** onto the Applications shortcut. The app is only ad-hoc signed, not notarized, so on another Mac Gatekeeper will refuse to open it at first: right-click the app, choose **Open**, and confirm (or allow it under System Settings → Privacy & Security). `hdiutil` prints a deprecation warning while building; it still works.

Without `--install`, the script leaves the app at `target/AudioController.app`, and you can run `open target/AudioController.app`.

The app must run **as a `.app` bundle**. The "System Audio Recording" permission that per-app volume needs is only requested for bundled apps, because it reads `NSAudioCaptureUsageDescription` from `bundle/Info.plist`. Running the bare binary with `cargo run` works for everything else, but per-app volume will not get permission.

### Start at login

Use **Launch at Login** in the app's menu. You can also add it under System Settings → General → Login Items.

## Permissions

macOS asks for these the first time each feature is used:

| Feature | Permission | Where to grant it |
| --- | --- | --- |
| Per-app volume | System Audio Recording | System Settings → Privacy & Security → Screen & System Audio Recording |
| Media keys (play/pause/next/previous) | Accessibility | System Settings → Privacy & Security → Accessibility |
| Global hotkeys | None (they use Carbon `RegisterEventHotKey`) | |

If the System Audio Recording permission is denied, a tapped app can go **silent** rather than show an error. Grant the permission and move the app's slider again. Setting the slider back to 100% removes the tap.

Because the app is ad-hoc signed, macOS may ask for the permissions again after you rebuild it. Remove the old entry in System Settings and grant it again if that happens.

## Using it

Click the speaker icon in the menu bar:

- **Output / Input**: the slider and mute button control the current device. Click a device to make it the default.
- **Apps**: only apps that are playing audio right now (or that already have a volume change applied), each with a 0–150% slider and a mute button. Settings are remembered per app (by bundle id) and reapplied when the app comes back.
- **Call boost**: when a call app (WhatsApp, FaceTime, Zoom, Teams, Slack, Discord, Skype, Webex by default) is using the microphone, macOS lowers all other audio. The app then raises the other playing apps by up to 1.5× on top of their own slider, shows "Call active: boosting other apps" in the Apps section, and restores them when the call ends. Boosted apps go through a tap, so it needs the System Audio Recording permission. This is experimental: it has not been tested with a real call, and the system's ducking may be applied after the boost.
- **Media**: ⏮ ⏯ ⏭.
- **Open Config…**, **Launch at Login**, **Quit**.

### Hotkeys (defaults)

| Action | Keys |
| --- | --- |
| Volume up / down | `Ctrl+Alt+Up` / `Ctrl+Alt+Down` |
| Toggle mute | `Ctrl+Alt+M` |
| Play/pause | `Ctrl+Alt+Space` |
| Next / previous | `Ctrl+Alt+Right` / `Ctrl+Alt+Left` |
| Cycle through favourite outputs | `Ctrl+Alt+O` |

### Configuration

`~/Library/Application Support/AudioController/config.toml`, created on first launch. Restart the app after editing it.

```toml
volume_step = 0.0625

[hotkeys]
volume_up = "Ctrl+Alt+Up"
volume_down = "Ctrl+Alt+Down"
toggle_mute = "Ctrl+Alt+M"
play_pause = "Ctrl+Alt+Space"
next = "Ctrl+Alt+Right"
previous = "Ctrl+Alt+Left"
cycle_output = "Ctrl+Alt+O"

[favorites]
outputs = ["MacBook Pro Speakers", "AirPods Pro"]   # device names used by cycle_output

[call_boost]
enabled = true
boost = 1.5                                          # 1.0 to 1.5
apps = ["net.whatsapp.WhatsApp", "us.zoom.xos"]      # bundle ids that count as call apps

[app_volumes]                                        # written by the app
"com.spotify.client" = 0.6
```

Modifier names accepted in hotkeys: `Ctrl`/`Control`, `Alt`/`Option`, `Cmd`/`Command`/`Super`, `Shift`. An invalid hotkey is logged and skipped.

## Command-line probe

A small debugging tool talks to Core Audio directly, without the UI:

```sh
cargo run -p audio-core --example probe -- list
cargo run -p audio-core --example probe -- set-output "MacBook Pro Speakers"
cargo run -p audio-core --example probe -- set-input "MacBook Pro Microphone"
cargo run -p audio-core --example probe -- volume 0.3
cargo run -p audio-core --example probe -- mute        # or: unmute
```

Other examples: `watch` prints audio apps and live Core Audio events; `tap_probe <bundle-id> <gain>` applies a per-app gain for 10 seconds (it needs the permission above).

## Project layout

```
crates/
  audio-core/   Core Audio layer: devices, volume/mute, listeners, process list, per-app taps
  media-keys/   Synthetic media key events
  app/          Menu bar app (binary: audioctl-bar), config and hotkeys
bundle/Info.plist   LSUIElement (no Dock icon) and the audio capture usage string
bundle/AppIcon.icns App icon, generated from assets/icon.svg
assets/             Logo sources: icon.svg, menubar.svg (template icon), banner.html (README banner), dmg-background.html (+ rendered .png/@2x.png for the DMG window)
docs/banner.png     README banner, rendered from assets/banner.html
scripts/bundle.sh   Builds and signs AudioController.app
scripts/make-dmg.sh Packages it as target/AudioController-<version>.dmg
```

The menu bar icon is `crates/app/assets/menubar.png`, a 40×40 black-on-transparent template image that macOS tints for light and dark menu bars. It is dimmed while the output is muted.

## Development

```sh
cargo build --workspace
cargo test --workspace
cargo clippy --workspace --all-targets
scripts/bundle.sh && open target/AudioController.app
```

Logs go through the `log` crate. To see them, run `target/AudioController.app/Contents/MacOS/audioctl-bar` from a terminal.

## Troubleshooting

- **Per-app slider has no effect, or the app goes silent**: check the System Audio Recording permission above. Quit and reopen the app after granting it.
- **Leftover devices in Audio MIDI Setup**: the app's taps use private aggregate devices, which the app removes on quit. If the app is killed with `kill -9`, macOS normally cleans them up when the process dies. Restarting `coreaudiod` (`sudo killall coreaudiod`) removes any that remain.
- **Virtual audio drivers (e.g. eqMac)**: per-app volume plays through the current default output, so audio goes through the virtual device's own processing too. Volume sliders only work on devices that expose volume control.
- **Media keys do nothing**: grant Accessibility permission, then restart the app.
