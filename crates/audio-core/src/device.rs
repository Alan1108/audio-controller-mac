use crate::error::{AudioError, Result};
use crate::prop::*;
use objc2_core_audio::*;
use objc2_core_audio_types::AudioBufferList;
use std::ffi::c_void;
use std::ptr::NonNull;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Scope {
    Output,
    Input,
}

impl Scope {
    pub fn raw(self) -> u32 {
        match self {
            Scope::Output => SCOPE_OUTPUT,
            Scope::Input => SCOPE_INPUT,
        }
    }
    fn default_selector(self) -> u32 {
        match self {
            Scope::Output => kAudioHardwarePropertyDefaultOutputDevice,
            Scope::Input => kAudioHardwarePropertyDefaultInputDevice,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Device {
    pub id: ObjectId,
    pub uid: String,
    pub name: String,
    pub transport: String,
    pub is_default: bool,
}

fn transport_name(t: u32) -> &'static str {
    match t {
        x if x == fourcc(b"bltn") => "Built-in",
        x if x == fourcc(b"blue") || x == fourcc(b"blea") => "Bluetooth",
        x if x == fourcc(b"usb ") => "USB",
        x if x == fourcc(b"hdmi") => "HDMI",
        x if x == fourcc(b"dprt") => "DisplayPort",
        x if x == fourcc(b"airp") => "AirPlay",
        x if x == fourcc(b"virt") => "Virtual",
        x if x == fourcc(b"grup") => "Aggregate",
        _ => "Other",
    }
}

/// Number of channels a device exposes in the given scope.
fn channel_count(dev: ObjectId, scope: Scope) -> u32 {
    let mut a = addr(kAudioDevicePropertyStreamConfiguration, scope.raw(), ELEMENT_MAIN);
    let mut size = 0u32;
    let ok = unsafe {
        AudioObjectGetPropertyDataSize(dev, NonNull::from(&mut a), 0, std::ptr::null(), NonNull::from(&mut size))
    };
    if ok != 0 || size == 0 {
        return 0;
    }
    // AudioBufferList is variable-length: use a u64-aligned scratch buffer.
    let mut buf = vec![0u64; (size as usize).div_ceil(8)];
    let ok = unsafe {
        AudioObjectGetPropertyData(
            dev,
            NonNull::from(&mut a),
            0,
            std::ptr::null(),
            NonNull::from(&mut size),
            NonNull::new_unchecked(buf.as_mut_ptr() as *mut c_void),
        )
    };
    if ok != 0 {
        return 0;
    }
    let list = buf.as_ptr() as *const AudioBufferList;
    unsafe {
        let n = (*list).mNumberBuffers as usize;
        let first = (*list).mBuffers.as_ptr();
        (0..n).map(|i| (*first.add(i)).mNumberChannels).sum()
    }
}

pub fn default_device(scope: Scope) -> Result<ObjectId> {
    get(SYSTEM_OBJECT, addr(scope.default_selector(), SCOPE_GLOBAL, ELEMENT_MAIN))
}

pub fn set_default_device(scope: Scope, id: ObjectId) -> Result<()> {
    set(SYSTEM_OBJECT, addr(scope.default_selector(), SCOPE_GLOBAL, ELEMENT_MAIN), id)
}

pub fn device_uid(id: ObjectId) -> Result<String> {
    get_string(id, addr(kAudioDevicePropertyDeviceUID, SCOPE_GLOBAL, ELEMENT_MAIN))
}

pub fn device_name(id: ObjectId) -> Result<String> {
    get_string(id, addr(kAudioObjectPropertyName, SCOPE_GLOBAL, ELEMENT_MAIN))
}

pub fn list_devices(scope: Scope) -> Result<Vec<Device>> {
    let ids: Vec<ObjectId> = get_vec(SYSTEM_OBJECT, addr(kAudioHardwarePropertyDevices, SCOPE_GLOBAL, ELEMENT_MAIN))?;
    let default = default_device(scope).unwrap_or(0);
    let mut out = Vec::new();
    for id in ids {
        if channel_count(id, scope) == 0 {
            continue;
        }
        // Skip our own private aggregate devices created for process taps.
        let uid = device_uid(id).unwrap_or_default();
        let transport = get::<u32>(id, addr(kAudioDevicePropertyTransportType, SCOPE_GLOBAL, ELEMENT_MAIN))
            .map(transport_name)
            .unwrap_or("Other")
            .to_string();
        out.push(Device {
            id,
            uid,
            name: device_name(id).unwrap_or_else(|_| format!("Device {id}")),
            transport,
            is_default: id == default,
        });
    }
    Ok(out)
}

/// Find a device by exact UID or case-insensitive name substring.
pub fn find_device(scope: Scope, query: &str) -> Result<Device> {
    let q = query.to_lowercase();
    let devices = list_devices(scope)?;
    devices
        .iter()
        .find(|d| d.uid == query)
        .or_else(|| devices.iter().find(|d| d.name.to_lowercase() == q))
        .or_else(|| devices.iter().find(|d| d.name.to_lowercase().contains(&q)))
        .cloned()
        .ok_or_else(|| AudioError::DeviceNotFound(query.to_string()))
}
