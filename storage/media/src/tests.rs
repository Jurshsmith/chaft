use std::{
    path::{Path, PathBuf},
    sync::{Arc, Barrier},
    thread,
};

use super::*;

fn temp_artifacts_under(root: &Path) -> Vec<PathBuf> {
    let mut artifacts = Vec::new();
    collect_temp_artifacts(root, &mut artifacts);
    artifacts.sort();
    artifacts
}

fn collect_temp_artifacts(root: &Path, artifacts: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_dir() {
            collect_temp_artifacts(&path, artifacts);
            continue;
        }
        if path
            .file_name()
            .and_then(|value| value.to_str())
            .is_some_and(|name| name.contains(".tmp."))
        {
            artifacts.push(path);
        }
    }
}

fn assert_blob_store_path_too_large<T>(result: Result<T, MediaError>) {
    match result {
        Err(MediaError::BlobStorePathTooLarge {
            actual_bytes,
            max_bytes,
        }) if actual_bytes > BLOB_STORE_PATH_MAX_BYTES
            && max_bytes == BLOB_STORE_PATH_MAX_BYTES => {}
        Ok(_) => panic!("expected oversized blob store path error, got ok"),
        Err(error) => panic!("expected oversized blob store path error, got {error}"),
    }
}

#[test]
fn describes_blob_with_chunk_hashes() {
    let descriptor = describe_blob(b"abcdef", 2);

    assert_eq!(descriptor.byte_len, 6);
    assert_eq!(descriptor.chunk_hashes.len(), 3);
}

#[test]
fn blob_store_rejects_blank_root_before_filesystem_work() {
    assert!(matches!(
        BlobStore::open(PathBuf::new()),
        Err(MediaError::BlobStorePathRequired)
    ));
}

#[test]
fn blob_store_rejects_oversized_root_before_filesystem_work() {
    assert_blob_store_path_too_large(BlobStore::open(PathBuf::from(
        "b".repeat(BLOB_STORE_PATH_MAX_BYTES + 1),
    )));
}

#[test]
fn stores_and_reads_content_addressed_blob() {
    let tempdir = tempfile::tempdir().unwrap();
    let store = BlobStore::open(tempdir.path()).unwrap();
    let descriptor = store.put_bytes(b"hello blob").unwrap();

    assert!(store.has_blob(&descriptor.hash).unwrap());
    assert_eq!(
        store.get_bytes(&descriptor.hash).unwrap(),
        Some(b"hello blob".to_vec())
    );
}

#[test]
fn concurrent_same_hash_whole_blob_writes_succeed_without_temp_artifacts() {
    let tempdir = tempfile::tempdir().unwrap();
    let store = Arc::new(BlobStore::open(tempdir.path()).unwrap());
    let bytes = Arc::new(b"same concurrent whole blob".repeat(1024));
    let hash = blob_hash(&bytes);
    let barrier = Arc::new(Barrier::new(8));
    let handles = (0..8)
        .map(|_| {
            let store = Arc::clone(&store);
            let bytes = Arc::clone(&bytes);
            let hash = hash.clone();
            let barrier = Arc::clone(&barrier);
            thread::spawn(move || {
                barrier.wait();
                store.put_bytes_with_hash(&hash, bytes.as_slice()).unwrap();
            })
        })
        .collect::<Vec<_>>();

    for handle in handles {
        handle.join().unwrap();
    }

    assert_eq!(store.get_bytes(&hash).unwrap(), Some(bytes.to_vec()));
    assert!(temp_artifacts_under(tempdir.path()).is_empty());
}

#[test]
fn concurrent_same_hash_chunk_writes_succeed_without_temp_artifacts() {
    let tempdir = tempfile::tempdir().unwrap();
    let store = Arc::new(BlobStore::open(tempdir.path()).unwrap());
    let bytes = Arc::new(b"same concurrent chunk".repeat(1024));
    let hash = blob_hash(&bytes);
    let barrier = Arc::new(Barrier::new(8));
    let handles = (0..8)
        .map(|_| {
            let store = Arc::clone(&store);
            let bytes = Arc::clone(&bytes);
            let hash = hash.clone();
            let barrier = Arc::clone(&barrier);
            thread::spawn(move || {
                barrier.wait();
                store.put_chunk_with_hash(&hash, bytes.as_slice()).unwrap();
            })
        })
        .collect::<Vec<_>>();

    for handle in handles {
        handle.join().unwrap();
    }

    assert_eq!(store.get_chunk(&hash).unwrap(), Some(bytes.to_vec()));
    assert!(temp_artifacts_under(tempdir.path()).is_empty());
}

#[test]
fn concurrent_same_hash_manifest_writes_succeed_without_temp_artifacts() {
    let tempdir = tempfile::tempdir().unwrap();
    let store = Arc::new(BlobStore::open(tempdir.path()).unwrap());
    let descriptor = Arc::new(describe_blob(b"same concurrent manifest", 4));
    let barrier = Arc::new(Barrier::new(8));
    let handles = (0..8)
        .map(|_| {
            let store = Arc::clone(&store);
            let descriptor = Arc::clone(&descriptor);
            let barrier = Arc::clone(&barrier);
            thread::spawn(move || {
                barrier.wait();
                store.put_manifest(&descriptor).unwrap();
            })
        })
        .collect::<Vec<_>>();

    for handle in handles {
        handle.join().unwrap();
    }

    assert_eq!(
        store.get_manifest(&descriptor.hash).unwrap(),
        Some((*descriptor).clone())
    );
    assert!(temp_artifacts_under(tempdir.path()).is_empty());
}

#[test]
fn rejects_bytes_that_do_not_match_expected_hash() {
    let tempdir = tempfile::tempdir().unwrap();
    let store = BlobStore::open(tempdir.path()).unwrap();
    let expected = blob_hash(b"expected");

    assert!(matches!(
        store.put_bytes_with_hash(&expected, b"actual"),
        Err(MediaError::HashMismatch { .. })
    ));
}

#[test]
fn rejects_uppercase_blob_hashes() {
    let tempdir = tempfile::tempdir().unwrap();
    let store = BlobStore::open(tempdir.path()).unwrap();
    let mut hash = blob_hash(b"uppercase hash target");
    hash.make_ascii_uppercase();

    assert!(matches!(
        store.put_bytes_with_hash(&hash, b"uppercase hash target"),
        Err(MediaError::InvalidHash)
    ));
    assert!(matches!(
        store.get_bytes(&hash),
        Err(MediaError::InvalidHash)
    ));
    assert!(matches!(
        store.put_chunk_with_hash(&hash, b"uppercase chunk"),
        Err(MediaError::InvalidHash)
    ));
    assert!(matches!(
        store.get_chunk(&hash),
        Err(MediaError::InvalidHash)
    ));
}

#[test]
fn rejects_uppercase_descriptor_and_availability_hashes() {
    let mut descriptor = describe_blob(b"uppercase descriptor", 8);
    descriptor.hash.make_ascii_uppercase();
    assert!(matches!(
        validate_blob_descriptor(&descriptor),
        Err(MediaError::InvalidHash)
    ));

    let mut descriptor = describe_blob(b"uppercase chunk descriptor", 8);
    descriptor.chunk_hashes[0].make_ascii_uppercase();
    assert!(matches!(
        validate_blob_descriptor(&descriptor),
        Err(MediaError::InvalidHash)
    ));

    let descriptor = describe_blob(b"uppercase availability", 8);
    let mut availability = BlobAvailability {
        hash: descriptor.hash.clone(),
        has_whole_blob: false,
        descriptor: Some(descriptor.clone()),
        available_chunk_hashes: vec![descriptor.chunk_hashes[0].clone()],
        missing_chunk_hashes: descriptor.chunk_hashes[1..].to_vec(),
    };
    availability.available_chunk_hashes[0].make_ascii_uppercase();
    assert!(matches!(
        validate_blob_availability(&availability),
        Err(MediaError::InvalidHash)
    ));
}

#[test]
fn rejects_oversized_whole_blob_file_before_hashing() {
    let tempdir = tempfile::tempdir().unwrap();
    let store = BlobStore::open(tempdir.path()).unwrap();
    let bytes = b"oversized whole blob target";
    let hash = blob_hash(bytes);
    let path = store.blob_path(&hash).unwrap();
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let file = fs::File::create(&path).unwrap();
    file.set_len(BLOB_FILE_MAX_BYTES as u64 + 1).unwrap();

    assert!(!store.has_blob(&hash).unwrap());
    assert!(matches!(
        store.get_bytes(&hash),
        Err(MediaError::BlobTooLarge {
            actual_bytes,
            max_bytes: BLOB_FILE_MAX_BYTES,
        }) if actual_bytes == BLOB_FILE_MAX_BYTES + 1
    ));

    store.put_bytes_with_hash(&hash, bytes).unwrap();
    assert!(store.has_blob(&hash).unwrap());
    assert_eq!(store.get_bytes(&hash).unwrap(), Some(bytes.to_vec()));
}

#[test]
fn stores_and_reassembles_chunked_blob() {
    let tempdir = tempfile::tempdir().unwrap();
    let store = BlobStore::open(tempdir.path()).unwrap();
    let descriptor = store.put_bytes_chunked(b"abcdef", 2).unwrap();

    assert_eq!(descriptor.chunk_hashes.len(), 3);
    assert!(store.has_chunk(&descriptor.chunk_hashes[0]).unwrap());
    assert!(store.has_complete_blob(&descriptor.hash).unwrap());
    assert_eq!(
        store.get_bytes_chunked(&descriptor.hash).unwrap(),
        Some(b"abcdef".to_vec())
    );
    assert_eq!(
        store.get_complete_bytes(&descriptor.hash).unwrap(),
        Some(b"abcdef".to_vec())
    );
}

#[test]
fn rejects_chunked_manifest_with_inconsistent_chunk_count() {
    let tempdir = tempfile::tempdir().unwrap();
    let store = BlobStore::open(tempdir.path()).unwrap();
    let mut descriptor = describe_blob(b"abcdef", 2);
    descriptor.chunk_hashes.pop();

    assert!(matches!(
        store.put_manifest(&descriptor),
        Err(MediaError::InvalidDescriptor)
    ));
    assert!(matches!(store.get_manifest(&descriptor.hash), Ok(None)));
}

#[test]
fn rejects_oversized_manifest_file_before_parse() {
    let tempdir = tempfile::tempdir().unwrap();
    let store = BlobStore::open(tempdir.path()).unwrap();
    let hash = blob_hash(b"oversized manifest target");
    let path = store.manifest_path(&hash).unwrap();
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let file = fs::File::create(&path).unwrap();
    file.set_len(BLOB_MANIFEST_MAX_BYTES as u64 + 1).unwrap();

    assert!(matches!(
        store.get_manifest(&hash),
        Err(MediaError::ManifestTooLarge {
            actual_bytes,
            max_bytes: BLOB_MANIFEST_MAX_BYTES,
        }) if actual_bytes == BLOB_MANIFEST_MAX_BYTES + 1
    ));
}

#[test]
fn rejects_oversized_chunk_file_before_hashing() {
    let tempdir = tempfile::tempdir().unwrap();
    let store = BlobStore::open(tempdir.path()).unwrap();
    let hash = blob_hash(b"oversized chunk target");
    let path = store.chunk_path(&hash).unwrap();
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let file = fs::File::create(&path).unwrap();
    file.set_len(BLOB_CHUNK_FILE_MAX_BYTES as u64 + 1).unwrap();

    assert!(matches!(
        store.get_chunk(&hash),
        Err(MediaError::ChunkTooLarge {
            actual_bytes,
            max_bytes: BLOB_CHUNK_FILE_MAX_BYTES,
        }) if actual_bytes == BLOB_CHUNK_FILE_MAX_BYTES + 1
    ));
}

#[test]
fn rejects_descriptor_with_oversized_chunk_size() {
    let tempdir = tempfile::tempdir().unwrap();
    let store = BlobStore::open(tempdir.path()).unwrap();
    let descriptor = BlobDescriptor {
        hash: blob_hash(b"oversized chunk descriptor"),
        byte_len: BLOB_CHUNK_FILE_MAX_BYTES as u64 + 1,
        chunk_size: BLOB_CHUNK_FILE_MAX_BYTES + 1,
        chunk_hashes: vec![blob_hash(b"oversized chunk")],
    };

    assert!(matches!(
        store.put_manifest(&descriptor),
        Err(MediaError::InvalidDescriptor)
    ));
}

#[test]
fn rejects_chunked_write_plan_with_too_many_chunks_before_hashing() {
    let tempdir = tempfile::tempdir().unwrap();
    let store = BlobStore::open(tempdir.path()).unwrap();
    let bytes = vec![0; BLOB_DESCRIPTOR_MAX_CHUNKS + 1];

    assert!(matches!(
        store.put_bytes_chunked(&bytes, 1),
        Err(MediaError::InvalidDescriptor)
    ));
}

#[test]
fn rejects_descriptor_with_too_many_chunks() {
    let tempdir = tempfile::tempdir().unwrap();
    let store = BlobStore::open(tempdir.path()).unwrap();
    let descriptor = BlobDescriptor {
        hash: blob_hash(b"too many chunk descriptor"),
        byte_len: BLOB_DESCRIPTOR_MAX_CHUNKS as u64 + 1,
        chunk_size: 1,
        chunk_hashes: vec![blob_hash(b"chunk"); BLOB_DESCRIPTOR_MAX_CHUNKS + 1],
    };

    assert!(matches!(
        store.put_manifest(&descriptor),
        Err(MediaError::InvalidDescriptor)
    ));
}

#[test]
fn rejects_reassembly_when_manifest_lies_about_chunk_lengths() {
    let tempdir = tempfile::tempdir().unwrap();
    let store = BlobStore::open(tempdir.path()).unwrap();
    let chunks = [b"abc".as_slice(), b"def".as_slice()];
    let descriptor = BlobDescriptor {
        hash: blob_hash(b"abcdef"),
        byte_len: 1000,
        chunk_size: 500,
        chunk_hashes: chunks.iter().map(|chunk| blob_hash(chunk)).collect(),
    };

    store.put_manifest(&descriptor).unwrap();
    for (chunk_hash, chunk) in descriptor.chunk_hashes.iter().zip(chunks) {
        store.put_chunk_with_hash(chunk_hash, chunk).unwrap();
    }
    let availability = store.availability(&descriptor.hash).unwrap().unwrap();

    assert!(!availability.is_complete());
    assert_eq!(availability.missing_chunk_hashes, descriptor.chunk_hashes);
    assert!(!store.has_complete_blob(&descriptor.hash).unwrap());
    assert!(matches!(
        store.get_bytes_chunked(&descriptor.hash),
        Err(MediaError::InvalidDescriptor)
    ));
}

#[test]
fn prunes_unreferenced_whole_blobs() {
    let tempdir = tempfile::tempdir().unwrap();
    let store = BlobStore::open(tempdir.path()).unwrap();
    let kept = store.put_bytes(b"kept").unwrap();
    let removed = store.put_bytes(b"removed").unwrap();
    let referenced = BTreeSet::from([kept.hash.clone()]);

    let report = store.prune_unreferenced(&referenced).unwrap();

    assert_eq!(report.referenced_blob_hashes, vec![kept.hash.clone()]);
    assert_eq!(report.removed_blob_hashes, vec![removed.hash.clone()]);
    assert!(store.has_blob(&kept.hash).unwrap());
    assert!(!store.has_blob(&removed.hash).unwrap());
}

#[test]
fn prunes_unreferenced_chunked_blobs_but_keeps_referenced_chunks() {
    let tempdir = tempfile::tempdir().unwrap();
    let store = BlobStore::open(tempdir.path()).unwrap();
    let kept = store.put_bytes_chunked(b"abcdef", 2).unwrap();
    let removed = store.put_bytes_chunked(b"uvwxyz", 2).unwrap();
    let referenced = BTreeSet::from([kept.hash.clone()]);

    let report = store.prune_unreferenced(&referenced).unwrap();

    assert_eq!(report.referenced_blob_hashes, vec![kept.hash.clone()]);
    assert_eq!(report.removed_manifest_hashes, vec![removed.hash.clone()]);
    assert!(store.get_manifest(&kept.hash).unwrap().is_some());
    assert!(store.get_manifest(&removed.hash).unwrap().is_none());
    for chunk_hash in kept.chunk_hashes {
        assert!(store.has_chunk(&chunk_hash).unwrap());
    }
    for chunk_hash in removed.chunk_hashes {
        assert!(!store.has_chunk(&chunk_hash).unwrap());
    }
}

#[test]
fn prunes_stale_temp_artifacts_without_touching_current_process_temps() {
    let tempdir = tempfile::tempdir().unwrap();
    let store = BlobStore::open(tempdir.path()).unwrap();
    let target_hash = blob_hash(b"temp artifact target");
    let blob_path = store.blob_path(&target_hash).unwrap();
    fs::create_dir_all(blob_path.parent().unwrap()).unwrap();
    let old_pid = if process::id() == u32::MAX {
        process::id() - 1
    } else {
        process::id() + 1
    };
    let old_blob_temp = blob_path.with_file_name(format!(".{target_hash}.tmp.{old_pid}.0"));
    let current_blob_temp =
        blob_path.with_file_name(format!(".{target_hash}.tmp.{}.0", process::id()));
    fs::write(&old_blob_temp, b"stale whole blob temp").unwrap();
    fs::write(&current_blob_temp, b"active whole blob temp").unwrap();

    let manifest_path = store.manifest_path(&target_hash).unwrap();
    fs::create_dir_all(manifest_path.parent().unwrap()).unwrap();
    let old_manifest_temp =
        manifest_path.with_file_name(format!(".{target_hash}.json.tmp.{old_pid}.1"));
    fs::write(&old_manifest_temp, b"stale manifest temp").unwrap();

    let report = store.prune_unreferenced(&BTreeSet::new()).unwrap();

    assert_eq!(report.removed_temp_file_paths.len(), 2);
    assert!(
        report
            .removed_temp_file_paths
            .iter()
            .any(|path| { path.ends_with(&format!(".{target_hash}.tmp.{old_pid}.0")) })
    );
    assert!(
        report
            .removed_temp_file_paths
            .iter()
            .any(|path| { path.ends_with(&format!(".{target_hash}.json.tmp.{old_pid}.1")) })
    );
    assert!(!old_blob_temp.exists());
    assert!(!old_manifest_temp.exists());
    assert!(current_blob_temp.exists());
}

#[test]
fn reports_missing_chunks_for_partial_blob() {
    let tempdir = tempfile::tempdir().unwrap();
    let store = BlobStore::open(tempdir.path()).unwrap();
    let descriptor = describe_blob(b"abcdef", 2);

    store.put_manifest(&descriptor).unwrap();
    store
        .put_chunk_with_hash(&descriptor.chunk_hashes[0], b"ab")
        .unwrap();

    assert_eq!(
        store.missing_chunks(&descriptor).unwrap(),
        descriptor.chunk_hashes[1..].to_vec()
    );
    assert!(!store.has_complete_blob(&descriptor.hash).unwrap());
    assert_eq!(store.get_bytes_chunked(&descriptor.hash).unwrap(), None);
    assert_eq!(store.get_complete_bytes(&descriptor.hash).unwrap(), None);
}

#[test]
fn reports_blob_availability_for_partial_manifest() {
    let tempdir = tempfile::tempdir().unwrap();
    let store = BlobStore::open(tempdir.path()).unwrap();
    let descriptor = describe_blob(b"abcdef", 2);

    store.put_manifest(&descriptor).unwrap();
    store
        .put_chunk_with_hash(&descriptor.chunk_hashes[0], b"ab")
        .unwrap();

    let availability = store.availability(&descriptor.hash).unwrap().unwrap();

    assert!(!availability.is_complete());
    assert_eq!(
        availability.available_chunk_hashes,
        vec![descriptor.chunk_hashes[0].clone()]
    );
    assert_eq!(
        availability.missing_chunk_hashes,
        descriptor.chunk_hashes[1..].to_vec()
    );
}

#[test]
fn chunked_availability_requires_exact_chunk_set_for_completion() {
    let descriptor = describe_blob(b"abcdef", 2);
    let complete = BlobAvailability {
        hash: descriptor.hash.clone(),
        has_whole_blob: false,
        descriptor: Some(descriptor.clone()),
        available_chunk_hashes: descriptor.chunk_hashes.clone(),
        missing_chunk_hashes: Vec::new(),
    };

    assert!(complete.is_complete());

    let mut duplicate_available = complete.clone();
    duplicate_available.available_chunk_hashes = vec![
        descriptor.chunk_hashes[0].clone(),
        descriptor.chunk_hashes[0].clone(),
        descriptor.chunk_hashes[1].clone(),
    ];
    assert!(!duplicate_available.is_complete());

    let mut wrong_descriptor = complete.clone();
    wrong_descriptor.descriptor = Some(describe_blob(b"uvwxyz", 2));
    assert!(!wrong_descriptor.is_complete());

    let mut missing_reported = complete;
    missing_reported.missing_chunk_hashes = vec![descriptor.chunk_hashes[2].clone()];
    assert!(!missing_reported.is_complete());

    let omitted_status = BlobAvailability {
        hash: descriptor.hash.clone(),
        has_whole_blob: false,
        descriptor: Some(descriptor.clone()),
        available_chunk_hashes: vec![descriptor.chunk_hashes[0].clone()],
        missing_chunk_hashes: Vec::new(),
    };
    assert!(matches!(
        validate_blob_availability(&omitted_status),
        Err(MediaError::InvalidDescriptor)
    ));

    let whole_blob = BlobAvailability {
        hash: descriptor.hash.clone(),
        has_whole_blob: true,
        descriptor: None,
        available_chunk_hashes: Vec::new(),
        missing_chunk_hashes: Vec::new(),
    };
    assert!(whole_blob.is_complete());

    let mut whole_blob_with_chunk_claim = whole_blob.clone();
    whole_blob_with_chunk_claim.available_chunk_hashes = vec![descriptor.chunk_hashes[0].clone()];
    assert!(!whole_blob_with_chunk_claim.is_complete());

    let mut whole_blob_with_wrong_descriptor = whole_blob;
    whole_blob_with_wrong_descriptor.descriptor = Some(describe_blob(b"uvwxyz", 2));
    assert!(!whole_blob_with_wrong_descriptor.is_complete());
}

#[test]
fn validates_repeated_chunk_availability_accounting() {
    let descriptor = describe_blob(b"abab", 2);
    assert_eq!(descriptor.chunk_hashes[0], descriptor.chunk_hashes[1]);
    let available_once = BlobAvailability {
        hash: descriptor.hash.clone(),
        has_whole_blob: false,
        descriptor: Some(descriptor.clone()),
        available_chunk_hashes: vec![descriptor.chunk_hashes[0].clone()],
        missing_chunk_hashes: Vec::new(),
    };
    assert!(matches!(
        validate_blob_availability(&available_once),
        Err(MediaError::InvalidDescriptor)
    ));

    let missing_twice = BlobAvailability {
        hash: descriptor.hash.clone(),
        has_whole_blob: false,
        descriptor: Some(descriptor.clone()),
        available_chunk_hashes: Vec::new(),
        missing_chunk_hashes: descriptor.chunk_hashes.clone(),
    };
    assert!(validate_blob_availability(&missing_twice).is_ok());
    assert!(!missing_twice.is_complete());

    let available_twice = BlobAvailability {
        hash: descriptor.hash.clone(),
        has_whole_blob: false,
        descriptor: Some(descriptor.clone()),
        available_chunk_hashes: descriptor.chunk_hashes.clone(),
        missing_chunk_hashes: Vec::new(),
    };
    assert!(validate_blob_availability(&available_twice).is_ok());
    assert!(available_twice.is_complete());
}

#[test]
fn plans_missing_chunks_from_remote_availability() {
    let local_dir = tempfile::tempdir().unwrap();
    let remote_dir = tempfile::tempdir().unwrap();
    let local = BlobStore::open(local_dir.path()).unwrap();
    let remote = BlobStore::open(remote_dir.path()).unwrap();
    let descriptor = remote.put_bytes_chunked(b"abcdef", 2).unwrap();

    local.put_manifest(&descriptor).unwrap();
    local
        .put_chunk_with_hash(&descriptor.chunk_hashes[0], b"ab")
        .unwrap();

    let needed = plan_missing_chunks(
        &local,
        &remote.availability(&descriptor.hash).unwrap().unwrap(),
    )
    .unwrap();

    assert_eq!(needed, descriptor.chunk_hashes[1..].to_vec());
}

#[test]
fn plans_repeated_missing_chunk_hash_once() {
    let local_dir = tempfile::tempdir().unwrap();
    let remote_dir = tempfile::tempdir().unwrap();
    let local = BlobStore::open(local_dir.path()).unwrap();
    let remote = BlobStore::open(remote_dir.path()).unwrap();
    let descriptor = remote.put_bytes_chunked(b"abab", 2).unwrap();
    assert_eq!(descriptor.chunk_hashes.len(), 2);
    assert_eq!(descriptor.chunk_hashes[0], descriptor.chunk_hashes[1]);

    local.put_manifest(&descriptor).unwrap();

    let availability = remote.availability(&descriptor.hash).unwrap().unwrap();
    assert_eq!(availability.available_chunk_hashes, descriptor.chunk_hashes);

    let needed = plan_missing_chunks(&local, &availability).unwrap();

    assert_eq!(needed, vec![descriptor.chunk_hashes[0].clone()]);
}

#[test]
fn rejects_missing_chunk_plan_when_availability_descriptor_hash_mismatches() {
    let local_dir = tempfile::tempdir().unwrap();
    let local = BlobStore::open(local_dir.path()).unwrap();
    let descriptor = describe_blob(b"abcdef", 2);
    let wrong_descriptor = describe_blob(b"uvwxyz", 2);
    let availability = BlobAvailability {
        hash: descriptor.hash.clone(),
        has_whole_blob: false,
        descriptor: Some(wrong_descriptor),
        available_chunk_hashes: descriptor.chunk_hashes.clone(),
        missing_chunk_hashes: Vec::new(),
    };

    assert!(matches!(
        plan_missing_chunks(&local, &availability),
        Err(MediaError::InvalidDescriptor)
    ));
}

#[test]
fn rejects_missing_chunk_plan_when_descriptorless_availability_lists_chunks() {
    let local_dir = tempfile::tempdir().unwrap();
    let local = BlobStore::open(local_dir.path()).unwrap();
    let descriptor = describe_blob(b"abcdef", 2);
    let availability = BlobAvailability {
        hash: descriptor.hash.clone(),
        has_whole_blob: false,
        descriptor: None,
        available_chunk_hashes: vec![descriptor.chunk_hashes[0].clone()],
        missing_chunk_hashes: Vec::new(),
    };

    assert!(matches!(
        plan_missing_chunks(&local, &availability),
        Err(MediaError::InvalidDescriptor)
    ));
}
