use thiserror::Error;

#[derive(Debug, Error)]
pub enum AudioError {
    #[error("Core Audio error {0} ({1})")]
    Os(i32, String),
    #[error("device not found: {0}")]
    DeviceNotFound(String),
    #[error("property not supported")]
    Unsupported,
    #[error("System Audio Recording permission denied or process taps unsupported")]
    PermissionDenied,
}

pub type Result<T> = std::result::Result<T, AudioError>;

/// Render an OSStatus as its four-char code when printable, else as a number.
pub(crate) fn check(status: i32) -> Result<()> {
    if status == 0 {
        return Ok(());
    }
    let b = status.to_be_bytes();
    let code = if b.iter().all(|c| (0x20..0x7f).contains(c)) {
        String::from_utf8_lossy(&b).into_owned()
    } else {
        status.to_string()
    };
    Err(AudioError::Os(status, code))
}

impl AudioError {
    /// True if this error looks like the System Audio Recording permission was denied.
    pub fn is_permission_denied(&self) -> bool {
        matches!(self, AudioError::PermissionDenied)
    }
}
