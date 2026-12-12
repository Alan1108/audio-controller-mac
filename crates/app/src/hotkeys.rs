//! Global hotkeys via the `global-hotkey` crate.
use crate::config::HotkeysConfig;
use global_hotkey::hotkey::HotKey;
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use std::collections::HashMap;
use std::str::FromStr;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    VolumeUp,
    VolumeDown,
    ToggleMute,
    PlayPause,
    Next,
    Previous,
    CycleOutput,
}

/// Parse strings like "Ctrl+Alt+Up". Modifiers: Ctrl|Control, Alt|Option,
/// Cmd|Super|Command|Meta, Shift (case-insensitive); keys: A-Z, 0-9, arrows, Space, F1-F12, ...
pub fn parse_hotkey(s: &str) -> Result<HotKey, String> {
    HotKey::from_str(s.trim()).map_err(|e| format!("invalid hotkey {s:?}: {e}"))
}

/// Owns the registered hotkeys. Keep alive for as long as hotkeys should work.
pub struct Hotkeys {
    // Held to keep registrations alive; unregisters on drop.
    _manager: GlobalHotKeyManager,
    map: HashMap<u32, Action>,
}

impl Hotkeys {
    /// Register all configured hotkeys. MUST be called on the main thread (macOS requires
    /// the manager to be created there, and the main run loop must be running for events).
    /// Invalid or unregistrable individual hotkeys are logged and skipped; only a failure to
    /// create the manager is an error.
    pub fn register(cfg: &HotkeysConfig) -> Result<Hotkeys, String> {
        let manager = GlobalHotKeyManager::new().map_err(|e| format!("hotkey manager: {e}"))?;
        let entries = [
            (&cfg.volume_up, Action::VolumeUp),
            (&cfg.volume_down, Action::VolumeDown),
            (&cfg.toggle_mute, Action::ToggleMute),
            (&cfg.play_pause, Action::PlayPause),
            (&cfg.next, Action::Next),
            (&cfg.previous, Action::Previous),
            (&cfg.cycle_output, Action::CycleOutput),
        ];
        let mut map = HashMap::new();
        for (s, action) in entries {
            let hk = match parse_hotkey(s) {
                Ok(hk) => hk,
                Err(e) => {
                    log::warn!("hotkeys: {action:?}: {e}; skipped");
                    continue;
                }
            };
            if let Err(e) = manager.register(hk) {
                log::warn!("hotkeys: {action:?} ({s}): register failed: {e}; skipped");
                continue;
            }
            map.insert(hk.id(), action);
        }
        Ok(Hotkeys { _manager: manager, map })
    }

    /// Drain pending hotkey events and return the first key-press Action found, if any.
    /// Non-blocking. Call periodically (e.g. from a timer on the main run loop).
    pub fn poll(&self) -> Option<Action> {
        let rx = GlobalHotKeyEvent::receiver();
        while let Ok(ev) = rx.try_recv() {
            if ev.state() == HotKeyState::Pressed {
                if let Some(a) = self.map.get(&ev.id()) {
                    return Some(*a);
                }
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use global_hotkey::hotkey::{Code, Modifiers};

    #[test]
    fn parses_defaults() {
        let hk = parse_hotkey("Ctrl+Alt+Up").unwrap();
        assert_eq!(hk, HotKey::new(Some(Modifiers::CONTROL | Modifiers::ALT), Code::ArrowUp));
        assert_eq!(parse_hotkey("Ctrl+Alt+Space").unwrap().key, Code::Space);
        assert_eq!(parse_hotkey("Ctrl+Alt+M").unwrap().key, Code::KeyM);
    }

    #[test]
    fn aliases() {
        assert_eq!(parse_hotkey("Control+Option+O").unwrap(), parse_hotkey("Ctrl+Alt+O").unwrap());
        let a = parse_hotkey("Cmd+Shift+F5").unwrap();
        assert_eq!(a.mods, Modifiers::META | Modifiers::SHIFT);
        assert_eq!(a.key, Code::F5);
        assert_eq!(parse_hotkey("Super+1").unwrap(), parse_hotkey("Command+1").unwrap());
    }

    #[test]
    fn bad() {
        assert!(parse_hotkey("").is_err());
        assert!(parse_hotkey("Ctrl+Alt+Bogus").is_err());
        assert!(parse_hotkey("Ctrl+Alt").is_err());
    }
}
