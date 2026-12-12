//! Menu construction and the `define_class!` handler that receives all actions/delegate callbacks.
use crate::slider_view::{self, AppRowSpec, SystemRowSpec};
use crate::state::{self, gain_to_slider, is_gain_muted, slider_to_gain};
use audio_core::Scope;
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, NSObject, NSObjectProtocol};
use objc2::{define_class, msg_send, sel, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSApplication, NSApplicationDelegate, NSButton, NSControl, NSControlStateValueOn, NSMenu, NSMenuDelegate,
    NSMenuItem, NSRunningApplication, NSSlider, NSWorkspace,
};
use objc2_foundation::{NSError, NSNotification, NSString, NSTimer, NSURL};

#[link(name = "ServiceManagement", kind = "framework")]
extern "C" {}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "ACHandler"]
    pub struct Handler;

    unsafe impl NSObjectProtocol for Handler {}

    unsafe impl NSMenuDelegate for Handler {
        #[unsafe(method(menuNeedsUpdate:))]
        fn menu_needs_update(&self, menu: &NSMenu) {
            rebuild(self.mtm(), menu, self);
        }

        #[unsafe(method(menuDidClose:))]
        fn menu_did_close(&self, _menu: &NSMenu) {
            // Persist slider changes made while the menu was open.
            state::with(|s| s.config.save());
        }
    }

    unsafe impl NSApplicationDelegate for Handler {
        #[unsafe(method(applicationWillTerminate:))]
        fn application_will_terminate(&self, _n: &NSNotification) {
            state::with(|s| s.shutdown());
        }
    }

    impl Handler {
        /// Output/input volume slider; tag 0 = output, 1 = input.
        #[unsafe(method(systemVolume:))]
        fn system_volume(&self, sender: &NSControl) {
            let scope = scope_for_tag(sender.tag());
            let v = (sender.doubleValue() / 100.0) as f32;
            if let Ok(dev) = audio_core::default_device(scope) {
                if let Err(e) = audio_core::set_volume(dev, scope, v) {
                    log::warn!("set_volume failed: {e}");
                }
            }
            if scope == Scope::Output {
                state::with(|s| s.update_icon());
            }
        }

        #[unsafe(method(systemMute:))]
        fn system_mute(&self, sender: &NSButton) {
            let scope = scope_for_tag(sender.tag());
            if let Ok(dev) = audio_core::default_device(scope) {
                match audio_core::is_muted(dev, scope) {
                    Ok(m) => {
                        if let Err(e) = audio_core::set_muted(dev, scope, !m) {
                            log::warn!("set_muted failed: {e}");
                        } else {
                            slider_view::set_mute_glyph(sender, !m);
                        }
                    }
                    Err(e) => log::warn!("is_muted failed: {e}"),
                }
            }
            if scope == Scope::Output {
                state::with(|s| s.update_icon());
            }
        }

        #[unsafe(method(selectDevice:))]
        fn select_device(&self, sender: &NSMenuItem) {
            let idx = sender.tag();
            let dev = state::with(|s| usize::try_from(idx).ok().and_then(|i| s.menu_devices.get(i).copied())).flatten();
            if let Some((scope, id)) = dev {
                if let Err(e) = audio_core::set_default_device(scope, id) {
                    log::warn!("set_default_device failed: {e}");
                }
                state::with(|s| s.update_icon());
            }
        }

        #[unsafe(method(appVolume:))]
        fn app_volume(&self, sender: &NSControl) {
            let gain = slider_to_gain(sender.doubleValue());
            if let Ok(idx) = usize::try_from(sender.tag()) {
                state::with(|s| s.set_app_gain(idx, gain));
            }
        }

        #[unsafe(method(appMute:))]
        fn app_mute(&self, sender: &NSButton) {
            if let Ok(idx) = usize::try_from(sender.tag()) {
                if let Some(muted) = state::with(|s| s.toggle_app_mute(idx)) {
                    slider_view::set_mute_glyph(sender, muted);
                    // Sibling slider follows the new gain.
                    if let Some(sv) = unsafe { sender.superview() } {
                        let g = state::with(|s| s.apps.get(idx).map(|a| s.app_gain(&a.bundle_id))).flatten();
                        if let Some(g) = g {
                            for sub in sv.subviews().iter() {
                                if let Some(sl) = sub.downcast_ref::<NSSlider>() {
                                    sl.setDoubleValue(gain_to_slider(g));
                                }
                            }
                        }
                    }
                }
            }
        }

        /// Media buttons: tag 0 = previous, 1 = play/pause, 2 = next.
        #[unsafe(method(media:))]
        fn media(&self, sender: &NSControl) {
            use media_keys::MediaKey;
            let key = match sender.tag() {
                0 => MediaKey::Previous,
                1 => MediaKey::PlayPause,
                _ => MediaKey::Next,
            };
            state::with(|s| s.media(key));
        }

        #[unsafe(method(openConfig:))]
        fn open_config(&self, _sender: &AnyObject) {
            let path = crate::config::Config::path();
            if !path.exists() {
                state::with(|s| s.config.save());
            }
            let ns = NSString::from_str(&path.to_string_lossy());
            let url = NSURL::fileURLWithPath(&ns);
            if !NSWorkspace::sharedWorkspace().openURL(&url) {
                log::warn!("failed to open config at {}", path.display());
            }
        }

        #[unsafe(method(toggleLogin:))]
        fn toggle_login(&self, _sender: &AnyObject) {
            let err = toggle_launch_at_login();
            state::with(|s| s.login_error = err);
        }

        #[unsafe(method(quit:))]
        fn quit(&self, _sender: &AnyObject) {
            state::with(|s| s.shutdown());
            NSApplication::sharedApplication(self.mtm()).terminate(None);
        }

        /// 50 ms timer: drain audio events and hotkeys.
        #[unsafe(method(tick:))]
        fn tick(&self, _timer: &NSTimer) {
            for e in state::drain_events() {
                state::with(|s| s.handle_event(e));
            }
            // Take the actions out first so handlers never run while hotkeys is borrowed.
            let actions: Vec<_> = state::with(|s| {
                let mut v = Vec::new();
                if let Some(h) = &s.hotkeys {
                    while let Some(a) = h.poll() {
                        v.push(a);
                    }
                }
                v
            })
            .unwrap_or_default();
            for a in actions {
                state::with(|s| s.handle_action(a));
            }
        }
    }
);

impl Handler {
    pub fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = mtm.alloc::<Self>().set_ivars(());
        unsafe { msg_send![super(this), init] }
    }
}

fn scope_for_tag(tag: isize) -> Scope {
    if tag == 0 {
        Scope::Output
    } else {
        Scope::Input
    }
}

// ---------- Launch at login (SMAppService) ----------

fn login_service() -> Option<Retained<AnyObject>> {
    let cls = AnyClass::get(c"SMAppService")?;
    unsafe { msg_send![cls, mainAppService] }
}

/// SMAppServiceStatus: 0 notRegistered, 1 enabled, 2 requiresApproval, 3 notFound.
fn login_status() -> isize {
    match login_service() {
        Some(svc) => unsafe { msg_send![&*svc, status] },
        None => 3,
    }
}

/// Returns an error message on failure.
fn toggle_launch_at_login() -> Option<String> {
    let svc = login_service()?;
    let enabled = login_status() == 1;
    let r: Result<(), Retained<NSError>> = if enabled {
        unsafe { msg_send![&*svc, unregisterAndReturnError: _] }
    } else {
        unsafe { msg_send![&*svc, registerAndReturnError: _] }
    };
    match r {
        Ok(()) => None,
        Err(e) => {
            let msg = e.localizedDescription().to_string();
            log::warn!("launch at login failed: {msg}");
            Some(msg)
        }
    }
}

// ---------- menu building ----------

fn item(mtm: MainThreadMarker, title: &str, action: Option<objc2::runtime::Sel>, target: Option<&Handler>) -> Retained<NSMenuItem> {
    let it = unsafe {
        NSMenuItem::initWithTitle_action_keyEquivalent(
            mtm.alloc::<NSMenuItem>(),
            &NSString::from_str(title),
            action,
            &NSString::from_str(""),
        )
    };
    if let Some(t) = target {
        unsafe { it.setTarget(Some(t)) };
    }
    it
}

fn disabled(mtm: MainThreadMarker, title: &str) -> Retained<NSMenuItem> {
    let it = item(mtm, title, None, None);
    it.setEnabled(false);
    it
}

fn view_item(mtm: MainThreadMarker, view: &objc2_app_kit::NSView) -> Retained<NSMenuItem> {
    let it = item(mtm, "", None, None);
    it.setView(Some(view));
    it
}

fn add_device_section(mtm: MainThreadMarker, menu: &NSMenu, h: &Handler, scope: Scope, title: &str, tag: isize) {
    menu.addItem(&NSMenuItem::sectionHeaderWithTitle(&NSString::from_str(title), mtm));

    let default = audio_core::default_device(scope).ok();
    let (vol, muted) = match default {
        Some(d) => (
            if audio_core::has_volume(d, scope) { audio_core::volume(d, scope).ok() } else { None },
            if audio_core::has_mute(d, scope) { audio_core::is_muted(d, scope).ok() } else { None },
        ),
        None => (None, None),
    };
    let target: &AnyObject = h;
    let row = slider_view::system_row(
        mtm,
        target,
        sel!(systemVolume:),
        sel!(systemMute:),
        &SystemRowSpec { tag, volume: vol, muted },
    );
    menu.addItem(&view_item(mtm, &row));

    match audio_core::list_devices(scope) {
        Ok(devs) => {
            for d in devs {
                let idx = state::with(|s| {
                    s.menu_devices.push((scope, d.id));
                    s.menu_devices.len() - 1
                })
                .unwrap_or(0);
                let it = item(mtm, &d.name, Some(sel!(selectDevice:)), Some(h));
                it.setTag(idx as isize);
                if d.is_default {
                    it.setState(NSControlStateValueOn);
                }
                menu.addItem(&it);
            }
        }
        Err(e) => {
            log::warn!("list_devices failed: {e}");
            menu.addItem(&disabled(mtm, "Devices unavailable"));
        }
    }
}

fn add_apps_section(mtm: MainThreadMarker, menu: &NSMenu, h: &Handler) {
    menu.addItem(&NSMenuItem::sectionHeaderWithTitle(&NSString::from_str("Apps"), mtm));
    let (apps, err) = state::with(|s| {
        s.refresh_apps();
        let rows: Vec<(String, i32, f32)> = s
            .apps
            .iter()
            .map(|a| (a.bundle_id.clone(), a.pid, s.app_gain(&a.bundle_id)))
            .collect();
        (rows, s.app_error.clone())
    })
    .unwrap_or_default();

    if state::with(|s| s.call_active).unwrap_or(false) {
        menu.addItem(&disabled(mtm, "Call active: boosting other apps"));
    }
    if apps.is_empty() {
        menu.addItem(&disabled(mtm, "No apps playing audio"));
    }
    let target: &AnyObject = h;
    for (i, (bundle, pid, gain)) in apps.iter().enumerate() {
        let running = NSRunningApplication::runningApplicationWithProcessIdentifier(*pid);
        let name = running
            .as_ref()
            .and_then(|r| r.localizedName())
            .map(|n| n.to_string())
            .unwrap_or_else(|| bundle.clone());
        let icon = running.as_ref().and_then(|r| r.icon());
        let row = slider_view::app_row(
            mtm,
            target,
            sel!(appVolume:),
            sel!(appMute:),
            &AppRowSpec {
                tag: i as isize,
                name: &name,
                icon,
                percent: gain_to_slider(*gain),
                muted: is_gain_muted(*gain),
            },
        );
        menu.addItem(&view_item(mtm, &row));
    }
    if let Some(e) = err {
        menu.addItem(&disabled(mtm, "Per-app volume failed"));
        menu.addItem(&disabled(mtm, "Allow it in System Settings > Privacy & Security >"));
        menu.addItem(&disabled(mtm, "Screen & System Audio Recording"));
        log::debug!("app error shown: {e}");
    }
}

pub fn rebuild(mtm: MainThreadMarker, menu: &NSMenu, h: &Handler) {
    menu.removeAllItems();
    state::with(|s| s.menu_devices.clear());

    add_device_section(mtm, menu, h, Scope::Output, "Output", 0);
    menu.addItem(&NSMenuItem::separatorItem(mtm));
    add_device_section(mtm, menu, h, Scope::Input, "Input", 1);
    menu.addItem(&NSMenuItem::separatorItem(mtm));
    add_apps_section(mtm, menu, h);
    menu.addItem(&NSMenuItem::separatorItem(mtm));

    let target: &AnyObject = h;
    let row = slider_view::media_row(mtm, target, sel!(media:));
    menu.addItem(&view_item(mtm, &row));
    menu.addItem(&NSMenuItem::separatorItem(mtm));

    menu.addItem(&item(mtm, "Open Config\u{2026}", Some(sel!(openConfig:)), Some(h)));
    let login = item(mtm, "Launch at Login", Some(sel!(toggleLogin:)), Some(h));
    if login_status() == 1 {
        login.setState(NSControlStateValueOn);
    }
    menu.addItem(&login);
    if let Some(Some(e)) = state::with(|s| s.login_error.clone()) {
        menu.addItem(&disabled(mtm, &format!("Login item: {e}")));
    }
    menu.addItem(&NSMenuItem::separatorItem(mtm));
    menu.addItem(&item(mtm, "Quit", Some(sel!(quit:)), Some(h)));
}
