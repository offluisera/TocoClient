//! OS credential vault (`keyring`) and secret redaction utilities.
//!
//! Only the Microsoft refresh token is persisted in the OS vault (Windows Credential Manager,
//! Linux kernel keyutils, or macOS Keychain). Access tokens live strictly in memory inside
//! [`SecretString`] and are never written to files, logs, or error strings.

use std::fmt;
use std::sync::Mutex;

use thiserror::Error;

/// Service name registered in the OS credential vault.
pub const VAULT_SERVICE: &str = "toco-client";
/// Account key used for the Microsoft OAuth refresh token.
pub const VAULT_REFRESH_KEY: &str = "microsoft-refresh-token";

/// In-memory secret wrapper whose `Debug` and `Display` implementations always redact the value.
#[derive(Clone, PartialEq, Eq)]
pub struct SecretString(String);

impl SecretString {
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    /// Exposes the inner secret strictly at the boundary where an HTTPS header/body is constructed.
    pub fn expose_secret(&self) -> &str {
        &self.0
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl fmt::Debug for SecretString {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("[REDACTED]")
    }
}

impl fmt::Display for SecretString {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("[REDACTED]")
    }
}

/// Errors produced by credential vault operations (never contains secret material).
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum VaultError {
    #[error("OS credential vault unavailable: {0}")]
    Backend(String),
}

/// Persistence interface for the Microsoft refresh token.
pub trait TokenVault: Send + Sync {
    fn save_refresh_token(&self, token: &SecretString) -> Result<(), VaultError>;
    fn load_refresh_token(&self) -> Result<Option<SecretString>, VaultError>;
    fn clear_refresh_token(&self) -> Result<(), VaultError>;
}

/// Native OS credential store backed by `keyring` (Windows Credential Manager / Linux keyutils / macOS Keychain).
#[derive(Debug, Default, Clone)]
pub struct OsKeyringVault {
    service: String,
    user: String,
}

impl OsKeyringVault {
    pub fn new() -> Self {
        Self {
            service: VAULT_SERVICE.to_string(),
            user: VAULT_REFRESH_KEY.to_string(),
        }
    }

    fn entry(&self) -> Result<keyring::Entry, VaultError> {
        keyring::Entry::new(&self.service, &self.user)
            .map_err(|err| VaultError::Backend(err.to_string()))
    }
}

impl TokenVault for OsKeyringVault {
    fn save_refresh_token(&self, token: &SecretString) -> Result<(), VaultError> {
        let entry = self.entry()?;
        entry
            .set_password(token.expose_secret())
            .map_err(|err| VaultError::Backend(err.to_string()))
    }

    fn load_refresh_token(&self) -> Result<Option<SecretString>, VaultError> {
        let entry = self.entry()?;
        match entry.get_password() {
            Ok(secret) if !secret.is_empty() => Ok(Some(SecretString::new(secret))),
            Ok(_) | Err(keyring::Error::NoEntry) => Ok(None),
            Err(err) => Err(VaultError::Backend(err.to_string())),
        }
    }

    fn clear_refresh_token(&self) -> Result<(), VaultError> {
        let entry = self.entry()?;
        match entry.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(err) => Err(VaultError::Backend(err.to_string())),
        }
    }
}

/// In-memory token vault for deterministic tests without touching the host OS keychain.
#[derive(Default)]
pub struct MemoryTokenVault {
    slot: Mutex<Option<SecretString>>,
}

impl MemoryTokenVault {
    pub fn new() -> Self {
        Self::default()
    }
}

impl TokenVault for MemoryTokenVault {
    fn save_refresh_token(&self, token: &SecretString) -> Result<(), VaultError> {
        let mut guard = self
            .slot
            .lock()
            .map_err(|_| VaultError::Backend("memory vault mutex poisoned".to_string()))?;
        *guard = Some(token.clone());
        Ok(())
    }

    fn load_refresh_token(&self) -> Result<Option<SecretString>, VaultError> {
        let guard = self
            .slot
            .lock()
            .map_err(|_| VaultError::Backend("memory vault mutex poisoned".to_string()))?;
        Ok(guard.clone())
    }

    fn clear_refresh_token(&self) -> Result<(), VaultError> {
        let mut guard = self
            .slot
            .lock()
            .map_err(|_| VaultError::Backend("memory vault mutex poisoned".to_string()))?;
        *guard = None;
        Ok(())
    }
}

/// Redacts bearer tokens, JWTs, emails, IPv4 addresses, and Windows user profile paths before logging.
pub fn redact_sensitive(raw: &str) -> String {
    let mut out = Vec::new();
    let mut redact_next = false;

    for token in raw.split_whitespace() {
        if redact_next {
            out.push("[REDACTED]".to_string());
            redact_next = false;
            continue;
        }
        let lower = token.to_ascii_lowercase();
        if lower == "bearer" || lower == "xbl3.0" {
            out.push(token.to_string());
            redact_next = true;
            continue;
        }
        if lower.starts_with("access_token=")
            || lower.starts_with("refresh_token=")
            || lower.starts_with("token=")
            || lower.starts_with("authorization=")
        {
            if let Some((k, _)) = token.split_once('=') {
                out.push(format!("{k}=[REDACTED]"));
            } else {
                out.push("[REDACTED]".to_string());
            }
            continue;
        }
        if looks_like_jwt(token) || looks_like_email(token) || looks_like_ipv4(token) {
            out.push("[REDACTED]".to_string());
            continue;
        }
        out.push(redact_user_path(token));
    }

    out.join(" ")
}

fn looks_like_jwt(s: &str) -> bool {
    let trimmed = s.trim_matches(|c: char| matches!(c, '"' | '\'' | ',' | ';'));
    let parts: Vec<&str> = trimmed.split('.').collect();
    parts.len() == 3
        && parts[0].len() >= 8
        && parts[1].len() >= 8
        && parts.iter().all(|p| {
            p.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        })
}

fn looks_like_email(s: &str) -> bool {
    let trimmed = s.trim_matches(|c: char| matches!(c, '"' | '\'' | ',' | ';' | '<' | '>'));
    if let Some((local, domain)) = trimmed.split_once('@') {
        !local.is_empty()
            && domain.contains('.')
            && !domain.starts_with('.')
            && !domain.ends_with('.')
    } else {
        false
    }
}

fn looks_like_ipv4(s: &str) -> bool {
    let trimmed = s.trim_matches(|c: char| matches!(c, '"' | '\'' | ',' | ';' | '(' | ')'));
    let host = trimmed.split(':').next().unwrap_or(trimmed);
    let octets: Vec<&str> = host.split('.').collect();
    octets.len() == 4 && octets.iter().all(|o| o.parse::<u8>().is_ok())
}

fn redact_user_path(s: &str) -> String {
    for marker in ["\\Users\\", "/Users/", "/home/"] {
        if let Some(idx) = s.find(marker) {
            let prefix = &s[..idx + marker.len()];
            let rest = &s[idx + marker.len()..];
            let sep = if marker.contains('\\') { '\\' } else { '/' };
            if let Some(end) = rest.find(sep) {
                return format!("{prefix}[USER]{}", &rest[end..]);
            }
            return format!("{prefix}[USER]");
        }
    }
    s.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secret_string_never_leaks_in_debug_or_display() {
        let secret = SecretString::new("super_secret_mc_token_12345");
        assert_eq!(format!("{secret:?}"), "[REDACTED]");
        assert_eq!(format!("{secret}"), "[REDACTED]");
        assert!(!format!("{secret:?}").contains("super_secret"));
    }

    #[test]
    fn memory_vault_stores_loads_and_clears_refresh_token() {
        let vault = MemoryTokenVault::new();
        assert_eq!(vault.load_refresh_token(), Ok(None));

        let token = SecretString::new("refresh_xyz");
        assert_eq!(vault.save_refresh_token(&token), Ok(()));
        assert_eq!(
            vault
                .load_refresh_token()
                .ok()
                .flatten()
                .map(|s| s.expose_secret().to_string()),
            Some("refresh_xyz".to_string())
        );

        assert_eq!(vault.clear_refresh_token(), Ok(()));
        assert_eq!(vault.load_refresh_token(), Ok(None));
    }

    #[test]
    fn redact_sensitive_masks_tokens_emails_ips_and_user_paths() {
        let line = "Bearer eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0NSJ9.signature user@example.com 192.168.1.42:25565 C:\\Users\\Luis\\AppData\\Toco";
        let safe = redact_sensitive(line);
        assert!(!safe.contains("eyJhbGci"));
        assert!(!safe.contains("user@example.com"));
        assert!(!safe.contains("192.168.1.42"));
        assert!(!safe.contains("Luis"));
        assert!(safe.contains("C:\\Users\\[USER]\\AppData\\Toco"));
    }
}
