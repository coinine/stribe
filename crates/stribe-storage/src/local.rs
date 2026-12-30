//! `local`: Local filesystem [`stribe_core::ObjectStorage`] adapter with path-traversal hardening.
//!
//! Single responsibility: store, stream, inspect, and delete objects under a dedicated local root
//! directory using atomic temp-file renames and strict relative key validation.

use crate::validate_object_key;
use async_trait::async_trait;
use bytes::Bytes;
use futures::{StreamExt, TryStreamExt};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use stribe_core::{ByteStream, DomainError, DomainResult, ObjectStorage, StoredObjectMeta};
use tokio::io::AsyncWriteExt;
use tokio_util::io::ReaderStream;

const STREAM_CHUNK_BYTES: usize = 64 * 1024;
static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Local filesystem implementation of [`ObjectStorage`].
#[derive(Debug, Clone)]
pub struct LocalStorage {
    root_dir: PathBuf,
}

impl LocalStorage {
    /// Create a local storage adapter rooted at `root_dir`, creating the directory if needed.
    pub fn new(root_dir: impl Into<PathBuf>) -> DomainResult<Self> {
        let root_dir = root_dir.into();
        if root_dir.as_os_str().is_empty() {
            return Err(DomainError::validation(
                "INVALID_STORAGE_ROOT",
                "Local storage root directory cannot be empty.",
            ));
        }
        std::fs::create_dir_all(&root_dir).map_err(|e| {
            DomainError::storage(format!(
                "Failed to initialize local storage directory '{}': {e}",
                root_dir.display()
            ))
        })?;
        Ok(Self { root_dir })
    }

    pub fn root_dir(&self) -> &Path {
        &self.root_dir
    }

    fn resolve_path(&self, key: &str) -> DomainResult<PathBuf> {
        let segments = validate_object_key(key)?;
        let mut path = self.root_dir.clone();
        for seg in segments {
            path.push(seg);
        }
        Ok(path)
    }

    fn temp_sibling_path(dest: &Path) -> PathBuf {
        let parent = dest.parent().unwrap_or_else(|| Path::new("."));
        let file_name = dest
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("object");
        let seq = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        parent.join(format!(".{file_name}.tmp.{nanos:x}.{seq:x}"))
    }
}

#[async_trait]
impl ObjectStorage for LocalStorage {
    fn backend_name(&self) -> &'static str {
        "local"
    }

    async fn put_file(&self, key: &str, file_path: &Path, _content_type: &str) -> DomainResult<()> {
        let dest = self.resolve_path(key)?;
        if let Some(parent) = dest.parent() {
            tokio::fs::create_dir_all(parent).await.map_err(|e| {
                DomainError::storage(format!("Failed to create parent directory: {e}"))
            })?;
        }

        let tmp_path = Self::temp_sibling_path(&dest);
        let copy_result: Result<(), std::io::Error> = async {
            let mut src = tokio::fs::File::open(file_path).await?;
            let mut dst = tokio::fs::File::create(&tmp_path).await?;
            tokio::io::copy(&mut src, &mut dst).await?;
            dst.flush().await?;
            dst.sync_data().await?;
            drop(dst);
            tokio::fs::rename(&tmp_path, &dest).await?;
            Ok(())
        }
        .await;

        if let Err(err) = copy_result {
            let _ = tokio::fs::remove_file(&tmp_path).await;
            return Err(DomainError::storage(format!(
                "Failed to write object '{key}' to local storage: {err}"
            )));
        }
        Ok(())
    }

    async fn put_bytes(&self, key: &str, data: Bytes, _content_type: &str) -> DomainResult<()> {
        let dest = self.resolve_path(key)?;
        if let Some(parent) = dest.parent() {
            tokio::fs::create_dir_all(parent).await.map_err(|e| {
                DomainError::storage(format!("Failed to create parent directory: {e}"))
            })?;
        }

        let tmp_path = Self::temp_sibling_path(&dest);
        let write_result: Result<(), std::io::Error> = async {
            let mut dst = tokio::fs::File::create(&tmp_path).await?;
            dst.write_all(&data).await?;
            dst.flush().await?;
            dst.sync_data().await?;
            drop(dst);
            tokio::fs::rename(&tmp_path, &dest).await?;
            Ok(())
        }
        .await;

        if let Err(err) = write_result {
            let _ = tokio::fs::remove_file(&tmp_path).await;
            return Err(DomainError::storage(format!(
                "Failed to store bytes for '{key}' in local storage: {err}"
            )));
        }
        Ok(())
    }

    async fn get_stream(&self, key: &str) -> DomainResult<(ByteStream, StoredObjectMeta)> {
        let dest = self.resolve_path(key)?;
        let file = tokio::fs::File::open(&dest)
            .await
            .map_err(|e| match e.kind() {
                ErrorKind::NotFound => DomainError::not_found(
                    "OBJECT_NOT_FOUND",
                    format!("Object '{key}' not found in local storage."),
                ),
                _ => {
                    DomainError::storage(format!("Failed to open '{key}' from local storage: {e}"))
                }
            })?;
        let meta = file.metadata().await.map_err(|e| {
            DomainError::storage(format!("Failed to stat '{key}' in local storage: {e}"))
        })?;

        let stream = ReaderStream::with_capacity(file, STREAM_CHUNK_BYTES)
            .map_err(|e| DomainError::storage(format!("Local file read stream error: {e}")))
            .boxed();

        Ok((
            stream,
            StoredObjectMeta {
                size: meta.len(),
                content_type: infer_content_type(&dest),
                etag: None,
            },
        ))
    }

    async fn get_bytes(&self, key: &str) -> DomainResult<(Bytes, StoredObjectMeta)> {
        let dest = self.resolve_path(key)?;
        let data = tokio::fs::read(&dest).await.map_err(|e| match e.kind() {
            ErrorKind::NotFound => DomainError::not_found(
                "OBJECT_NOT_FOUND",
                format!("Object '{key}' not found in local storage."),
            ),
            _ => DomainError::storage(format!("Failed to read '{key}' from local storage: {e}")),
        })?;
        let size = data.len() as u64;
        Ok((
            Bytes::from(data),
            StoredObjectMeta {
                size,
                content_type: infer_content_type(&dest),
                etag: None,
            },
        ))
    }

    async fn head(&self, key: &str) -> DomainResult<Option<StoredObjectMeta>> {
        let dest = self.resolve_path(key)?;
        match tokio::fs::metadata(&dest).await {
            Ok(meta) if meta.is_file() => Ok(Some(StoredObjectMeta {
                size: meta.len(),
                content_type: infer_content_type(&dest),
                etag: None,
            })),
            Ok(_) => Ok(None),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
            Err(e) => Err(DomainError::storage(format!(
                "Failed to inspect '{key}' in local storage: {e}"
            ))),
        }
    }

    async fn delete(&self, key: &str) -> DomainResult<()> {
        let dest = self.resolve_path(key)?;
        match tokio::fs::remove_file(&dest).await {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
            Err(e) => Err(DomainError::storage(format!(
                "Failed to delete '{key}' from local storage: {e}"
            ))),
        }
    }

    async fn presign_get(
        &self,
        key: &str,
        _expires_in: Duration,
        _download_file_name: Option<&str>,
    ) -> DomainResult<Option<String>> {
        let _ = validate_object_key(key)?;
        Ok(None)
    }

    async fn presign_put(
        &self,
        key: &str,
        _content_type: &str,
        _expires_in: Duration,
    ) -> DomainResult<Option<String>> {
        let _ = validate_object_key(key)?;
        Ok(None)
    }
}

fn infer_content_type(path: &Path) -> Option<String> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    let ct = match ext.as_str() {
        "png" => "image/png",
        "webp" => "image/webp",
        "jpg" | "jpeg" => "image/jpeg",
        "apk" => "application/vnd.android.package-archive",
        "ipa" => "application/octet-stream",
        "hap" | "app" => "application/vnd.harmonyos.hap",
        "plist" => "application/xml",
        "json" | "json5" => "application/json",
        _ => return None,
    };
    Some(ct.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures::TryStreamExt;
    use std::io::Write;
    use tempfile::{NamedTempFile, TempDir};

    #[tokio::test]
    async fn local_storage_full_crud_and_streaming() {
        let dir = TempDir::new().unwrap();
        let storage = LocalStorage::new(dir.path()).unwrap();
        assert_eq!(storage.backend_name(), "local");

        // put_bytes + head + get_bytes
        storage
            .put_bytes(
                "apps/a1/icons/r1.png",
                Bytes::from_static(b"png-bytes"),
                "image/png",
            )
            .await
            .unwrap();
        let meta = storage.head("apps/a1/icons/r1.png").await.unwrap().unwrap();
        assert_eq!(meta.size, 9);
        assert_eq!(meta.content_type.as_deref(), Some("image/png"));

        let (bytes, _) = storage.get_bytes("apps/a1/icons/r1.png").await.unwrap();
        assert_eq!(&bytes[..], b"png-bytes");

        // put_file + get_stream
        let mut src = NamedTempFile::new().unwrap();
        let payload = vec![0xABu8; 200_000];
        src.write_all(&payload).unwrap();
        storage
            .put_file(
                "apps/a1/android/r1/app.apk",
                src.path(),
                "application/vnd.android.package-archive",
            )
            .await
            .unwrap();

        let (stream, stream_meta) = storage
            .get_stream("apps/a1/android/r1/app.apk")
            .await
            .unwrap();
        assert_eq!(stream_meta.size, payload.len() as u64);
        let chunks: Vec<Bytes> = stream.try_collect().await.unwrap();
        let collected: Vec<u8> = chunks.into_iter().flat_map(|b| b.to_vec()).collect();
        assert_eq!(collected, payload);

        // presign returns Ok(None)
        assert_eq!(
            storage
                .presign_get(
                    "apps/a1/android/r1/app.apk",
                    Duration::from_secs(60),
                    Some("app.apk")
                )
                .await
                .unwrap(),
            None
        );
        assert_eq!(
            storage
                .presign_put(
                    "apps/a1/android/r1/app.apk",
                    "application/octet-stream",
                    Duration::from_secs(60)
                )
                .await
                .unwrap(),
            None
        );

        // idempotent delete
        storage.delete("apps/a1/android/r1/app.apk").await.unwrap();
        storage.delete("apps/a1/android/r1/app.apk").await.unwrap();
        assert!(
            storage
                .head("apps/a1/android/r1/app.apk")
                .await
                .unwrap()
                .is_none()
        );
    }

    #[tokio::test]
    async fn local_storage_rejects_path_traversal_and_absolute_keys() {
        let dir = TempDir::new().unwrap();
        let storage = LocalStorage::new(dir.path()).unwrap();

        for bad_key in [
            "",
            "/etc/passwd",
            "../outside.txt",
            "apps/../../etc/passwd",
            "apps/./file.apk",
            "apps\\file.apk",
            "apps/bad\0key",
            "C:/windows/system32",
            "apps//double-slash.apk",
        ] {
            let err = storage
                .put_bytes(
                    bad_key,
                    Bytes::from_static(b"x"),
                    "application/octet-stream",
                )
                .await
                .unwrap_err();
            assert_eq!(
                err.code(),
                "INVALID_STORAGE_KEY",
                "expected rejection for key: {bad_key:?}"
            );
            assert!(storage.head(bad_key).await.is_err());
            assert!(storage.delete(bad_key).await.is_err());
        }
    }
}
