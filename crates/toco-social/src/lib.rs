//! Social integrations: Discord Rich Presence ("Toco Client") and the `MusicProvider` trait.
//!
//! Synthonize's API does not exist yet: only [`MockProvider`] is provided and no remote URLs are invented.

use thiserror::Error;

/// Exact application name displayed in Discord Rich Presence.
pub const DISCORD_APP_NAME: &str = "Toco Client";

/// Discord Rich Presence settings (server address is hidden by default).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DiscordSettings {
    pub enabled: bool,
    pub show_music: bool,
    pub show_server: bool,
}

impl Default for DiscordSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            show_music: true,
            show_server: false,
        }
    }
}

/// Current playback metadata returned by a [`MusicProvider`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrackInfo {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub duration_secs: u32,
    pub position_secs: u32,
}

/// Errors emitted by music providers.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum SocialError {
    /// Music service is not connected yet.
    #[error("music provider is not connected")]
    NotConnected,
}

/// Provider abstraction for future Synthonize integration.
pub trait MusicProvider {
    fn is_connected(&self) -> bool;
    fn current_track(&self) -> Result<Option<TrackInfo>, SocialError>;
}

/// Offline mock provider used until the Synthonize API exists.
#[derive(Debug, Default)]
pub struct MockProvider;

impl MusicProvider for MockProvider {
    fn is_connected(&self) -> bool {
        false
    }

    fn current_track(&self) -> Result<Option<TrackInfo>, SocialError> {
        Err(SocialError::NotConnected)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn discord_hides_server_by_default_and_mock_music_is_disconnected() {
        let discord = DiscordSettings::default();
        assert!(discord.enabled);
        assert!(!discord.show_server);
        assert_eq!(DISCORD_APP_NAME, "Toco Client");

        let music = MockProvider;
        assert!(!music.is_connected());
        assert_eq!(music.current_track(), Err(SocialError::NotConnected));
    }
}
