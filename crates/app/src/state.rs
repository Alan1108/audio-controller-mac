//! Single main-thread application state plus the pure logic that does not touch AppKit.
use crate::config::Config;
use crate::hotkeys::{Action, Hotkeys};
use crate::status_item::StatusItem;
use audio_core::listener::{Event, Subscription};
use audio_core::process::AudioApp;
use crate::config::CallBoostConfig;
use audio_core::tap::AppVolumeController;
use audio_core::Scope;
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Mutex;

pub const MAX_APP_GAIN: f32 = 1.5;

// ---------- pure helpers (unit tested) ----------

/// SF Symbol for the status item given output volume (None = unsupported) and mute state.
pub fn symbol_name(volume: Option<f32>, muted: bool) -> &'static str {
    if muted {
        return "speaker.slash";
    }
    match volume {
        None => "speaker",
        Some(v) if v <= 0.001 => "speaker",
        Some(v) if v < 0.34 => "speaker.wave.1",
        Some(v) if v < 0.67 => "speaker.wave.2",
        Some(_) => "speaker.wave.3",
    }
}

/// Slider percent (0..150) to gain; snaps to exactly 1.0 near 100% so the tap is torn down.
pub fn slider_to_gain(percent: f64) -> f32 {
    let p = percent.clamp(0.0, 150.0);
    if (p - 100.0).abs() < 2.5 {
        1.0
    } else if p < 1.0 {
        0.0
    } else {
        (p / 100.0) as f32
    }
}

pub fn gain_to_slider(gain: f32) -> f64 {
    f64::from(gain.clamp(0.0, MAX_APP_GAIN)) * 100.0
}

pub fn is_gain_muted(gain: f32) -> bool {
    gain <= 0.001
}

/// True if `bundle` is one of the configured call apps (or a helper under one).
pub fn is_call_app(bundle: &str, call_apps: &[String]) -> bool {
    call_apps.iter().any(|c| bundle == c || bundle.strip_prefix(c.as_str()).is_some_and(|r| r.starts_with('.')))
}

/// A call is in progress when a call app is capturing audio (microphone in use).
pub fn call_in_progress(apps: &[AudioApp], call_apps: &[String]) -> bool {
    apps.iter().any(|a| a.running_input && is_call_app(&a.bundle_id, call_apps))
}

/// The app's own gain scaled by the call boost, clamped to the supported range. A muted app stays muted.
pub fn boosted_gain(base: f32, boost: f32) -> f32 {
    (base * boost.clamp(1.0, MAX_APP_GAIN)).clamp(0.0, MAX_APP_GAIN)
}

// ---------- event queue (listener thread -> main thread) ----------

static EVENTS: Mutex<Vec<Event>> = Mutex::new(Vec::new());

/// Called from any thread; the main-thread timer drains the queue.
pub fn push_event(e: Event) {
    if let Ok(mut q) = EVENTS.lock() {
        if !q.contains(&e) {
            q.push(e);
        }
    }
}

pub fn drain_events() -> Vec<Event> {
    EVENTS.lock().map(|mut q| std::mem::take(&mut *q)).unwrap_or_default()
}

// ---------- state ----------

pub struct AppState {
    pub config: Config,
    pub ctl: AppVolumeController,
    pub apps: Vec<AudioApp>,
    /// Menu tag -> device, rebuilt with each menu.
    pub menu_devices: Vec<(Scope, u32)>,
    pub app_error: Option<String>,
    pub login_error: Option<String>,
    /// Gain to restore when un-muting an app.
    pub premute: HashMap<String, f32>,
    /// Last gain we tried to apply per bundle id (so a failing target is not retried on every refresh).
    pub applied: HashMap<String, f32>,
    /// A call app is using the microphone and call boost is enabled.
    pub call_active: bool,
    pub media_prompted: bool,
    pub status: Option<StatusItem>,
    pub hotkeys: Option<Hotkeys>,
    pub subscription: Option<Subscription>,
    pub shut_down: bool,
}

thread_local! {
    static STATE: RefCell<Option<AppState>> = const { RefCell::new(None) };
}

pub fn install(s: AppState) {
    STATE.with(|c| *c.borrow_mut() = Some(s));
}

/// Run `f` with the state; returns None if uninstalled or re-entrantly borrowed.
pub fn with<R>(f: impl FnOnce(&mut AppState) -> R) -> Option<R> {
    STATE.with(|c| {
        let mut g = c.try_borrow_mut().ok()?;
        g.as_mut().map(f)
    })
}

impl AppState {
    pub fn new(config: Config) -> Self {
        AppState {
            config,
            ctl: AppVolumeController::new(),
            apps: Vec::new(),
            menu_devices: Vec::new(),
            app_error: None,
            login_error: None,
            premute: HashMap::new(),
            applied: HashMap::new(),
            call_active: false,
            media_prompted: false,
            status: None,
            hotkeys: None,
            subscription: None,
            shut_down: false,
        }
    }

    /// Current default output: (volume if supported, muted).
    pub fn output_info(&self) -> (Option<f32>, bool) {
        let Ok(dev) = audio_core::default_device(Scope::Output) else {
            return (None, false);
        };
        let vol = if audio_core::has_volume(dev, Scope::Output) {
            audio_core::volume(dev, Scope::Output).ok()
        } else {
            None
        };
        let muted = audio_core::is_muted(dev, Scope::Output).unwrap_or(false);
        (vol, muted)
    }

    pub fn update_icon(&self) {
        let (vol, muted) = self.output_info();
        if let Some(s) = &self.status {
            s.set_symbol(symbol_name(vol, muted));
        }
    }

    /// Re-list audio apps, drop dead taps, and bring every listed app to its desired gain
    /// (saved gain, boosted while a call is active).
    pub fn refresh_apps(&mut self) {
        match audio_core::process::list_audio_apps() {
            Ok(apps) => {
                let cb: &CallBoostConfig = &self.config.call_boost;
                self.call_active = cb.enabled && call_in_progress(&apps, &cb.apps);
                let ctl = &self.ctl;
                let mut apps = visible_apps(apps, |b| (ctl.gain(b) - 1.0).abs() > 0.001);
                apps.sort_by(|a, b| a.bundle_id.cmp(&b.bundle_id));
                self.apps = apps;
            }
            Err(e) => {
                log::warn!("list_audio_apps failed: {e}");
                self.apps.clear();
                self.call_active = false;
            }
        }
        let alive: Vec<String> = self.apps.iter().map(|a| a.bundle_id.clone()).collect();
        self.ctl.retain_alive(&alive);
        self.applied.retain(|b, _| alive.contains(b));
        let todo: Vec<(String, Vec<u32>, f32)> = self
            .apps
            .iter()
            .filter_map(|a| {
                let desired = self.desired_gain(a);
                let unchanged = (desired - self.ctl.gain(&a.bundle_id)).abs() < 0.001;
                let already_tried = self.applied.get(&a.bundle_id).is_some_and(|g| (g - desired).abs() < 0.001);
                (!unchanged && !already_tried).then(|| (a.bundle_id.clone(), a.process_objects.clone(), desired))
            })
            .collect();
        for (bundle, objs, gain) in todo {
            self.applied.insert(bundle.clone(), gain);
            if let Err(e) = self.ctl.set_gain(&bundle, &objs, gain.clamp(0.0, MAX_APP_GAIN)) {
                log::warn!("apply gain for {bundle} failed: {e}");
                self.app_error = Some(e.to_string());
            }
        }
    }

    /// The gain actually applied to `app` for a given user gain: boosted while a call is active,
    /// except for the call apps themselves and apps that are not playing.
    fn gain_for(&self, app: &AudioApp, base: f32) -> f32 {
        if self.call_active && app.running_output && !is_call_app(&app.bundle_id, &self.config.call_boost.apps) {
            boosted_gain(base, self.config.call_boost.boost)
        } else {
            base
        }
    }

    fn desired_gain(&self, app: &AudioApp) -> f32 {
        self.gain_for(app, self.app_gain(&app.bundle_id))
    }

    /// The user's own gain for an app (what the slider shows), without any call boost.
    pub fn app_gain(&self, bundle: &str) -> f32 {
        self.config.app_volumes.get(bundle).copied().unwrap_or(1.0)
    }

    /// Set an app's gain (menu index into `apps`), persist in memory (saved on menu close/quit).
    pub fn set_app_gain(&mut self, idx: usize, gain: f32) {
        let Some(app) = self.apps.get(idx) else { return };
        let (bundle, objs) = (app.bundle_id.clone(), app.process_objects.clone());
        let gain = gain.clamp(0.0, MAX_APP_GAIN);
        let effective = self.gain_for(app, gain);
        match self.ctl.set_gain(&bundle, &objs, effective) {
            Ok(()) => {
                self.app_error = None;
                if (gain - 1.0).abs() < 0.001 {
                    self.config.app_volumes.remove(&bundle);
                } else {
                    self.config.app_volumes.insert(bundle.clone(), gain);
                }
                self.applied.insert(bundle, effective);
            }
            Err(e) => {
                log::warn!("set_gain({bundle}, {gain}) failed: {e}");
                self.app_error = Some(e.to_string());
            }
        }
    }

    /// Toggle mute for an app (gain 0 <-> previous gain); returns the new muted state.
    pub fn toggle_app_mute(&mut self, idx: usize) -> bool {
        let Some(app) = self.apps.get(idx) else { return false };
        let bundle = app.bundle_id.clone();
        let cur = self.app_gain(&bundle);
        if is_gain_muted(cur) {
            let restore = self.premute.remove(&bundle).filter(|g| !is_gain_muted(*g)).unwrap_or(1.0);
            self.set_app_gain(idx, restore);
        } else {
            self.premute.insert(bundle.clone(), cur);
            self.set_app_gain(idx, 0.0);
        }
        is_gain_muted(self.app_gain(&bundle))
    }

    pub fn handle_event(&mut self, e: Event) {
        match e {
            Event::DefaultOutputChanged => {
                if let Err(err) = self.ctl.rebuild_for_default_output() {
                    log::warn!("rebuild taps failed: {err}");
                }
                self.update_icon();
            }
            Event::VolumeChanged | Event::DefaultInputChanged | Event::DevicesChanged => self.update_icon(),
            Event::ProcessesChanged => self.refresh_apps(),
        }
    }

    pub fn handle_action(&mut self, a: Action) {
        use media_keys::MediaKey;
        match a {
            Action::VolumeUp => self.step_volume(self.config.volume_step),
            Action::VolumeDown => self.step_volume(-self.config.volume_step),
            Action::ToggleMute => self.toggle_output_mute(),
            Action::PlayPause => self.media(MediaKey::PlayPause),
            Action::Next => self.media(MediaKey::Next),
            Action::Previous => self.media(MediaKey::Previous),
            Action::CycleOutput => self.cycle_output(),
        }
    }

    pub fn media(&mut self, key: media_keys::MediaKey) {
        if !self.media_prompted {
            self.media_prompted = true;
            media_keys::accessibility_trusted(true);
        }
        media_keys::send(key);
    }

    fn step_volume(&mut self, delta: f32) {
        let Ok(dev) = audio_core::default_device(Scope::Output) else { return };
        if !audio_core::has_volume(dev, Scope::Output) {
            return;
        }
        let cur = audio_core::volume(dev, Scope::Output).unwrap_or(0.0);
        let new = (cur + delta).clamp(0.0, 1.0);
        if let Err(e) = audio_core::set_volume(dev, Scope::Output, new) {
            log::warn!("set_volume failed: {e}");
        }
        if new > 0.0 && audio_core::is_muted(dev, Scope::Output).unwrap_or(false) {
            let _ = audio_core::set_muted(dev, Scope::Output, false);
        }
        self.update_icon();
    }

    fn toggle_output_mute(&mut self) {
        let Ok(dev) = audio_core::default_device(Scope::Output) else { return };
        match audio_core::is_muted(dev, Scope::Output) {
            Ok(m) => {
                if let Err(e) = audio_core::set_muted(dev, Scope::Output, !m) {
                    log::warn!("set_muted failed: {e}");
                }
            }
            Err(e) => log::warn!("is_muted failed: {e}"),
        }
        self.update_icon();
    }

    fn cycle_output(&mut self) {
        let favs = &self.config.favorites.outputs;
        if favs.is_empty() {
            return;
        }
        let Ok(devices) = audio_core::list_devices(Scope::Output) else { return };
        let cur = devices.iter().find(|d| d.is_default).map(|d| d.id);
        // Resolve favourites to existing devices (skipping unplugged ones), in order.
        let resolved: Vec<u32> = favs
            .iter()
            .filter_map(|f| audio_core::find_device(Scope::Output, f).ok().map(|d| d.id))
            .collect();
        if resolved.is_empty() {
            return;
        }
        let next = match cur.and_then(|c| resolved.iter().position(|r| *r == c)) {
            Some(i) => resolved[(i + 1) % resolved.len()],
            None => resolved[0],
        };
        if Some(next) != cur {
            if let Err(e) = audio_core::set_default_device(Scope::Output, next) {
                log::warn!("set_default_device failed: {e}");
            }
        }
        self.update_icon();
    }

    /// Idempotent teardown: stop taps and save config.
    pub fn shutdown(&mut self) {
        if self.shut_down {
            return;
        }
        self.shut_down = true;
        self.subscription = None;
        self.ctl.shutdown();
        self.config.save();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn symbols() {
        assert_eq!(symbol_name(Some(0.9), false), "speaker.wave.3");
        assert_eq!(symbol_name(Some(0.5), false), "speaker.wave.2");
        assert_eq!(symbol_name(Some(0.1), false), "speaker.wave.1");
        assert_eq!(symbol_name(Some(0.0), false), "speaker");
        assert_eq!(symbol_name(Some(0.9), true), "speaker.slash");
        assert_eq!(symbol_name(None, false), "speaker");
    }

    #[test]
    fn gain_mapping() {
        assert_eq!(slider_to_gain(100.0), 1.0);
        assert_eq!(slider_to_gain(98.0), 1.0);
        assert_eq!(slider_to_gain(0.5), 0.0);
        assert_eq!(slider_to_gain(200.0), 1.5);
        assert!((slider_to_gain(60.0) - 0.6).abs() < 1e-6);
        assert_eq!(gain_to_slider(1.5), 150.0);
        assert!(is_gain_muted(0.0));
    }
}

/// Only list apps that are actually playing audio right now, plus apps that already have a
/// volume change applied (so it can still be reset while paused). Core Audio also reports
/// every daemon that ever opened an audio session (CoreSpeech, audiomxd, ...), which we hide.
pub fn visible_apps(apps: Vec<AudioApp>, is_controlled: impl Fn(&str) -> bool) -> Vec<AudioApp> {
    apps.into_iter()
        .filter(|a| a.running_output || is_controlled(&a.bundle_id))
        .collect()
}

#[cfg(test)]
mod visible_apps_tests {
    use super::*;

    fn app(id: &str, running: bool) -> AudioApp {
        AudioApp { bundle_id: id.into(), pid: 1, process_objects: vec![1], running_output: running, running_input: false }
    }

    #[test]
    fn hides_idle_daemons_but_keeps_playing_and_controlled() {
        let apps = vec![
            app("com.apple.audiomxd", false),
            app("com.spotify.client", true),
            app("com.apple.Music", false),
        ];
        let out = visible_apps(apps, |b| b == "com.apple.Music");
        let ids: Vec<_> = out.iter().map(|a| a.bundle_id.as_str()).collect();
        assert_eq!(ids, ["com.spotify.client", "com.apple.Music"]);
    }
}

#[cfg(test)]
mod call_boost_tests {
    use super::*;

    fn apps() -> Vec<String> {
        vec!["net.whatsapp.WhatsApp".into(), "us.zoom.xos".into()]
    }

    fn app(id: &str, input: bool) -> AudioApp {
        AudioApp { bundle_id: id.into(), pid: 1, process_objects: vec![1], running_output: true, running_input: input }
    }

    #[test]
    fn matches_call_apps_and_their_helpers_only() {
        assert!(is_call_app("net.whatsapp.WhatsApp", &apps()));
        assert!(is_call_app("net.whatsapp.WhatsApp.helper", &apps()));
        assert!(!is_call_app("net.whatsapp.WhatsAppX", &apps()));
        assert!(!is_call_app("com.spotify.client", &apps()));
    }

    #[test]
    fn call_needs_a_call_app_capturing_audio() {
        assert!(call_in_progress(&[app("net.whatsapp.WhatsApp", true)], &apps()));
        assert!(!call_in_progress(&[app("net.whatsapp.WhatsApp", false)], &apps()));
        // A non-call app using the mic (dictation, a recorder) is not a call.
        assert!(!call_in_progress(&[app("com.apple.VoiceMemos", true)], &apps()));
    }

    #[test]
    fn boost_scales_and_clamps() {
        assert_eq!(boosted_gain(1.0, 1.5), 1.5);
        assert!((boosted_gain(0.6, 1.5) - 0.9).abs() < 1e-6);
        assert_eq!(boosted_gain(1.4, 1.5), MAX_APP_GAIN);
        assert_eq!(boosted_gain(0.0, 1.5), 0.0);
        assert_eq!(boosted_gain(1.0, 9.0), MAX_APP_GAIN);
        assert_eq!(boosted_gain(1.0, 0.2), 1.0);
    }
}
