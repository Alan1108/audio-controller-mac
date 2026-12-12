//! Audio-producing processes. STUB: to be implemented.
use crate::error::Result;

#[derive(Debug, Clone)]
pub struct AudioApp {
    /// Bundle id of the owning app, e.g. "com.spotify.client" (helpers grouped under their parent app).
    pub bundle_id: String,
    /// Main process pid (used by the UI to look up name/icon via NSRunningApplication).
    pub pid: i32,
    /// Core Audio process object ids of every process in the group (what a tap needs).
    pub process_objects: Vec<u32>,
    /// True if currently outputting audio.
    pub running_output: bool,
}

/// All processes Core Audio knows about that have/ had audio output, grouped per app.
pub fn list_audio_apps() -> Result<Vec<AudioApp>> { todo!() }
