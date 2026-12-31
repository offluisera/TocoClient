//! Asynchronous, resumable Minecraft 1.8.9 asset downloader with SHA-1 verification and atomic `.part` writes.
//!
//! Designed to run strictly on the background services runtime (never on the UI main thread).

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::time::Duration;

use tokio::sync::Semaphore;
use tokio::task::JoinSet;

use crate::AssetError;
use crate::integrity::{
    MAX_ASSET_OBJECT_BYTES, MAX_CLIENT_JAR_BYTES, MAX_MANIFEST_BYTES, default_game_dir,
    sha1_hex_bytes, validate_download_url, validate_sha1_hex, verify_file_sha1,
};
use crate::manifest::{
    AssetIndex, MOJANG_RESOURCES_BASE_URL, MOJANG_VERSION_MANIFEST_V2_URL,
    TARGET_MINECRAFT_VERSION, VersionDetails, VersionManifestV2,
};

/// Current stage reported during a 1.8.9 asset synchronization run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DownloadStage {
    FetchingManifest,
    DownloadingClientJar,
    DownloadingAssets,
    Ready,
}

/// Live progress snapshot emitted from the background download task to the UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DownloadProgress {
    pub stage: DownloadStage,
    pub completed_files: u64,
    pub total_files: u64,
    pub completed_bytes: u64,
    pub total_bytes: u64,
}

impl DownloadProgress {
    /// Returns integer percentage in `0..=100` based on bytes (or files if total bytes is zero).
    pub fn percent(&self) -> u8 {
        if self.stage == DownloadStage::Ready {
            return 100;
        }
        if self.total_bytes > 0 {
            let pct = self
                .completed_bytes
                .saturating_mul(100)
                .checked_div(self.total_bytes)
                .unwrap_or(0);
            return pct.min(100) as u8;
        }
        if self.total_files > 0 {
            let pct = self
                .completed_files
                .saturating_mul(100)
                .checked_div(self.total_files)
                .unwrap_or(0);
            return pct.min(100) as u8;
        }
        0
    }
}

/// Configuration for the 1.8.9 Mojang asset downloader.
#[derive(Debug, Clone)]
pub struct DownloadConfig {
    pub game_dir: PathBuf,
    pub manifest_url: String,
    pub resources_base_url: String,
    pub max_concurrency: usize,
    pub max_retries: usize,
    allow_localhost: bool,
}

impl Default for DownloadConfig {
    fn default() -> Self {
        Self {
            game_dir: default_game_dir(),
            manifest_url: MOJANG_VERSION_MANIFEST_V2_URL.to_string(),
            resources_base_url: MOJANG_RESOURCES_BASE_URL.to_string(),
            max_concurrency: 8,
            max_retries: 3,
            allow_localhost: false,
        }
    }
}

/// Summary of verified local 1.8.9 files produced by [`ensure_1_8_9_assets`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstalledAssets {
    pub game_dir: PathBuf,
    pub version_json_path: PathBuf,
    pub client_jar_path: PathBuf,
    pub asset_index_path: PathBuf,
    pub objects_dir: PathBuf,
    pub total_objects: usize,
    pub downloaded_objects: usize,
}

/// Ensures Minecraft 1.8.9 `client.jar` and its asset index/objects exist on disk and match SHA-1.
///
/// Resumes safely after network interruptions: any already-present file whose size and SHA-1 match
/// is skipped, and newly downloaded files are staged in `.part` files before atomic rename.
pub async fn ensure_1_8_9_assets<F>(
    config: &DownloadConfig,
    on_progress: F,
) -> Result<InstalledAssets, AssetError>
where
    F: Fn(DownloadProgress) + Send + Sync + 'static,
{
    let on_progress = Arc::new(on_progress);
    let versions_dir = config
        .game_dir
        .join("versions")
        .join(TARGET_MINECRAFT_VERSION);
    let indexes_dir = config.game_dir.join("assets").join("indexes");
    let objects_dir = config.game_dir.join("assets").join("objects");

    fs::create_dir_all(&versions_dir)?;
    fs::create_dir_all(&indexes_dir)?;
    fs::create_dir_all(&objects_dir)?;

    let client = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(15))
        .timeout(Duration::from_secs(90))
        .user_agent("TocoClient/0.1.0")
        .build()
        .map_err(|err| AssetError::Http(err.to_string()))?;

    on_progress(DownloadProgress {
        stage: DownloadStage::FetchingManifest,
        completed_files: 0,
        total_files: 0,
        completed_bytes: 0,
        total_bytes: 0,
    });

    // 1. Fetch version_manifest_v2.json
    let manifest_bytes = fetch_bounded_bytes(
        &client,
        &config.manifest_url,
        MAX_MANIFEST_BYTES,
        config.max_retries,
        config.allow_localhost,
    )
    .await?;
    let manifest: VersionManifestV2 =
        serde_json::from_slice(&manifest_bytes).map_err(|err| AssetError::Json(err.to_string()))?;
    let version_entry = manifest.find_version(TARGET_MINECRAFT_VERSION)?;

    // 2. Fetch and verify 1.8.9.json
    let version_json_path = versions_dir.join(format!("{TARGET_MINECRAFT_VERSION}.json"));
    download_verified_file(
        &client,
        &version_entry.url,
        &version_json_path,
        &version_entry.sha1,
        None,
        MAX_MANIFEST_BYTES,
        config.max_retries,
        config.allow_localhost,
    )
    .await?;
    let version_json_bytes = fs::read(&version_json_path)?;
    let details: VersionDetails = serde_json::from_slice(&version_json_bytes)
        .map_err(|err| AssetError::Json(err.to_string()))?;

    // 3. Download and verify client.jar + asset index JSON
    let client_jar_path = versions_dir.join("client.jar");
    let asset_index_path = indexes_dir.join(format!("{}.json", details.asset_index.id));

    on_progress(DownloadProgress {
        stage: DownloadStage::DownloadingClientJar,
        completed_files: 0,
        total_files: 2,
        completed_bytes: 0,
        total_bytes: details
            .downloads
            .client
            .size
            .saturating_add(details.asset_index.size),
    });

    download_verified_file(
        &client,
        &details.downloads.client.url,
        &client_jar_path,
        &details.downloads.client.sha1,
        Some(details.downloads.client.size),
        MAX_CLIENT_JAR_BYTES,
        config.max_retries,
        config.allow_localhost,
    )
    .await?;

    download_verified_file(
        &client,
        &details.asset_index.url,
        &asset_index_path,
        &details.asset_index.sha1,
        Some(details.asset_index.size),
        MAX_MANIFEST_BYTES,
        config.max_retries,
        config.allow_localhost,
    )
    .await?;

    // 4. Parse asset index and deduplicate hashed objects
    let index_bytes = fs::read(&asset_index_path)?;
    let asset_index: AssetIndex =
        serde_json::from_slice(&index_bytes).map_err(|err| AssetError::Json(err.to_string()))?;

    let mut unique_objects: BTreeMap<String, (String, u64)> = BTreeMap::new();
    for obj in asset_index.objects.values() {
        let hash = obj.validated_hash()?;
        let url = obj.download_url(&config.resources_base_url)?;
        unique_objects.entry(hash).or_insert((url, obj.size));
    }

    let total_files = unique_objects.len() as u64;
    let total_bytes: u64 = unique_objects.values().map(|(_, sz)| *sz).sum();
    let completed_files = Arc::new(AtomicU64::new(0));
    let completed_bytes = Arc::new(AtomicU64::new(0));
    let downloaded_count = Arc::new(AtomicUsize::new(0));

    on_progress(DownloadProgress {
        stage: DownloadStage::DownloadingAssets,
        completed_files: 0,
        total_files,
        completed_bytes: 0,
        total_bytes,
    });

    let semaphore = Arc::new(Semaphore::new(config.max_concurrency.clamp(1, 16)));
    let mut join_set = JoinSet::new();

    for (hash, (url, size)) in unique_objects {
        let permit = semaphore
            .clone()
            .acquire_owned()
            .await
            .map_err(|_| AssetError::Http("download scheduler closed".to_string()))?;
        let client_cl = client.clone();
        let target_path = objects_dir.join(&hash[..2]).join(&hash);
        let max_retries = config.max_retries;
        let allow_localhost = config.allow_localhost;
        let completed_files_cl = Arc::clone(&completed_files);
        let completed_bytes_cl = Arc::clone(&completed_bytes);
        let downloaded_count_cl = Arc::clone(&downloaded_count);
        let on_progress_cl = Arc::clone(&on_progress);

        join_set.spawn(async move {
            let _permit = permit;
            let did_download = download_verified_file(
                &client_cl,
                &url,
                &target_path,
                &hash,
                Some(size),
                MAX_ASSET_OBJECT_BYTES,
                max_retries,
                allow_localhost,
            )
            .await?;

            if did_download {
                downloaded_count_cl.fetch_add(1, Ordering::Relaxed);
            }
            let done_files = completed_files_cl.fetch_add(1, Ordering::Relaxed) + 1;
            let done_bytes = completed_bytes_cl.fetch_add(size, Ordering::Relaxed) + size;

            on_progress_cl(DownloadProgress {
                stage: DownloadStage::DownloadingAssets,
                completed_files: done_files,
                total_files,
                completed_bytes: done_bytes,
                total_bytes,
            });
            Ok::<(), AssetError>(())
        });
    }

    while let Some(joined) = join_set.join_next().await {
        match joined {
            Ok(Ok(())) => {}
            Ok(Err(err)) => {
                join_set.abort_all();
                return Err(err);
            }
            Err(err) => {
                join_set.abort_all();
                return Err(AssetError::Http(format!("download task aborted: {err}")));
            }
        }
    }

    on_progress(DownloadProgress {
        stage: DownloadStage::Ready,
        completed_files: total_files,
        total_files,
        completed_bytes: total_bytes,
        total_bytes,
    });

    Ok(InstalledAssets {
        game_dir: config.game_dir.clone(),
        version_json_path,
        client_jar_path,
        asset_index_path,
        objects_dir,
        total_objects: total_files as usize,
        downloaded_objects: downloaded_count.load(Ordering::Relaxed),
    })
}

/// Checks locally (no network) whether `1.8.9.json`, `client.jar`, and the asset index exist and pass SHA-1.
pub fn check_local_1_8_9_integrity(game_dir: &Path) -> Result<bool, AssetError> {
    let versions_dir = game_dir.join("versions").join(TARGET_MINECRAFT_VERSION);
    let version_json_path = versions_dir.join(format!("{TARGET_MINECRAFT_VERSION}.json"));
    let client_jar_path = versions_dir.join("client.jar");

    if !version_json_path.is_file() || !client_jar_path.is_file() {
        return Ok(false);
    }

    let Ok(version_bytes) = fs::read(&version_json_path) else {
        return Ok(false);
    };
    if (version_bytes.len() as u64) > MAX_MANIFEST_BYTES {
        return Ok(false);
    }
    let Ok(details) = serde_json::from_slice::<VersionDetails>(&version_bytes) else {
        return Ok(false);
    };

    if !verify_file_sha1(
        &client_jar_path,
        &details.downloads.client.sha1,
        Some(details.downloads.client.size),
        MAX_CLIENT_JAR_BYTES,
    )? {
        return Ok(false);
    }

    let asset_index_path = game_dir
        .join("assets")
        .join("indexes")
        .join(format!("{}.json", details.asset_index.id));
    if !verify_file_sha1(
        &asset_index_path,
        &details.asset_index.sha1,
        Some(details.asset_index.size),
        MAX_MANIFEST_BYTES,
    )? {
        return Ok(false);
    }

    let index_bytes = fs::read(&asset_index_path)?;
    let Ok(index) = serde_json::from_slice::<AssetIndex>(&index_bytes) else {
        return Ok(false);
    };
    let objects_dir = game_dir.join("assets").join("objects");
    for obj in index.objects.values() {
        let hash = obj.validated_hash()?;
        let obj_path = objects_dir.join(&hash[..2]).join(&hash);
        let Ok(meta) = fs::metadata(&obj_path) else {
            return Ok(false);
        };
        if !meta.is_file() || meta.len() != obj.size {
            return Ok(false);
        }
    }

    Ok(true)
}

#[allow(clippy::too_many_arguments)]
async fn download_verified_file(
    client: &reqwest::Client,
    url: &str,
    dest: &Path,
    expected_sha1: &str,
    expected_size: Option<u64>,
    max_bytes: u64,
    max_retries: usize,
    allow_localhost: bool,
) -> Result<bool, AssetError> {
    let expected = validate_sha1_hex(expected_sha1)?;
    if let Some(size) = expected_size
        && size > max_bytes
    {
        return Err(AssetError::FileTooLarge {
            url: url.to_string(),
            size,
            limit: max_bytes,
        });
    }

    // Resume / cache hit check before making any network call
    if verify_file_sha1(dest, &expected, expected_size, max_bytes)? {
        return Ok(false);
    }

    let bytes = fetch_bounded_bytes(client, url, max_bytes, max_retries, allow_localhost).await?;
    if let Some(size) = expected_size
        && (bytes.len() as u64) != size
    {
        return Err(AssetError::SizeMismatch {
            url: url.to_string(),
            expected: size,
            actual: bytes.len() as u64,
        });
    }

    let actual_sha1 = sha1_hex_bytes(&bytes);
    if actual_sha1 != expected {
        return Err(AssetError::ChecksumMismatch {
            path: dest.display().to_string(),
            expected,
            actual: actual_sha1,
        });
    }

    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)?;
    }

    // Stage to a temporary .part file and atomically replace destination
    let part_path = temp_part_path(dest);
    {
        let mut file = File::create(&part_path)?;
        file.write_all(&bytes)?;
        file.sync_all()?;
    }
    if dest.exists() {
        let _ = fs::remove_file(dest);
    }
    fs::rename(&part_path, dest)?;
    Ok(true)
}

async fn fetch_bounded_bytes(
    client: &reqwest::Client,
    url: &str,
    max_bytes: u64,
    max_retries: usize,
    allow_localhost: bool,
) -> Result<Vec<u8>, AssetError> {
    validate_download_url(url, allow_localhost)?;

    let attempts = max_retries.max(1);
    let mut last_err = AssetError::Http(format!("request failed for {url}"));

    for attempt in 0..attempts {
        match fetch_once(client, url, max_bytes).await {
            Ok(bytes) => return Ok(bytes),
            Err(err) => {
                let retryable = matches!(err, AssetError::Http(_));
                last_err = err;
                if !retryable || attempt + 1 == attempts {
                    return Err(last_err);
                }
                let backoff_ms = 200u64.saturating_mul(1u64 << attempt.min(4));
                tokio::time::sleep(Duration::from_millis(backoff_ms)).await;
            }
        }
    }

    Err(last_err)
}

async fn fetch_once(
    client: &reqwest::Client,
    url: &str,
    max_bytes: u64,
) -> Result<Vec<u8>, AssetError> {
    let mut response = client
        .get(url)
        .send()
        .await
        .map_err(|err| AssetError::Http(err.to_string()))?;

    let status = response.status();
    if !status.is_success() {
        return Err(AssetError::Http(format!("HTTP {status} for {url}")));
    }

    if let Some(content_len) = response.content_length()
        && content_len > max_bytes
    {
        return Err(AssetError::FileTooLarge {
            url: url.to_string(),
            size: content_len,
            limit: max_bytes,
        });
    }

    let mut out = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|err| AssetError::Http(err.to_string()))?
    {
        let new_len = (out.len() as u64).saturating_add(chunk.len() as u64);
        if new_len > max_bytes {
            return Err(AssetError::FileTooLarge {
                url: url.to_string(),
                size: new_len,
                limit: max_bytes,
            });
        }
        out.extend_from_slice(&chunk);
    }
    Ok(out)
}

fn temp_part_path(dest: &Path) -> PathBuf {
    let mut os = dest.as_os_str().to_os_string();
    os.push(".part");
    PathBuf::from(os)
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::io::Cursor;
    use std::sync::atomic::AtomicU32;
    use std::time::{SystemTime, UNIX_EPOCH};

    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;
    use zip::ZipWriter;
    use zip::write::SimpleFileOptions;

    use super::*;
    use crate::jar::SafeJarReader;

    fn unique_temp_dir(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        std::env::temp_dir().join(format!("toco-assets-test-{label}-{nanos}"))
    }

    fn build_synthetic_jar_bytes() -> Vec<u8> {
        let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
        let opts = SimpleFileOptions::default();
        let _ = writer.start_file("assets/minecraft/textures/blocks/stone.png", opts);
        let _ = writer.write_all(b"FAKE-PNG-STONE-16X16");
        let _ = writer.start_file("net/minecraft/client/Minecraft.class", opts);
        let _ = writer.write_all(b"\xCA\xFE\xBA\xBE");
        writer.finish().map(Cursor::into_inner).unwrap_or_default()
    }

    #[tokio::test]
    async fn downloads_verifies_resumes_and_recovers_from_corruption_and_503() {
        let jar_bytes = build_synthetic_jar_bytes();
        let jar_sha1 = sha1_hex_bytes(&jar_bytes);

        let obj1_bytes = b"synthetic-sound-click".to_vec();
        let obj1_sha1 = sha1_hex_bytes(&obj1_bytes);
        let obj2_bytes = b"synthetic-lang-pt-br".to_vec();
        let obj2_sha1 = sha1_hex_bytes(&obj2_bytes);

        let index_json = format!(
            r#"{{"objects":{{"minecraft/sounds/click.ogg":{{"hash":"{obj1_sha1}","size":{}}},"minecraft/lang/pt_BR.lang":{{"hash":"{obj2_sha1}","size":{}}}}}}}"#,
            obj1_bytes.len(),
            obj2_bytes.len()
        )
        .into_bytes();
        let index_sha1 = sha1_hex_bytes(&index_json);

        let mut routes: HashMap<String, Vec<u8>> = HashMap::new();
        let obj1_route = format!("/resources/{}/{obj1_sha1}", &obj1_sha1[..2]);
        let obj2_route = format!("/resources/{}/{obj2_sha1}", &obj2_sha1[..2]);

        // Start server twice? Better: start server with a placeholder, wait — we need base_url inside version JSON!
        // Build routes with a shared RwLock or bind listener first. Let's bind listener directly.
        let listener = TcpListener::bind("127.0.0.1:0").await;
        assert!(listener.is_ok());
        let Ok(listener) = listener else {
            return;
        };
        let addr = listener
            .local_addr()
            .map(|a| a.to_string())
            .unwrap_or_default();
        let base_url = format!("http://{addr}");

        let version_json = format!(
            r#"{{
                "id": "1.8.9",
                "assetIndex": {{
                    "id": "1.8",
                    "sha1": "{index_sha1}",
                    "size": {},
                    "totalSize": {},
                    "url": "{base_url}/1.8.json"
                }},
                "downloads": {{
                    "client": {{
                        "sha1": "{jar_sha1}",
                        "size": {},
                        "url": "{base_url}/client.jar"
                    }}
                }}
            }}"#,
            index_json.len(),
            obj1_bytes.len() + obj2_bytes.len(),
            jar_bytes.len()
        )
        .into_bytes();
        let version_sha1 = sha1_hex_bytes(&version_json);

        let manifest_json = format!(
            r#"{{"versions":[{{"id":"1.8.9","url":"{base_url}/1.8.9.json","sha1":"{version_sha1}"}}]}}"#
        )
        .into_bytes();

        routes.insert("/version_manifest_v2.json".to_string(), manifest_json);
        routes.insert("/1.8.9.json".to_string(), version_json);
        routes.insert("/1.8.json".to_string(), index_json);
        routes.insert("/client.jar".to_string(), jar_bytes);
        routes.insert(obj1_route.clone(), obj1_bytes);
        routes.insert(obj2_route, obj2_bytes);

        let routes = Arc::new(routes);
        let fail_counter = Arc::new(AtomicU32::new(0));
        let fail_once = obj1_route.clone();

        tokio::spawn(async move {
            loop {
                let Ok((mut socket, _)) = listener.accept().await else {
                    break;
                };
                let routes_cl = Arc::clone(&routes);
                let fail_once_cl = fail_once.clone();
                let fail_counter_cl = Arc::clone(&fail_counter);
                tokio::spawn(async move {
                    let mut req_buf = [0u8; 2048];
                    let Ok(n) = socket.read(&mut req_buf).await else {
                        return;
                    };
                    let req = String::from_utf8_lossy(&req_buf[..n]);
                    let path = req
                        .lines()
                        .next()
                        .and_then(|line| line.split_whitespace().nth(1))
                        .unwrap_or("/");
                    if path == fail_once_cl && fail_counter_cl.fetch_add(1, Ordering::SeqCst) == 0 {
                        let _ = socket
                            .write_all(b"HTTP/1.1 503 Service Unavailable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                            .await;
                        return;
                    }
                    if let Some(body) = routes_cl.get(path) {
                        let header = format!(
                            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                            body.len()
                        );
                        let _ = socket.write_all(header.as_bytes()).await;
                        let _ = socket.write_all(body).await;
                    } else {
                        let _ = socket
                            .write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                            .await;
                    }
                });
            }
        });

        let temp_dir = unique_temp_dir("resume");
        let cfg = DownloadConfig {
            game_dir: temp_dir.clone(),
            manifest_url: format!("{base_url}/version_manifest_v2.json"),
            resources_base_url: format!("{base_url}/resources"),
            max_concurrency: 2,
            max_retries: 3,
            allow_localhost: true,
        };

        // Run 1: downloads everything and recovers from the injected 503 on obj1
        let first = ensure_1_8_9_assets(&cfg, |_| {}).await;
        assert!(first.is_ok(), "first download failed: {first:?}");
        if let Ok(installed) = first {
            assert_eq!(installed.total_objects, 2);
            assert_eq!(installed.downloaded_objects, 2);
            assert_eq!(check_local_1_8_9_integrity(&temp_dir).ok(), Some(true));

            // Confirm SafeJarReader reads only assets/minecraft/** from downloaded client.jar
            let jar = SafeJarReader::open(&installed.client_jar_path);
            assert!(jar.is_ok());
            if let Ok(mut jar) = jar {
                assert_eq!(
                    jar.read_asset("assets/minecraft/textures/blocks/stone.png")
                        .ok(),
                    Some(b"FAKE-PNG-STONE-16X16".to_vec())
                );
                assert!(matches!(
                    jar.read_asset("net/minecraft/client/Minecraft.class"),
                    Err(AssetError::ForbiddenJarEntry(_))
                ));
            }
        }

        // Run 2: full resume / cache hit -> 0 objects re-downloaded
        let second = ensure_1_8_9_assets(&cfg, |_| {}).await;
        assert!(second.is_ok());
        if let Ok(installed) = second {
            assert_eq!(installed.downloaded_objects, 0);
        }

        // Run 3: corrupt one object on disk -> detected and repaired automatically
        let obj1_path = temp_dir
            .join("assets")
            .join("objects")
            .join(&obj1_sha1[..2])
            .join(&obj1_sha1);
        let _ = fs::write(&obj1_path, b"corrupted-data");
        let third = ensure_1_8_9_assets(&cfg, |_| {}).await;
        assert!(third.is_ok());
        if let Ok(installed) = third {
            assert_eq!(installed.downloaded_objects, 1);
            assert_eq!(
                verify_file_sha1(&obj1_path, &obj1_sha1, None, MAX_ASSET_OBJECT_BYTES).ok(),
                Some(true)
            );
        }

        let _ = fs::remove_dir_all(&temp_dir);
    }
}
