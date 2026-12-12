//! Property-change notifications. STUB: to be implemented.
use crate::error::Result;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    /// Device list changed (plug/unplug).
    DevicesChanged,
    DefaultOutputChanged,
    DefaultInputChanged,
    /// Volume or mute of the default output/input device changed.
    VolumeChanged,
    /// A process started/stopped using audio.
    ProcessesChanged,
}

/// Keeps listeners registered; removes them on drop.
pub struct Subscription { _private: () }

/// Register for events. `callback` may be invoked on any thread (a private serial dispatch queue).
pub fn subscribe(_callback: impl Fn(Event) + Send + Sync + 'static) -> Result<Subscription> { todo!() }
