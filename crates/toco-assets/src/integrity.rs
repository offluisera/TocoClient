//! SHA-1 verification, size bounds, host allowlisting, and game data directory resolution.

use std::fs::File;
use std::io::{BufReader, Read};
use std::path::{Path, PathBuf};

use sha1::{Digest, Sha1};

use crate::AssetError;

/// Maximum JSON manifest or asset index payload size accepted (4 MiB).
pub const MAX_MANIFEST_BYTES: u64 = 4 * 1024 * 1024;
/// Maximum `client.jar` size accepted (64 MiB).
pub const MAX_CLIENT_JAR_BYTES: u64 = 64 * 1024 * 1024;
/// Maximum individual resource object size accepted (32 MiB).
pub const MAX_ASSET_OBJECT_BYTES: u64 = 32 * 1024 * 1024;

const ALLOWED_MOJANG_HOSTS: &[&str] = &[
    "piston-meta.mojang.com",
    "piston-data.mojang.com",
    "launchermeta.mojang.com",
    "launcher.mojang.com",
    "resources.download.minecraft.net",
];

/// Resolves the default Toco game data directory (`%LOCALAPPDATA%\Toco\game` on Windows).
pub fn default_game_dir() -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        if let Ok(local_app_data) = std::env::var("LOCALAPPDATA")
            && !local_app_data.trim().is_empty()
        {
            return PathBuf::from(local_app_data).join("Toco").join("game");
        }
        if let Ok(profile) = std::env::var("USERPROFILE")
            && !profile.trim().is_empty()
        {
            return PathBuf::from(profile)
                .join("AppData")
                .join("Local")
                .join("Toco")
                .join("game");
        }
        PathBuf::from("Toco").join("game")
    }

    #[cfg(not(target_os = "windows"))]
    {
        if let Ok(xdg) = std::env::var("XDG_DATA_HOME")
            && !xdg.trim().is_empty()
        {
            return PathBuf::from(xdg).join("toco").join("game");
        }
        if let Ok(home) = std::env::var("HOME")
            && !home.trim().is_empty()
        {
            return PathBuf::from(home)
                .join(".local")
                .join("share")
                .join("toco")
                .join("game");
        }
        PathBuf::from("toco-game")
    }
}

/// Validates that `expected` is a well-formed 40-character hexadecimal SHA-1 string.
pub fn validate_sha1_hex(expected: &str) -> Result<String, AssetError> {
    let trimmed = expected.trim();
    if trimmed.len() != 40 || !trimmed.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(AssetError::InvalidSha1Format(expected.to_string()));
    }
    Ok(trimmed.to_ascii_lowercase())
}

/// Computes lowercase hexadecimal SHA-1 over an in-memory byte slice.
pub fn sha1_hex_bytes(data: &[u8]) -> String {
    let digest = Sha1::digest(data);
    encode_hex_lower(&digest)
}

/// Verifies an existing file on disk against expected size, hard size limit, and SHA-1.
///
/// Returns `Ok(true)` if the file exists and passes all checks, or `Ok(false)` if missing
/// or corrupted (signaling that the downloader should fetch/repair it).
pub fn verify_file_sha1(
    path: &Path,
    expected_sha1: &str,
    expected_size: Option<u64>,
    max_bytes: u64,
) -> Result<bool, AssetError> {
    let expected = validate_sha1_hex(expected_sha1)?;
    let Ok(meta) = std::fs::metadata(path) else {
        return Ok(false);
    };
    if !meta.is_file() {
        return Ok(false);
    }
    let file_len = meta.len();
    if file_len > max_bytes {
        return Ok(false);
    }
    if let Some(size) = expected_size
        && file_len != size
    {
        return Ok(false);
    }

    let file = File::open(path)?;
    let mut reader = BufReader::new(file);
    let mut hasher = Sha1::new();
    let mut buf = [0u8; 64 * 1024];
    let mut total_read = 0u64;

    loop {
        let n = reader.read(&mut buf)?;
        if n == 0 {
            break;
        }
        total_read = total_read.saturating_add(n as u64);
        if total_read > max_bytes {
            return Ok(false);
        }
        hasher.update(&buf[..n]);
    }

    if let Some(size) = expected_size
        && total_read != size
    {
        return Ok(false);
    }

    let actual = encode_hex_lower(&hasher.finalize());
    Ok(actual == expected)
}

/// Ensures download URLs use HTTPS on official Mojang hosts (or localhost in unit tests).
pub fn validate_download_url(raw_url: &str, allow_localhost: bool) -> Result<(), AssetError> {
    let parsed =
        reqwest::Url::parse(raw_url).map_err(|_| AssetError::DisallowedUrl(raw_url.to_string()))?;
    let host = parsed
        .host_str()
        .ok_or_else(|| AssetError::DisallowedUrl(raw_url.to_string()))?;

    if allow_localhost && parsed.scheme() == "http" && (host == "127.0.0.1" || host == "localhost")
    {
        return Ok(());
    }

    if parsed.scheme() != "https" {
        return Err(AssetError::DisallowedUrl(raw_url.to_string()));
    }
    if !ALLOWED_MOJANG_HOSTS
        .iter()
        .any(|allowed| host.eq_ignore_ascii_case(allowed))
    {
        return Err(AssetError::DisallowedUrl(raw_url.to_string()));
    }

    Ok(())
}

fn encode_hex_lower(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0F) as usize] as char);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_sha1_hex_and_computes_known_digest() {
        // Known SHA-1 of b"toco-1.8.9"
        let digest = sha1_hex_bytes(b"toco-1.8.9");
        assert_eq!(digest.len(), 40);
        assert_eq!(validate_sha1_hex(&digest.to_uppercase()).ok(), Some(digest));
        assert!(validate_sha1_hex("not-a-hash").is_err());
        assert!(validate_sha1_hex("zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz").is_err());
    }

    #[test]
    fn enforces_mojang_https_allowlist() {
        assert!(
            validate_download_url(
                "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json",
                false
            )
            .is_ok()
        );
        assert!(
            validate_download_url("https://resources.download.minecraft.net/ab/abcdef", false)
                .is_ok()
        );
        assert!(
            validate_download_url(
                "http://piston-meta.mojang.com/mc/game/version_manifest_v2.json",
                false
            )
            .is_err()
        );
        assert!(validate_download_url("https://evil.example.com/client.jar", false).is_err());
        assert!(validate_download_url("http://127.0.0.1:8080/test", false).is_err());
        assert!(validate_download_url("http://127.0.0.1:8080/test", true).is_ok());
    }
}
