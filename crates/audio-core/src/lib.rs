//! Core Audio access layer: devices, volume/mute (and later: listeners, process taps).
pub mod device;
pub mod error;
pub mod prop;
pub mod volume;

pub use device::{default_device, find_device, list_devices, set_default_device, Device, Scope};
pub use error::{AudioError, Result};
pub use volume::{has_mute, has_volume, is_muted, set_muted, set_volume, volume};
pub mod listener;
pub mod process;
pub mod tap;
