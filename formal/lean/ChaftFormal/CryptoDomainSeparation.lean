/-
  CryptoDomainSeparation.lean
  ---------------------------
  Formal model of `security/crypto/src/lib.rs` (SEC-05):
    - `CurrentModel.messageMarkdownAad` (colon-delimited `chaft:v1:message_markdown:{w}:{c}:{m}`)
    - `CurrentModel.attachmentBlobAad` (colon-delimited `chaft:v1:attachment_blob:{w}:{c}:{m}:{idx}`)
    - `CurrentModel.openAes256GcmSiv` (self-AAD check `payload.aad != payload.aad`)
    - `CurrentModel.openAes256GcmSivWithAad`
    - `TargetModel` length-prefixed canonical AAD encoding for Wave 2/3 domain-separation proofs.
-/

import ChaftFormal.CryptoAxioms

namespace ChaftFormal.CryptoDomainSeparation

open ChaftFormal.CryptoAxioms

/-- Payload encryption mode matching `chaft_types::PayloadEncryption`. -/
inductive PayloadEncryption where
  | DevelopmentPlaintext
  | Aes256GcmSiv
  | OpenMlsPending
  deriving DecidableEq, Repr

/-- `SealedPayload` matching `security/crypto/src/lib.rs`. -/
structure SealedPayload where
  mode : PayloadEncryption
  keyId : String
  nonce : Bytes
  aad : Bytes
  bytes : Bytes
  deriving DecidableEq, Repr

/-- Crypto error variants matching `security/crypto/src/lib.rs:16-32`. -/
inductive CryptoError where
  | NotDevelopmentPlaintext
  | NotAes256GcmSiv
  | InvalidNonceLength
  | AssociatedDataMismatch
  | SealFailed
  | OpenFailed
  deriving DecidableEq, Repr

def AES_256_GCM_SIV_NONCE_LEN : Nat := 12

/-- Convert an ASCII string to `Bytes` (`List UInt8`). -/
def strToBytes (s : String) : Bytes :=
  s.toUTF8.toList

/-- Encode `Nat` as 4-byte little-endian (`u32_le`). -/
def u32Le (n : Nat) : Bytes :=
  [ UInt8.ofNat (n % 256),
    UInt8.ofNat ((n / 256) % 256),
    UInt8.ofNat ((n / 65536) % 256),
    UInt8.ofNat ((n / 16777216) % 256) ]

namespace CurrentModel

/-- Exact Lean model of `message_markdown_aad` (`security/crypto/src/lib.rs:136-146`). -/
def messageMarkdownAad (workspaceId channelId messageId : String) : String :=
  "chaft:v1:message_markdown:" ++ workspaceId ++ ":" ++ channelId ++ ":" ++ messageId

/-- Exact Lean model of `attachment_blob_aad` (`security/crypto/src/lib.rs:179-190`). -/
def attachmentBlobAad (workspaceId channelId messageId : String) (attachmentIndex : Nat) : String :=
  "chaft:v1:attachment_blob:" ++ workspaceId ++ ":" ++ channelId ++ ":" ++ messageId ++ ":" ++ toString attachmentIndex

/-- Exact Lean model of `seal_aes_256_gcm_siv` (`security/crypto/src/lib.rs:72-99`),
    deterministic given `nonce`. -/
def sealAes256GcmSiv
    (keyId : String)
    (key : Bytes32)
    (nonce : Bytes)
    (plaintext aad : Bytes) : SealedPayload :=
  { mode := .Aes256GcmSiv
    keyId := keyId
    nonce := nonce
    aad := aad
    bytes := aeadSeal key nonce aad plaintext }

/-- Exact Lean model of `open_aes_256_gcm_siv_with_aad` (`security/crypto/src/lib.rs:108-134`). -/
def openAes256GcmSivWithAad
    (key : Bytes32)
    (payload : SealedPayload)
    (aad : Bytes) : Except CryptoError Bytes :=
  if payload.mode != .Aes256GcmSiv then
    .error .NotAes256GcmSiv
  else if payload.nonce.length != AES_256_GCM_SIV_NONCE_LEN then
    .error .InvalidNonceLength
  else if payload.aad != aad then
    .error .AssociatedDataMismatch
  else
    match aeadOpen key payload.nonce aad payload.bytes with
    | some pt => .ok pt
    | none => .error .OpenFailed

/-- Exact Lean model of `open_aes_256_gcm_siv` (`security/crypto/src/lib.rs:101-106`),
    which passes `payload.aad` as the expected `aad`, reducing `payload.aad != aad` to a no-op. -/
def openAes256GcmSiv
    (key : Bytes32)
    (payload : SealedPayload) : Except CryptoError Bytes :=
  openAes256GcmSivWithAad key payload payload.aad

end CurrentModel

namespace TargetModel

/-- Length-prefixed canonical encoding for message markdown AAD (v2), preventing delimiter ambiguity. -/
def encodeLenPrefixed (parts : List Bytes) : Bytes :=
  parts.foldl (fun acc p => acc ++ u32Le p.length ++ p) []

def messageMarkdownAadV2 (workspaceId channelId messageId : String) : Bytes :=
  strToBytes "chaft:v2:message_markdown" ++ [0x00] ++
    encodeLenPrefixed [strToBytes workspaceId, strToBytes channelId, strToBytes messageId]

def attachmentBlobAadV2 (workspaceId channelId messageId : String) (attachmentIndex : Nat) : Bytes :=
  strToBytes "chaft:v2:attachment_blob" ++ [0x00] ++
    encodeLenPrefixed [strToBytes workspaceId, strToBytes channelId, strToBytes messageId, u32Le attachmentIndex]

end TargetModel

namespace GreenModel

def U32_BOUND : Nat := 4294967296

/-- Canonical encoding of a list of length-prefixed AAD fields: `(u32_le(f.len) || f)*`. -/
def encodeFields : List Bytes → Bytes
  | [] => []
  | f :: fs => u32Le f.length ++ f ++ encodeFields fs

/-- Canonical length-prefixed AAD framing matching Rust `encode_length_prefixed_aad`:
    `domain || 0x00 || u32_le(fields.len) || (u32_le(f.len) || f)*`. -/
def encodeLengthPrefixedAad (domain : Bytes) (fields : List Bytes) : Bytes :=
  domain ++ [0x00] ++ u32Le fields.length ++ encodeFields fields

theorem u32Le_length (n : Nat) : (u32Le n).length = 4 := rfl

theorem u32Le_inj {a b : Nat} (ha : a < U32_BOUND) (hb : b < U32_BOUND)
    (h : u32Le a = u32Le b) : a = b := by
  unfold u32Le at h
  simp only [List.cons.injEq, and_true] at h
  rcases h with ⟨h0, h1, h2, h3⟩
  have c0 := congrArg UInt8.toNat h0
  have c1 := congrArg UInt8.toNat h1
  have c2 := congrArg UInt8.toNat h2
  have c3 := congrArg UInt8.toNat h3
  simp only [UInt8.toNat_ofNat, Nat.mod_mod] at c0 c1 c2 c3
  unfold U32_BOUND at ha hb
  omega

theorem prefix_no_nul_inj :
    ∀ (d1 d2 t1 t2 : Bytes),
      (0x00 : UInt8) ∉ d1 →
      (0x00 : UInt8) ∉ d2 →
      d1 ++ 0x00 :: t1 = d2 ++ 0x00 :: t2 →
      d1 = d2 ∧ t1 = t2
  | [], [], _, _, _, _, h => by
    simp only [List.nil_append, List.cons.injEq] at h
    exact ⟨rfl, h.2⟩
  | [], b :: bs, t1, t2, _, hd2, h => by
    simp only [List.nil_append, List.cons_append, List.cons.injEq] at h
    exact False.elim (hd2 (h.1 ▸ List.Mem.head bs))
  | a :: as, [], t1, t2, hd1, _, h => by
    simp only [List.cons_append, List.nil_append, List.cons.injEq] at h
    exact False.elim (hd1 (h.1.symm ▸ List.Mem.head as))
  | a :: as, b :: bs, t1, t2, hd1, hd2, h => by
    simp only [List.cons_append, List.cons.injEq] at h
    have has : (0x00 : UInt8) ∉ as := fun hm => hd1 (List.Mem.tail a hm)
    have hbs : (0x00 : UInt8) ∉ bs := fun hm => hd2 (List.Mem.tail b hm)
    have ih := prefix_no_nul_inj as bs t1 t2 has hbs h.2
    exact ⟨by rw [h.1, ih.1], ih.2⟩

theorem encodeFields_inj :
    ∀ (f1 f2 : List Bytes),
      f1.length = f2.length →
      (∀ p ∈ f1, p.length < U32_BOUND) →
      (∀ p ∈ f2, p.length < U32_BOUND) →
      encodeFields f1 = encodeFields f2 →
      f1 = f2
  | [], [], _, _, _, _ => rfl
  | [], _ :: _, hlen, _, _, _ => by cases hlen
  | _ :: _, [], hlen, _, _, _ => by cases hlen
  | p :: ps, q :: qs, hlen, hf1, hf2, h => by
    simp only [encodeFields, List.append_assoc] at h
    have hLenTag : (u32Le p.length).length = (u32Le q.length).length := by
      simp [u32Le_length]
    obtain ⟨hTag, hRest⟩ := List.append_inj h hLenTag
    have hpBound : p.length < U32_BOUND := hf1 p (List.Mem.head ps)
    have hqBound : q.length < U32_BOUND := hf2 q (List.Mem.head qs)
    have hpLen : p.length = q.length := u32Le_inj hpBound hqBound hTag
    obtain ⟨hpq, hTail⟩ := List.append_inj hRest hpLen
    have hps : ps = qs := encodeFields_inj ps qs (Nat.succ.inj hlen)
      (fun x hx => hf1 x (List.Mem.tail p hx))
      (fun x hx => hf2 x (List.Mem.tail q hx))
      hTail
    rw [hpq, hps]

/-- Injectivity of `encodeLengthPrefixedAad` when domains contain no `0x00` byte
    and field counts and field byte lengths fit in `u32`. -/
theorem green_encode_aad_injective
    (d1 d2 : Bytes)
    (f1 f2 : List Bytes)
    (hd1 : (0x00 : UInt8) ∉ d1)
    (hd2 : (0x00 : UInt8) ∉ d2)
    (hf1len : f1.length < U32_BOUND)
    (hf2len : f2.length < U32_BOUND)
    (hf1 : ∀ p ∈ f1, p.length < U32_BOUND)
    (hf2 : ∀ p ∈ f2, p.length < U32_BOUND)
    (hEq : encodeLengthPrefixedAad d1 f1 = encodeLengthPrefixedAad d2 f2) :
    d1 = d2 ∧ f1 = f2 := by
  unfold encodeLengthPrefixedAad at hEq
  simp only [List.append_assoc, List.singleton_append] at hEq
  obtain ⟨hd, hRest⟩ := prefix_no_nul_inj d1 d2 _ _ hd1 hd2 hEq
  have hCountLen : (u32Le f1.length).length = (u32Le f2.length).length := by
    simp [u32Le_length]
  obtain ⟨hCountTag, hFieldsEq⟩ := List.append_inj hRest hCountLen
  have hLenEq : f1.length = f2.length := u32Le_inj hf1len hf2len hCountTag
  exact ⟨hd, encodeFields_inj f1 f2 hLenEq hf1 hf2 hFieldsEq⟩

/-- Kernel-reducible ASCII string to byte list conversion (matches UTF-8 for ASCII domain tags). -/
def asciiBytes (s : String) : Bytes :=
  s.toList.map (fun c => UInt8.ofNat c.toNat)

def messageMarkdownDomain : Bytes := asciiBytes "chaft:v2:message_markdown"
def attachmentBlobDomain : Bytes := asciiBytes "chaft:v2:attachment_blob"
def deviceIdentityDomain : Bytes := asciiBytes "chaft:v2:device_identity"
def fullBackupDomain : Bytes := asciiBytes "chaft:v2:full_backup"
def recoveryBundleDomain : Bytes := asciiBytes "chaft:v2:recovery_bundle"

def allAadDomainsV2 : List Bytes :=
  [ messageMarkdownDomain,
    attachmentBlobDomain,
    deviceIdentityDomain,
    fullBackupDomain,
    recoveryBundleDomain ]

theorem allAadDomainsV2_no_nul :
    ∀ d ∈ allAadDomainsV2, (0x00 : UInt8) ∉ d := by
  decide

theorem allAadDomainsV2_pairwise_distinct :
    allAadDomainsV2.Pairwise (· ≠ ·) := by
  decide

/-- Cross-domain disjointness: any two distinct domains from `{message_markdown,
    attachment_blob, device_identity, full_backup, recovery_bundle}` produce
    strictly disjoint AAD byte sequences under `encodeLengthPrefixedAad`. -/
theorem green_domains_disjoint
    (d1 d2 : Bytes)
    (hd1Mem : d1 ∈ allAadDomainsV2)
    (hd2Mem : d2 ∈ allAadDomainsV2)
    (hdNe : d1 ≠ d2)
    (f1 f2 : List Bytes)
    (hf1len : f1.length < U32_BOUND)
    (hf2len : f2.length < U32_BOUND)
    (hf1 : ∀ p ∈ f1, p.length < U32_BOUND)
    (hf2 : ∀ p ∈ f2, p.length < U32_BOUND) :
    encodeLengthPrefixedAad d1 f1 ≠ encodeLengthPrefixedAad d2 f2 := by
  intro hEq
  have h1 := allAadDomainsV2_no_nul d1 hd1Mem
  have h2 := allAadDomainsV2_no_nul d2 hd2Mem
  obtain ⟨hdEq, _⟩ := green_encode_aad_injective d1 d2 f1 f2 h1 h2 hf1len hf2len hf1 hf2 hEq
  exact hdNe hdEq

/-- Domain-specific message markdown v2 AAD constructor matching Rust `message_markdown_aad_v2`. -/
def messageMarkdownAadV2
    (workspaceId channelId messageId keyId : String) (plaintextByteLen : Bytes) : Bytes :=
  encodeLengthPrefixedAad messageMarkdownDomain
    [ strToBytes workspaceId, strToBytes channelId, strToBytes messageId,
      strToBytes keyId, plaintextByteLen ]

/-- Domain-specific attachment blob v2 AAD constructor matching Rust `attachment_blob_aad_v2`. -/
def attachmentBlobAadV2
    (workspaceId channelId attachmentId : String) (idx : Bytes)
    (keyId : String) (plaintextByteLen : Bytes) : Bytes :=
  encodeLengthPrefixedAad attachmentBlobDomain
    [ strToBytes workspaceId, strToBytes channelId, strToBytes attachmentId,
      idx, strToBytes keyId, plaintextByteLen ]

/-- Opening with `openAes256GcmSivWithAad` requires the caller-supplied expected AAD
    to match the sealed AAD exactly. -/
theorem green_open_aad_requires_match
    (keyId : String)
    (k1 k2 : Bytes32)
    (nonce pt aad1 aad2 ptOut : Bytes)
    (hOpen : CurrentModel.openAes256GcmSivWithAad k2
      (CurrentModel.sealAes256GcmSiv keyId k1 nonce pt aad1) aad2 = .ok ptOut) :
    aad1 = aad2 ∧
    (ptOut = pt → k1 = k2) ∧
    (k1 = k2 → ptOut = pt) := by
  unfold CurrentModel.openAes256GcmSivWithAad CurrentModel.sealAes256GcmSiv at hOpen
  dsimp only at hOpen
  split at hOpen
  · contradiction
  · split at hOpen
    · contradiction
    · split at hOpen
      · contradiction
      · rename_i _ _ hAad
        have hAadEq : aad1 = aad2 := by
          simpa using hAad
        cases hDec : aeadOpen k2 nonce aad2 (aeadSeal k1 nonce aad1 pt) with
        | none =>
          rw [hDec] at hOpen
          contradiction
        | some dec =>
          rw [hDec] at hOpen
          have hDecEq : dec = ptOut := by
            simpa using hOpen
          subst hDecEq
          subst hAadEq
          refine ⟨rfl, ?_, ?_⟩
          · intro hPt
            rw [hPt] at hDec
            exact (aead_aad_and_key_binding k1 k2 nonce nonce aad1 aad1 pt
              (aeadSeal k1 nonce aad1 pt) rfl hDec).1
          · intro hKey
            rw [hKey, aead_roundtrip] at hDec
            exact Option.some.inj hDec.symm

/-- Opening with `openAes256GcmSivWithAad` using an expected AAD distinct from the
    sealed AAD never succeeds (even if the sealing key matches). -/
theorem green_open_different_aad_fails
    (keyId : String)
    (k1 k2 : Bytes32)
    (nonce pt aad1 aad2 : Bytes)
    (hNe : aad1 ≠ aad2) :
    ∀ ptOut, CurrentModel.openAes256GcmSivWithAad k2
      (CurrentModel.sealAes256GcmSiv keyId k1 nonce pt aad1) aad2 ≠ .ok ptOut := by
  intro ptOut hOpen
  exact hNe (green_open_aad_requires_match keyId k1 k2 nonce pt aad1 aad2 ptOut hOpen).1

/-- Cross-domain decryption is impossible: sealing under one v2 AAD domain and opening
    under another v2 AAD domain always fails. -/
theorem green_open_cross_domain_fails
    (keyId : String)
    (k1 k2 : Bytes32)
    (nonce pt : Bytes)
    (d1 d2 : Bytes)
    (hd1Mem : d1 ∈ allAadDomainsV2)
    (hd2Mem : d2 ∈ allAadDomainsV2)
    (hdNe : d1 ≠ d2)
    (f1 f2 : List Bytes)
    (hf1len : f1.length < U32_BOUND)
    (hf2len : f2.length < U32_BOUND)
    (hf1 : ∀ p ∈ f1, p.length < U32_BOUND)
    (hf2 : ∀ p ∈ f2, p.length < U32_BOUND) :
    ∀ ptOut, CurrentModel.openAes256GcmSivWithAad k2
      (CurrentModel.sealAes256GcmSiv keyId k1 nonce pt (encodeLengthPrefixedAad d1 f1))
      (encodeLengthPrefixedAad d2 f2) ≠ .ok ptOut := by
  apply green_open_different_aad_fails
  exact green_domains_disjoint d1 d2 hd1Mem hd2Mem hdNe f1 f2 hf1len hf2len hf1 hf2

end GreenModel

end ChaftFormal.CryptoDomainSeparation
