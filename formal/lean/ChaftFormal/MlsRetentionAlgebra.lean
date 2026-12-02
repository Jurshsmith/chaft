/-
  MlsRetentionAlgebra.lean
  ------------------------
  Formal algebraic model of `security/mls/src/lib.rs` (SEC-04) & Contract B1:
    - `MAX_RETAINED_MLS_CONTENT_KEYS = 8192`
    - `OPENMLS_PRIVATE_GROUP_STATE_MAX_BYTES = 4 * 1024 * 1024 = 4,194,304`
    - `CurrentModel.persistWorkspaceGroupState`: JSON serialization of `PersistedMlsWorkspaceGroupState`
      followed by the 12.5% (`len / 8`) eviction loop (`security/mls/src/lib.rs:1113-1127`)
    - `TargetModel` compact v2 binary/base64 record budget showing all 8,192 keys fit with >3 MiB headroom.
-/

namespace ChaftFormal.MlsRetentionAlgebra

/-- Maximum retained MLS content keys (`security/mls/src/lib.rs:125`). -/
def MAX_RETAINED_MLS_CONTENT_KEYS : Nat := 8192

/-- Maximum persisted private group state bytes (`domain/types/src/lib.rs:67`). -/
def OPENMLS_PRIVATE_GROUP_STATE_MAX_BYTES : Nat := 4 * 1024 * 1024

/-- Minimum JSON size of a single `PersistedMlsContentKey` entry in v1 serde_json format:
    `{"protocol":"openmls/workspace-content-key/rfc9420","ciphersuite":"MLS_128_DHKEMX25519_AES128GCM_SHA256_Ed25519","groupId":"<64 hex>","epoch":0,"keyId":"openmls:workspace:<64 hex>:content:v0","contentKey":[<32 bytes>]}`.
    Even with single-digit byte values (`0,` = 2 bytes * 32) the JSON entry exceeds 340 bytes;
    with typical random 32-byte keys (2-3 decimal digits per byte + commas) it is ~400 bytes/entry. -/
def TYPICAL_V1_KEY_JSON_BYTES : Nat := 400

/-- Fixed JSON header overhead (`schemaVersion`, `protocol`, `ciphersuite`, `groupId`,
    `epoch`, `identity`, `signatureKeyPair`) in `PersistedMlsWorkspaceGroupState`. -/
def V1_GROUP_HEADER_JSON_BYTES : Nat := 512

/-- Model of persisted MLS workspace group state sizing & eviction. -/
structure PersistedGroupMetrics where
  retainedKeys : Nat
  keyEntryBytes : Nat
  storageEntriesBytes : Nat
  deriving DecidableEq, Repr

namespace CurrentModel

/-- Total serialized byte length of `PersistedMlsWorkspaceGroupState` in v1 JSON format. -/
def serializedJsonBytes (m : PersistedGroupMetrics) : Nat :=
  V1_GROUP_HEADER_JSON_BYTES + m.retainedKeys * m.keyEntryBytes + m.storageEntriesBytes

/-- Exact drop count in `persist_workspace_group_state` (`security/mls/src/lib.rs:1118`):
    `(persisted.previous_content_keys.len() / 8).max(1)`. -/
def evictionDropCount (len : Nat) : Nat :=
  if len == 0 then 0 else max (len / 8) 1

/-- One iteration of the `while private_group_state.len() > OPENMLS_PRIVATE_GROUP_STATE_MAX_BYTES` loop
    (`security/mls/src/lib.rs:1115-1122`). -/
def pruneOnce (m : PersistedGroupMetrics) : PersistedGroupMetrics :=
  if serializedJsonBytes m > OPENMLS_PRIVATE_GROUP_STATE_MAX_BYTES && m.retainedKeys > 0 then
    let drop := evictionDropCount m.retainedKeys
    { m with retainedKeys := m.retainedKeys - drop }
  else
    m

/-- Bounded loop executing up to `fuel` eviction steps (`persist_workspace_group_state`). -/
def pruneLoop : Nat → PersistedGroupMetrics → PersistedGroupMetrics
  | 0, m => m
  | fuel + 1, m =>
      if serializedJsonBytes m > OPENMLS_PRIVATE_GROUP_STATE_MAX_BYTES && m.retainedKeys > 0 then
        pruneLoop fuel (pruneOnce m)
      else
        m

/-- Outcome of `persist_workspace_group_state`: either `ok (finalMetrics, totalPruned)` or `error`
    (payload still exceeds `OPENMLS_PRIVATE_GROUP_STATE_MAX_BYTES` after pruning). -/
def persistWorkspaceGroupState (m : PersistedGroupMetrics) : Except Nat (PersistedGroupMetrics × Nat) :=
  let finalM := pruneLoop 64 m
  let pruned := m.retainedKeys - finalM.retainedKeys
  if serializedJsonBytes finalM > OPENMLS_PRIVATE_GROUP_STATE_MAX_BYTES then
    .error (serializedJsonBytes finalM)
  else
    .ok (finalM, pruned)

end CurrentModel

namespace TargetModel

/-- Compact v2 record size per retained content key (base64 key + compact commitEventId + epoch). -/
def COMPACT_V2_KEY_RECORD_BYTES : Nat := 112

/-- Maximum total bytes for all 8,192 keys in compact v2 encoding. -/
def maxV2KeysBytes : Nat :=
  MAX_RETAINED_MLS_CONTENT_KEYS * COMPACT_V2_KEY_RECORD_BYTES

theorem v2_8192_keys_under_1MiB : maxV2KeysBytes < 1024 * 1024 := by
  decide

end TargetModel

end ChaftFormal.MlsRetentionAlgebra
