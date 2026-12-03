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

namespace GreenModel

/-- Compact v2 serialized group header + metadata budget (schemaVersion, protocol, ciphersuite,
    groupId, epoch, identity, signatureKeyPair, groupContextHash, bounded commit-ID rings). -/
def V2_GROUP_HEADER_JSON_BYTES : Nat := 1024

/-- Tight JSON byte size of one canonical v2 retained content key entry:
    `{"e":8191,"k":"<44-char base64>"},` = 61 bytes ≤ 64 bytes. -/
def COMPACT_V2_CANONICAL_KEY_BYTES : Nat := 64

/-- Tight JSON byte size of one forked/branch v2 retained content key entry with `commitEventId`:
    `{"e":8191,"k":"<44-char base64>","c":"<36-char eventId>"},` = 105 bytes ≤ 112 bytes. -/
def COMPACT_V2_FORK_KEY_BYTES : Nat := 112

/-- Generous upper bound for base64-encoded OpenMLS storage entries + bounded pre-commit snapshots. -/
def MAX_STORAGE_AND_SNAPSHOTS_BYTES : Nat := 2500000

/-- Total serialized byte length of `PersistedMlsWorkspaceGroupState` in compact v2 JSON format. -/
def serializedV2Bytes (m : PersistedGroupMetrics) : Nat :=
  V2_GROUP_HEADER_JSON_BYTES + m.retainedKeys * m.keyEntryBytes + m.storageEntriesBytes

theorem green_8192_canonical_keys_under_513KiB :
    MAX_RETAINED_MLS_CONTENT_KEYS * COMPACT_V2_CANONICAL_KEY_BYTES < 513 * 1024 := by
  decide

theorem green_8192_fork_keys_under_1MiB :
    MAX_RETAINED_MLS_CONTENT_KEYS * COMPACT_V2_FORK_KEY_BYTES < 1024 * 1024 := by
  decide

theorem green_8192_keys_plus_storage_under_4MiB
    (m : PersistedGroupMetrics)
    (hKeys : m.retainedKeys ≤ MAX_RETAINED_MLS_CONTENT_KEYS)
    (hEntry : m.keyEntryBytes ≤ COMPACT_V2_FORK_KEY_BYTES)
    (hStorage : m.storageEntriesBytes ≤ MAX_STORAGE_AND_SNAPSHOTS_BYTES) :
    serializedV2Bytes m ≤ OPENMLS_PRIVATE_GROUP_STATE_MAX_BYTES := by
  have hMul : m.retainedKeys * m.keyEntryBytes ≤ MAX_RETAINED_MLS_CONTENT_KEYS * COMPACT_V2_FORK_KEY_BYTES :=
    Nat.mul_le_mul hKeys hEntry
  unfold serializedV2Bytes V2_GROUP_HEADER_JSON_BYTES MAX_RETAINED_MLS_CONTENT_KEYS
    COMPACT_V2_FORK_KEY_BYTES MAX_STORAGE_AND_SNAPSHOTS_BYTES OPENMLS_PRIVATE_GROUP_STATE_MAX_BYTES at *
  omega

/-- Single eviction check for compact v2 persistence (after snapshot pruning). -/
def persistV2WorkspaceGroupState (m : PersistedGroupMetrics) : Except Nat (PersistedGroupMetrics × Nat) :=
  if serializedV2Bytes m > OPENMLS_PRIVATE_GROUP_STATE_MAX_BYTES then
    .error (serializedV2Bytes m)
  else
    .ok (m, 0)

theorem green_persist_no_eviction_at_8192
    (m : PersistedGroupMetrics)
    (hKeys : m.retainedKeys ≤ MAX_RETAINED_MLS_CONTENT_KEYS)
    (hEntry : m.keyEntryBytes ≤ COMPACT_V2_FORK_KEY_BYTES)
    (hStorage : m.storageEntriesBytes ≤ MAX_STORAGE_AND_SNAPSHOTS_BYTES) :
    persistV2WorkspaceGroupState m = .ok (m, 0) := by
  have hBound := green_8192_keys_plus_storage_under_4MiB m hKeys hEntry hStorage
  unfold persistV2WorkspaceGroupState
  have hNotGt : ¬ (serializedV2Bytes m > OPENMLS_PRIVATE_GROUP_STATE_MAX_BYTES) := Nat.not_lt.mpr hBound
  simp [hNotGt]

/-- Canonical precedence key for deterministic DMLS fork resolution (`CommitKey`). -/
structure CommitKey where
  epoch : Nat
  becRank : Nat
  physicalMs : Nat
  logical : Nat
  eventId : Nat
  deriving DecidableEq, Repr

def CommitKey.toList (k : CommitKey) : List Nat :=
  [k.epoch, k.becRank, k.physicalMs, k.logical, k.eventId]

theorem CommitKey.toList_inj {a b : CommitKey} (h : a.toList = b.toList) : a = b := by
  cases a; cases b
  simp [CommitKey.toList] at h
  rcases h with ⟨rfl, rfl, rfl, rfl, rfl⟩
  rfl

def listLt : List Nat → List Nat → Bool
  | [], [] => false
  | [], _ :: _ => true
  | _ :: _, [] => false
  | a :: as, b :: bs => if a < b then true else if b < a then false else listLt as bs

theorem listLt_asym {xs ys : List Nat} (h : listLt xs ys = true) : listLt ys xs = false := by
  induction xs generalizing ys with
  | nil =>
      cases ys with
      | nil => simp [listLt] at h
      | cons y ys => simp [listLt]
  | cons x xs ih =>
      cases ys with
      | nil => simp [listLt] at h
      | cons y ys =>
          simp only [listLt] at h ⊢
          split at h
          · have h1 : ¬ (y < x) := by omega
            have h2 : x < y := ‹x < y›
            simp [h1, h2]
          · split at h
            · simp at h
            · have hEq : x = y := by omega
              subst hEq
              simp [ih h]

theorem listLt_trans {xs ys zs : List Nat}
    (hxy : listLt xs ys = true) (hyz : listLt ys zs = true) : listLt xs zs = true := by
  induction xs generalizing ys zs with
  | nil =>
      cases ys with
      | nil => simp [listLt] at hxy
      | cons y ys =>
          cases zs with
          | nil => simp [listLt] at hyz
          | cons z zs => simp [listLt]
  | cons x xs ih =>
      cases ys with
      | nil => simp [listLt] at hxy
      | cons y ys =>
          cases zs with
          | nil => simp [listLt] at hyz
          | cons z zs =>
              simp only [listLt] at hxy hyz ⊢
              split at hxy
              · split at hyz
                · have hxz : x < z := by omega
                  simp [hxz]
                · split at hyz
                  · simp at hyz
                  · have hyEqz : y = z := by omega
                    subst hyEqz
                    simp [*]
              · split at hxy
                · simp at hxy
                · have hxEqy : x = y := by omega
                  subst hxEqy
                  split at hyz
                  · simp [*]
                  · split at hyz
                    · simp at hyz
                    · have hxEqz : x = z := by omega
                      subst hxEqz
                      simp [ih hxy hyz]

theorem listLt_trichotomy (xs ys : List Nat) :
    listLt xs ys = true ∨ xs = ys ∨ listLt ys xs = true := by
  induction xs generalizing ys with
  | nil =>
      cases ys with
      | nil => exact Or.inr (Or.inl rfl)
      | cons y ys => exact Or.inl (by simp [listLt])
  | cons x xs ih =>
      cases ys with
      | nil => exact Or.inr (Or.inr (by simp [listLt]))
      | cons y ys =>
          by_cases h1 : x < y
          · exact Or.inl (by simp [listLt, h1])
          · by_cases h2 : y < x
            · exact Or.inr (Or.inr (by simp [listLt, h2]))
            · have hEq : x = y := by omega
              subst hEq
              rcases ih ys with h | h | h
              · exact Or.inl (by simp [listLt, h])
              · exact Or.inr (Or.inl (by simp [h]))
              · exact Or.inr (Or.inr (by simp [listLt, h]))

def commitLt (a b : CommitKey) : Bool :=
  listLt a.toList b.toList

def commitLe (a b : CommitKey) : Bool :=
  commitLt a b || decide (a = b)

def minCommit (a b : CommitKey) : CommitKey :=
  if commitLe a b then a else b

theorem commitLt_asym {a b : CommitKey} (h : commitLt a b = true) : commitLt b a = false :=
  listLt_asym h

theorem commitLt_trans {a b c : CommitKey}
    (hab : commitLt a b = true) (hbc : commitLt b c = true) : commitLt a c = true :=
  listLt_trans hab hbc

theorem commitLt_trichotomy (a b : CommitKey) :
    commitLt a b = true ∨ a = b ∨ commitLt b a = true := by
  rcases listLt_trichotomy a.toList b.toList with h | h | h
  · exact Or.inl h
  · exact Or.inr (Or.inl (CommitKey.toList_inj h))
  · exact Or.inr (Or.inr h)

theorem commitLe_refl (a : CommitKey) : commitLe a a = true := by
  simp [commitLe]

theorem commitLe_antisym {a b : CommitKey}
    (hab : commitLe a b = true) (hba : commitLe b a = true) : a = b := by
  unfold commitLe at *
  rcases Bool.or_eq_true_iff.mp hab with h1 | h1
  · rcases Bool.or_eq_true_iff.mp hba with h2 | h2
    · exact absurd h2 (by simp [commitLt_asym h1])
    · exact (decide_eq_true_eq.mp h2).symm
  · exact decide_eq_true_eq.mp h1

theorem commitLe_total (a b : CommitKey) : commitLe a b = true ∨ commitLe b a = true := by
  rcases commitLt_trichotomy a b with h | rfl | h
  · exact Or.inl (Bool.or_eq_true_iff.mpr (Or.inl h))
  · exact Or.inl (commitLe_refl a)
  · exact Or.inr (Bool.or_eq_true_iff.mpr (Or.inl h))

theorem commitLe_trans {a b c : CommitKey}
    (hab : commitLe a b = true) (hbc : commitLe b c = true) : commitLe a c = true := by
  unfold commitLe at *
  rcases Bool.or_eq_true_iff.mp hab with h1 | h1
  · rcases Bool.or_eq_true_iff.mp hbc with h2 | h2
    · exact Bool.or_eq_true_iff.mpr (Or.inl (commitLt_trans h1 h2))
    · have hEq := decide_eq_true_eq.mp h2
      subst hEq
      exact Bool.or_eq_true_iff.mpr (Or.inl h1)
  · have hEq := decide_eq_true_eq.mp h1
    subst hEq
    exact hbc

/-- Deterministic canonical winner selector over a list of concurrent commit candidates. -/
def selectCanonicalWinner : List CommitKey → Option CommitKey
  | [] => none
  | x :: xs =>
      some <| match selectCanonicalWinner xs with
        | none => x
        | some y => minCommit x y

theorem selectCanonicalWinner_mem {xs : List CommitKey} {w : CommitKey}
    (h : selectCanonicalWinner xs = some w) : w ∈ xs := by
  induction xs generalizing w with
  | nil => simp [selectCanonicalWinner] at h
  | cons x xs ih =>
      cases hTail : selectCanonicalWinner xs with
      | none =>
          simp [selectCanonicalWinner, hTail] at h
          subst h
          simp
      | some y =>
          simp [selectCanonicalWinner, hTail, minCommit] at h
          by_cases hLe : commitLe x y = true
          · simp [hLe] at h
            subst h
            simp
          · simp [hLe] at h
            subst h
            exact List.mem_cons_of_mem _ (ih hTail)

theorem selectCanonicalWinner_is_min {xs : List CommitKey} {w x : CommitKey}
    (hw : selectCanonicalWinner xs = some w) (hx : x ∈ xs) : commitLe w x = true := by
  induction xs generalizing w x with
  | nil => cases hx
  | cons y ys ih =>
      cases hTail : selectCanonicalWinner ys with
      | none =>
          simp [selectCanonicalWinner, hTail] at hw
          subst hw
          rcases List.mem_cons.mp hx with rfl | hMem
          · exact commitLe_refl x
          · cases ys with
            | nil => cases hMem
            | cons z zs => simp [selectCanonicalWinner] at hTail
      | some z =>
          simp [selectCanonicalWinner, hTail, minCommit] at hw
          by_cases hLe : commitLe y z = true
          · simp [hLe] at hw
            subst hw
            rcases List.mem_cons.mp hx with rfl | hMem
            · exact commitLe_refl x
            · exact commitLe_trans hLe (ih hTail hMem)
          · simp [hLe] at hw
            subst hw
            rcases List.mem_cons.mp hx with rfl | hMem
            · rcases commitLe_total z x with hzx | hxz
              · exact hzx
              · exact absurd hxz hLe
            · exact ih hTail hMem

/-- Arrival-order invariance: any two lists containing the same concurrent commit candidates
    always yield the identical canonical winner. -/
theorem selectCanonicalWinner_order_invariant {xs ys : List CommitKey} {w1 w2 : CommitKey}
    (hSame : ∀ k, k ∈ xs ↔ k ∈ ys)
    (h1 : selectCanonicalWinner xs = some w1)
    (h2 : selectCanonicalWinner ys = some w2) : w1 = w2 := by
  have hw1_in_ys : w1 ∈ ys := (hSame w1).mp (selectCanonicalWinner_mem h1)
  have hw2_in_xs : w2 ∈ xs := (hSame w2).mpr (selectCanonicalWinner_mem h2)
  have hLe12 : commitLe w1 w2 = true := selectCanonicalWinner_is_min h1 hw2_in_xs
  have hLe21 : commitLe w2 w1 = true := selectCanonicalWinner_is_min h2 hw1_in_ys
  exact commitLe_antisym hLe12 hLe21

/-- Epoch after rolling back to `parentEpoch`, applying the canonical winner (`+1`),
    and re-applying `reappliedCount` valid losing proposals. -/
def rollbackAndReapplyEpoch (parentEpoch reappliedCount : Nat) : Nat :=
  parentEpoch + 1 + reappliedCount

theorem rollbackAndReapply_epoch_strictly_monotonic (parentEpoch reappliedCount : Nat) :
    rollbackAndReapplyEpoch parentEpoch reappliedCount > parentEpoch := by
  unfold rollbackAndReapplyEpoch
  omega

end GreenModel

end ChaftFormal.MlsRetentionAlgebra
