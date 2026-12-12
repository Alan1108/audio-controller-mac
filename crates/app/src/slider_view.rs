//! Builders for the custom NSView rows embedded in menu items (sliders, mute buttons, media buttons).
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Sel};
use objc2::MainThreadMarker;
use objc2_app_kit::{NSButton, NSImage, NSImageView, NSSlider, NSTextField, NSView};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};

pub const ROW_W: f64 = 280.0;
const PAD: f64 = 14.0;
const BTN_W: f64 = 26.0;

fn frame(x: f64, y: f64, w: f64, h: f64) -> NSRect {
    NSRect::new(NSPoint::new(x, y), NSSize::new(w, h))
}

pub fn symbol(name: &str) -> Option<Retained<NSImage>> {
    NSImage::imageWithSystemSymbolName_accessibilityDescription(&NSString::from_str(name), None)
}

fn new_view(mtm: MainThreadMarker, w: f64, h: f64) -> Retained<NSView> {
    NSView::initWithFrame(mtm.alloc::<NSView>(), frame(0.0, 0.0, w, h))
}

fn make_slider(
    mtm: MainThreadMarker,
    target: &AnyObject,
    action: Sel,
    (min, max, value): (f64, f64, f64),
    tag: isize,
    enabled: bool,
    f: NSRect,
) -> Retained<NSSlider> {
    let s = unsafe {
        NSSlider::sliderWithValue_minValue_maxValue_target_action(value, min, max, Some(target), Some(action), mtm)
    };
    s.setContinuous(true);
    s.setTag(tag);
    s.setEnabled(enabled);
    s.setFrame(f);
    s
}

#[allow(clippy::too_many_arguments)]
fn make_icon_button(
    mtm: MainThreadMarker,
    target: &AnyObject,
    action: Sel,
    symbol_name: &str,
    fallback_title: &str,
    tag: isize,
    enabled: bool,
    f: NSRect,
) -> Retained<NSButton> {
    let b = match symbol(symbol_name) {
        Some(img) => unsafe { NSButton::buttonWithImage_target_action(&img, Some(target), Some(action), mtm) },
        None => unsafe {
            NSButton::buttonWithTitle_target_action(
                &NSString::from_str(fallback_title),
                Some(target),
                Some(action),
                mtm,
            )
        },
    };
    b.setBordered(false);
    b.setTag(tag);
    b.setEnabled(enabled);
    b.setFrame(f);
    b
}

pub fn mute_symbol(muted: bool) -> &'static str {
    if muted {
        "speaker.slash.fill"
    } else {
        "speaker.wave.2.fill"
    }
}

/// Update a mute button's glyph.
pub fn set_mute_glyph(b: &NSButton, muted: bool) {
    if let Some(img) = symbol(mute_symbol(muted)) {
        b.setImage(Some(&img));
    }
}

pub struct SystemRowSpec {
    /// 0 = output, 1 = input (becomes the control tag).
    pub tag: isize,
    /// Volume 0..1; None disables the slider.
    pub volume: Option<f32>,
    /// Mute state; None disables the mute button.
    pub muted: Option<bool>,
}

/// Row for the default output/input device: [icon] [slider 0-100] [mute].
pub fn system_row(
    mtm: MainThreadMarker,
    target: &AnyObject,
    slider_action: Sel,
    mute_action: Sel,
    spec: &SystemRowSpec,
) -> Retained<NSView> {
    let h = 28.0;
    let view = new_view(mtm, ROW_W, h);
    let icon_name = if spec.tag == 0 { "speaker.wave.2" } else { "mic" };
    if let Some(img) = symbol(icon_name) {
        let iv = NSImageView::imageViewWithImage(&img, mtm);
        iv.setFrame(frame(PAD, 4.0, 18.0, 20.0));
        view.addSubview(&iv);
    }
    let sx = PAD + 26.0;
    let sw = ROW_W - sx - PAD - BTN_W - 4.0;
    let slider = make_slider(
        mtm,
        target,
        slider_action,
        (0.0, 100.0, f64::from(spec.volume.unwrap_or(0.0)) * 100.0),
        spec.tag,
        spec.volume.is_some(),
        frame(sx, 4.0, sw, 20.0),
    );
    view.addSubview(&slider);
    let muted = spec.muted.unwrap_or(false);
    let btn = make_icon_button(
        mtm,
        target,
        mute_action,
        mute_symbol(muted),
        "Mute",
        spec.tag,
        spec.muted.is_some(),
        frame(ROW_W - PAD - BTN_W, 2.0, BTN_W, 24.0),
    );
    view.addSubview(&btn);
    view
}

pub struct AppRowSpec<'a> {
    /// Index into AppState::apps.
    pub tag: isize,
    pub name: &'a str,
    pub icon: Option<Retained<NSImage>>,
    /// Slider position in percent (0..150).
    pub percent: f64,
    pub muted: bool,
}

/// Row for one app: [icon] name / [slider 0-150%] [mute].
pub fn app_row(
    mtm: MainThreadMarker,
    target: &AnyObject,
    slider_action: Sel,
    mute_action: Sel,
    spec: &AppRowSpec,
) -> Retained<NSView> {
    let h = 50.0;
    let view = new_view(mtm, ROW_W, h);
    if let Some(img) = &spec.icon {
        let iv = NSImageView::imageViewWithImage(img, mtm);
        iv.setFrame(frame(PAD, 28.0, 18.0, 18.0));
        view.addSubview(&iv);
    }
    let label: Retained<NSTextField> = NSTextField::labelWithString(&NSString::from_str(spec.name), mtm);
    label.setFrame(frame(PAD + 24.0, 28.0, ROW_W - PAD * 2.0 - 24.0, 18.0));
    view.addSubview(&label);

    let sx = PAD + 24.0;
    let sw = ROW_W - sx - PAD - BTN_W - 4.0;
    let slider = make_slider(
        mtm,
        target,
        slider_action,
        (0.0, 150.0, spec.percent),
        spec.tag,
        true,
        frame(sx, 4.0, sw, 20.0),
    );
    view.addSubview(&slider);
    let btn = make_icon_button(
        mtm,
        target,
        mute_action,
        mute_symbol(spec.muted),
        "Mute",
        spec.tag,
        true,
        frame(ROW_W - PAD - BTN_W, 2.0, BTN_W, 24.0),
    );
    view.addSubview(&btn);
    view
}

/// Row with previous / play-pause / next buttons (tag 0 / 1 / 2).
pub fn media_row(mtm: MainThreadMarker, target: &AnyObject, action: Sel) -> Retained<NSView> {
    let h = 30.0;
    let view = new_view(mtm, ROW_W, h);
    let items = [("backward.fill", "<<"), ("playpause.fill", ">||"), ("forward.fill", ">>")];
    let bw = 48.0;
    let gap = 24.0;
    let total = bw * 3.0 + gap * 2.0;
    let x0 = (ROW_W - total) / 2.0;
    for (i, (sym, fallback)) in items.iter().enumerate() {
        let b = make_icon_button(
            mtm,
            target,
            action,
            sym,
            fallback,
            i as isize,
            true,
            frame(x0 + i as f64 * (bw + gap), 3.0, bw, 24.0),
        );
        view.addSubview(&b);
    }
    view
}
