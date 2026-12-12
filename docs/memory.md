# Memory

A running log of decisions, findings and lessons that are not obvious from the code. Newest entries at the bottom. Add to it when something surprising is learned.

## Decisions

- **2026-12-11**: Built as a menu bar app with native AppKit (`objc2`). Per-app volume is included in v1 and implemented with process taps. Media control is play/pause/next/previous only. Install is personal use via cargo plus a local `.app` bundle.
- **2026-12-11**: Work was split across parallel agents by file ownership (`listener.rs` + `process.rs`, `tap.rs`, media keys + config + hotkeys, the menu UI) against API stubs committed first. That avoided merge conflicts.

## Findings

- **2026-12-11**: Call boost was requested because macOS ducks other audio when a call app (WhatsApp) uses the mic and the call gets louder. Unknown: whether the system's ducking is applied before or after our tap gain, so boosting may not fully compensate. Test with a real call. Avoiding Bluetooth call mode (set Input to the MacBook mic, keep headphones as Output) is a separate fix that works without the app changes.

- The user's default output is **eqMac**, a virtual audio driver ("External Headphones (eqMac)"). Per-app taps use it as their main sub-device, so audio also passes through eqMac's own processing. Not yet tested with taps.
- `list_audio_apps()` returns every process Core Audio knows about, including daemons (`CoreSpeech`, `audiomxd`, `assistantd`, ...). The UI filters to apps with `running_output`, plus apps that already have a gain applied.
- `AudioHardwareService`'s `VirtualMainVolume` (`'vmvc'`) is not exported by the `objc2-core-audio` bindings, so it is defined by hand in `prop.rs`.
- `objc2-app-kit` and `objc2-foundation` 0.3 have no `all` feature; some classes need feature flags and some are on by default.
- `SMAppService` (Launch at Login) is called through `msg_send!` with the framework linked directly, because no `objc2-service-management` crate was available.
- Logo assets are rendered with headless Chrome (`--screenshot`, `--default-background-color=00000000` for transparency, `--virtual-time-budget` so the web font loads). No `rsvg-convert` or ImageMagick on this machine. `.icns` is built with `sips` + `iconutil`.

- DMG window styling is done with Finder AppleScript (no `create-dmg`/`dmgbuild` installed): background as a 1x+2x multi-resolution TIFF from `tiffutil -cathidpicheck`, window content 660x400, icons at (165,190) and (495,190). Finder deletes `.VolumeIcon.icns` if it is present while the window is scripted, so the volume icon is copied afterwards. `hdiutil` prints deprecation warnings (it still works). Icon labels follow the system appearance (black in light mode, white in dark mode), so the background is a mid-tone purple that keeps both readable.

## Incidents

- **2026-12-11**: The user reported the menu opening and closing instantly on every click after the logo change. It could not be reproduced: programmatic clicks on the bare binary and on the bundled app both stayed open, even with the icon updated every 100 ms. The user reinstalled and it worked. Suspected cause: a stale copy of the app was running when `--install` replaced the bundle. `bundle.sh --install` now quits a running copy first.

## Testing notes

- A GUI click cannot be driven reliably from the terminal here: the display sleeps, and System Events exposes no menu bars for this app. A temporary in-app debug hook that called `performClick` on the status button was used to open the menu programmatically (not committed).
- Do not run `--install` or kill the app while the user is using it; stop only processes you started.

## Open items

- Test call boost with a real WhatsApp call (does the boost undo the ducking? is 1.5× enough?).
- Test per-app volume end to end with real audio and the System Audio Recording permission.
- Test media keys, hotkeys and device hot-plug updates.
- Decide whether to refresh the menu while it is open, and whether mute/media clicks should close it.
