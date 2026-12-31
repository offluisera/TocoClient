//! Microsoft OAuth (PKCE + Device Code fallback), Xbox Live, XSTS, Minecraft entitlement
//! verification, and OS keyring storage.
//!
//! Enforces rule 4 & 7 of the project specification: only verified original Minecraft Java
//! accounts may unlock Play. There is no offline mode and tokens are never logged or written
//! to plain files.

pub mod oauth;
pub mod pkce;
pub mod vault;

use thiserror::Error;

pub use oauth::{
    ActiveSession, AuthEndpoints, DeviceCodeChallenge, MicrosoftAuthConfig, MicrosoftAuthenticator,
    OAUTH_SCOPE, PendingBrowserAuth, map_xsts_xerr,
};
pub use pkce::PkcePair;
pub use vault::{
    MemoryTokenVault, OsKeyringVault, SecretString, TokenVault, VAULT_REFRESH_KEY, VAULT_SERVICE,
    VaultError, redact_sensitive,
};

/// Verified Minecraft Java player profile (contains no secrets or tokens).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedAccount {
    pub username: String,
    pub uuid: String,
    pub owns_minecraft_java: bool,
}

/// High-level authentication state displayed by the native UI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuthState {
    /// No account signed in yet.
    SignedOut,
    /// Waiting for the user to finish OAuth PKCE in the system browser.
    WaitingBrowser,
    /// Authenticated with a verified original Minecraft Java account.
    SignedIn(VerifiedAccount),
    /// Sign-in failed with a user-actionable reason.
    Failed(AuthError),
}

/// Errors mapped to localized, clear messages for the login screen.
#[derive(Debug, Clone, Error, PartialEq, Eq)]
pub enum AuthError {
    /// Microsoft account does not own Minecraft Java Edition.
    #[error("account does not own Minecraft Java Edition")]
    MissingEntitlement,
    /// Account has no Xbox profile configured.
    #[error("Microsoft account has no Xbox profile")]
    MissingXboxProfile,
    /// Child account is not part of a Microsoft Family group.
    #[error("child account requires a Microsoft Family group")]
    ChildAccountNoFamily,
    /// Device is offline or authentication host is unreachable.
    #[error("no internet connection")]
    Offline,
    /// Azure app approval for Minecraft Services API is still pending (HTTP 403).
    #[error("Microsoft app approval for Minecraft API is pending")]
    AppApprovalPending,
    /// Azure Application (client) ID is not configured yet (`TOCO_MSA_CLIENT_ID`).
    #[error("Microsoft Azure client ID is not configured")]
    ClientIdNotConfigured,
    /// User cancelled browser sign-in.
    #[error("sign-in was cancelled")]
    Cancelled,
    /// Browser callback or device code timed out.
    #[error("sign-in timed out")]
    TimedOut,
    /// Failed to bind or read local loopback OAuth callback.
    #[error("local OAuth callback failed: {0}")]
    LocalCallbackFailed(String),
    /// OS credential vault failed.
    #[error("credential vault error: {0}")]
    VaultFailed(String),
    /// Cryptographic RNG failure.
    #[error("crypto error: {0}")]
    Crypto(String),
    /// Unexpected HTTP/JSON error from authentication service.
    #[error("authentication service error: {0}")]
    Protocol(String),
}

impl AuthState {
    /// Returns `true` strictly when a verified original account owns Minecraft Java.
    pub fn can_play(&self) -> bool {
        matches!(self, Self::SignedIn(acc) if acc.owns_minecraft_java)
    }
}

/// Opens a URL in the user's default system browser without embedding any webview.
pub fn open_system_browser(url: &str) -> Result<(), AuthError> {
    if !(url.starts_with("https://") || url.starts_with("http://127.0.0.1:")) {
        return Err(AuthError::Protocol(
            "refused non-HTTPS auth URL".to_string(),
        ));
    }
    #[cfg(target_os = "windows")]
    let status = std::process::Command::new("cmd")
        .args(["/C", "start", "", url])
        .spawn();
    #[cfg(target_os = "macos")]
    let status = std::process::Command::new("open").arg(url).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let status = std::process::Command::new("xdg-open").arg(url).spawn();

    status
        .map(|_| ())
        .map_err(|err| AuthError::LocalCallbackFailed(err.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn play_requires_verified_entitlement() {
        assert!(!AuthState::SignedOut.can_play());
        assert!(!AuthState::WaitingBrowser.can_play());
        assert!(!AuthState::Failed(AuthError::MissingEntitlement).can_play());

        let unowned = AuthState::SignedIn(VerifiedAccount {
            username: "Player".to_string(),
            uuid: "00000000-0000-0000-0000-000000000000".to_string(),
            owns_minecraft_java: false,
        });
        assert!(!unowned.can_play());

        let owned = AuthState::SignedIn(VerifiedAccount {
            username: "TocoTester".to_string(),
            uuid: "11111111-1111-1111-1111-111111111111".to_string(),
            owns_minecraft_java: true,
        });
        assert!(owned.can_play());
    }
}
