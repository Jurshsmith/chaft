/-
  BackupAndPathSafety.lean
  ------------------------
  Clean foundational definitions for Wave 2/3 encrypted backup and path-traversal safety proofs:
    - Safe relative path normalization predicates (`isSafeSegment`, `isSafeRelativePath`)
    - Encrypted backup archive header & Argon2id/AEAD binding types integrated with `CryptoAxioms`
-/

import ChaftFormal.CryptoAxioms

namespace ChaftFormal.BackupAndPathSafety

open ChaftFormal.CryptoAxioms

/-- A single relative path segment is safe iff it is non-empty, not `"."`, not `".."`,
    contains no path separators (`'/'`, `'\\'`), and contains no NUL byte (`'\x00'`). -/
def isSafeSegment (seg : String) : Bool :=
  !seg.isEmpty &&
  seg != "." &&
  seg != ".." &&
  !seg.toList.any (fun c => c == '/' || c == '\\' || c == '\x00')

/-- A relative path represented as segments is safe iff it is non-empty and every segment is safe. -/
def isSafeRelativePath (segments : List String) : Bool :=
  !segments.isEmpty && segments.all isSafeSegment

/-- Encrypted backup entry metadata. -/
structure BackupEntry where
  relPath : List String
  contents : Bytes
  deriving DecidableEq, Repr

/-- Argon2id + AES-256-GCM-SIV backup envelope header. -/
structure EncryptedBackupEnvelope where
  formatVersion : Nat
  salt : Bytes
  memKiB : Nat
  iters : Nat
  lanes : Nat
  nonce : Bytes
  aad : Bytes
  ciphertext : Bytes
  deriving DecidableEq, Repr

/-- Derive backup wrapping key via `CryptoAxioms.argon2idDerive`. -/
def deriveBackupKey (passphrase : Bytes) (env : EncryptedBackupEnvelope) : Bytes32 :=
  argon2idDerive passphrase env.salt env.memKiB env.iters env.lanes

/-- Path safety sanity lemma: parent traversal `["..", "etc", "passwd"]` is rejected. -/
theorem rejects_parent_traversal :
    isSafeRelativePath ["..", "etc", "passwd"] = false := by
  decide

/-- Path safety sanity lemma: current-dir segment `[".", "db.sqlite"]` is rejected. -/
theorem rejects_dot_segment :
    isSafeRelativePath [".", "db.sqlite"] = false := by
  decide

/-- Path safety sanity lemma: empty path is rejected. -/
theorem rejects_empty_path :
    isSafeRelativePath [] = false := by
  decide

/-- Valid normal relative path is accepted. -/
theorem accepts_normal_backup_path :
    isSafeRelativePath ["events", "workspace.sqlite"] = true := by
  decide

namespace GreenModel

/-- Safe relative path resolution under `base`, mirroring `safe_restore_path` in
    `runtime/src/full_backup/restore_fs.rs`. -/
def resolveSafePath (base rel : List String) : Option (List String) :=
  if isSafeRelativePath rel then some (base ++ rel) else none

theorem isSafeSegment_implies_safe (seg : String) (h : isSafeSegment seg = true) :
    seg ≠ "" ∧ seg ≠ "." ∧ seg ≠ ".." := by
  simp only [isSafeSegment, Bool.and_eq_true, Bool.not_eq_true', bne_iff_ne] at h
  rcases h with ⟨⟨⟨hNotEmpty, hNotDot⟩, hNotDotDot⟩, _⟩
  refine ⟨?_, hNotDot, hNotDotDot⟩
  intro hEq
  rw [hEq] at hNotEmpty
  contradiction

theorem isSafeRelativePath_nonempty_and_no_traversal (rel : List String)
    (h : isSafeRelativePath rel = true) :
    rel ≠ [] ∧ "." ∉ rel ∧ ".." ∉ rel := by
  simp only [isSafeRelativePath, Bool.and_eq_true, Bool.not_eq_true', List.all_eq_true] at h
  rcases h with ⟨hNotEmpty, hAll⟩
  have hNeNil : rel ≠ [] := by
    intro hNil
    rw [hNil] at hNotEmpty
    contradiction
  refine ⟨hNeNil, ?_, ?_⟩
  · intro hMem
    exact (isSafeSegment_implies_safe "." (hAll "." hMem)).2.1 rfl
  · intro hMem
    exact (isSafeSegment_implies_safe ".." (hAll ".." hMem)).2.2 rfl

/-- Any resolved restore path is strictly inside `base` (never equal to `base` and never
    escaping above `base`). -/
theorem resolveSafePath_strict_descendant (base rel full : List String)
    (h : resolveSafePath base rel = some full) :
    full = base ++ rel ∧ isSafeRelativePath rel = true ∧ full.length > base.length := by
  unfold resolveSafePath at h
  split at h
  case isTrue hSafe =>
    cases h
    have hNonEmpty := (isSafeRelativePath_nonempty_and_no_traversal rel hSafe).1
    refine ⟨rfl, hSafe, ?_⟩
    cases rel with
    | nil => exact absurd rfl hNonEmpty
    | cons _ _ => simp [List.length_append]
  case isFalse =>
    contradiction

theorem resolveSafePath_rejects_traversal (base rel : List String)
    (hBad : rel = [] ∨ "." ∈ rel ∨ ".." ∈ rel) :
    resolveSafePath base rel = none := by
  unfold resolveSafePath
  split
  case isTrue hSafe =>
    exfalso
    have ⟨hNe, hNoDot, hNoDotDot⟩ := isSafeRelativePath_nonempty_and_no_traversal rel hSafe
    rcases hBad with hNil | hDot | hDotDot
    · exact hNe hNil
    · exact hNoDot hDot
    · exact hNoDotDot hDotDot
  case isFalse =>
    rfl

/-- Seal plaintext archive using Argon2id-derived key and AES-256-GCM-SIV with header AAD. -/
def sealBackupCiphertext (passphrase : Bytes) (env : EncryptedBackupEnvelope) (plaintext : Bytes) :
    Bytes :=
  aeadSeal (deriveBackupKey passphrase env) env.nonce env.aad plaintext

/-- Open an encrypted backup envelope using Argon2id + AEAD AAD authentication. -/
def openBackupEnvelope (passphrase : Bytes) (env : EncryptedBackupEnvelope) : Option Bytes :=
  aeadOpen (deriveBackupKey passphrase env) env.nonce env.aad env.ciphertext

theorem backup_envelope_roundtrip (passphrase : Bytes) (env : EncryptedBackupEnvelope)
    (plaintext : Bytes)
    (hCt : env.ciphertext = sealBackupCiphertext passphrase env plaintext) :
    openBackupEnvelope passphrase env = some plaintext := by
  unfold openBackupEnvelope
  rw [hCt]
  unfold sealBackupCiphertext
  exact aead_roundtrip (deriveBackupKey passphrase env) env.nonce env.aad plaintext

/-- Wrong passphrase or tampered KDF/nonce/AAD parameters can never decrypt a sealed backup. -/
theorem backup_envelope_passphrase_and_aad_binding
    (p1 p2 : Bytes) (env1 env2 : EncryptedBackupEnvelope) (plaintext1 plaintext2 : Bytes)
    (hSeal : env1.ciphertext = sealBackupCiphertext p1 env1 plaintext1)
    (hSameCt : env2.ciphertext = env1.ciphertext)
    (hOpen : openBackupEnvelope p2 env2 = some plaintext2) :
    plaintext1 = plaintext2 ∧
    p1 = p2 ∧
    env1.salt = env2.salt ∧
    env1.memKiB = env2.memKiB ∧
    env1.iters = env2.iters ∧
    env1.lanes = env2.lanes ∧
    env1.nonce = env2.nonce ∧
    env1.aad = env2.aad := by
  unfold openBackupEnvelope at hOpen
  rw [hSameCt, hSeal] at hOpen
  unfold sealBackupCiphertext at hOpen
  have hAead :=
    aead_aad_and_key_binding
      (deriveBackupKey p1 env1) (deriveBackupKey p2 env2)
      env1.nonce env2.nonce env1.aad env2.aad plaintext1 plaintext2
      (aeadSeal (deriveBackupKey p1 env1) env1.nonce env1.aad plaintext1)
      rfl hOpen
  rcases hAead with ⟨hKeyEq, hNonceEq, hAadEq, hPtEq⟩
  unfold deriveBackupKey at hKeyEq
  have hKdf :=
    argon2id_domain_injective
      p1 p2 env1.salt env2.salt env1.memKiB env2.memKiB env1.iters env2.iters env1.lanes env2.lanes
      hKeyEq
  rcases hKdf with ⟨hp, hs, hm, hi, hl⟩
  exact ⟨hPtEq, hp, hs, hm, hi, hl, hNonceEq, hAadEq⟩

/-- Atomic backup restore target state (RUN-05, matching `BackupRestoreAtomicity.tla`). -/
inductive TargetContent where
  | Empty
  | RestoredComplete
  deriving DecidableEq, Repr

structure AtomicRestoreState where
  targetExists : Bool
  targetContent : TargetContent
  stagingVerified : Bool
  deriving DecidableEq, Repr

def verifyStaging (s : AtomicRestoreState) : AtomicRestoreState :=
  { s with stagingVerified := true }

def atomicSwap (s : AtomicRestoreState) : AtomicRestoreState :=
  if s.targetExists && s.stagingVerified then
    { targetExists := true, targetContent := .RestoredComplete, stagingVerified := false }
  else
    s

theorem green_restore_preserves_target_existence (s : AtomicRestoreState)
    (hExists : s.targetExists = true) :
    (verifyStaging s).targetExists = true ∧ (atomicSwap (verifyStaging s)).targetExists = true := by
  simp [verifyStaging, atomicSwap, hExists]

theorem green_restore_atomic_outcome (s : AtomicRestoreState)
    (hExists : s.targetExists = true) :
    (atomicSwap (verifyStaging s)).targetContent = .RestoredComplete := by
  simp [verifyStaging, atomicSwap, hExists]

/-- Monotonic storage format envelope transition: never downgrades newer forward-compatible versions. -/
def commitEnvelopeVersion (prior target : Nat) : Nat :=
  max prior target

theorem commitEnvelopeVersion_never_downgrades (prior target : Nat) :
    prior ≤ commitEnvelopeVersion prior target ∧ target ≤ commitEnvelopeVersion prior target := by
  unfold commitEnvelopeVersion
  exact ⟨Nat.le_max_left prior target, Nat.le_max_right prior target⟩

end GreenModel

end ChaftFormal.BackupAndPathSafety
