//! Synthetic media key presses via system-defined NSEvents posted to the HID event tap.
use objc2::rc::Retained;
use objc2_app_kit::{NSEvent, NSEventModifierFlags, NSEventType};
use objc2_core_graphics::{CGEvent, CGEventTapLocation};
use objc2_foundation::{NSDictionary, NSNumber, NSPoint, NSString};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaKey { PlayPause, Next, Previous }

const NX_KEYTYPE_PLAY: i32 = 16;
const NX_KEYTYPE_NEXT: i32 = 17;
const NX_KEYTYPE_PREVIOUS: i32 = 18;
const FLAGS_DOWN: usize = 0xa00;
const FLAGS_UP: usize = 0xb00;

fn keycode(key: MediaKey) -> i32 {
    match key {
        MediaKey::PlayPause => NX_KEYTYPE_PLAY,
        MediaKey::Next => NX_KEYTYPE_NEXT,
        MediaKey::Previous => NX_KEYTYPE_PREVIOUS,
    }
}

/// data1 encoding for a system-defined media key event: `(keycode << 16) | state_flags`
/// where state flags are 0xa00 (down) or 0xb00 (up).
pub fn encode_data1(key: MediaKey, down: bool) -> isize {
    let flags = if down { FLAGS_DOWN } else { FLAGS_UP } as i32;
    ((keycode(key) << 16) | flags) as isize
}

fn post_event(key: MediaKey, down: bool) {
    let flags = if down { FLAGS_DOWN } else { FLAGS_UP };
    let ev: Option<Retained<NSEvent>> =
        NSEvent::otherEventWithType_location_modifierFlags_timestamp_windowNumber_context_subtype_data1_data2(
            NSEventType::SystemDefined,
            NSPoint::new(0.0, 0.0),
            NSEventModifierFlags::from_bits_retain(flags),
            0.0,
            0,
            None,
            8,
            encode_data1(key, down),
            -1,
        );
    match ev.and_then(|e| e.CGEvent()) {
        Some(cg) => CGEvent::post(CGEventTapLocation::HIDEventTap, Some(&cg)),
        None => log::warn!("media-keys: failed to build event for {key:?}"),
    }
}

/// Post a key down+up for `key` to the system. Needs Accessibility permission.
pub fn send(key: MediaKey) {
    post_event(key, true);
    post_event(key, false);
}

#[link(name = "ApplicationServices", kind = "framework")]
extern "C" {
    fn AXIsProcessTrustedWithOptions(options: *const std::ffi::c_void) -> bool;
}

/// True if the app is trusted for Accessibility; when `prompt` is true, shows the system prompt.
pub fn accessibility_trusted(prompt: bool) -> bool {
    // NSDictionary is toll-free bridged with CFDictionaryRef; the key's value is the
    // string constant kAXTrustedCheckOptionPrompt.
    let key = NSString::from_str("AXTrustedCheckOptionPrompt");
    let val = NSNumber::new_bool(prompt);
    let dict = NSDictionary::from_retained_objects(&[&*key], &[val]);
    unsafe { AXIsProcessTrustedWithOptions(Retained::as_ptr(&dict) as *const std::ffi::c_void) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn data1_encoding() {
        assert_eq!(encode_data1(MediaKey::PlayPause, true), (16 << 16) | 0xa00);
        assert_eq!(encode_data1(MediaKey::PlayPause, false), (16 << 16) | 0xb00);
        assert_eq!(encode_data1(MediaKey::Next, true), 0x110a00);
        assert_eq!(encode_data1(MediaKey::Previous, false), 0x120b00);
    }
}
