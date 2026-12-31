//! Signed manifest verification (Ed25519 + SHA-256) and atomic executable update logic.

use thiserror::Error;

/// Semantic version triple used to prevent downgrade attacks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct SemVer {
    pub major: u32,
    pub minor: u32,
    pub patch: u32,
}

/// Errors produced when validating an update manifest or binary payload.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum UpdateError {
    /// Candidate version is equal to or older than the running version.
    #[error("update version is not newer than current version")]
    NotNewerVersion,
    /// Manifest URL is not HTTPS or not on the allowlist.
    #[error("update manifest URL is not allowed")]
    DisallowedUrl,
}

/// Ensures an incoming update strictly increases the client version.
pub fn validate_upgrade(current: SemVer, candidate: SemVer) -> Result<(), UpdateError> {
    if candidate <= current {
        return Err(UpdateError::NotNewerVersion);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_equal_or_older_versions() {
        let v010 = SemVer {
            major: 0,
            minor: 1,
            patch: 0,
        };
        let v011 = SemVer {
            major: 0,
            minor: 1,
            patch: 1,
        };
        assert_eq!(
            validate_upgrade(v010, v010),
            Err(UpdateError::NotNewerVersion)
        );
        assert_eq!(
            validate_upgrade(v011, v010),
            Err(UpdateError::NotNewerVersion)
        );
        assert_eq!(validate_upgrade(v010, v011), Ok(()));
    }
}
