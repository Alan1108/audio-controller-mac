//! Per-app volume via Core Audio process taps (macOS 14.2+). STUB: to be implemented.
use crate::error::Result;

pub struct AppVolumeController { _private: () }

impl AppVolumeController {
    pub fn new() -> Self { todo!() }
    /// Set gain for an app (1.0 = untouched, 0.0 = mute, up to 1.5). At 1.0 the tap is torn down.
    /// `process_objects` are from `AudioApp::process_objects`.
    pub fn set_gain(&mut self, _bundle_id: &str, _process_objects: &[u32], _gain: f32) -> Result<()> { todo!() }
    pub fn gain(&self, _bundle_id: &str) -> f32 { todo!() }
    /// Rebuild all active sessions against the (new) default output device.
    pub fn rebuild_for_default_output(&mut self) -> Result<()> { todo!() }
    /// Drop sessions whose bundle id is not in `alive` (process exited).
    pub fn retain_alive(&mut self, _alive: &[String]) { todo!() }
    /// Tear everything down (also done on Drop).
    pub fn shutdown(&mut self) { todo!() }
}
