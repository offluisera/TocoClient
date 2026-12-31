//! Asset management: embedded original Toco brand artwork, resumable Mojang 1.8.9 downloader,
//! SHA-1 verification, and safe `client.jar` asset extraction (`assets/minecraft/**` only).
//!
//! Minecraft files are NEVER stored in this repository, tests, or installer.

pub mod atlas;
pub mod downloader;
pub mod integrity;
pub mod jar;
pub mod manifest;

use thiserror::Error;

pub use atlas::{BLOCK_TEXTURE_PATHS, BlockTextureArray, load_block_texture_array};
pub use downloader::{
    DownloadConfig, DownloadProgress, DownloadStage, InstalledAssets, check_local_1_8_9_integrity,
    ensure_1_8_9_assets,
};
pub use integrity::default_game_dir;
pub use jar::SafeJarReader;
pub use manifest::TARGET_MINECRAFT_VERSION;

/// Embedded Toco mascot poses extracted from original Toco brand artwork.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MascotPose {
    /// Neutral arms-crossed pose (Login / Home).
    Idle,
    /// Listening to music with headphones (Synthonize / Music).
    Listening,
    /// Running pose (Downloading / Updating).
    Running,
    /// Celebrating pose (Onboarding complete / Success).
    Celebrating,
    /// Confused pose (Error / Offline).
    Confused,
    /// Sleeping pose (Empty list).
    Sleeping,
}

/// Decoded RGBA8 bitmap ready for upload to `wgpu`.
#[derive(Debug, Clone)]
pub struct DecodedImage {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// Errors produced when decoding, downloading, verifying, or reading Toco/Minecraft assets.
#[derive(Debug, Error)]
pub enum AssetError {
    /// Embedded PNG could not be decoded.
    #[error("failed to decode embedded asset: {0}")]
    Decode(#[from] image::ImageError),
    /// Filesystem I/O failure.
    #[error("asset I/O error: {0}")]
    Io(#[from] std::io::Error),
    /// ZIP/JAR read failure.
    #[error("archive read error: {0}")]
    Zip(#[from] zip::result::ZipError),
    /// HTTP network or status error.
    #[error("download error: {0}")]
    Http(String),
    /// Manifest or asset index JSON parse error.
    #[error("invalid manifest JSON: {0}")]
    Json(String),
    /// Requested Minecraft version was missing from Mojang's manifest.
    #[error("Minecraft version '{0}' was not found in version manifest")]
    VersionNotFound(String),
    /// Malformed SHA-1 string (must be 40 hex characters).
    #[error("invalid SHA-1 format: {0}")]
    InvalidSha1Format(String),
    /// URL failed HTTPS / Mojang host allowlist verification.
    #[error("disallowed download URL: {0}")]
    DisallowedUrl(String),
    /// File exceeded the configured safety byte cap.
    #[error("file from {url} is too large ({size} bytes, limit {limit} bytes)")]
    FileTooLarge { url: String, size: u64, limit: u64 },
    /// Downloaded file byte length did not match the manifest.
    #[error("size mismatch for {url}: expected {expected} bytes, got {actual}")]
    SizeMismatch {
        url: String,
        expected: u64,
        actual: u64,
    },
    /// Downloaded file failed SHA-1 integrity verification.
    #[error("SHA-1 mismatch for {path}: expected {expected}, got {actual}")]
    ChecksumMismatch {
        path: String,
        expected: String,
        actual: String,
    },
    /// ZIP/JAR contained an unsafe path (`..`, absolute path, or backslash).
    #[error("unsafe archive path rejected: {0}")]
    UnsafeArchivePath(String),
    /// Attempted to read a forbidden entry (such as `.class` or outside `assets/minecraft/`).
    #[error("forbidden JAR entry rejected (only assets/minecraft/** is allowed): {0}")]
    ForbiddenJarEntry(String),
    /// Archive exceeded maximum allowed number of entries.
    #[error("archive has {count} entries, exceeding limit of {limit}")]
    TooManyArchiveEntries { count: usize, limit: usize },
    /// Single archive entry exceeded maximum uncompressed byte cap.
    #[error("archive entry '{path}' ({size} bytes) exceeds limit of {limit} bytes")]
    ArchiveEntryTooLarge { path: String, size: u64, limit: u64 },
}

const MASCOT_IDLE_PNG: &[u8] = include_bytes!("../../../assets/mascot/toco-parado.png");
const MASCOT_LISTENING_PNG: &[u8] = include_bytes!("../../../assets/mascot/toco-ouvindo.png");
const MASCOT_RUNNING_PNG: &[u8] = include_bytes!("../../../assets/mascot/toco-correndo.png");
const MASCOT_CELEBRATING_PNG: &[u8] = include_bytes!("../../../assets/mascot/toco-comemorando.png");
const MASCOT_CONFUSED_PNG: &[u8] = include_bytes!("../../../assets/mascot/toco-confuso.png");
const MASCOT_SLEEPING_PNG: &[u8] = include_bytes!("../../../assets/mascot/toco-dormindo.png");
const BRAND_ICON_PNG: &[u8] = include_bytes!("../../../assets/brand/toco-icon-128.png");

/// Returns the raw PNG bytes for the embedded 128x128 Toco app icon.
pub const fn brand_icon_png_bytes() -> &'static [u8] {
    BRAND_ICON_PNG
}

/// Decodes the embedded 128x128 Toco brand icon into RGBA8 pixel data.
pub fn decode_brand_icon() -> Result<DecodedImage, AssetError> {
    let img =
        image::load_from_memory_with_format(BRAND_ICON_PNG, image::ImageFormat::Png)?.to_rgba8();
    let (width, height) = img.dimensions();
    Ok(DecodedImage {
        width,
        height,
        rgba: img.into_raw(),
    })
}

/// Returns the raw PNG bytes for an original Toco mascot pose.
pub const fn mascot_png_bytes(pose: MascotPose) -> &'static [u8] {
    match pose {
        MascotPose::Idle => MASCOT_IDLE_PNG,
        MascotPose::Listening => MASCOT_LISTENING_PNG,
        MascotPose::Running => MASCOT_RUNNING_PNG,
        MascotPose::Celebrating => MASCOT_CELEBRATING_PNG,
        MascotPose::Confused => MASCOT_CONFUSED_PNG,
        MascotPose::Sleeping => MASCOT_SLEEPING_PNG,
    }
}

/// Decodes an embedded Toco mascot pose into RGBA8 pixel data.
pub fn decode_mascot(pose: MascotPose) -> Result<DecodedImage, AssetError> {
    let img = image::load_from_memory_with_format(mascot_png_bytes(pose), image::ImageFormat::Png)?
        .to_rgba8();
    let (width, height) = img.dimensions();
    Ok(DecodedImage {
        width,
        height,
        rgba: img.into_raw(),
    })
}

/// Returns all mascot poses in deterministic order.
pub const fn all_mascot_poses() -> [MascotPose; 6] {
    [
        MascotPose::Idle,
        MascotPose::Listening,
        MascotPose::Running,
        MascotPose::Celebrating,
        MascotPose::Confused,
        MascotPose::Sleeping,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_all_embedded_toco_mascot_poses() {
        for pose in all_mascot_poses() {
            let decoded = decode_mascot(pose);
            assert!(decoded.is_ok(), "failed to decode {pose:?}");
            if let Ok(img) = decoded {
                assert!(img.width > 0 && img.height > 0);
                assert_eq!(img.rgba.len(), (img.width * img.height * 4) as usize);
            }
        }
    }
}
