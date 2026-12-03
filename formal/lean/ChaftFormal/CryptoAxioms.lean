/-
  CryptoAxioms.lean
  -----------------
  Explicitly documented symbolic cryptographic primitive axioms for Chaft's formal
  verification suite. Low-level audited primitives (BLAKE3, Ed25519, AES-256-GCM-SIV,
  Argon2id, X25519, and OpenMLS RFC 9420 internals) are axiomatized here so higher-level
  protocol, authorization, codec, domain-separation, and non-interference proofs stay
  clean and mechanically checked without `sorry` anywhere in the codebase.

  Every `axiom` in `formal/lean/` MUST reside exclusively in this file.
-/

namespace ChaftFormal.CryptoAxioms

/-- Abstract byte array model for symbolic cryptographic reasoning. -/
abbrev Bytes := List UInt8

/-- Abstract 32-byte digest / public key / symmetric key. -/
structure Bytes32 where
  raw : Bytes
  deriving Inhabited, DecidableEq, Repr

/-- Abstract 64-byte Ed25519 signature. -/
structure Signature64 where
  raw : Bytes
  deriving Inhabited, DecidableEq, Repr

/-- Abstract symbolic BLAKE3 hash function. -/
opaque blake3Hash : Bytes → Bytes32

/-- Axiom 1 (BLAKE3 Collision Resistance): Distinct preimages do not collide. -/
axiom blake3_collision_resistant :
  ∀ a b : Bytes, blake3Hash a = blake3Hash b → a = b

/-- Symbolic Ed25519 verification predicate over `(publicKey, message, signature)`. -/
opaque ed25519Verify : Bytes32 → Bytes → Signature64 → Prop

/-- Symbolic ownership predicate asserting a signing key belongs to an honest actor
    that only signs payloads authorized by its local protocol state. -/
opaque honestSigningKey : Bytes32 → Prop
opaque actorSigned : Bytes32 → Bytes → Prop

/-- Axiom 2 (Ed25519 EUF-CMA Unforgeability): An honest key's verified signature
    implies the honest actor actually signed that exact message. -/
axiom ed25519_unforgeable :
  ∀ (pk : Bytes32) (msg : Bytes) (sig : Signature64),
    honestSigningKey pk →
    ed25519Verify pk msg sig →
    actorSigned pk msg

/-- Symbolic AEAD seal/open model for AES-256-GCM-SIV `(key, nonce, aad, plaintext)`. -/
opaque aeadSeal : Bytes32 → Bytes → Bytes → Bytes → Bytes
opaque aeadOpen : Bytes32 → Bytes → Bytes → Bytes → Option Bytes

/-- Axiom 3 (AEAD Correctness & INT-CTXT Binding): Opening under matching `(key, nonce, aad)`
    recovers the exact plaintext, and mismatching `key` or `aad` fails authentication. -/
axiom aead_roundtrip :
  ∀ (k : Bytes32) (nonce aad pt : Bytes),
    aeadOpen k nonce aad (aeadSeal k nonce aad pt) = some pt

axiom aead_aad_and_key_binding :
  ∀ (k1 k2 : Bytes32) (n1 n2 aad1 aad2 pt1 pt2 ct : Bytes),
    ct = aeadSeal k1 n1 aad1 pt1 →
    aeadOpen k2 n2 aad2 ct = some pt2 →
    k1 = k2 ∧ n1 = n2 ∧ aad1 = aad2 ∧ pt1 = pt2

/-- Symbolic Argon2id key derivation `(passphrase, salt, memKiB, iters, lanes)`. -/
opaque argon2idDerive : Bytes → Bytes → Nat → Nat → Nat → Bytes32

/-- Axiom 4 (Argon2id Injectivity / Preimage Resistance across KDF parameter tuples). -/
axiom argon2id_domain_injective :
  ∀ (p1 p2 s1 s2 : Bytes) (m1 m2 t1 t2 l1 l2 : Nat),
    argon2idDerive p1 s1 m1 t1 l1 = argon2idDerive p2 s2 m2 t2 l2 →
    p1 = p2 ∧ s1 = s2 ∧ m1 = m2 ∧ t1 = t2 ∧ l1 = l2

/-- Symbolic X25519 contributory Diffie-Hellman check + shared secret. -/
opaque x25519IsContributory : Bytes32 → Prop
opaque x25519SharedSecret : Bytes32 → Bytes32 → Option Bytes32

/-- Axiom 5 (X25519 Contributory DH): Shared secret exists iff the peer public key
    is contributory (non-small-subgroup). -/
axiom x25519_contributory_iff_some :
  ∀ (sk pk : Bytes32),
    (∃ ss, x25519SharedSecret sk pk = some ss) ↔ x25519IsContributory pk

end ChaftFormal.CryptoAxioms
