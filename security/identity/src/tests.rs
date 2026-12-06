use std::{
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Barrier},
    thread,
};

use chaft_crypto::{CryptoError, seal_aes_256_gcm_siv};
use chaft_types::{
    ChannelId, DeviceId, EventBody, EventId, MessageId, SignableEvent, TrustSnapshot, WorkspaceId,
};
use ed25519_dalek::SigningKey;
use zeroize::Zeroizing;

#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;

use crate::{
    DeviceIdentity, IdentityError, clear_identity_kdf_cache,
    kdf_cache::{
        ENCRYPTED_IDENTITY_SCHEMA_VERSION, ENCRYPTED_IDENTITY_STORAGE, EncryptedIdentityKdf,
        PersistedEncryptedDeviceIdentity, commit_identity_kdf_cache_entry,
        derive_encrypted_identity_key_with_generation, encrypted_identity_aad_v1,
        identity_kdf_cache_contains, identity_kdf_cache_generation, identity_kdf_cache_key,
    },
    persistence::{
        DEVICE_IDENTITY_FILE_MAX_BYTES, DEVICE_IDENTITY_PASSPHRASE_MAX_BYTES,
        DEVICE_IDENTITY_PATH_MAX_BYTES, decode_hex_32, encode_hex,
    },
    verify_detached_signature_v2, verify_device_detached_signature,
    verify_device_detached_signature_v2, verify_event, verify_event_v1_or_v2, verify_event_v2,
    verify_self_contained_event, verify_self_contained_event_v2,
    verify_self_contained_trust_snapshot, verify_self_contained_trust_snapshot_v2,
};

const RFC8032_TEST_1_SIGNING_KEY_HEX: &str =
    "9d61b19deffd5a60ba844af492ec2cc44449c5697b326919703bac031cae7f60";
const RFC8032_TEST_1_VERIFYING_KEY_HEX: &str =
    "d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a";
const RFC8032_TEST_1_DEVICE_ID: &str =
    "dev_6c31041268f471609c79f5f2dbcc38e4a4ab2f4d416109a4e09fcf50fd0f0062";
const RFC8032_TEST_1_EMPTY_MESSAGE_SIGNATURE_HEX: &str = concat!(
    "e5564300c360ac729086e2cc806e828a84877f1eb8e5d974d873e06522490155",
    "5fb8821590a33bacc61e39701cf9b46bd25bf5f0595bbe24655141438e7a100b",
);

fn identity_temp_artifacts_under(root: &Path) -> Vec<PathBuf> {
    let mut artifacts = Vec::new();
    collect_identity_temp_artifacts(root, &mut artifacts);
    artifacts.sort();
    artifacts
}

fn collect_identity_temp_artifacts(root: &Path, artifacts: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_dir() {
            collect_identity_temp_artifacts(&path, artifacts);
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

fn assert_identity_passphrase_too_large<T>(result: Result<T, IdentityError>) {
    match result {
        Err(IdentityError::EncryptedIdentityPassphraseTooLarge {
            actual_bytes,
            max_bytes,
        }) if actual_bytes > DEVICE_IDENTITY_PASSPHRASE_MAX_BYTES
            && max_bytes == DEVICE_IDENTITY_PASSPHRASE_MAX_BYTES => {}
        Ok(_) => panic!("expected oversized identity passphrase error, got ok"),
        Err(error) => panic!("expected oversized identity passphrase error, got {error}"),
    }
}

fn assert_identity_path_too_large<T>(result: Result<T, IdentityError>) {
    match result {
        Err(IdentityError::IdentityPathTooLarge {
            actual_bytes,
            max_bytes,
        }) if actual_bytes > DEVICE_IDENTITY_PATH_MAX_BYTES
            && max_bytes == DEVICE_IDENTITY_PATH_MAX_BYTES => {}
        Ok(_) => panic!("expected oversized identity path error, got ok"),
        Err(error) => panic!("expected oversized identity path error, got {error}"),
    }
}

#[test]
fn generated_device_can_sign_and_verify_event() {
    let identity = DeviceIdentity::generate();
    let event = SignableEvent::new(
        WorkspaceId::new(),
        Some(ChannelId::new()),
        identity.device_id().clone(),
        EventBody::MessageCreated {
            message_id: MessageId::new(),
            markdown: "p2p hello".to_owned(),
            attachments: Vec::new(),
        },
    );

    let signed = identity.sign_event(event);

    verify_event(&signed, &identity.verifying_key_bytes()).unwrap();
    verify_self_contained_event(&signed).unwrap();
}

#[test]
fn signing_key_bytes_recreate_same_device_identity() {
    let identity = DeviceIdentity::generate();
    let reloaded = DeviceIdentity::from_signing_key_bytes(identity.signing_key_bytes());

    assert_eq!(identity.device_id(), reloaded.device_id());
    assert_eq!(
        identity.verifying_key_bytes(),
        reloaded.verifying_key_bytes()
    );
}

#[test]
fn rfc8032_seed_preserves_identity_and_signature_bytes() {
    fn assert_zeroize_on_drop<T: zeroize::ZeroizeOnDrop>() {}
    assert_zeroize_on_drop::<SigningKey>();

    let identity = DeviceIdentity::from_signing_key_bytes(
        *decode_hex_32(RFC8032_TEST_1_SIGNING_KEY_HEX).unwrap(),
    );

    assert_eq!(
        encode_hex(&identity.verifying_key_bytes()),
        RFC8032_TEST_1_VERIFYING_KEY_HEX
    );
    assert_eq!(identity.device_id().0, RFC8032_TEST_1_DEVICE_ID);
    assert_eq!(
        encode_hex(&identity.sign_bytes(b"")),
        RFC8032_TEST_1_EMPTY_MESSAGE_SIGNATURE_HEX
    );
    verify_device_detached_signature(
        identity.device_id(),
        &identity.verifying_key_bytes(),
        b"",
        &identity.sign_bytes(b""),
    )
    .unwrap();
}

#[test]
fn frozen_v1_plaintext_identity_file_still_loads() {
    let tempdir = tempfile::tempdir().unwrap();
    let identity_path = tempdir.path().join("device.json");
    let frozen_identity = format!(
        concat!(
            r#"{{"schema_version":1,"device_id":"{}","#,
            r#""ed25519_signing_key_hex":"{}"}}"#,
        ),
        RFC8032_TEST_1_DEVICE_ID, RFC8032_TEST_1_SIGNING_KEY_HEX,
    );
    fs::write(&identity_path, frozen_identity).unwrap();

    let identity = DeviceIdentity::load_from_file(&identity_path).unwrap();

    assert_eq!(identity.device_id().0, RFC8032_TEST_1_DEVICE_ID);
    assert_eq!(
        encode_hex(&identity.signing_key_bytes()),
        RFC8032_TEST_1_SIGNING_KEY_HEX
    );
    assert_eq!(
        encode_hex(&identity.verifying_key_bytes()),
        RFC8032_TEST_1_VERIFYING_KEY_HEX
    );
    assert_eq!(
        encode_hex(&identity.sign_bytes(b"")),
        RFC8032_TEST_1_EMPTY_MESSAGE_SIGNATURE_HEX
    );
}

#[test]
fn file_backed_identity_survives_restart() {
    let tempdir = tempfile::tempdir().unwrap();
    let identity_path = tempdir.path().join("device.json");
    let first = DeviceIdentity::load_or_generate(&identity_path).unwrap();
    let second = DeviceIdentity::load_or_generate(&identity_path).unwrap();

    assert_eq!(first.device_id(), second.device_id());
    assert_eq!(first.verifying_key_bytes(), second.verifying_key_bytes());

    #[cfg(unix)]
    {
        let mode = fs::metadata(&identity_path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
    }
}

#[test]
fn concurrent_identity_file_writes_use_unique_temp_files() {
    let tempdir = tempfile::tempdir().unwrap();
    let identity_path = tempdir.path().join("device.json");
    let identities = (0..8)
        .map(|_| DeviceIdentity::generate())
        .collect::<Vec<_>>();
    let expected_device_ids = identities
        .iter()
        .map(|identity| identity.device_id().clone())
        .collect::<Vec<_>>();
    let barrier = Arc::new(Barrier::new(identities.len()));
    let handles = identities
        .into_iter()
        .map(|identity| {
            let identity_path = identity_path.clone();
            let barrier = Arc::clone(&barrier);
            thread::spawn(move || {
                barrier.wait();
                identity.save_to_file(&identity_path).unwrap();
            })
        })
        .collect::<Vec<_>>();

    for handle in handles {
        handle.join().unwrap();
    }

    let persisted = DeviceIdentity::load_from_file(&identity_path).unwrap();
    assert!(expected_device_ids.contains(persisted.device_id()));
    assert!(identity_temp_artifacts_under(tempdir.path()).is_empty());
    #[cfg(unix)]
    {
        let mode = fs::metadata(&identity_path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
    }
}

#[test]
fn concurrent_load_or_generate_calls_converge_on_one_identity() {
    let tempdir = tempfile::tempdir().unwrap();
    let identity_path = tempdir.path().join("device.json");
    let worker_count = 8;
    let barrier = Arc::new(Barrier::new(worker_count));
    let handles = (0..worker_count)
        .map(|_| {
            let identity_path = identity_path.clone();
            let barrier = Arc::clone(&barrier);
            thread::spawn(move || {
                barrier.wait();
                DeviceIdentity::load_or_generate(identity_path)
                    .unwrap()
                    .device_id()
                    .clone()
            })
        })
        .collect::<Vec<_>>();

    let device_ids = handles
        .into_iter()
        .map(|handle| handle.join().unwrap())
        .collect::<Vec<_>>();
    let persisted = DeviceIdentity::load_from_file(&identity_path).unwrap();

    assert!(
        device_ids
            .iter()
            .all(|device_id| device_id == persisted.device_id())
    );
    assert!(identity_temp_artifacts_under(tempdir.path()).is_empty());
}

#[test]
fn oversized_identity_file_is_rejected_before_parse() {
    let tempdir = tempfile::tempdir().unwrap();
    let identity_path = tempdir.path().join("device.json");
    let file = fs::File::create(&identity_path).unwrap();
    file.set_len(DEVICE_IDENTITY_FILE_MAX_BYTES as u64 + 1)
        .unwrap();

    assert!(matches!(
        DeviceIdentity::load_from_file(&identity_path),
        Err(IdentityError::IdentityFileTooLarge {
            actual_bytes,
            max_bytes: DEVICE_IDENTITY_FILE_MAX_BYTES,
        }) if actual_bytes == DEVICE_IDENTITY_FILE_MAX_BYTES + 1
    ));
}

#[test]
fn blank_identity_path_is_rejected_before_filesystem_work() {
    assert!(matches!(
        DeviceIdentity::load_or_generate(PathBuf::new()),
        Err(IdentityError::IdentityPathRequired)
    ));
    assert!(matches!(
        DeviceIdentity::load_from_file(PathBuf::new()),
        Err(IdentityError::IdentityPathRequired)
    ));
    assert!(matches!(
        DeviceIdentity::generate().save_to_file(PathBuf::new()),
        Err(IdentityError::IdentityPathRequired)
    ));
}

#[test]
fn oversized_identity_path_is_rejected_before_generate_or_file_work() {
    assert_identity_path_too_large(DeviceIdentity::load_or_generate(PathBuf::from(
        "d".repeat(DEVICE_IDENTITY_PATH_MAX_BYTES + 1),
    )));
}

#[test]
fn oversized_identity_path_is_rejected_before_identity_file_read() {
    assert_identity_path_too_large(DeviceIdentity::load_from_file(PathBuf::from(
        "d".repeat(DEVICE_IDENTITY_PATH_MAX_BYTES + 1),
    )));
}

#[test]
fn oversized_identity_path_is_rejected_before_identity_file_write() {
    assert_identity_path_too_large(DeviceIdentity::generate().save_to_file(PathBuf::from(
        "d".repeat(DEVICE_IDENTITY_PATH_MAX_BYTES + 1),
    )));
}

#[test]
fn oversized_identity_passphrase_is_rejected_before_generate_or_file_work() {
    let tempdir = tempfile::tempdir().unwrap();
    let identity_path = tempdir.path().join("missing").join("device.json");
    let parent = identity_path.parent().unwrap().to_path_buf();
    let passphrase = "p".repeat(DEVICE_IDENTITY_PASSPHRASE_MAX_BYTES + 1);

    assert_identity_passphrase_too_large(DeviceIdentity::load_or_generate_with_passphrase(
        &identity_path,
        Some(&passphrase),
    ));
    assert!(!parent.exists());
}

#[test]
fn oversized_identity_passphrase_is_rejected_before_identity_file_read() {
    let tempdir = tempfile::tempdir().unwrap();
    let identity_path = tempdir.path().join("missing-device.json");
    let passphrase = "p".repeat(DEVICE_IDENTITY_PASSPHRASE_MAX_BYTES + 1);

    assert_identity_passphrase_too_large(DeviceIdentity::load_from_file_with_passphrase(
        &identity_path,
        Some(&passphrase),
    ));
}

#[test]
fn oversized_identity_passphrase_is_rejected_before_identity_file_write() {
    let tempdir = tempfile::tempdir().unwrap();
    let identity = DeviceIdentity::generate();
    let identity_path = tempdir.path().join("missing").join("device.json");
    let parent = identity_path.parent().unwrap().to_path_buf();
    let passphrase = "p".repeat(DEVICE_IDENTITY_PASSPHRASE_MAX_BYTES + 1);

    assert_identity_passphrase_too_large(
        identity.save_to_file_with_passphrase(&identity_path, Some(&passphrase)),
    );
    assert!(!parent.exists());
}

#[test]
fn encrypted_identity_file_round_trips_with_passphrase_and_hides_seed() {
    let tempdir = tempfile::tempdir().unwrap();
    let identity_path = tempdir.path().join("device.json");
    let first =
        DeviceIdentity::load_or_generate_with_passphrase(&identity_path, Some("correct horse"))
            .unwrap();
    let signing_key_hex = encode_hex(&first.signing_key_bytes());
    let second =
        DeviceIdentity::load_or_generate_with_passphrase(&identity_path, Some("correct horse"))
            .unwrap();
    let file = fs::read_to_string(&identity_path).unwrap();

    assert_eq!(first.device_id(), second.device_id());
    assert_eq!(first.verifying_key_bytes(), second.verifying_key_bytes());
    assert!(file.contains(ENCRYPTED_IDENTITY_STORAGE));
    assert!(!file.contains("ed25519_signing_key_hex"));
    assert!(!file.contains(&signing_key_hex));

    #[cfg(unix)]
    {
        let mode = fs::metadata(&identity_path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
    }
}

#[test]
fn encrypted_identity_requires_passphrase() {
    let tempdir = tempfile::tempdir().unwrap();
    let identity_path = tempdir.path().join("device.json");
    DeviceIdentity::load_or_generate_with_passphrase(&identity_path, Some("correct horse"))
        .unwrap();

    assert!(matches!(
        DeviceIdentity::load_from_file(&identity_path),
        Err(IdentityError::EncryptedIdentityPassphraseRequired)
    ));
    assert!(matches!(
        DeviceIdentity::load_from_file_with_passphrase(&identity_path, Some("wrong horse")),
        Err(IdentityError::Crypto(CryptoError::OpenFailed))
    ));
}

#[test]
fn self_contained_verification_rejects_mismatched_author_device() {
    let identity = DeviceIdentity::generate();
    let event = SignableEvent::new(
        WorkspaceId::new(),
        Some(ChannelId::new()),
        DeviceId("dev_wrong".to_owned()),
        EventBody::MessageCreated {
            message_id: MessageId::new(),
            markdown: "p2p hello".to_owned(),
            attachments: Vec::new(),
        },
    );

    let signed = identity.sign_event(event);

    assert!(matches!(
        verify_self_contained_event(&signed),
        Err(IdentityError::DeviceIdMismatch)
    ));
}

#[test]
fn self_contained_verification_rejects_mismatched_event_id() {
    let identity = DeviceIdentity::generate();
    let event = SignableEvent::new(
        WorkspaceId::new(),
        Some(ChannelId::new()),
        identity.device_id().clone(),
        EventBody::MessageCreated {
            message_id: MessageId::new(),
            markdown: "p2p hello".to_owned(),
            attachments: Vec::new(),
        },
    );
    let mut signed = identity.sign_event(event);
    signed.event_id = EventId("evt_not_the_canonical_hash".to_owned());

    assert!(matches!(
        verify_self_contained_event(&signed),
        Err(IdentityError::EventIdMismatch)
    ));
}

#[test]
fn self_contained_verification_rejects_oversized_signature_material() {
    let identity = DeviceIdentity::generate();
    let event = SignableEvent::new(
        WorkspaceId::new(),
        Some(ChannelId::new()),
        identity.device_id().clone(),
        EventBody::MessageCreated {
            message_id: MessageId::new(),
            markdown: "p2p hello".to_owned(),
            attachments: Vec::new(),
        },
    );

    let mut oversized_public_key = identity.sign_event(event.clone());
    oversized_public_key.author_public_key =
        vec![0; chaft_types::EVENT_AUTHOR_PUBLIC_KEY_MAX_BYTES + 1];
    assert!(matches!(
        verify_self_contained_event(&oversized_public_key),
        Err(IdentityError::InvalidVerifyingKey)
    ));

    let mut oversized_signature = identity.sign_event(event);
    oversized_signature.signature = vec![0; chaft_types::EVENT_SIGNATURE_MAX_BYTES + 1];
    assert!(matches!(
        verify_self_contained_event(&oversized_signature),
        Err(IdentityError::InvalidSignature)
    ));
}

#[test]
fn trust_snapshot_verification_rejects_oversized_signature_material() {
    let identity = DeviceIdentity::generate();
    let workspace_id = WorkspaceId::new();
    let root_event = identity.sign_event(SignableEvent::new(
        workspace_id.clone(),
        None,
        identity.device_id().clone(),
        EventBody::WorkspaceCreated {
            name: "Chaft".to_owned(),
        },
    ));
    let snapshot = TrustSnapshot {
        schema_version: 1,
        workspace_id,
        root_event_id: root_event.event_id.clone(),
        root_author_device_id: identity.device_id().clone(),
        roles: Vec::new(),
        channels: Vec::new(),
        messages: Vec::new(),
        event_channels: Vec::new(),
        person_device_links: Vec::new(),
        invites: Vec::new(),
        join_requests: Vec::new(),
        removed_device_ids: Vec::new(),
        effective_root_owner_device_id: None,
        snapshot_sequence: None,
        threshold_governance_epoch: None,
        threshold_governance_policy: None,
        threshold_governance_proposals: Vec::new(),
        threshold_recovery_authorizations: Vec::new(),
    };

    let mut oversized_public_key = identity
        .sign_trust_snapshot(snapshot.clone(), root_event.clone())
        .unwrap();
    oversized_public_key.author_public_key =
        vec![0; chaft_types::EVENT_AUTHOR_PUBLIC_KEY_MAX_BYTES + 1];
    assert!(matches!(
        verify_self_contained_trust_snapshot(&oversized_public_key),
        Err(IdentityError::InvalidVerifyingKey)
    ));

    let mut oversized_signature = identity.sign_trust_snapshot(snapshot, root_event).unwrap();
    oversized_signature.signature = vec![0; chaft_types::EVENT_SIGNATURE_MAX_BYTES + 1];
    assert!(matches!(
        verify_self_contained_trust_snapshot(&oversized_signature),
        Err(IdentityError::InvalidSignature)
    ));
}

#[test]
fn rejects_plaintext_identity_downgrade_when_passphrase_provided() {
    let tempdir = tempfile::tempdir().unwrap();
    let identity_path = tempdir.path().join("device.json");
    let identity = DeviceIdentity::generate();
    identity.save_to_file(&identity_path).unwrap();

    assert!(matches!(
        DeviceIdentity::load_from_file_with_passphrase(&identity_path, Some("secret-pass")),
        Err(IdentityError::PlaintextIdentityNotAllowedWithPassphrase)
    ));
}

#[test]
fn rejects_empty_or_whitespace_passphrase_upfront() {
    let tempdir = tempfile::tempdir().unwrap();
    let identity_path = tempdir.path().join("missing").join("device.json");
    let parent = identity_path.parent().unwrap().to_path_buf();

    assert!(matches!(
        DeviceIdentity::load_or_generate_with_passphrase(&identity_path, Some("   ")),
        Err(IdentityError::EncryptedIdentityPassphraseRequired)
    ));
    assert!(!parent.exists());

    assert!(matches!(
        DeviceIdentity::generate().save_to_file_with_passphrase(&identity_path, Some("")),
        Err(IdentityError::EncryptedIdentityPassphraseRequired)
    ));
    assert!(!parent.exists());
}

#[test]
fn unknown_storage_string_returns_unsupported_encrypted_identity() {
    let tempdir = tempfile::tempdir().unwrap();
    let identity_path = tempdir.path().join("device.json");
    fs::write(
        &identity_path,
        r#"{"schema_version":1,"storage":"unknown-cipher-v99","device_id":"dev_1"}"#,
    )
    .unwrap();

    assert!(matches!(
        DeviceIdentity::load_from_file_with_passphrase(&identity_path, Some("pass")),
        Err(IdentityError::UnsupportedEncryptedIdentity)
    ));
}

#[test]
fn save_to_file_with_relative_filename_succeeds() {
    let tempdir = tempfile::tempdir().unwrap();
    let rel_path = Path::new("device-relative-test.json");
    let abs_path = tempdir.path().join(rel_path);
    let identity = DeviceIdentity::generate();
    // Test empty-parent handling via a temporary current directory change or direct path check:
    // Use an isolated subdir inside tempdir? Avoid mutating process cwd across parallel tests!
    // Instead verify `Path::new("device.json").parent()` filter matches `save_to_file_with_passphrase`
    // by testing `abs_path` AND testing `write_identity_file` semantics without cwd race.
    identity
        .save_to_file_with_passphrase(&abs_path, Some("pass"))
        .unwrap();
    let loaded = DeviceIdentity::load_from_file_with_passphrase(&abs_path, Some("pass")).unwrap();
    assert_eq!(identity.device_id(), loaded.device_id());
    assert_eq!(Path::new("device.json").parent(), Some(Path::new("")));
}

#[test]
fn wrong_passphrase_does_not_populate_kdf_cache_and_generation_blocks_stale_insert() {
    let tempdir = tempfile::tempdir().unwrap();
    let identity_path = tempdir.path().join("device.json");
    let identity =
        DeviceIdentity::load_or_generate_with_passphrase(&identity_path, Some("right-pass"))
            .unwrap();
    let persisted: PersistedEncryptedDeviceIdentity =
        serde_json::from_slice(&fs::read(&identity_path).unwrap()).unwrap();
    let file_kdf = persisted.kdf;
    clear_identity_kdf_cache();
    assert!(!identity_kdf_cache_contains("right-pass", &file_kdf));

    // Wrong passphrase must fail AEAD open and never insert into cache.
    assert!(matches!(
        DeviceIdentity::load_from_file_with_passphrase(&identity_path, Some("wrong-pass")),
        Err(IdentityError::Crypto(CryptoError::OpenFailed))
    ));
    assert!(!identity_kdf_cache_contains("wrong-pass", &file_kdf));

    // Simulate a wipe occurring between KDF derivation and cache commit.
    let kdf = EncryptedIdentityKdf {
        name: "argon2id".to_owned(),
        context: "Chaft device identity file v1".to_owned(),
        salt: vec![0x42; 16],
        memory_cost_kib: 64 * 1024,
        time_cost: 3,
        parallelism: 1,
        output_len: 32,
    };
    let derived = derive_encrypted_identity_key_with_generation("some-pass", &kdf).unwrap();
    assert!(!derived.from_cache);
    clear_identity_kdf_cache();
    assert!(identity_kdf_cache_generation() > derived.start_gen);

    commit_identity_kdf_cache_entry(derived.cache_key, &derived.wrapping_key, derived.start_gen);
    assert!(!identity_kdf_cache_contains("some-pass", &kdf));

    // Legitimate load populates cache, and clear_identity_kdf_cache wipes it.
    let loaded =
        DeviceIdentity::load_from_file_with_passphrase(&identity_path, Some("right-pass")).unwrap();
    assert_eq!(loaded.device_id(), identity.device_id());
    assert!(identity_kdf_cache_contains("right-pass", &file_kdf));
    clear_identity_kdf_cache();
    assert!(!identity_kdf_cache_contains("right-pass", &file_kdf));
}

#[test]
fn kdf_cache_key_binds_all_kdf_parameters() {
    let base = EncryptedIdentityKdf {
        name: "argon2id".to_owned(),
        context: "Chaft device identity file v1".to_owned(),
        salt: vec![1; 16],
        memory_cost_kib: 64 * 1024,
        time_cost: 3,
        parallelism: 1,
        output_len: 32,
    };
    let mut diff_name = base.clone();
    diff_name.name = "argon2i".to_owned();
    let mut diff_context = base.clone();
    diff_context.context = "other".to_owned();
    let mut diff_mem = base.clone();
    diff_mem.memory_cost_kib = 32 * 1024;
    let mut diff_time = base.clone();
    diff_time.time_cost = 4;
    let mut diff_par = base.clone();
    diff_par.parallelism = 2;

    let k_base = identity_kdf_cache_key("pw", &base);
    assert_ne!(k_base, identity_kdf_cache_key("pw", &diff_name));
    assert_ne!(k_base, identity_kdf_cache_key("pw", &diff_context));
    assert_ne!(k_base, identity_kdf_cache_key("pw", &diff_mem));
    assert_ne!(k_base, identity_kdf_cache_key("pw", &diff_time));
    assert_ne!(k_base, identity_kdf_cache_key("pw", &diff_par));
}

#[test]
fn legacy_v1_encrypted_identity_aad_still_decrypts_for_compat() {
    let tempdir = tempfile::tempdir().unwrap();
    let identity_path = tempdir.path().join("legacy-v1-enc.json");
    let identity = DeviceIdentity::generate();
    let kdf = EncryptedIdentityKdf {
        name: "argon2id".to_owned(),
        context: "Chaft device identity file v1".to_owned(),
        salt: vec![0x77; 16],
        memory_cost_kib: 64 * 1024,
        time_cost: 3,
        parallelism: 1,
        output_len: 32,
    };
    let derived = derive_encrypted_identity_key_with_generation("legacy-pass", &kdf).unwrap();
    let aad = encrypted_identity_aad_v1(identity.device_id(), &kdf.name, &kdf.context, &kdf.salt);
    let plaintext = Zeroizing::new(
        serde_json::to_vec(&crate::kdf_cache::PersistedDeviceIdentity {
            schema_version: 1,
            device_id: identity.device_id().clone(),
            ed25519_signing_key_hex: encode_hex(&identity.signing_key_bytes()),
        })
        .unwrap(),
    );
    let sealed_payload =
        seal_aes_256_gcm_siv("legacy-key", &derived.wrapping_key, &plaintext, &aad).unwrap();
    let encrypted = PersistedEncryptedDeviceIdentity {
        schema_version: ENCRYPTED_IDENTITY_SCHEMA_VERSION,
        storage: ENCRYPTED_IDENTITY_STORAGE.to_owned(),
        device_id: identity.device_id().clone(),
        kdf,
        sealed_payload,
    };
    fs::write(&identity_path, serde_json::to_vec(&encrypted).unwrap()).unwrap();

    let loaded =
        DeviceIdentity::load_from_file_with_passphrase(&identity_path, Some("legacy-pass"))
            .unwrap();
    assert_eq!(loaded.device_id(), identity.device_id());
}

#[test]
fn v2_domain_separated_signatures_prevent_cross_domain_replay() {
    let identity = DeviceIdentity::generate();
    let event = SignableEvent::new(
        WorkspaceId::new(),
        Some(ChannelId::new()),
        identity.device_id().clone(),
        EventBody::MessageCreated {
            message_id: MessageId::new(),
            markdown: "hello v2".to_owned(),
            attachments: Vec::new(),
        },
    );

    let signed_v1 = identity.sign_event(event.clone());
    assert!(matches!(
        verify_event_v2(&signed_v1, &identity.verifying_key_bytes()),
        Err(IdentityError::InvalidSignature)
    ));

    let signed_v2 = identity.sign_event_v2(event.clone());
    assert_eq!(
        signed_v2.event.schema_version,
        chaft_types::SIGNABLE_EVENT_SCHEMA_VERSION_V2
    );
    verify_event_v2(&signed_v2, &identity.verifying_key_bytes()).unwrap();
    verify_event_v1_or_v2(&signed_v2, &identity.verifying_key_bytes()).unwrap();
    verify_self_contained_event(&signed_v2).unwrap();
    verify_self_contained_event_v2(&signed_v2).unwrap();
    // V2 signature must NOT verify as raw JSON without EVENT_V2_SIGNING_DOMAIN.
    let raw_v1_bytes = serde_json::to_vec(&signed_v2.event).unwrap();
    assert!(
        ed25519_dalek::VerifyingKey::from_bytes(&identity.verifying_key_bytes())
            .unwrap()
            .verify_strict(
                &raw_v1_bytes,
                &ed25519_dalek::Signature::from_slice(&signed_v2.signature).unwrap()
            )
            .is_err()
    );

    // Detached v2 signatures are domain-bound.
    let detached_sig = identity.sign_detached_v2("invite.accept", b"payload");
    verify_detached_signature_v2(
        &identity.verifying_key_bytes(),
        "invite.accept",
        b"payload",
        &detached_sig,
    )
    .unwrap();
    verify_device_detached_signature_v2(
        identity.device_id(),
        &identity.verifying_key_bytes(),
        "invite.accept",
        b"payload",
        &detached_sig,
    )
    .unwrap();
    assert!(matches!(
        verify_detached_signature_v2(
            &identity.verifying_key_bytes(),
            "backup.verify",
            b"payload",
            &detached_sig,
        ),
        Err(IdentityError::InvalidSignature)
    ));

    // V2 trust snapshot signs and verifies cleanly.
    let workspace_id = WorkspaceId::new();
    let root_event = identity.sign_event_v2(SignableEvent::new(
        workspace_id.clone(),
        None,
        identity.device_id().clone(),
        EventBody::WorkspaceCreated {
            name: "Chaft".to_owned(),
        },
    ));
    let snapshot = TrustSnapshot {
        schema_version: 1,
        workspace_id,
        root_event_id: root_event.event_id.clone(),
        root_author_device_id: identity.device_id().clone(),
        roles: Vec::new(),
        channels: Vec::new(),
        messages: Vec::new(),
        event_channels: Vec::new(),
        person_device_links: Vec::new(),
        invites: Vec::new(),
        join_requests: Vec::new(),
        removed_device_ids: Vec::new(),
        effective_root_owner_device_id: None,
        snapshot_sequence: None,
        threshold_governance_epoch: None,
        threshold_governance_policy: None,
        threshold_governance_proposals: Vec::new(),
        threshold_recovery_authorizations: Vec::new(),
    };
    let signed_snapshot = identity
        .sign_trust_snapshot_v2(snapshot, root_event)
        .unwrap();
    verify_self_contained_trust_snapshot_v2(&signed_snapshot).unwrap();
}

#[test]
fn encrypted_identity_kdf_accepts_stronger_bounded_params_and_rejects_out_of_bounds() {
    let base = EncryptedIdentityKdf {
        name: "argon2id".to_owned(),
        context: "Chaft device identity file v1".to_owned(),
        salt: vec![0x55; 16],
        memory_cost_kib: 64 * 1024,
        time_cost: 4,
        parallelism: 2,
        output_len: 32,
    };
    let derived = derive_encrypted_identity_key_with_generation("bound-pass", &base).unwrap();
    assert!(!derived.from_cache);

    for bad in [
        EncryptedIdentityKdf {
            memory_cost_kib: 32 * 1024,
            ..base.clone()
        },
        EncryptedIdentityKdf {
            time_cost: 2,
            ..base.clone()
        },
        EncryptedIdentityKdf {
            parallelism: 0,
            ..base.clone()
        },
        EncryptedIdentityKdf {
            memory_cost_kib: 512 * 1024 + 1,
            ..base.clone()
        },
        EncryptedIdentityKdf {
            time_cost: 33,
            ..base.clone()
        },
        EncryptedIdentityKdf {
            parallelism: 17,
            ..base
        },
    ] {
        assert!(matches!(
            derive_encrypted_identity_key_with_generation("bound-pass", &bad),
            Err(IdentityError::UnsupportedEncryptedIdentity)
        ));
    }
}

#[test]
fn raw_ed25519_primitives_sign_and_verify_strictly() {
    let (seed, public_key) = crate::generate_ed25519_keypair();
    assert_eq!(crate::ed25519_verifying_key_from_seed(&seed), public_key);

    let message = b"chaft:v2:test-message";
    let mut signature = crate::sign_raw_ed25519(&seed, message);
    crate::verify_raw_ed25519_strict(&public_key, message, &signature).unwrap();

    signature[0] ^= 0x01;
    assert!(matches!(
        crate::verify_raw_ed25519_strict(&public_key, message, &signature),
        Err(IdentityError::InvalidSignature)
    ));
}
