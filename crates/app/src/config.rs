//! Persistent user configuration (TOML) at `~/Library/Application Support/AudioController/config.toml`.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct HotkeysConfig {
    pub volume_up: String,
    pub volume_down: String,
    pub toggle_mute: String,
    pub play_pause: String,
    pub next: String,
    pub previous: String,
    pub cycle_output: String,
}

impl Default for HotkeysConfig {
    fn default() -> Self {
        Self {
            volume_up: "Ctrl+Alt+Up".into(),
            volume_down: "Ctrl+Alt+Down".into(),
            toggle_mute: "Ctrl+Alt+M".into(),
            play_pause: "Ctrl+Alt+Space".into(),
            next: "Ctrl+Alt+Right".into(),
            previous: "Ctrl+Alt+Left".into(),
            cycle_output: "Ctrl+Alt+O".into(),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FavoritesConfig {
    /// Favorite output device names, in cycle order.
    pub outputs: Vec<String>,
}

/// While a call app is using the microphone, macOS lowers ("ducks") other audio. Call boost
/// raises the volume of the other playing apps to compensate, and restores it afterwards.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CallBoostConfig {
    pub enabled: bool,
    /// Multiplier applied on top of each app's own gain (1.0..=1.5).
    pub boost: f32,
    /// Bundle ids (helper processes included) that count as call apps.
    pub apps: Vec<String>,
}

impl Default for CallBoostConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            boost: 1.5,
            apps: [
                "net.whatsapp.WhatsApp",
                "com.apple.FaceTime",
                "us.zoom.xos",
                "com.microsoft.teams2",
                "com.tinyspeck.slackmacgap",
                "com.hnc.Discord",
                "com.skype.skype",
                "Cisco-Systems.Spark",
            ]
            .map(String::from)
            .to_vec(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub volume_step: f32,
    pub hotkeys: HotkeysConfig,
    pub favorites: FavoritesConfig,
    pub call_boost: CallBoostConfig,
    /// bundle id -> gain
    pub app_volumes: BTreeMap<String, f32>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            volume_step: 0.0625,
            hotkeys: HotkeysConfig::default(),
            favorites: FavoritesConfig::default(),
            call_boost: CallBoostConfig::default(),
            app_volumes: BTreeMap::new(),
        }
    }
}

const DEFAULT_FILE: &str = r#"# AudioController configuration

# Fraction of full volume per volume up/down step (0.0625 = 1/16).
volume_step = 0.0625

# Global hotkeys. Modifiers: Ctrl, Alt (Option), Cmd (Super/Command), Shift.
[hotkeys]
volume_up = "Ctrl+Alt+Up"
volume_down = "Ctrl+Alt+Down"
toggle_mute = "Ctrl+Alt+M"
play_pause = "Ctrl+Alt+Space"
next = "Ctrl+Alt+Right"
previous = "Ctrl+Alt+Left"
cycle_output = "Ctrl+Alt+O"

# Output devices (by name) used by the cycle-output hotkey.
[favorites]
outputs = []

# While one of these apps is using the microphone (a call), macOS lowers other audio.
# Call boost raises the other playing apps by `boost` (max 1.5) and restores them afterwards.
[call_boost]
enabled = true
boost = 1.5
apps = ["net.whatsapp.WhatsApp", "com.apple.FaceTime", "us.zoom.xos", "com.microsoft.teams2", "com.tinyspeck.slackmacgap", "com.hnc.Discord", "com.skype.skype", "Cisco-Systems.Spark"]

# Per-app gain, keyed by bundle id, e.g. "com.spotify.client" = 0.5
[app_volumes]
"#;

impl Config {
    /// Parse a config from TOML text. Missing fields take defaults.
    pub fn from_str(s: &str) -> Result<Config, toml::de::Error> {
        toml::from_str(s)
    }

    /// Serialize to TOML text.
    pub fn to_toml(&self) -> Result<String, toml::ser::Error> {
        toml::to_string_pretty(self)
    }

    /// `~/Library/Application Support/AudioController/config.toml`
    pub fn path() -> PathBuf {
        dirs::data_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("AudioController")
            .join("config.toml")
    }

    /// Load the config; writes a commented default file if missing. Never panics:
    /// on read/parse errors it logs and returns defaults.
    pub fn load() -> Config {
        let path = Self::path();
        match std::fs::read_to_string(&path) {
            Ok(text) => match Self::from_str(&text) {
                Ok(c) => c,
                Err(e) => {
                    log::error!("config: malformed {}: {e}; using defaults", path.display());
                    Config::default()
                }
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                if let Some(dir) = path.parent() {
                    let _ = std::fs::create_dir_all(dir);
                }
                if let Err(e) = std::fs::write(&path, DEFAULT_FILE) {
                    log::warn!("config: cannot write default {}: {e}", path.display());
                }
                Config::default()
            }
            Err(e) => {
                log::error!("config: cannot read {}: {e}; using defaults", path.display());
                Config::default()
            }
        }
    }

    /// Persist the config (creates the directory). Errors are logged.
    pub fn save(&self) {
        let path = Self::path();
        let text = match self.to_toml() {
            Ok(t) => t,
            Err(e) => {
                log::error!("config: serialize failed: {e}");
                return;
            }
        };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Err(e) = std::fs::write(&path, text) {
            log::error!("config: cannot write {}: {e}", path.display());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults() {
        let c = Config::from_str("").unwrap();
        assert_eq!(c, Config::default());
        assert_eq!(c.volume_step, 0.0625);
        assert_eq!(c.hotkeys.cycle_output, "Ctrl+Alt+O");
    }

    #[test]
    fn default_file_parses_to_defaults() {
        assert_eq!(Config::from_str(DEFAULT_FILE).unwrap(), Config::default());
    }

    #[test]
    fn partial_parse() {
        let c = Config::from_str(
            "volume_step = 0.1\n[hotkeys]\nnext = \"Cmd+Right\"\n[favorites]\noutputs=[\"A\",\"B\"]\n[app_volumes]\n\"com.x.y\" = 0.5\n",
        )
        .unwrap();
        assert_eq!(c.volume_step, 0.1);
        assert_eq!(c.hotkeys.next, "Cmd+Right");
        assert_eq!(c.hotkeys.volume_up, "Ctrl+Alt+Up");
        assert_eq!(c.favorites.outputs, vec!["A", "B"]);
        assert_eq!(c.app_volumes["com.x.y"], 0.5);
    }

    #[test]
    fn round_trip() {
        let mut c = Config::default();
        c.volume_step = 0.125;
        c.favorites.outputs = vec!["Speakers".into()];
        c.app_volumes.insert("com.spotify.client".into(), 0.75);
        let back = Config::from_str(&c.to_toml().unwrap()).unwrap();
        assert_eq!(back, c);
    }

    #[test]
    fn malformed_is_error() {
        assert!(Config::from_str("volume_step = [").is_err());
    }
}
