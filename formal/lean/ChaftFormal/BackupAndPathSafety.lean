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

end ChaftFormal.BackupAndPathSafety
