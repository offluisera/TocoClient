//! Dedicated audio subsystem for game sounds and music playback.
//!
//! Runs off the main frame thread and must never block gameplay on disk I/O.

use thiserror::Error;

/// Audio configuration values clamped to safe normalized ranges.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AudioConfig {
    pub master_volume: f32,
    pub music_volume: f32,
    pub duck_music_in_combat: bool,
}

impl Default for AudioConfig {
    fn default() -> Self {
        Self {
            master_volume: 1.0,
            music_volume: 0.7,
            duck_music_in_combat: false,
        }
    }
}

/// Errors emitted by audio device initialization or playback.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum AudioError {
    /// No output audio device is currently available.
    #[error("no audio output device available")]
    NoOutputDevice,
}

/// Clamps a volume scalar to `[0.0, 1.0]`.
pub fn clamp_volume(volume: f32) -> f32 {
    if volume.is_nan() {
        return 0.0;
    }
    volume.clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clamps_volume_safely() {
        assert_eq!(clamp_volume(1.5), 1.0);
        assert_eq!(clamp_volume(-0.2), 0.0);
        assert_eq!(clamp_volume(f32::NAN), 0.0);
        assert!(!AudioConfig::default().duck_music_in_combat);
    }
}
