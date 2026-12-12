mod config;
mod hotkeys;
mod menu;
mod slider_view;
mod state;
mod status_item;

use objc2::runtime::ProtocolObject;
use objc2::MainThreadMarker;
use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy, NSMenu};
use objc2_foundation::{NSRunLoop, NSRunLoopCommonModes, NSTimer};

fn main() {
    let mtm = MainThreadMarker::new().expect("must run on the main thread");
    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);

    let handler = menu::Handler::new(mtm);
    app.setDelegate(Some(ProtocolObject::from_ref(&*handler)));

    let cfg = config::Config::load();
    let mut st = state::AppState::new(cfg);

    let menu = NSMenu::new(mtm);
    menu.setAutoenablesItems(false);
    menu.setDelegate(Some(ProtocolObject::from_ref(&*handler)));
    st.status = Some(status_item::StatusItem::new(mtm, &menu));
    st.update_icon();

    match hotkeys::Hotkeys::register(&st.config.hotkeys) {
        Ok(h) => st.hotkeys = Some(h),
        Err(e) => log::warn!("hotkeys unavailable: {e}"),
    }

    // Listener callbacks arrive on a private queue: only enqueue; the main-thread timer drains.
    match audio_core::listener::subscribe(state::push_event) {
        Ok(sub) => st.subscription = Some(sub),
        Err(e) => log::warn!("audio listener unavailable: {e}"),
    }

    state::install(st);
    state::with(|s| s.refresh_apps());

    let timer = unsafe {
        NSTimer::timerWithTimeInterval_target_selector_userInfo_repeats(
            0.05,
            &handler,
            objc2::sel!(tick:),
            None,
            true,
        )
    };
    unsafe { NSRunLoop::currentRunLoop().addTimer_forMode(&timer, NSRunLoopCommonModes) };

    app.run();

    state::with(|s| s.shutdown());
    // Keep these alive for the whole run.
    drop((handler, menu, timer));
}
