//! Thin, typed wrappers over AudioObjectGetPropertyData / SetPropertyData.
use crate::error::{check, AudioError, Result};
use objc2_core_audio::*;
use objc2_core_foundation::{CFRetained, CFString};
use std::ffi::c_void;
use std::mem::{size_of, MaybeUninit};
use std::ptr::NonNull;

pub type ObjectId = u32;

pub const SYSTEM_OBJECT: ObjectId = kAudioObjectSystemObject as ObjectId;
pub const SCOPE_GLOBAL: u32 = kAudioObjectPropertyScopeGlobal;
pub const SCOPE_INPUT: u32 = kAudioObjectPropertyScopeInput;
pub const SCOPE_OUTPUT: u32 = kAudioObjectPropertyScopeOutput;
pub const ELEMENT_MAIN: u32 = 0;

pub const fn fourcc(s: &[u8; 4]) -> u32 {
    u32::from_be_bytes(*s)
}

/// 'vmvc' — kAudioHardwareServiceDeviceProperty_VirtualMainVolume (AudioToolbox, not exported by bindings).
pub const SEL_VIRTUAL_MAIN_VOLUME: u32 = fourcc(b"vmvc");

pub fn addr(selector: u32, scope: u32, element: u32) -> AudioObjectPropertyAddress {
    AudioObjectPropertyAddress { mSelector: selector, mScope: scope, mElement: element }
}

pub fn has(obj: ObjectId, mut a: AudioObjectPropertyAddress) -> bool {
    unsafe { AudioObjectHasProperty(obj, NonNull::from(&mut a)) }
}

pub fn is_settable(obj: ObjectId, mut a: AudioObjectPropertyAddress) -> bool {
    let mut out: u8 = 0;
    let st = unsafe { AudioObjectIsPropertySettable(obj, NonNull::from(&mut a), NonNull::from(&mut out)) };
    st == 0 && out != 0
}

pub fn get<T: Copy>(obj: ObjectId, mut a: AudioObjectPropertyAddress) -> Result<T> {
    let mut v = MaybeUninit::<T>::zeroed();
    let mut size = size_of::<T>() as u32;
    let st = unsafe {
        AudioObjectGetPropertyData(
            obj,
            NonNull::from(&mut a),
            0,
            std::ptr::null(),
            NonNull::from(&mut size),
            NonNull::new_unchecked(v.as_mut_ptr() as *mut c_void),
        )
    };
    check(st)?;
    Ok(unsafe { v.assume_init() })
}

pub fn set<T: Copy>(obj: ObjectId, mut a: AudioObjectPropertyAddress, value: T) -> Result<()> {
    let mut v = value;
    let st = unsafe {
        AudioObjectSetPropertyData(
            obj,
            NonNull::from(&mut a),
            0,
            std::ptr::null(),
            size_of::<T>() as u32,
            NonNull::from(&mut v).cast(),
        )
    };
    check(st)
}

/// Read a variable-length array property (e.g. device list).
pub fn get_vec<T: Copy + Default>(obj: ObjectId, mut a: AudioObjectPropertyAddress) -> Result<Vec<T>> {
    let mut size = 0u32;
    check(unsafe { AudioObjectGetPropertyDataSize(obj, NonNull::from(&mut a), 0, std::ptr::null(), NonNull::from(&mut size)) })?;
    let n = size as usize / size_of::<T>();
    let mut out = vec![T::default(); n];
    if n == 0 {
        return Ok(out);
    }
    let mut size = (n * size_of::<T>()) as u32;
    check(unsafe {
        AudioObjectGetPropertyData(
            obj,
            NonNull::from(&mut a),
            0,
            std::ptr::null(),
            NonNull::from(&mut size),
            NonNull::new_unchecked(out.as_mut_ptr() as *mut c_void),
        )
    })?;
    out.truncate(size as usize / size_of::<T>());
    Ok(out)
}

/// Read a CFString property (the HAL hands back a +1 retained reference).
pub fn get_string(obj: ObjectId, a: AudioObjectPropertyAddress) -> Result<String> {
    let ptr: *const CFString = get(obj, a)?;
    let nn = NonNull::new(ptr as *mut CFString).ok_or(AudioError::Unsupported)?;
    let s: CFRetained<CFString> = unsafe { CFRetained::from_raw(nn) };
    Ok(s.to_string())
}
