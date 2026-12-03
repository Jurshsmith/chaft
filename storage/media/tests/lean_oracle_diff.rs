use std::collections::HashSet;
use std::io::{BufRead, BufReader, BufWriter, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::{Mutex, OnceLock};

use chaft_media::{
    BLOB_CHUNK_FILE_MAX_BYTES, BLOB_DESCRIPTOR_MAX_CHUNKS, BLOB_FILE_MAX_BYTES, BlobAvailability,
    BlobDescriptor, BlobStore, blob_hash, describe_blob, plan_missing_chunks,
    validate_blob_availability, validate_blob_descriptor,
};
use proptest::prelude::*;
use serde_json::{Value, json};
use tempfile::tempdir;

struct LeanOracle {
    _child: Child,
    stdin: BufWriter<ChildStdin>,
    stdout: BufReader<ChildStdout>,
}

impl LeanOracle {
    fn spawn() -> Option<Mutex<Self>> {
        let bin = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../formal/lean/.lake/build/bin/chaft-oracle");
        let require = std::env::var("CHAFT_REQUIRE_LEAN_ORACLE").as_deref() == Ok("1");
        if !bin.is_file() {
            assert!(
                !require,
                "CHAFT_REQUIRE_LEAN_ORACLE=1 is set, but Lean oracle binary was not found at {}",
                bin.display()
            );
            return None;
        }
        let mut child = Command::new(&bin)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .expect("failed to spawn chaft-oracle");
        let stdin = BufWriter::new(child.stdin.take().expect("oracle stdin"));
        let stdout = BufReader::new(child.stdout.take().expect("oracle stdout"));
        Some(Mutex::new(Self {
            _child: child,
            stdin,
            stdout,
        }))
    }

    fn call(&mut self, req: &Value) -> Value {
        let mut line = serde_json::to_string(req).expect("serialize request");
        line.push('\n');
        self.stdin
            .write_all(line.as_bytes())
            .expect("write to oracle");
        self.stdin.flush().expect("flush oracle stdin");

        let mut resp_line = String::new();
        let read = self
            .stdout
            .read_line(&mut resp_line)
            .expect("read oracle response");
        assert!(read > 0, "chaft-oracle closed stdout unexpectedly");
        serde_json::from_str(&resp_line).expect("parse oracle JSON response")
    }
}

fn oracle() -> Option<&'static Mutex<LeanOracle>> {
    static ORACLE: OnceLock<Option<Mutex<LeanOracle>>> = OnceLock::new();
    ORACLE.get_or_init(LeanOracle::spawn).as_ref()
}

fn call_oracle(req: &Value) -> Option<Value> {
    let lock = oracle()?;
    let mut guard = lock.lock().expect("oracle mutex poisoned");
    Some(guard.call(req))
}

fn descriptor_to_json(d: &BlobDescriptor) -> Value {
    json!({
        "hash": d.hash,
        "byteLen": d.byte_len,
        "chunkSize": d.chunk_size,
        "chunkHashes": d.chunk_hashes,
    })
}

fn valid_hex_hash_strategy() -> impl Strategy<Value = String> {
    prop::collection::vec(any::<u8>(), 1..=32).prop_map(|bytes| blob_hash(&bytes))
}

fn maybe_invalid_hash_strategy() -> impl Strategy<Value = String> {
    prop_oneof![
        6 => valid_hex_hash_strategy(),
        1 => Just(String::new()),
        1 => Just("A".repeat(64)),
        1 => Just("0".repeat(63)),
        1 => Just("g".repeat(64)),
    ]
}

fn arbitrary_descriptor_strategy() -> impl Strategy<Value = BlobDescriptor> {
    prop_oneof![
        // Real describe_blob descriptors
        (prop::collection::vec(any::<u8>(), 0..512), 1usize..256usize)
            .prop_map(|(bytes, chunk_size)| describe_blob(&bytes, chunk_size)),
        // Edge-case / potentially invalid descriptors
        (
            maybe_invalid_hash_strategy(),
            prop_oneof![
                Just(0u64),
                1u64..1024u64,
                Just(BLOB_FILE_MAX_BYTES as u64),
                Just((BLOB_FILE_MAX_BYTES as u64) + 1),
            ],
            prop_oneof![
                Just(0usize),
                1usize..256usize,
                Just(BLOB_CHUNK_FILE_MAX_BYTES),
                Just(BLOB_CHUNK_FILE_MAX_BYTES + 1),
            ],
            prop::collection::vec(maybe_invalid_hash_strategy(), 0..8),
        )
            .prop_map(|(hash, byte_len, chunk_size, chunk_hashes)| {
                BlobDescriptor {
                    hash,
                    byte_len,
                    chunk_size,
                    chunk_hashes,
                }
            }),
        // Duplicate-with-diff-len edge case
        (valid_hex_hash_strategy(), valid_hex_hash_strategy()).prop_map(|(root, dup)| {
            BlobDescriptor {
                hash: root,
                byte_len: 10,
                chunk_size: 4,
                chunk_hashes: vec![dup.clone(), valid_hex_hash_strategy_det(1), dup],
            }
        }),
        // Too many chunks (> BLOB_DESCRIPTOR_MAX_CHUNKS)
        valid_hex_hash_strategy().prop_map(|root| BlobDescriptor {
            hash: root,
            byte_len: (BLOB_DESCRIPTOR_MAX_CHUNKS as u64) + 1,
            chunk_size: 1,
            chunk_hashes: Vec::new(),
        }),
    ]
}

fn valid_hex_hash_strategy_det(seed: u8) -> String {
    blob_hash(&[seed, seed.wrapping_add(1), 0x42])
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    #[test]
    fn proptest_validate_descriptor_matches_lean_green_model(
        descriptor in arbitrary_descriptor_strategy()
    ) {
        let Some(resp) = call_oracle(&json!({
            "op": "media_validate_descriptor",
            "hash": descriptor.hash,
            "byteLen": descriptor.byte_len,
            "chunkSize": descriptor.chunk_size,
            "chunkHashes": descriptor.chunk_hashes,
        })) else {
            return Ok(());
        };
        prop_assert_eq!(resp.get("ok").and_then(Value::as_bool), Some(true), "resp: {}", resp);
        let lean_valid = resp.get("valid").and_then(Value::as_bool).expect("valid");
        let rust_valid = validate_blob_descriptor(&descriptor).is_ok();
        prop_assert_eq!(rust_valid, lean_valid, "descriptor: {:?}", descriptor);
    }

    #[test]
    fn proptest_availability_and_plan_missing_chunks_match_lean_green_model(
        chunks in prop::collection::vec(prop::collection::vec(any::<u8>(), 1..64), 1..8),
        tail in prop::collection::vec(any::<u8>(), 1..64),
        chunk_size in 8usize..64usize,
        local_mask in prop::collection::vec(any::<bool>(), 0..16),
        remote_avail_mask in prop::collection::vec(any::<bool>(), 0..16),
        corrupt_availability in prop_oneof![
            4 => Just(0u8),
            1 => Just(1u8),
            1 => Just(2u8),
            1 => Just(3u8),
        ],
    ) {
        // Build a real payload & valid descriptor.
        let mut payload = Vec::new();
        for c in &chunks {
            payload.extend_from_slice(c);
        }
        payload.extend_from_slice(&tail);
        let descriptor = describe_blob(&payload, chunk_size);
        prop_assert!(validate_blob_descriptor(&descriptor).is_ok());

        let tmp = tempdir().expect("tempdir");
        let store = BlobStore::open(tmp.path()).expect("blob store");
        let mut on_disk_pairs: Vec<(String, usize)> = Vec::new();
        let mut stored_hashes = HashSet::new();

        for (idx, chunk_bytes) in payload.chunks(chunk_size).enumerate() {
            let chunk_hash = descriptor.chunk_hashes[idx].clone();
            let store_it = local_mask.get(idx).copied().unwrap_or(false);
            if store_it && stored_hashes.insert(chunk_hash.clone()) {
                store
                    .put_chunk_with_hash(&chunk_hash, chunk_bytes)
                    .expect("put chunk");
                on_disk_pairs.push((chunk_hash, chunk_bytes.len()));
            }
        }

        // Build remote BlobAvailability (mostly valid, occasionally perturbed).
        let mut avail = Vec::new();
        let mut miss = Vec::new();
        let mut forced_missing = HashSet::new();
        for (idx, h) in descriptor.chunk_hashes.iter().enumerate() {
            if !remote_avail_mask.get(idx).copied().unwrap_or(true) {
                forced_missing.insert(h.clone());
            }
        }
        for h in &descriptor.chunk_hashes {
            if forced_missing.contains(h) {
                miss.push(h.clone());
            } else {
                avail.push(h.clone());
            }
        }

        let mut remote = BlobAvailability {
            hash: descriptor.hash.clone(),
            has_whole_blob: false,
            descriptor: Some(descriptor.clone()),
            available_chunk_hashes: avail,
            missing_chunk_hashes: miss,
        };

        match corrupt_availability {
            1 => {
                // Corrupt root hash mismatch
                remote.hash = valid_hex_hash_strategy_det(99);
            }
            2 => {
                // Corrupt partition by moving an available chunk into missing too
                if let Some(h) = remote.available_chunk_hashes.first().cloned() {
                    remote.missing_chunk_hashes.push(h);
                }
            }
            3 => {
                // None descriptor with non-empty chunks
                remote.descriptor = None;
                remote.available_chunk_hashes = vec![valid_hex_hash_strategy_det(7)];
            }
            _ => {}
        }

        let Some(resp) = call_oracle(&json!({
            "op": "media_plan_missing_chunks",
            "descriptor": descriptor_to_json(&descriptor),
            "onDisk": on_disk_pairs.iter().map(|(h, l)| json!([h, *l as u64])).collect::<Vec<_>>(),
            "remote": {
                "hash": remote.hash,
                "hasWholeBlob": remote.has_whole_blob,
                "descriptor": remote.descriptor.as_ref().map(descriptor_to_json),
                "availableChunkHashes": remote.available_chunk_hashes,
                "missingChunkHashes": remote.missing_chunk_hashes,
            }
        })) else {
            return Ok(());
        };
        prop_assert_eq!(resp.get("ok").and_then(Value::as_bool), Some(true), "resp: {}", resp);

        let lean_avail_valid = resp
            .get("availabilityValid")
            .and_then(Value::as_bool)
            .expect("availabilityValid");
        let rust_avail_valid = validate_blob_availability(&remote).is_ok();
        prop_assert_eq!(rust_avail_valid, lean_avail_valid, "remote: {:?}", remote);

        let lean_missing: Vec<String> = resp
            .get("missing")
            .and_then(Value::as_array)
            .expect("missing")
            .iter()
            .map(|v| v.as_str().expect("str").to_owned())
            .collect();
        match plan_missing_chunks(&store, &remote) {
            Ok(rust_missing) => {
                prop_assert!(lean_avail_valid);
                prop_assert_eq!(rust_missing, lean_missing);
            }
            Err(_) => {
                prop_assert!(!lean_avail_valid);
                prop_assert!(lean_missing.is_empty());
            }
        }
    }
}
