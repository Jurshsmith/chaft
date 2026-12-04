use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    process,
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, SystemTime},
};

use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum MediaError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("manifest serialization error: {0}")]
    Serde(#[from] serde_json::Error),
    #[error("blob hash mismatch: expected {expected}, actual {actual}")]
    HashMismatch { expected: String, actual: String },
    #[error("invalid blob hash")]
    InvalidHash,
    #[error("invalid blob descriptor")]
    InvalidDescriptor,
    #[error("conflicting blob manifest already exists")]
    InvalidBlobManifest,
    #[error("blob manifest is too large ({actual_bytes} bytes, max {max_bytes})")]
    ManifestTooLarge {
        actual_bytes: usize,
        max_bytes: usize,
    },
    #[error("blob chunk is too large ({actual_bytes} bytes, max {max_bytes})")]
    ChunkTooLarge {
        actual_bytes: usize,
        max_bytes: usize,
    },
    #[error("blob file is too large ({actual_bytes} bytes, max {max_bytes})")]
    BlobTooLarge {
        actual_bytes: usize,
        max_bytes: usize,
    },
    #[error("blob store path is required")]
    BlobStorePathRequired,
    #[error("blob store path is too large ({actual_bytes} bytes, max {max_bytes})")]
    BlobStorePathTooLarge {
        actual_bytes: usize,
        max_bytes: usize,
    },
}

pub const BLOB_FILE_MAX_BYTES: usize = (128 * 1024 * 1024) + 1024;
pub const BLOB_MANIFEST_MAX_BYTES: usize = 1024 * 1024;
pub const BLOB_CHUNK_FILE_MAX_BYTES: usize = 16 * 1024 * 1024;
pub const BLOB_DESCRIPTOR_MAX_CHUNKS: usize = 8 * 1024;
pub const BLOB_STORE_PATH_MAX_BYTES: usize = 64 * 1024;
pub const STALE_BLOB_TEMP_AGE: Duration = Duration::from_secs(60 * 60);

static TEMP_FILE_COUNTER: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlobDescriptor {
    pub hash: String,
    pub byte_len: u64,
    pub chunk_size: usize,
    pub chunk_hashes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlobAvailability {
    pub hash: String,
    pub has_whole_blob: bool,
    pub descriptor: Option<BlobDescriptor>,
    pub available_chunk_hashes: Vec<String>,
    pub missing_chunk_hashes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlobPruneReport {
    pub referenced_blob_hashes: Vec<String>,
    pub removed_blob_hashes: Vec<String>,
    pub removed_manifest_hashes: Vec<String>,
    pub removed_chunk_hashes: Vec<String>,
    pub removed_temp_file_paths: Vec<String>,
}

impl BlobAvailability {
    pub fn is_complete(&self) -> bool {
        if validate_blob_availability(self).is_err() {
            return false;
        }
        if self.has_whole_blob {
            return true;
        }

        let Some(descriptor) = self.descriptor.as_ref() else {
            return false;
        };
        if descriptor.hash != self.hash || !self.missing_chunk_hashes.is_empty() {
            return false;
        }
        if self.available_chunk_hashes.len() != descriptor.chunk_hashes.len() {
            return false;
        }

        let mut available = self.available_chunk_hashes.clone();
        let mut expected = descriptor.chunk_hashes.clone();
        available.sort();
        expected.sort();
        available == expected
    }
}

pub fn describe_blob(bytes: &[u8], chunk_size: usize) -> BlobDescriptor {
    let chunk_size = chunk_size.max(1);
    let chunk_hashes = bytes
        .chunks(chunk_size)
        .map(|chunk| blake3::hash(chunk).to_hex().to_string())
        .collect();

    BlobDescriptor {
        hash: blake3::hash(bytes).to_hex().to_string(),
        byte_len: bytes.len() as u64,
        chunk_size,
        chunk_hashes,
    }
}

pub fn blob_hash(bytes: &[u8]) -> String {
    blake3::hash(bytes).to_hex().to_string()
}

pub fn blake3_digest_stream(feed: impl FnOnce(&mut blake3::Hasher)) -> [u8; 32] {
    let mut hasher = blake3::Hasher::new();
    feed(&mut hasher);
    *hasher.finalize().as_bytes()
}

pub fn is_canonical_blob_hash(hash: &str) -> bool {
    validate_hash(hash).is_ok()
}

#[derive(Debug, Clone)]
pub struct BlobStore {
    root: PathBuf,
}

impl BlobStore {
    pub fn open(root: impl AsRef<Path>) -> Result<Self, MediaError> {
        let root = root.as_ref().to_path_buf();
        validate_blob_store_path(&root)?;
        fs::create_dir_all(&root)?;
        Ok(Self { root })
    }

    pub fn put_bytes(&self, bytes: &[u8]) -> Result<BlobDescriptor, MediaError> {
        let descriptor = describe_blob(bytes, 1024 * 1024);
        self.put_bytes_with_hash(&descriptor.hash, bytes)?;
        Ok(descriptor)
    }

    pub fn put_bytes_chunked(
        &self,
        bytes: &[u8],
        chunk_size: usize,
    ) -> Result<BlobDescriptor, MediaError> {
        let chunk_size = chunk_size.max(1);
        validate_chunk_plan(bytes.len(), chunk_size)?;
        let descriptor = describe_blob(bytes, chunk_size);
        self.put_manifest(&descriptor)?;

        for (chunk_hash, chunk) in descriptor
            .chunk_hashes
            .iter()
            .zip(bytes.chunks(descriptor.chunk_size))
        {
            self.put_chunk_with_hash(chunk_hash, chunk)?;
        }

        Ok(descriptor)
    }

    pub fn put_bytes_with_hash(&self, expected_hash: &str, bytes: &[u8]) -> Result<(), MediaError> {
        validate_hash(expected_hash)?;
        validate_blob_file_size(bytes.len())?;
        let actual = blob_hash(bytes);
        if actual != expected_hash {
            return Err(MediaError::HashMismatch {
                expected: expected_hash.to_owned(),
                actual,
            });
        }

        let path = self.blob_path(expected_hash)?;
        if existing_regular_file_matches_hash(&path, expected_hash, BLOB_FILE_MAX_BYTES)? {
            return Ok(());
        }

        self.write_store_file_atomically(&path, bytes)?;
        Ok(())
    }

    pub fn get_bytes(&self, hash: &str) -> Result<Option<Vec<u8>>, MediaError> {
        self.get_bytes_with_limit(hash, BLOB_FILE_MAX_BYTES)
    }

    fn get_bytes_with_limit(
        &self,
        hash: &str,
        byte_limit: usize,
    ) -> Result<Option<Vec<u8>>, MediaError> {
        validate_hash(hash)?;
        let path = self.blob_path(hash)?;
        let Some(bytes) =
            read_bounded_regular_file_if_present(&path, byte_limit, |actual_bytes, max_bytes| {
                MediaError::BlobTooLarge {
                    actual_bytes,
                    max_bytes,
                }
            })?
        else {
            return Ok(None);
        };

        let actual = blob_hash(&bytes);
        if actual != hash {
            return Err(MediaError::HashMismatch {
                expected: hash.to_owned(),
                actual,
            });
        }
        Ok(Some(bytes))
    }

    pub fn get_bytes_chunked(&self, hash: &str) -> Result<Option<Vec<u8>>, MediaError> {
        self.get_bytes_chunked_with_limit(hash, BLOB_FILE_MAX_BYTES)
    }

    fn get_bytes_chunked_with_limit(
        &self,
        hash: &str,
        byte_limit: usize,
    ) -> Result<Option<Vec<u8>>, MediaError> {
        let Some(descriptor) = self.get_manifest(hash)? else {
            return Ok(None);
        };
        let total_len =
            usize::try_from(descriptor.byte_len).map_err(|_| MediaError::InvalidDescriptor)?;
        if total_len > byte_limit {
            return Err(MediaError::BlobTooLarge {
                actual_bytes: total_len,
                max_bytes: byte_limit,
            });
        }
        // Verify all chunk files exist on disk before reserving the full reassembled buffer
        // (up to 128 MiB) so an unpopulated stub manifest cannot cause upfront OOM pre-allocation.
        for chunk_hash in &descriptor.chunk_hashes {
            if !self.has_chunk(chunk_hash)? {
                return Ok(None);
            }
        }
        let mut bytes = Vec::with_capacity(total_len);

        for (chunk_index, chunk_hash) in descriptor.chunk_hashes.iter().enumerate() {
            let Some(chunk) = self.get_chunk(chunk_hash)? else {
                return Ok(None);
            };
            validate_chunk_payload_unchecked(&descriptor, chunk_index, &chunk)?;
            bytes.extend_from_slice(&chunk);
        }

        validate_reassembled_blob_unchecked(&descriptor, &bytes)?;
        Ok(Some(bytes))
    }

    pub fn get_complete_bytes(&self, hash: &str) -> Result<Option<Vec<u8>>, MediaError> {
        self.get_complete_bytes_with_limit(hash, BLOB_FILE_MAX_BYTES)
    }

    pub fn get_complete_bytes_with_limit(
        &self,
        hash: &str,
        byte_limit: usize,
    ) -> Result<Option<Vec<u8>>, MediaError> {
        let byte_limit = byte_limit.min(BLOB_FILE_MAX_BYTES);
        if let Some(bytes) = self.get_bytes_with_limit(hash, byte_limit)? {
            return Ok(Some(bytes));
        }
        self.get_bytes_chunked_with_limit(hash, byte_limit)
    }

    pub fn has_blob(&self, hash: &str) -> Result<bool, MediaError> {
        validate_hash(hash)?;
        regular_file_within_max(&self.blob_path(hash)?, BLOB_FILE_MAX_BYTES)
    }

    pub fn has_complete_blob(&self, hash: &str) -> Result<bool, MediaError> {
        validate_hash(hash)?;
        let blob_path = self.blob_path(hash)?;
        if existing_regular_file_matches_hash(&blob_path, hash, BLOB_FILE_MAX_BYTES)? {
            return Ok(true);
        }
        let Some(descriptor) = self.get_manifest(hash)? else {
            return Ok(false);
        };
        self.has_valid_reassembled_chunks(&descriptor)
    }

    pub fn put_chunk_with_hash(&self, expected_hash: &str, bytes: &[u8]) -> Result<(), MediaError> {
        validate_hash(expected_hash)?;
        validate_chunk_file_size(bytes.len())?;
        let actual = blob_hash(bytes);
        if actual != expected_hash {
            return Err(MediaError::HashMismatch {
                expected: expected_hash.to_owned(),
                actual,
            });
        }

        let path = self.chunk_path(expected_hash)?;
        if existing_regular_file_matches_hash(&path, expected_hash, BLOB_CHUNK_FILE_MAX_BYTES)? {
            return Ok(());
        }

        self.write_store_file_atomically(&path, bytes)?;
        Ok(())
    }

    pub fn get_chunk(&self, hash: &str) -> Result<Option<Vec<u8>>, MediaError> {
        validate_hash(hash)?;
        let path = self.chunk_path(hash)?;
        let Some(bytes) = read_bounded_regular_file_if_present(
            &path,
            BLOB_CHUNK_FILE_MAX_BYTES,
            |actual_bytes, max_bytes| MediaError::ChunkTooLarge {
                actual_bytes,
                max_bytes,
            },
        )?
        else {
            return Ok(None);
        };

        let actual = blob_hash(&bytes);
        if actual != hash {
            return Err(MediaError::HashMismatch {
                expected: hash.to_owned(),
                actual,
            });
        }
        Ok(Some(bytes))
    }

    pub fn has_chunk(&self, hash: &str) -> Result<bool, MediaError> {
        validate_hash(hash)?;
        regular_file_within_max(&self.chunk_path(hash)?, BLOB_CHUNK_FILE_MAX_BYTES)
    }

    pub fn put_manifest(&self, descriptor: &BlobDescriptor) -> Result<(), MediaError> {
        validate_descriptor(descriptor)?;
        let bytes = serde_json::to_vec(descriptor)?;
        if bytes.len() > BLOB_MANIFEST_MAX_BYTES {
            return Err(MediaError::ManifestTooLarge {
                actual_bytes: bytes.len(),
                max_bytes: BLOB_MANIFEST_MAX_BYTES,
            });
        }

        let path = self.manifest_path(&descriptor.hash)?;
        match fs::symlink_metadata(&path) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.into()),
            Ok(metadata) if metadata.file_type().is_dir() => {
                fs::remove_dir_all(&path)?;
            }
            Ok(metadata) if !metadata.file_type().is_file() => {
                // Non-regular file (e.g., symlink) is atomically replaced below.
            }
            Ok(_) => {
                if let Ok(Some(existing)) = self.get_manifest(&descriptor.hash) {
                    if existing == *descriptor {
                        return Ok(());
                    }
                    return Err(MediaError::InvalidBlobManifest);
                }
                // Corrupt or unreadable existing manifest: allow self-healing replacement.
            }
        }

        self.write_store_file_atomically(&path, &bytes)?;
        Ok(())
    }

    /// Validates all chunks referenced by `descriptor`, verifies that streaming
    /// reassembly matches `descriptor.byte_len` and `descriptor.hash`, and ONLY
    /// then persists the manifest so an untrusted descriptor cannot poison
    /// `manifests/` before verification.
    pub fn verify_and_put_manifest(&self, descriptor: &BlobDescriptor) -> Result<bool, MediaError> {
        validate_descriptor(descriptor)?;
        if self.has_valid_reassembled_chunks(descriptor)? {
            self.put_manifest(descriptor)?;
            return Ok(true);
        }
        if self.missing_chunks(descriptor)?.is_empty() {
            return Err(MediaError::InvalidBlobManifest);
        }
        Ok(false)
    }

    pub fn get_manifest(&self, hash: &str) -> Result<Option<BlobDescriptor>, MediaError> {
        validate_hash(hash)?;
        let path = self.manifest_path(hash)?;
        let Some(bytes) = read_bounded_regular_file_if_present(
            &path,
            BLOB_MANIFEST_MAX_BYTES,
            |actual_bytes, max_bytes| MediaError::ManifestTooLarge {
                actual_bytes,
                max_bytes,
            },
        )?
        else {
            return Ok(None);
        };

        let descriptor: BlobDescriptor = serde_json::from_slice(&bytes)?;
        validate_descriptor(&descriptor)?;
        if descriptor.hash != hash {
            return Err(MediaError::HashMismatch {
                expected: hash.to_owned(),
                actual: descriptor.hash,
            });
        }
        Ok(Some(descriptor))
    }

    pub fn missing_chunks(&self, descriptor: &BlobDescriptor) -> Result<Vec<String>, MediaError> {
        validate_descriptor(descriptor)?;
        let mut presence_cache: HashMap<&str, bool> =
            HashMap::with_capacity(descriptor.chunk_hashes.len());
        let mut missing = Vec::new();
        for (chunk_index, chunk_hash) in descriptor.chunk_hashes.iter().enumerate() {
            let present = match presence_cache.get(chunk_hash.as_str()).copied() {
                Some(present) => present,
                None => {
                    let present = self.has_expected_chunk_len_unchecked(descriptor, chunk_index)?;
                    presence_cache.insert(chunk_hash.as_str(), present);
                    present
                }
            };
            if !present {
                missing.push(chunk_hash.clone());
            }
        }
        Ok(missing)
    }

    pub fn availability(&self, hash: &str) -> Result<Option<BlobAvailability>, MediaError> {
        validate_hash(hash)?;
        let has_whole_blob = self.has_blob(hash)?;
        let descriptor = self.get_manifest(hash)?;

        if !has_whole_blob && descriptor.is_none() {
            return Ok(None);
        }

        let (available_chunk_hashes, missing_chunk_hashes) =
            if let Some(descriptor) = descriptor.as_ref() {
                let mut presence_cache: HashMap<&str, bool> =
                    HashMap::with_capacity(descriptor.chunk_hashes.len());
                let mut available = Vec::new();
                let mut missing = Vec::new();
                for (chunk_index, chunk_hash) in descriptor.chunk_hashes.iter().enumerate() {
                    let present = match presence_cache.get(chunk_hash.as_str()).copied() {
                        Some(present) => present,
                        None => {
                            let present =
                                self.has_expected_chunk_len_unchecked(descriptor, chunk_index)?;
                            presence_cache.insert(chunk_hash.as_str(), present);
                            present
                        }
                    };
                    if present {
                        available.push(chunk_hash.clone());
                    } else {
                        missing.push(chunk_hash.clone());
                    }
                }
                (available, missing)
            } else {
                (Vec::new(), Vec::new())
            };

        Ok(Some(BlobAvailability {
            hash: hash.to_owned(),
            has_whole_blob,
            descriptor,
            available_chunk_hashes,
            missing_chunk_hashes,
        }))
    }

    pub fn prune_unreferenced(
        &self,
        referenced_blob_hashes: &BTreeSet<String>,
    ) -> Result<BlobPruneReport, MediaError> {
        for hash in referenced_blob_hashes {
            validate_hash(hash)?;
        }

        let mut referenced_chunk_hashes = BTreeSet::new();
        for hash in referenced_blob_hashes {
            if let Ok(Some(descriptor)) = self.get_manifest(hash) {
                for chunk_hash in descriptor.chunk_hashes {
                    referenced_chunk_hashes.insert(chunk_hash);
                }
            }
        }

        let mut removed_blob_hashes = Vec::new();
        for (hash, path) in self.stored_blob_files()? {
            if referenced_blob_hashes.contains(&hash) {
                continue;
            }
            if remove_file_if_present(&path)? {
                removed_blob_hashes.push(hash);
            }
        }

        let mut removed_manifest_hashes = Vec::new();
        for (hash, path) in self.stored_manifest_files()? {
            if referenced_blob_hashes.contains(&hash) {
                continue;
            }
            if remove_file_if_present(&path)? {
                removed_manifest_hashes.push(hash);
            }
        }

        let mut removed_chunk_hashes = Vec::new();
        for (hash, path) in self.stored_chunk_files()? {
            if referenced_chunk_hashes.contains(&hash) {
                continue;
            }
            if remove_file_if_present(&path)? {
                removed_chunk_hashes.push(hash);
            }
        }

        let removed_temp_file_paths = self.remove_stale_temp_artifacts()?;
        self.remove_empty_directories()?;

        Ok(BlobPruneReport {
            referenced_blob_hashes: referenced_blob_hashes.iter().cloned().collect(),
            removed_blob_hashes,
            removed_manifest_hashes,
            removed_chunk_hashes,
            removed_temp_file_paths,
        })
    }

    fn blob_path(&self, hash: &str) -> Result<PathBuf, MediaError> {
        validate_hash(hash)?;
        let prefix = &hash[..2];
        Ok(self.root.join(prefix).join(hash))
    }

    fn chunk_path(&self, hash: &str) -> Result<PathBuf, MediaError> {
        validate_hash(hash)?;
        let prefix = &hash[..2];
        Ok(self.root.join("chunks").join(prefix).join(hash))
    }

    fn has_expected_chunk_len_unchecked(
        &self,
        descriptor: &BlobDescriptor,
        chunk_index: usize,
    ) -> Result<bool, MediaError> {
        let chunk_hash = descriptor
            .chunk_hashes
            .get(chunk_index)
            .ok_or(MediaError::InvalidDescriptor)?;
        let path = self.chunk_path(chunk_hash)?;
        let metadata = match fs::symlink_metadata(path) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
            Err(error) => return Err(error.into()),
        };
        if !metadata.file_type().is_file() {
            return Ok(false);
        }
        Ok(metadata.len() == expected_chunk_byte_len_unchecked(descriptor, chunk_index)? as u64)
    }

    fn has_valid_reassembled_chunks(
        &self,
        descriptor: &BlobDescriptor,
    ) -> Result<bool, MediaError> {
        let mut reassembled_hasher = blake3::Hasher::new();
        let mut total_bytes = 0u64;
        let mut buf = [0u8; 16 * 1024];

        for (chunk_index, chunk_hash) in descriptor.chunk_hashes.iter().enumerate() {
            let expected_len = expected_chunk_byte_len_unchecked(descriptor, chunk_index)?;
            let path = self.chunk_path(chunk_hash)?;
            let metadata = match fs::symlink_metadata(&path) {
                Ok(metadata) => metadata,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
                Err(error) => return Err(error.into()),
            };
            if !metadata.file_type().is_file() || metadata.len() != expected_len as u64 {
                return Ok(false);
            }

            let mut file = match fs::File::open(&path) {
                Ok(file) => file,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
                Err(error) => return Err(error.into()),
            };
            let mut chunk_hasher = blake3::Hasher::new();
            let mut chunk_read = 0usize;
            let mut limited = (&mut file).take(expected_len as u64 + 1);
            loop {
                let n = limited.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                chunk_read = chunk_read.saturating_add(n);
                if chunk_read > expected_len {
                    return Ok(false);
                }
                chunk_hasher.update(&buf[..n]);
                reassembled_hasher.update(&buf[..n]);
            }
            if chunk_read != expected_len {
                return Ok(false);
            }
            if chunk_hasher.finalize().to_hex().as_str() != chunk_hash {
                return Ok(false);
            }
            total_bytes = total_bytes
                .checked_add(expected_len as u64)
                .ok_or(MediaError::InvalidDescriptor)?;
        }

        Ok(total_bytes == descriptor.byte_len
            && reassembled_hasher.finalize().to_hex().as_str() == descriptor.hash)
    }

    fn manifest_path(&self, hash: &str) -> Result<PathBuf, MediaError> {
        validate_hash(hash)?;
        let prefix = &hash[..2];
        Ok(self
            .root
            .join("manifests")
            .join(prefix)
            .join(format!("{hash}.json")))
    }

    fn stored_blob_files(&self) -> Result<Vec<(String, PathBuf)>, MediaError> {
        let mut files = Vec::new();
        let entries = match fs::read_dir(&self.root) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(files),
            Err(error) => return Err(error.into()),
        };

        for prefix in entries {
            let prefix = prefix?;
            let file_type = match prefix.file_type() {
                Ok(file_type) => file_type,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
                Err(error) => return Err(error.into()),
            };
            if !file_type.is_dir() {
                continue;
            }
            let name = prefix.file_name();
            if name == "chunks" || name == "manifests" {
                continue;
            }
            collect_hash_files(&prefix.path(), None, &mut files)?;
        }
        files.sort_by(|left, right| left.0.cmp(&right.0));
        Ok(files)
    }

    fn stored_chunk_files(&self) -> Result<Vec<(String, PathBuf)>, MediaError> {
        let mut files = Vec::new();
        collect_hash_files(&self.root.join("chunks"), None, &mut files)?;
        files.sort_by(|left, right| left.0.cmp(&right.0));
        Ok(files)
    }

    fn stored_manifest_files(&self) -> Result<Vec<(String, PathBuf)>, MediaError> {
        let mut files = Vec::new();
        collect_hash_files(&self.root.join("manifests"), Some("json"), &mut files)?;
        files.sort_by(|left, right| left.0.cmp(&right.0));
        Ok(files)
    }

    fn remove_empty_directories(&self) -> Result<(), MediaError> {
        remove_empty_directories_under(&self.root.join("chunks"), &[])?;
        remove_empty_directories_under(&self.root.join("manifests"), &[])?;
        remove_empty_directories_under(&self.root, &["chunks", "manifests"])?;
        fs::create_dir_all(&self.root)?;
        Ok(())
    }

    fn remove_stale_temp_artifacts(&self) -> Result<Vec<String>, MediaError> {
        let mut artifacts = Vec::new();
        let now = SystemTime::now();
        collect_stale_temp_artifact_files(&self.root, &self.root, now, &mut artifacts)?;
        artifacts.sort_by(|left, right| left.0.cmp(&right.0));

        let mut removed = Vec::new();
        for (relative_path, path) in artifacts {
            if remove_file_if_present(&path)? {
                removed.push(relative_path);
            }
        }
        Ok(removed)
    }

    fn write_store_file_atomically(&self, path: &Path, bytes: &[u8]) -> Result<(), MediaError> {
        write_file_atomically_under(&self.root, path, bytes)
    }
}

fn validate_blob_store_path(path: &Path) -> Result<(), MediaError> {
    let actual_bytes = path.as_os_str().as_encoded_bytes().len();
    if actual_bytes == 0 {
        return Err(MediaError::BlobStorePathRequired);
    }
    if actual_bytes > BLOB_STORE_PATH_MAX_BYTES {
        return Err(MediaError::BlobStorePathTooLarge {
            actual_bytes,
            max_bytes: BLOB_STORE_PATH_MAX_BYTES,
        });
    }
    Ok(())
}

pub fn plan_missing_chunks(
    local_store: &BlobStore,
    remote: &BlobAvailability,
) -> Result<Vec<String>, MediaError> {
    validate_blob_availability(remote)?;
    let Some(descriptor) = remote.descriptor.as_ref() else {
        return Ok(Vec::new());
    };

    let mut expected_indices: HashMap<&str, usize> =
        HashMap::with_capacity(descriptor.chunk_hashes.len());
    for (index, chunk_hash) in descriptor.chunk_hashes.iter().enumerate() {
        expected_indices.entry(chunk_hash.as_str()).or_insert(index);
    }

    let mut needed = Vec::new();
    let mut seen: HashSet<&str> = HashSet::with_capacity(remote.available_chunk_hashes.len());
    for chunk_hash in &remote.available_chunk_hashes {
        let hash_str = chunk_hash.as_str();
        let Some(&chunk_index) = expected_indices.get(hash_str) else {
            continue;
        };
        if seen.insert(hash_str)
            && !local_store.has_expected_chunk_len_unchecked(descriptor, chunk_index)?
        {
            needed.push(chunk_hash.clone());
        }
    }
    Ok(needed)
}

pub fn validate_chunk_payload(
    descriptor: &BlobDescriptor,
    chunk_index: usize,
    bytes: &[u8],
) -> Result<(), MediaError> {
    validate_descriptor(descriptor)?;
    validate_chunk_payload_unchecked(descriptor, chunk_index, bytes)
}

fn validate_chunk_payload_unchecked(
    descriptor: &BlobDescriptor,
    chunk_index: usize,
    bytes: &[u8],
) -> Result<(), MediaError> {
    let expected_hash = descriptor
        .chunk_hashes
        .get(chunk_index)
        .ok_or(MediaError::InvalidDescriptor)?;
    if bytes.len() != expected_chunk_byte_len_unchecked(descriptor, chunk_index)? {
        return Err(MediaError::InvalidDescriptor);
    }
    let actual = blob_hash(bytes);
    if actual != *expected_hash {
        return Err(MediaError::HashMismatch {
            expected: expected_hash.clone(),
            actual,
        });
    }
    Ok(())
}

pub fn validate_blob_descriptor(descriptor: &BlobDescriptor) -> Result<(), MediaError> {
    validate_descriptor(descriptor)
}

pub fn validate_blob_availability(availability: &BlobAvailability) -> Result<(), MediaError> {
    validate_hash(&availability.hash)?;

    let Some(descriptor) = availability.descriptor.as_ref() else {
        if availability.available_chunk_hashes.is_empty()
            && availability.missing_chunk_hashes.is_empty()
        {
            return Ok(());
        }
        return Err(MediaError::InvalidDescriptor);
    };

    validate_descriptor(descriptor)?;
    if descriptor.hash != availability.hash {
        return Err(MediaError::InvalidDescriptor);
    }

    let expected = count_chunk_hashes(&descriptor.chunk_hashes)?;
    let available = count_chunk_hashes(&availability.available_chunk_hashes)?;
    let missing = count_chunk_hashes(&availability.missing_chunk_hashes)?;

    for (chunk_hash, available_count) in &available {
        let expected_count = expected
            .get(chunk_hash)
            .ok_or(MediaError::InvalidDescriptor)?;
        let missing_count = missing.get(chunk_hash).copied().unwrap_or(0);
        if missing_count > 0 || available_count.saturating_add(missing_count) > *expected_count {
            return Err(MediaError::InvalidDescriptor);
        }
    }
    for (chunk_hash, missing_count) in &missing {
        let expected_count = expected
            .get(chunk_hash)
            .ok_or(MediaError::InvalidDescriptor)?;
        if missing_count > expected_count {
            return Err(MediaError::InvalidDescriptor);
        }
    }
    for (chunk_hash, expected_count) in &expected {
        let available_count = available.get(chunk_hash).copied().unwrap_or(0);
        let missing_count = missing.get(chunk_hash).copied().unwrap_or(0);
        if available_count.saturating_add(missing_count) != *expected_count {
            return Err(MediaError::InvalidDescriptor);
        }
    }

    Ok(())
}

fn count_chunk_hashes(hashes: &[String]) -> Result<BTreeMap<&str, usize>, MediaError> {
    let mut counts = BTreeMap::new();
    for hash in hashes {
        validate_hash(hash)?;
        let count = counts.entry(hash.as_str()).or_insert(0usize);
        *count = count.checked_add(1).ok_or(MediaError::InvalidDescriptor)?;
    }
    Ok(counts)
}

pub fn validate_reassembled_blob(
    descriptor: &BlobDescriptor,
    bytes: &[u8],
) -> Result<(), MediaError> {
    validate_descriptor(descriptor)?;
    validate_reassembled_blob_unchecked(descriptor, bytes)
}

fn validate_reassembled_blob_unchecked(
    descriptor: &BlobDescriptor,
    bytes: &[u8],
) -> Result<(), MediaError> {
    if u64::try_from(bytes.len()).map_err(|_| MediaError::InvalidDescriptor)? != descriptor.byte_len
    {
        return Err(MediaError::InvalidDescriptor);
    }
    let actual = blob_hash(bytes);
    if actual != descriptor.hash {
        return Err(MediaError::HashMismatch {
            expected: descriptor.hash.clone(),
            actual,
        });
    }
    Ok(())
}

fn validate_hash(hash: &str) -> Result<(), MediaError> {
    if hash.len() == 64
        && hash
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
    {
        Ok(())
    } else {
        Err(MediaError::InvalidHash)
    }
}

fn empty_blob_hash() -> String {
    blake3::hash(b"").to_hex().to_string()
}

fn validate_descriptor(descriptor: &BlobDescriptor) -> Result<(), MediaError> {
    validate_hash(&descriptor.hash)?;
    if descriptor.byte_len > BLOB_FILE_MAX_BYTES as u64 {
        return Err(MediaError::InvalidDescriptor);
    }
    if descriptor.byte_len == 0 && descriptor.hash != empty_blob_hash() {
        return Err(MediaError::InvalidDescriptor);
    }
    let expected_chunk_count = expected_chunk_count(descriptor.byte_len, descriptor.chunk_size)?;
    if descriptor.chunk_hashes.len() != expected_chunk_count {
        return Err(MediaError::InvalidDescriptor);
    }
    for chunk_hash in &descriptor.chunk_hashes {
        validate_hash(chunk_hash)?;
    }
    if has_duplicate_hash_with_different_expected_length(descriptor) {
        return Err(MediaError::InvalidDescriptor);
    }
    Ok(())
}

fn has_duplicate_hash_with_different_expected_length(descriptor: &BlobDescriptor) -> bool {
    let Some((last_hash, prefix_hashes)) = descriptor.chunk_hashes.split_last() else {
        return false;
    };
    if prefix_hashes.is_empty() || descriptor.chunk_size == 0 {
        return false;
    }
    let remainder = descriptor.byte_len % (descriptor.chunk_size as u64);
    remainder != 0 && prefix_hashes.iter().any(|hash| hash == last_hash)
}

fn expected_chunk_byte_len_unchecked(
    descriptor: &BlobDescriptor,
    chunk_index: usize,
) -> Result<usize, MediaError> {
    if chunk_index >= descriptor.chunk_hashes.len() {
        return Err(MediaError::InvalidDescriptor);
    }
    if chunk_index + 1 < descriptor.chunk_hashes.len() {
        return Ok(descriptor.chunk_size);
    }

    let chunks_before = u64::try_from(chunk_index).map_err(|_| MediaError::InvalidDescriptor)?;
    let consumed_before = chunks_before
        .checked_mul(descriptor.chunk_size as u64)
        .ok_or(MediaError::InvalidDescriptor)?;
    let remaining = descriptor
        .byte_len
        .checked_sub(consumed_before)
        .ok_or(MediaError::InvalidDescriptor)?;
    usize::try_from(remaining).map_err(|_| MediaError::InvalidDescriptor)
}

fn collect_hash_files(
    root: &Path,
    extension: Option<&str>,
    files: &mut Vec<(String, PathBuf)>,
) -> Result<(), MediaError> {
    let entries = match fs::read_dir(root) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error.into()),
    };

    for entry in entries {
        let entry = entry?;
        let file_type = match entry.file_type() {
            Ok(file_type) => file_type,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error.into()),
        };
        if file_type.is_dir() {
            collect_hash_files(&entry.path(), extension, files)?;
            continue;
        }
        if !file_type.is_file() {
            continue;
        }

        let path = entry.path();
        let hash = if let Some(extension) = extension {
            if path.extension().and_then(|value| value.to_str()) != Some(extension) {
                continue;
            }
            let Some(stem) = path.file_stem().and_then(|value| value.to_str()) else {
                continue;
            };
            stem.to_owned()
        } else {
            if path.extension().is_some() {
                continue;
            }
            let Some(name) = path.file_name().and_then(|value| value.to_str()) else {
                continue;
            };
            name.to_owned()
        };

        if validate_hash(&hash).is_ok() {
            files.push((hash, path));
        }
    }

    Ok(())
}

fn collect_stale_temp_artifact_files(
    root: &Path,
    store_root: &Path,
    now: SystemTime,
    files: &mut Vec<(String, PathBuf)>,
) -> Result<(), MediaError> {
    let entries = match fs::read_dir(root) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error.into()),
    };

    for entry in entries {
        let entry = entry?;
        let file_type = match entry.file_type() {
            Ok(file_type) => file_type,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error.into()),
        };
        let path = entry.path();
        if file_type.is_dir() {
            collect_stale_temp_artifact_files(&path, store_root, now, files)?;
            continue;
        }
        if !file_type.is_file() {
            continue;
        }

        let Some(name) = path.file_name().and_then(|value| value.to_str()) else {
            continue;
        };
        if !is_blob_temp_artifact_name(name) {
            continue;
        }

        let metadata = match fs::symlink_metadata(&path) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error.into()),
        };
        if !metadata.file_type().is_file() {
            continue;
        }
        let Ok(modified) = metadata.modified() else {
            continue;
        };
        let Ok(age) = now.duration_since(modified) else {
            continue;
        };
        if age < STALE_BLOB_TEMP_AGE {
            continue;
        }

        let relative_path = path
            .strip_prefix(store_root)
            .unwrap_or(&path)
            .to_string_lossy()
            .into_owned();
        files.push((relative_path, path));
    }

    Ok(())
}

fn is_blob_temp_artifact_name(file_name: &str) -> bool {
    if !file_name.starts_with('.') {
        return false;
    }
    let Some(marker_index) = file_name.rfind(".tmp.") else {
        return false;
    };
    let tail = &file_name[marker_index + ".tmp.".len()..];
    let mut parts = tail.split('.');
    let Some(pid) = parts.next() else {
        return false;
    };
    if pid.parse::<u32>().is_err() {
        return false;
    }
    match (parts.next(), parts.next()) {
        (None, _) => true,
        (Some(counter), None) => counter.parse::<u64>().is_ok(),
        (Some(_), Some(_)) => false,
    }
}

fn validate_chunk_plan(byte_len: usize, chunk_size: usize) -> Result<(), MediaError> {
    let byte_len = u64::try_from(byte_len).map_err(|_| MediaError::InvalidDescriptor)?;
    expected_chunk_count(byte_len, chunk_size)?;
    Ok(())
}

fn expected_chunk_count(byte_len: u64, chunk_size: usize) -> Result<usize, MediaError> {
    if byte_len > BLOB_FILE_MAX_BYTES as u64 {
        return Err(MediaError::InvalidDescriptor);
    }
    if chunk_size == 0 || chunk_size > BLOB_CHUNK_FILE_MAX_BYTES {
        return Err(MediaError::InvalidDescriptor);
    }
    let expected_chunk_count = if byte_len == 0 {
        0
    } else {
        let chunk_size = chunk_size as u64;
        let chunks = ((byte_len - 1) / chunk_size) + 1;
        usize::try_from(chunks).map_err(|_| MediaError::InvalidDescriptor)?
    };
    if expected_chunk_count > BLOB_DESCRIPTOR_MAX_CHUNKS {
        return Err(MediaError::InvalidDescriptor);
    }
    Ok(expected_chunk_count)
}

fn validate_blob_file_size(actual_bytes: usize) -> Result<(), MediaError> {
    if actual_bytes > BLOB_FILE_MAX_BYTES {
        return Err(MediaError::BlobTooLarge {
            actual_bytes,
            max_bytes: BLOB_FILE_MAX_BYTES,
        });
    }
    Ok(())
}

fn validate_chunk_file_size(actual_bytes: usize) -> Result<(), MediaError> {
    if actual_bytes > BLOB_CHUNK_FILE_MAX_BYTES {
        return Err(MediaError::ChunkTooLarge {
            actual_bytes,
            max_bytes: BLOB_CHUNK_FILE_MAX_BYTES,
        });
    }
    Ok(())
}

fn regular_file_within_max(path: &Path, max_bytes: usize) -> Result<bool, MediaError> {
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error.into()),
    };
    Ok(metadata.file_type().is_file() && metadata.len() <= max_bytes as u64)
}

fn existing_regular_file_matches_hash(
    path: &Path,
    expected_hash: &str,
    max_bytes: usize,
) -> Result<bool, MediaError> {
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error.into()),
    };
    if metadata.file_type().is_dir() {
        fs::remove_dir_all(path)?;
        return Ok(false);
    }
    if !metadata.file_type().is_file() || metadata.len() > max_bytes as u64 {
        return Ok(false);
    }

    let mut file = match fs::File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error.into()),
    };
    let mut hasher = blake3::Hasher::new();
    let mut total_read = 0usize;
    let mut buf = [0u8; 16 * 1024];
    let mut limited = (&mut file).take(max_bytes as u64 + 1);
    loop {
        let n = limited.read(&mut buf)?;
        if n == 0 {
            break;
        }
        total_read = total_read.saturating_add(n);
        if total_read > max_bytes {
            return Ok(false);
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher.finalize().to_hex().as_str() == expected_hash)
}

fn read_bounded_regular_file_if_present(
    path: &Path,
    max_bytes: usize,
    too_large_error: impl Fn(usize, usize) -> MediaError,
) -> Result<Option<Vec<u8>>, MediaError> {
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error.into()),
    };
    if !metadata.file_type().is_file() {
        return Err(MediaError::Io(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "expected regular blob store file",
        )));
    }
    if metadata.len() > max_bytes as u64 {
        return Err(too_large_error(
            usize::try_from(metadata.len()).unwrap_or(usize::MAX),
            max_bytes,
        ));
    }

    let file = match fs::File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error.into()),
    };
    let mut limited_file = file.take(max_bytes as u64 + 1);
    let mut bytes = Vec::with_capacity(metadata.len().min(max_bytes as u64) as usize);
    limited_file.read_to_end(&mut bytes)?;
    if bytes.len() > max_bytes {
        return Err(too_large_error(bytes.len(), max_bytes));
    }
    Ok(Some(bytes))
}

fn remove_file_if_present(path: &Path) -> Result<bool, MediaError> {
    match fs::remove_file(path) {
        Ok(()) => Ok(true),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error.into()),
    }
}

fn write_file_atomically_under(
    store_root: &Path,
    path: &Path,
    bytes: &[u8],
) -> Result<(), MediaError> {
    let Some(parent) = path.parent() else {
        return Err(MediaError::Io(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "blob path has no parent directory",
        )));
    };
    let dirs_to_sync = collect_missing_parent_dirs(store_root, parent);
    fs::create_dir_all(parent)?;
    for dir_to_sync in dirs_to_sync.iter().rev() {
        sync_parent_directory(dir_to_sync)?;
    }

    let (temp_path, mut file) = create_unique_temp_file(path)?;
    let result = (|| -> Result<(), MediaError> {
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temp_path, path)?;
        sync_parent_directory(parent)?;
        Ok(())
    })();

    if result.is_err() {
        let _ = remove_file_if_present(&temp_path);
    }

    result
}

fn collect_missing_parent_dirs(store_root: &Path, target_dir: &Path) -> Vec<PathBuf> {
    let mut parents_to_sync = Vec::new();
    let mut current = target_dir;
    while current != store_root {
        if !current.exists()
            && let Some(parent) = current.parent()
        {
            parents_to_sync.push(parent.to_path_buf());
            current = parent;
            continue;
        }
        break;
    }
    parents_to_sync
}

fn create_unique_temp_file(path: &Path) -> Result<(PathBuf, fs::File), MediaError> {
    let file_name = path
        .file_name()
        .and_then(|value| value.to_str())
        .unwrap_or("blob");
    for _ in 0..32 {
        let counter = TEMP_FILE_COUNTER.fetch_add(1, Ordering::Relaxed);
        let temp_path =
            path.with_file_name(format!(".{file_name}.tmp.{}.{}", process::id(), counter));
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp_path)
        {
            Ok(file) => return Ok((temp_path, file)),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error.into()),
        }
    }

    Err(MediaError::Io(std::io::Error::new(
        std::io::ErrorKind::AlreadyExists,
        "could not create unique blob temp file",
    )))
}

fn sync_parent_directory(parent: &Path) -> Result<(), MediaError> {
    #[cfg(unix)]
    {
        fs::File::open(parent)?.sync_all()?;
    }
    #[cfg(not(unix))]
    {
        let _ = fs::File::open(parent).and_then(|directory| directory.sync_all());
    }
    Ok(())
}

fn remove_empty_directories_under(
    root: &Path,
    preserve_names: &[&str],
) -> Result<bool, MediaError> {
    let entries = match fs::read_dir(root) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(true),
        Err(error) => return Err(error.into()),
    };

    let mut is_empty = true;
    for entry in entries {
        let entry = match entry {
            Ok(entry) => entry,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error.into()),
        };
        let file_type = match entry.file_type() {
            Ok(file_type) => file_type,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error.into()),
        };
        if !file_type.is_dir() {
            is_empty = false;
            continue;
        }
        let name = entry.file_name();
        if name
            .to_str()
            .is_some_and(|dir_name| preserve_names.contains(&dir_name))
        {
            is_empty = false;
            continue;
        }

        let subpath = entry.path();
        if remove_empty_directories_under(&subpath, &[])? {
            match fs::remove_dir(&subpath) {
                Ok(()) => {}
                Err(error)
                    if matches!(
                        error.kind(),
                        std::io::ErrorKind::NotFound | std::io::ErrorKind::DirectoryNotEmpty
                    ) =>
                {
                    is_empty = false;
                }
                Err(error) => return Err(error.into()),
            }
        } else {
            is_empty = false;
        }
    }

    Ok(is_empty)
}

#[cfg(test)]
mod tests;
