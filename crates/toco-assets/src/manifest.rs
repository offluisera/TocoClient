//! Official Mojang `version_manifest_v2.json`, version details (`1.8.9.json`), and asset index (`1.8.json`) schemas.

use std::collections::BTreeMap;

use serde::Deserialize;

use crate::AssetError;
use crate::integrity::validate_sha1_hex;

/// Target Minecraft Java version supported by Toco Client.
pub const TARGET_MINECRAFT_VERSION: &str = "1.8.9";

/// Official Mojang v2 version manifest endpoint.
pub const MOJANG_VERSION_MANIFEST_V2_URL: &str =
    "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json";

/// Official Mojang hashed asset objects CDN base URL.
pub const MOJANG_RESOURCES_BASE_URL: &str = "https://resources.download.minecraft.net";

/// Top-level `version_manifest_v2.json` document.
#[derive(Debug, Clone, Deserialize)]
pub struct VersionManifestV2 {
    pub versions: Vec<VersionEntry>,
}

/// Single version entry inside `version_manifest_v2.json`.
#[derive(Debug, Clone, Deserialize)]
pub struct VersionEntry {
    pub id: String,
    pub url: String,
    pub sha1: String,
}

/// Version metadata JSON (`<version>.json`, e.g., `1.8.9.json`).
#[derive(Debug, Clone, Deserialize)]
pub struct VersionDetails {
    pub id: String,
    #[serde(rename = "assetIndex")]
    pub asset_index: AssetIndexRef,
    pub downloads: VersionDownloads,
}

/// Reference to the version's asset index JSON (for 1.8.9, id `"1.8"`).
#[derive(Debug, Clone, Deserialize)]
pub struct AssetIndexRef {
    pub id: String,
    pub sha1: String,
    pub size: u64,
    #[serde(rename = "totalSize")]
    pub total_size: u64,
    pub url: String,
}

/// Download artifacts block inside `<version>.json`.
#[derive(Debug, Clone, Deserialize)]
pub struct VersionDownloads {
    pub client: DownloadArtifact,
}

/// Single downloadable file with expected SHA-1 and byte size.
#[derive(Debug, Clone, Deserialize)]
pub struct DownloadArtifact {
    pub sha1: String,
    pub size: u64,
    pub url: String,
}

/// Asset index document (`assets/indexes/<id>.json`) mapping virtual asset paths to content hashes.
#[derive(Debug, Clone, Deserialize)]
pub struct AssetIndex {
    pub objects: BTreeMap<String, AssetObject>,
}

/// Single hashed resource object in [`AssetIndex`].
#[derive(Debug, Clone, Deserialize)]
pub struct AssetObject {
    pub hash: String,
    pub size: u64,
}

impl VersionManifestV2 {
    /// Locates the requested version entry (e.g. `"1.8.9"`).
    pub fn find_version(&self, version_id: &str) -> Result<&VersionEntry, AssetError> {
        self.versions
            .iter()
            .find(|v| v.id == version_id)
            .ok_or_else(|| AssetError::VersionNotFound(version_id.to_string()))
    }
}

impl AssetObject {
    /// Validates the object's SHA-1 hash and returns its two-character prefix directory (`&hash[0..2]`).
    pub fn validated_hash(&self) -> Result<String, AssetError> {
        validate_sha1_hex(&self.hash)
    }

    /// Builds the official resource download URL `<base>/<hash[0..2]>/<hash>`.
    pub fn download_url(&self, resources_base_url: &str) -> Result<String, AssetError> {
        let hash = self.validated_hash()?;
        let prefix = &hash[..2];
        let base = resources_base_url.trim_end_matches('/');
        Ok(format!("{base}/{prefix}/{hash}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_synthetic_mojang_manifest_and_asset_index() {
        let manifest_json = r#"{
            "versions": [
                {
                    "id": "1.8.9",
                    "url": "https://piston-meta.mojang.com/v1/packages/0000000000000000000000000000000000000000/1.8.9.json",
                    "sha1": "0123456789abcdef0123456789abcdef01234567"
                }
            ]
        }"#;
        let parsed: Result<VersionManifestV2, _> = serde_json::from_str(manifest_json);
        assert!(parsed.is_ok());
        if let Ok(manifest) = parsed {
            let entry = manifest.find_version(TARGET_MINECRAFT_VERSION);
            assert!(entry.is_ok());
            assert!(manifest.find_version("9.9.9").is_err());
        }

        let index_json = r#"{
            "objects": {
                "minecraft/sounds/click.ogg": {
                    "hash": "abcdef0123456789abcdef0123456789abcdef01",
                    "size": 1234
                }
            }
        }"#;
        let index: Result<AssetIndex, _> = serde_json::from_str(index_json);
        assert!(index.is_ok());
        if let Ok(idx) = index
            && let Some(obj) = idx.objects.get("minecraft/sounds/click.ogg")
        {
            assert_eq!(
                obj.download_url(MOJANG_RESOURCES_BASE_URL).ok(),
                Some(
                    "https://resources.download.minecraft.net/ab/abcdef0123456789abcdef0123456789abcdef01"
                        .to_string()
                )
            );
        }
    }
}
