//! Synthetic media key presses. STUB: to be implemented.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaKey { PlayPause, Next, Previous }

/// Post a key down+up for `key` to the system. Needs Accessibility permission.
pub fn send(_key: MediaKey) { todo!() }

/// True if the app is trusted for Accessibility; when `prompt` is true, shows the system prompt.
pub fn accessibility_trusted(_prompt: bool) -> bool { todo!() }
