/-
  RedCounterexamplesWireMediaCrypto.lean
  --------------------------------------
  Mechanically checked Red-phase counterexample proofs (ZERO `sorry` / `admit` / `axiom`)
  falsifying four P0 vulnerabilities in the current Chaft implementation:
    - NET-04: TrustSnapshot 0x0A 0x7B looks_like_json collision & PeerEndpointPublished .trim().is_empty()
    - STO-03: Blob manifest > 1 MiB overflow, 256 GiB unchecked byte_len, duplicate chunk availability rejection
    - SEC-04: MLS 8,192 JSON content keys + storage entries exceeding 4 MiB, triggering 12.5% eviction cliff
    - SEC-05: Colon-delimited AAD domain collisions & open_aes_256_gcm_siv self-AAD bypass
-/

import ChaftFormal.CryptoAxioms
import ChaftFormal.WireCodecBijection
import ChaftFormal.MediaChunkAlgebra
import ChaftFormal.CryptoDomainSeparation
import ChaftFormal.MlsRetentionAlgebra
import ChaftFormal.PortableExportNonInterference
import ChaftFormal.BackupAndPathSafety

namespace ChaftFormal.RedCounterexamplesWireMediaCrypto

open ChaftFormal.CryptoAxioms
open ChaftFormal.WireCodecBijection
open ChaftFormal.MediaChunkAlgebra
open ChaftFormal.CryptoDomainSeparation
open ChaftFormal.MlsRetentionAlgebra

/-! ## NET-04: Wire Codec Bijectivity Counterexamples -/

/-- Concrete `SignedTrustSnapshot` whose encoded inner `snapshot` protobuf payload is exactly
    123 (`0x7B`) bytes long (all `0x08` varint field tags, zero closing brace `0x7D`). -/
def net04SnapshotWitness : SignedTrustSnapshot :=
  { snapshotPayload := List.replicate 123 0x08
    rootEventBytes := [0x08, 0x01]
    authorPublicKey := List.replicate 32 0x11
    signature := List.replicate 64 0x22 }

/-- The encoded wire bytes begin with protobuf field-1 tag `0x0A` (treated as ASCII `\n`
    whitespace by `looks_like_json`) followed immediately by length byte `0x7B` (`'{'`). -/
theorem net04_encoded_starts_with_0x0A_0x7B :
    ∃ tail, WireCodecBijection.CurrentModel.encodeTrustSnapshot net04SnapshotWitness =
      0x0A :: 0x7B :: tail := by
  have hLen : (List.replicate 123 (0x08 : UInt8)).length = 123 := List.length_replicate _ _
  have hVar : encodeVarint 123 = [0x7B] := by decide
  refine ⟨List.replicate 123 0x08 ++ [0x12] ++ encodeVarint net04SnapshotWitness.rootEventBytes.length ++
    net04SnapshotWitness.rootEventBytes ++ [0x1A] ++ encodeVarint net04SnapshotWitness.authorPublicKey.length ++
    net04SnapshotWitness.authorPublicKey ++ [0x22] ++ encodeVarint net04SnapshotWitness.signature.length ++
    net04SnapshotWitness.signature, ?_⟩
  unfold WireCodecBijection.CurrentModel.encodeTrustSnapshot encodeProtoField1 net04SnapshotWitness
  dsimp only
  rw [hLen, hVar]
  simp [List.append_assoc]

/-- `CurrentModel.looksLikeJson` misclassifies the protobuf wire payload as JSON. -/
theorem net04_looks_like_json_misclassifies_protobuf :
    WireCodecBijection.CurrentModel.looksLikeJson
      (WireCodecBijection.CurrentModel.encodeTrustSnapshot net04SnapshotWitness) = true := by
  obtain ⟨tail, hBytes⟩ := net04_encoded_starts_with_0x0A_0x7B
  rw [hBytes]
  have hWs : isAsciiWhitespace 0x0A = true := by decide
  have hNotWs : isAsciiWhitespace 0x7B = false := by decide
  unfold WireCodecBijection.CurrentModel.looksLikeJson
  simp [List.dropWhile, hWs, hNotWs]

/-- Any faithful JSON decoder that rejects raw protobuf framing (e.g. rejects payloads without
    closing `}` or rejects binary protobuf wire bytes) breaks `decode(encode(s)) = ok s` on
    `net04SnapshotWitness`. -/
theorem net04_trust_snapshot_roundtrip_fails
    (decodeJson : Bytes → Except WireError SignedTrustSnapshot)
    (decodeProto : Bytes → Except WireError SignedTrustSnapshot)
    (hJsonRejectsProto :
      decodeJson (WireCodecBijection.CurrentModel.encodeTrustSnapshot net04SnapshotWitness) =
        .error .jsonParseError) :
    WireCodecBijection.CurrentModel.decodeTrustSnapshot decodeJson decodeProto
      (WireCodecBijection.CurrentModel.encodeTrustSnapshot net04SnapshotWitness) ≠
      .ok net04SnapshotWitness := by
  unfold WireCodecBijection.CurrentModel.decodeTrustSnapshot
  rw [net04_looks_like_json_misclassifies_protobuf]
  simp [hJsonRejectsProto]

/-- Concrete `PeerEndpointPublished` witness with whitespace-only `replica_retention_hint = some "   "`. -/
def net04PeerEndpointWitness : PeerEndpointPublished :=
  { endpointId := "ep_01"
    endpoint := "https://peer.example:8443"
    transport := "quic"
    isBackupPeer := true
    expiresAtMs := none
    replicaStorageClass := none
    replicaRetentionHint := some "   " }

/-- `CurrentModel.decodePeerEndpoint` drops `some "   "` to `none` via `.trim().is_empty()`,
    breaking `decode(encode(e)) = ok e`. -/
theorem net04_peer_endpoint_trim_breaks_roundtrip
    (validateStorageClass : String → Option String) :
    WireCodecBijection.CurrentModel.decodePeerEndpoint validateStorageClass
      (WireCodecBijection.CurrentModel.encodePeerEndpoint net04PeerEndpointWitness) ≠
      .ok net04PeerEndpointWitness := by
  intro hEq
  have hHint : (none : Option String) = some "   " := by
    have hVal :
        WireCodecBijection.CurrentModel.decodePeerEndpoint validateStorageClass
          (WireCodecBijection.CurrentModel.encodePeerEndpoint net04PeerEndpointWitness) =
        .ok { net04PeerEndpointWitness with replicaRetentionHint := none } := by
      rfl
    rw [hVal] at hEq
    injection hEq with hRec
    exact congrArg PeerEndpointPublished.replicaRetentionHint hRec
  cases hHint

/-! ## STO-03: Media Chunk & Manifest Algebra Counterexamples -/

/-- Counterexample 3a (Manifest Overflow):
    `BLOB_DESCRIPTOR_MAX_CHUNKS * 67 = 1,097,728 > 1,048,576 = BLOB_MANIFEST_MAX_BYTES`. -/
theorem sto03_manifest_max_chunks_exceeds_max_bytes :
    BLOB_DESCRIPTOR_MAX_CHUNKS * MIN_JSON_CHUNK_HASH_BYTES > BLOB_MANIFEST_MAX_BYTES := by
  decide

/-- A valid 16,384-chunk `BlobDescriptor` passes `CurrentModel.validateDescriptor` yet its
    minimum JSON serialization exceeds `BLOB_MANIFEST_MAX_BYTES`. -/
def sto03MaxChunksDescriptor : BlobDescriptor :=
  { hash := zeroHash64
    byteLen := BLOB_DESCRIPTOR_MAX_CHUNKS * 1024
    chunkSize := 1024
    chunkHashes := List.replicate BLOB_DESCRIPTOR_MAX_CHUNKS zeroHash64 }

theorem sto03_max_chunks_descriptor_valid_yet_overflows_manifest :
    MediaChunkAlgebra.CurrentModel.validateDescriptor sto03MaxChunksDescriptor = true ∧
    minManifestJsonBytes sto03MaxChunksDescriptor > BLOB_MANIFEST_MAX_BYTES := by
  have hLen : sto03MaxChunksDescriptor.chunkHashes.length = BLOB_DESCRIPTOR_MAX_CHUNKS :=
    List.length_replicate _ _
  have hAll : sto03MaxChunksDescriptor.chunkHashes.all isValidHash = true := by
    simp [sto03MaxChunksDescriptor, List.all_replicate, zeroHash64_valid]
  have hExp :
      MediaChunkAlgebra.CurrentModel.expectedChunkCount
        sto03MaxChunksDescriptor.byteLen sto03MaxChunksDescriptor.chunkSize =
      some BLOB_DESCRIPTOR_MAX_CHUNKS := by
    decide
  constructor
  · unfold MediaChunkAlgebra.CurrentModel.validateDescriptor
    rw [hExp, hLen, hAll]
    simp [sto03MaxChunksDescriptor, zeroHash64_valid]
  · rw [minManifestJsonBytes, hLen]
    decide

/-- Counterexample 3b (Unchecked `byte_len`):
    `16384 * (16 * 1024 * 1024) = 274,877,906,944` (256 GiB) > `134,218,752` (128 MiB + 1 KiB). -/
theorem sto03_max_chunks_times_max_chunk_exceeds_file_max :
    BLOB_DESCRIPTOR_MAX_CHUNKS * BLOB_CHUNK_FILE_MAX_BYTES > BLOB_FILE_MAX_BYTES := by
  decide

def sto03OversizedByteLenDescriptor : BlobDescriptor :=
  { hash := zeroHash64
    byteLen := BLOB_DESCRIPTOR_MAX_CHUNKS * BLOB_CHUNK_FILE_MAX_BYTES
    chunkSize := BLOB_CHUNK_FILE_MAX_BYTES
    chunkHashes := List.replicate BLOB_DESCRIPTOR_MAX_CHUNKS zeroHash64 }

theorem sto03_unchecked_byte_len_accepted_by_current_validator :
    MediaChunkAlgebra.CurrentModel.validateDescriptor sto03OversizedByteLenDescriptor = true ∧
    sto03OversizedByteLenDescriptor.byteLen > BLOB_FILE_MAX_BYTES := by
  have hLen : sto03OversizedByteLenDescriptor.chunkHashes.length = BLOB_DESCRIPTOR_MAX_CHUNKS :=
    List.length_replicate _ _
  have hAll : sto03OversizedByteLenDescriptor.chunkHashes.all isValidHash = true := by
    simp [sto03OversizedByteLenDescriptor, List.all_replicate, zeroHash64_valid]
  have hExp :
      MediaChunkAlgebra.CurrentModel.expectedChunkCount
        sto03OversizedByteLenDescriptor.byteLen sto03OversizedByteLenDescriptor.chunkSize =
      some BLOB_DESCRIPTOR_MAX_CHUNKS := by
    decide
  constructor
  · unfold MediaChunkAlgebra.CurrentModel.validateDescriptor
    rw [hExp, hLen, hAll]
    simp [sto03OversizedByteLenDescriptor, zeroHash64_valid]
  · decide

/-- Counterexample 3c (Duplicate chunk hash across full + uneven tail chunk):
    A 5-byte blob with `chunkSize = 4` and repeated chunk hash `[zeroHash64, zeroHash64]`
    where disk chunk `zeroHash64` has length 4 yields `available = [zeroHash64]`,
    `missing = [zeroHash64]`, which fails `CurrentModel.validateBlobAvailability`. -/
def sto03DuplicateChunkDescriptor : BlobDescriptor :=
  { hash := zeroHash64
    byteLen := 5
    chunkSize := 4
    chunkHashes := [zeroHash64, zeroHash64] }

def sto03DiskChunkLen (h : String) : Option Nat :=
  if h == zeroHash64 then some 4 else none

theorem sto03_duplicate_chunk_breaks_availability_validation :
    MediaChunkAlgebra.CurrentModel.validateDescriptor sto03DuplicateChunkDescriptor = true ∧
    let avail := MediaChunkAlgebra.CurrentModel.availabilityFromDiskChunks
      sto03DuplicateChunkDescriptor sto03DiskChunkLen
    avail.availableChunkHashes = [zeroHash64] ∧
    avail.missingChunkHashes = [zeroHash64] ∧
    MediaChunkAlgebra.CurrentModel.validateBlobAvailability avail = false := by
  decide

/-! ## SEC-04: MLS Retention & 12.5% Eviction Cliff Counterexamples -/

/-- Witness modeling a workspace group at 950 epochs with `MAX_RETAINED_MLS_CONTENT_KEYS = 8192`
    retained keys (~400 bytes/entry JSON) and ~1,000,000 bytes of OpenMLS `storage_entries`. -/
def sec04GroupMetricsWitness : PersistedGroupMetrics :=
  { retainedKeys := MAX_RETAINED_MLS_CONTENT_KEYS
    keyEntryBytes := TYPICAL_V1_KEY_JSON_BYTES
    storageEntriesBytes := 1000000 }

/-- `8192 * 400 + 1,000,000 + 512 = 4,277,312 > 4,194,304 = OPENMLS_PRIVATE_GROUP_STATE_MAX_BYTES`. -/
theorem sec04_v1_json_8192_keys_exceeds_4MiB :
    MlsRetentionAlgebra.CurrentModel.serializedJsonBytes sec04GroupMetricsWitness >
      OPENMLS_PRIVATE_GROUP_STATE_MAX_BYTES := by
  decide

/-- The overflow forces `persistWorkspaceGroupState` across the 12.5% eviction cliff,
    evicting `8192 / 8 = 1024` retained content keys (dropping from 8,192 down to 7,168). -/
theorem sec04_eviction_cliff_drops_1024_keys :
    MlsRetentionAlgebra.CurrentModel.persistWorkspaceGroupState sec04GroupMetricsWitness =
      .ok ({ sec04GroupMetricsWitness with retainedKeys := 7168 }, 1024) := by
  rfl

/-- Even at ~700-950 epochs of OpenMLS storage entries (`storageEntriesBytes = 920,000`),
    8,192 JSON keys still exceed 4 MiB and trigger the 12.5% eviction cliff. -/
theorem sec04_700_to_950_epochs_storage_triggers_eviction :
    let m : PersistedGroupMetrics :=
      { retainedKeys := MAX_RETAINED_MLS_CONTENT_KEYS
        keyEntryBytes := TYPICAL_V1_KEY_JSON_BYTES
        storageEntriesBytes := 920000 }
    MlsRetentionAlgebra.CurrentModel.serializedJsonBytes m > OPENMLS_PRIVATE_GROUP_STATE_MAX_BYTES ∧
    MlsRetentionAlgebra.CurrentModel.persistWorkspaceGroupState m =
      .ok ({ m with retainedKeys := 7168 }, 1024) := by
  exact ⟨by decide, rfl⟩

/-! ## SEC-05: Crypto Domain Separation & Self-AAD Bypass Counterexamples -/

/-- Counterexample 5a (`message_markdown_aad` collision):
    Distinct `(workspaceId, channelId, messageId)` tuples `("a:b", "c", "d")` and `("a", "b:c", "d")`
    produce byte-for-byte identical AAD strings. -/
theorem sec05_message_markdown_aad_collision :
    ("a:b", "c", "d") ≠ ("a", "b:c", "d") ∧
    CryptoDomainSeparation.CurrentModel.messageMarkdownAad "a:b" "c" "d" =
      CryptoDomainSeparation.CurrentModel.messageMarkdownAad "a" "b:c" "d" := by
  constructor
  · decide
  · rfl

/-- Counterexample 5b (`attachment_blob_aad` collision):
    Distinct tuples `("a:b", "c", "d", 0)` and `("a", "b:c", "d", 0)`
    produce byte-for-byte identical AAD strings. -/
theorem sec05_attachment_blob_aad_collision :
    ("a:b", "c", "d", (0 : Nat)) ≠ ("a", "b:c", "d", (0 : Nat)) ∧
    CryptoDomainSeparation.CurrentModel.attachmentBlobAad "a:b" "c" "d" 0 =
      CryptoDomainSeparation.CurrentModel.attachmentBlobAad "a" "b:c" "d" 0 := by
  constructor
  · decide
  · rfl

/-- Counterexample 5c (`open_aes_256_gcm_siv` self-AAD bypass):
    A payload sealed under `aadForChannelA` is accepted by `CurrentModel.openAes256GcmSiv`
    without checking any caller-expected `expectedAadForChannelB`, even when
    `aadForChannelA ≠ expectedAadForChannelB` (and `openAes256GcmSivWithAad` rejects it). -/
theorem sec05_open_aes_256_gcm_siv_self_aad_bypass
    (key : Bytes32)
    (nonce : Bytes)
    (hNonceLen : nonce.length = AES_256_GCM_SIV_NONCE_LEN)
    (aadChannelA expectedAadChannelB pt : Bytes)
    (hDistinctAad : aadChannelA ≠ expectedAadChannelB) :
    let payload := CryptoDomainSeparation.CurrentModel.sealAes256GcmSiv
      "key_1" key nonce pt aadChannelA
    CryptoDomainSeparation.CurrentModel.openAes256GcmSiv key payload = .ok pt ∧
    CryptoDomainSeparation.CurrentModel.openAes256GcmSivWithAad key payload expectedAadChannelB =
      .error .AssociatedDataMismatch := by
  intro payload
  have hAadNe : (payload.aad != expectedAadChannelB) = true := by
    simp [payload, CryptoDomainSeparation.CurrentModel.sealAes256GcmSiv, hDistinctAad]
  have hNonceOk : (payload.nonce.length != AES_256_GCM_SIV_NONCE_LEN) = false := by
    simp [payload, CryptoDomainSeparation.CurrentModel.sealAes256GcmSiv, hNonceLen]
  have hModeOk : (payload.mode != PayloadEncryption.Aes256GcmSiv) = false := by
    simp [payload, CryptoDomainSeparation.CurrentModel.sealAes256GcmSiv]
  constructor
  · unfold CryptoDomainSeparation.CurrentModel.openAes256GcmSiv
    unfold CryptoDomainSeparation.CurrentModel.openAes256GcmSivWithAad
    simp [hModeOk, hNonceOk, hNonceLen, payload, CryptoDomainSeparation.CurrentModel.sealAes256GcmSiv,
      aead_roundtrip]
  · unfold CryptoDomainSeparation.CurrentModel.openAes256GcmSivWithAad
    simp [hModeOk, hNonceOk, hAadNe]

end ChaftFormal.RedCounterexamplesWireMediaCrypto
