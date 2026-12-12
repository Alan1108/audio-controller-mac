//! The menu bar status item (speaker icon).
use crate::slider_view::symbol;
use objc2::rc::Retained;
use objc2::MainThreadMarker;
use objc2_app_kit::{NSMenu, NSStatusBar, NSStatusItem, NSVariableStatusItemLength};
use objc2_foundation::NSString;

pub struct StatusItem {
    item: Retained<NSStatusItem>,
    mtm: MainThreadMarker,
}

impl StatusItem {
    pub fn new(mtm: MainThreadMarker, menu: &NSMenu) -> Self {
        let item = NSStatusBar::systemStatusBar().statusItemWithLength(NSVariableStatusItemLength);
        item.setMenu(Some(menu));
        let s = StatusItem { item, mtm };
        s.set_symbol("speaker.wave.2");
        s
    }

    pub fn set_symbol(&self, name: &str) {
        let Some(button) = self.item.button(self.mtm) else { return };
        match symbol(name) {
            Some(img) => {
                button.setImage(Some(&img));
                button.setTitle(&NSString::from_str(""));
            }
            None => button.setTitle(&NSString::from_str("Audio")),
        }
    }
}
