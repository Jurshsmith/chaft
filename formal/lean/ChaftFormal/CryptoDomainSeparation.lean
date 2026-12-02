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

end ChaftFormal.CryptoDomainSeparation
