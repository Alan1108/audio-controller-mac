//! The menu bar status item: the app's template icon (tinted by macOS for light/dark menu bars).
use objc2::rc::Retained;
use objc2::{AnyThread, MainThreadMarker};
use objc2_app_kit::{NSImage, NSMenu, NSStatusBar, NSStatusItem, NSVariableStatusItemLength};
use objc2_foundation::{NSData, NSSize, NSString};

/// 40x40 px black-on-transparent template image (assets/menubar.svg), shown at 20x20 pt.
static ICON_PNG: &[u8] = include_bytes!("../assets/menubar.png");
const ICON_POINTS: f64 = 20.0;
const MUTED_ALPHA: f64 = 0.45;

fn template_icon() -> Option<Retained<NSImage>> {
    let data = NSData::with_bytes(ICON_PNG);
    let img = NSImage::initWithData(NSImage::alloc(), &data)?;
    img.setSize(NSSize::new(ICON_POINTS, ICON_POINTS));
    img.setTemplate(true);
    Some(img)
}

pub struct StatusItem {
    item: Retained<NSStatusItem>,
    mtm: MainThreadMarker,
}

impl StatusItem {
    pub fn new(mtm: MainThreadMarker, menu: &NSMenu) -> Self {
        let item = NSStatusBar::systemStatusBar().statusItemWithLength(NSVariableStatusItemLength);
        item.setMenu(Some(menu));
        let s = StatusItem { item, mtm };
        if let Some(button) = s.item.button(mtm) {
            match template_icon() {
                Some(img) => button.setImage(Some(&img)),
                None => button.setTitle(&NSString::from_str("Audio")),
            }
        }
        s
    }

    /// The icon is a fixed logo, so the output state is shown by dimming it when muted.
    /// `name` is the SF Symbol name chosen by `state::symbol_name`; only the muted one matters.
    pub fn set_symbol(&self, name: &str) {
        let Some(button) = self.item.button(self.mtm) else { return };
        button.setAlphaValue(if name == "speaker.slash" { MUTED_ALPHA } else { 1.0 });
    }
}
