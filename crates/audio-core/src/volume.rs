use crate::device::Scope;
use crate::error::{AudioError, Result};
use crate::prop::*;
use objc2_core_audio::*;

fn vol_addr(scope: Scope, element: u32) -> objc2_core_audio::AudioObjectPropertyAddress {
    addr(SEL_VIRTUAL_MAIN_VOLUME, scope.raw(), element)
}

fn chan_addr(scope: Scope, ch: u32) -> objc2_core_audio::AudioObjectPropertyAddress {
    addr(kAudioDevicePropertyVolumeScalar, scope.raw(), ch)
}

/// Channels to use for the per-channel fallback (stereo is 1 and 2).
const FALLBACK_CHANNELS: [u32; 2] = [1, 2];

pub fn has_volume(dev: ObjectId, scope: Scope) -> bool {
    has(dev, vol_addr(scope, ELEMENT_MAIN)) || FALLBACK_CHANNELS.iter().any(|c| has(dev, chan_addr(scope, *c)))
}

/// Volume in 0.0..=1.0.
pub fn volume(dev: ObjectId, scope: Scope) -> Result<f32> {
    if has(dev, vol_addr(scope, ELEMENT_MAIN)) {
        return get(dev, vol_addr(scope, ELEMENT_MAIN));
    }
    let vals: Vec<f32> = FALLBACK_CHANNELS
        .iter()
        .filter(|c| has(dev, chan_addr(scope, **c)))
        .filter_map(|c| get::<f32>(dev, chan_addr(scope, *c)).ok())
        .collect();
    if vals.is_empty() {
        return Err(AudioError::Unsupported);
    }
    Ok(vals.iter().sum::<f32>() / vals.len() as f32)
}

pub fn set_volume(dev: ObjectId, scope: Scope, v: f32) -> Result<()> {
    let v = v.clamp(0.0, 1.0);
    if is_settable(dev, vol_addr(scope, ELEMENT_MAIN)) {
        return set(dev, vol_addr(scope, ELEMENT_MAIN), v);
    }
    let mut any = false;
    for c in FALLBACK_CHANNELS {
        if is_settable(dev, chan_addr(scope, c)) {
            set(dev, chan_addr(scope, c), v)?;
            any = true;
        }
    }
    if any { Ok(()) } else { Err(AudioError::Unsupported) }
}

fn mute_addr(scope: Scope, element: u32) -> objc2_core_audio::AudioObjectPropertyAddress {
    addr(kAudioDevicePropertyMute, scope.raw(), element)
}

pub fn has_mute(dev: ObjectId, scope: Scope) -> bool {
    has(dev, mute_addr(scope, ELEMENT_MAIN))
}

pub fn is_muted(dev: ObjectId, scope: Scope) -> Result<bool> {
    if !has_mute(dev, scope) {
        return Err(AudioError::Unsupported);
    }
    Ok(get::<u32>(dev, mute_addr(scope, ELEMENT_MAIN))? != 0)
}

pub fn set_muted(dev: ObjectId, scope: Scope, muted: bool) -> Result<()> {
    if !is_settable(dev, mute_addr(scope, ELEMENT_MAIN)) {
        return Err(AudioError::Unsupported);
    }
    set(dev, mute_addr(scope, ELEMENT_MAIN), muted as u32)
}
