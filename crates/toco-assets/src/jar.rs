//! Safe read-only reader for `client.jar` and ZIP resource packs.
//!
//! Enforces section 4 of `docs/PLANO_TOCO_NATIVO.md`:
//! - Reads ONLY files under `assets/minecraft/**`
//! - NEVER reads, executes, or inspects `.class` bytecode
//! - Rejects path traversal (`..`), absolute paths, backslashes, zip bombs, and excessive entry counts

use std::fs::File;
use std::io::{Read, Seek};
use std::path::Path;

use zip::ZipArchive;

use crate::AssetError;

/// Maximum number of entries allowed in a ZIP/JAR archive.
pub const MAX_ZIP_ENTRIES: usize = 12_000;
/// Maximum uncompressed size allowed when reading a single asset entry (16 MiB).
pub const MAX_ZIP_ENTRY_BYTES: u64 = 16 * 1024 * 1024;

const ALLOWED_ASSET_PREFIX: &str = "assets/minecraft/";

/// Validates that a ZIP entry path is strictly inside `assets/minecraft/**` and free of traversal or `.class`.
pub fn validate_jar_asset_path(raw: &str) -> Result<&str, AssetError> {
    if raw.is_empty()
        || raw.contains('\0')
        || raw.contains('\\')
        || raw.starts_with('/')
        || raw.contains(':')
        || raw.ends_with('/')
    {
        return Err(AssetError::UnsafeArchivePath(raw.to_string()));
    }

    for segment in raw.split('/') {
        if segment.is_empty() || segment == "." || segment == ".." {
            return Err(AssetError::UnsafeArchivePath(raw.to_string()));
        }
    }

    if raw.to_ascii_lowercase().ends_with(".class") {
        return Err(AssetError::ForbiddenJarEntry(raw.to_string()));
    }

    if !raw.starts_with(ALLOWED_ASSET_PREFIX) {
        return Err(AssetError::ForbiddenJarEntry(raw.to_string()));
    }

    Ok(raw)
}

/// Safe, bounded reader over `client.jar` (or any ZIP stream in tests) restricted to `assets/minecraft/**`.
pub struct SafeJarReader<R: Read + Seek> {
    archive: ZipArchive<R>,
}

impl SafeJarReader<File> {
    /// Opens a `client.jar` or resource pack ZIP from disk and enforces archive entry count limits.
    pub fn open(path: &Path) -> Result<Self, AssetError> {
        let file = File::open(path)?;
        Self::from_reader(file)
    }
}

impl<R: Read + Seek> SafeJarReader<R> {
    /// Wraps any seekable ZIP stream and validates total entry count immediately.
    pub fn from_reader(reader: R) -> Result<Self, AssetError> {
        let archive = ZipArchive::new(reader)?;
        if archive.len() > MAX_ZIP_ENTRIES {
            return Err(AssetError::TooManyArchiveEntries {
                count: archive.len(),
                limit: MAX_ZIP_ENTRIES,
            });
        }
        Ok(Self { archive })
    }

    /// Lists all safe asset paths strictly under `assets/minecraft/**`.
    ///
    /// Any archive containing a path-traversal entry (`..`, absolute path, etc.) is rejected outright.
    pub fn list_minecraft_assets(&mut self) -> Result<Vec<String>, AssetError> {
        let mut assets = Vec::new();
        for idx in 0..self.archive.len() {
            let entry = self.archive.by_index(idx)?;
            let name = entry.name()?.into_owned();
            if is_malicious_path(&name) {
                return Err(AssetError::UnsafeArchivePath(name));
            }
            if validate_jar_asset_path(&name).is_ok() {
                assets.push(name);
            }
        }
        Ok(assets)
    }

    /// Reads a single asset strictly under `assets/minecraft/**` with a hard uncompressed byte cap.
    pub fn read_asset(&mut self, asset_path: &str) -> Result<Vec<u8>, AssetError> {
        let safe_path = validate_jar_asset_path(asset_path)?;
        let entry = self.archive.by_name(safe_path)?;
        if entry.size() > MAX_ZIP_ENTRY_BYTES {
            return Err(AssetError::ArchiveEntryTooLarge {
                path: safe_path.to_string(),
                size: entry.size(),
                limit: MAX_ZIP_ENTRY_BYTES,
            });
        }

        // Enforce actual decompressed byte limit even if the ZIP header lies (zip bomb protection).
        let mut limited = entry.take(MAX_ZIP_ENTRY_BYTES + 1);
        let mut bytes = Vec::new();
        limited.read_to_end(&mut bytes)?;
        if (bytes.len() as u64) > MAX_ZIP_ENTRY_BYTES {
            return Err(AssetError::ArchiveEntryTooLarge {
                path: safe_path.to_string(),
                size: bytes.len() as u64,
                limit: MAX_ZIP_ENTRY_BYTES,
            });
        }
        Ok(bytes)
    }
}

fn is_malicious_path(name: &str) -> bool {
    if name.contains('\0') || name.contains('\\') || name.starts_with('/') || name.contains(':') {
        return true;
    }
    name.split('/').any(|seg| seg == "..")
}

#[cfg(test)]
mod tests {
    use std::io::{Cursor, Write};

    use zip::ZipWriter;
    use zip::write::SimpleFileOptions;

    use super::*;

    fn build_synthetic_zip(entries: &[(&str, &[u8])]) -> Cursor<Vec<u8>> {
        let buf = Vec::new();
        let cursor = Cursor::new(buf);
        let mut writer = ZipWriter::new(cursor);
        let opts = SimpleFileOptions::default();
        for (name, data) in entries {
            let started = writer.start_file(*name, opts);
            assert!(started.is_ok());
            let written = writer.write_all(data);
            assert!(written.is_ok());
        }
        let finished = writer.finish();
        assert!(finished.is_ok());
        finished.unwrap_or_else(|_| Cursor::new(Vec::new()))
    }

    #[test]
    fn reads_only_minecraft_assets_and_blocks_class_files() {
        let zip_stream = build_synthetic_zip(&[
            (
                "assets/minecraft/textures/blocks/stone.png",
                b"synthetic-png",
            ),
            ("net/minecraft/client/Main.class", b"\xCA\xFE\xBA\xBE"),
            ("META-INF/MANIFEST.MF", b"Manifest-Version: 1.0"),
        ]);

        let reader = SafeJarReader::from_reader(zip_stream);
        assert!(reader.is_ok());
        if let Ok(mut jar) = reader {
            let listed = jar.list_minecraft_assets();
            assert_eq!(
                listed.ok(),
                Some(vec![
                    "assets/minecraft/textures/blocks/stone.png".to_string()
                ])
            );
            assert_eq!(
                jar.read_asset("assets/minecraft/textures/blocks/stone.png")
                    .ok(),
                Some(b"synthetic-png".to_vec())
            );
            assert!(matches!(
                jar.read_asset("net/minecraft/client/Main.class"),
                Err(AssetError::ForbiddenJarEntry(_))
            ));
            assert!(matches!(
                jar.read_asset("META-INF/MANIFEST.MF"),
                Err(AssetError::ForbiddenJarEntry(_))
            ));
        }
    }

    #[test]
    fn rejects_zip_slip_and_unsafe_paths() {
        let evil_zip = build_synthetic_zip(&[("../outside.txt", b"bad")]);
        let reader = SafeJarReader::from_reader(evil_zip);
        assert!(reader.is_ok());
        if let Ok(mut jar) = reader {
            assert!(matches!(
                jar.list_minecraft_assets(),
                Err(AssetError::UnsafeArchivePath(_))
            ));
        }

        assert!(matches!(
            validate_jar_asset_path("assets/minecraft/../../evil.txt"),
            Err(AssetError::UnsafeArchivePath(_))
        ));
        assert!(matches!(
            validate_jar_asset_path("/etc/passwd"),
            Err(AssetError::UnsafeArchivePath(_))
        ));
        assert!(matches!(
            validate_jar_asset_path("assets\\minecraft\\stone.png"),
            Err(AssetError::UnsafeArchivePath(_))
        ));
        assert!(matches!(
            validate_jar_asset_path("assets/minecraft/Fake.class"),
            Err(AssetError::ForbiddenJarEntry(_))
        ));
    }
}
