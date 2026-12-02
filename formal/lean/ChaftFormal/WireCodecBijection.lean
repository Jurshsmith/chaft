/-
  WireCodecBijection.lean
  -----------------------
  Formal model of Chaft's wire framing & codec round-trip properties (`network/wire/src/codec.rs`)
  and Contract C1 (Explicit TrustSnapshot Framing & Codec Bijectivity).

  `CurrentModel` faithfully captures the existing Rust implementation:
    - `looks_like_json` (skipping ASCII whitespace, checking for `{` = `0x7B`)
    - `decode_trust_snapshot` branching on `looks_like_json` before protobuf decoding
    - `PeerEndpointPublished` decoding filtering `.trim().is_empty()` on optional strings

  `TargetModel` defines the Wave 2/3 Contract C1 framing (`b"CHFTTS01"` prefix, proto-first
  legacy fallback, and raw string preservation) for future Green bijectivity proofs.
-/

import ChaftFormal.CryptoAxioms

namespace ChaftFormal.WireCodecBijection

open ChaftFormal.CryptoAxioms

/-- Error variants matching `network/wire/src/codec.rs` (`WireError`). -/
inductive WireError where
  | frameTooLarge
  | jsonParseError
  | protoDecodeError
  | trustSnapshotFieldMissing (field : String)
  | eventIdMismatch (expected actual : String)
  | invalidReplicaStorageClass (raw : String)
  deriving DecidableEq, Repr

/-- Signed trust snapshot model focusing on outer framing & encoded inner snapshot length. -/
structure SignedTrustSnapshot where
  snapshotPayload : Bytes
  rootEventBytes : Bytes
  authorPublicKey : Bytes
  signature : Bytes
  deriving DecidableEq, Repr

/-- `PeerEndpointPublished` body focusing on optional string fields filtered on decode. -/
structure PeerEndpointPublished where
  endpointId : String
  endpoint : String
  transport : String
  isBackupPeer : Bool
  expiresAtMs : Option Nat
  replicaStorageClass : Option String
  replicaRetentionHint : Option String
  deriving DecidableEq, Repr

/-- Wire representation of `PeerEndpointPublished`. -/
structure WirePeerEndpointPublished where
  endpointId : String
  endpoint : String
  transport : String
  isBackupPeer : Bool
  expiresAtMs : Option Nat
  replicaStorageClass : Option String
  replicaRetentionHint : Option String
  deriving DecidableEq, Repr

/-- ASCII whitespace predicate matching Rust `u8::is_ascii_whitespace`:
    `0x20` (SP), `0x09` (HT), `0x0A` (LF), `0x0C` (FF), `0x0D` (CR). -/
def isAsciiWhitespace (b : UInt8) : Bool :=
  b == 0x20 || b == 0x09 || b == 0x0A || b == 0x0C || b == 0x0D

/-- ASCII whitespace predicate on `Char`. -/
def isCharWhitespace (c : Char) : Bool :=
  c == ' ' || c == '\t' || c == '\n' || c == '\x0c' || c == '\r'

/-- True iff all characters in `s` are ASCII whitespace (`s.trim().is_empty()`). -/
def isTrimmedEmpty (s : String) : Bool :=
  s.toList.all isCharWhitespace

/-- Minimal protobuf varint encoder for unsigned `Nat` (sufficient for framing lengths). -/
def encodeVarintAux : Nat → Nat → Bytes
  | 0, n => [UInt8.ofNat (n % 128)]
  | fuel + 1, n =>
      if n < 128 then
        [UInt8.ofNat n]
      else
        UInt8.ofNat ((n % 128) + 128) :: encodeVarintAux fuel (n / 128)

def encodeVarint (n : Nat) : Bytes :=
  encodeVarintAux 10 n

/-- Protobuf field-1 length-delimited prefix: tag `(1 << 3) | 2 = 0x0A` followed by varint length. -/
def encodeProtoField1 (payload : Bytes) : Bytes :=
  [0x0A] ++ encodeVarint payload.length ++ payload

/-- Abstract JSON decoder predicate: valid JSON object starts with `'{'` (`0x7B`) after whitespace,
    never with protobuf tag `0x0A` followed by `0x7B` and non-JSON binary protobuf framing.
    Specifically, we model an injected JSON parser `parseJsonSnapshot : Bytes → Option SignedTrustSnapshot`
    together with the soundness condition that JSON parsers reject raw protobuf payloads whose
    first non-whitespace byte is the length byte `0x7B` when it is not a valid JSON object. -/
def isValidJsonObjectBytes (bytes : Bytes) : Bool :=
  match bytes.dropWhile isAsciiWhitespace with
  | 0x7B :: rest =>
      -- A valid JSON snapshot object must contain ASCII field quotes `"` (`0x22`) or closing `}` (`0x7D`).
      rest.any (fun b => b == 0x7D)
  | _ => false

namespace CurrentModel

/-- Exact Lean model of `network/wire/src/codec.rs:1138-1143` (`looks_like_json`). -/
def looksLikeJson (bytes : Bytes) : Bool :=
  match bytes.dropWhile isAsciiWhitespace with
  | b :: _ => b == 0x7B
  | [] => false

/-- Exact Lean model of `encode_trust_snapshot` (`WireSignedTrustSnapshot::encode_to_vec`).
    Field 1 (`snapshot`, wire type 2) is encoded as `0x0A || varint(snapshotPayload.length) || snapshotPayload`,
    followed by fields 2..4. -/
def encodeTrustSnapshot (s : SignedTrustSnapshot) : Bytes :=
  encodeProtoField1 s.snapshotPayload ++
    [0x12] ++ encodeVarint s.rootEventBytes.length ++ s.rootEventBytes ++
    [0x1A] ++ encodeVarint s.authorPublicKey.length ++ s.authorPublicKey ++
    [0x22] ++ encodeVarint s.signature.length ++ s.signature

/-- Model of `decode_trust_snapshot` (`network/wire/src/codec.rs:1175-1182`), parameterized by
    the JSON decoder and protobuf decoder. Whenever `looksLikeJson bytes` is `true`,
    `CurrentModel` unconditionally dispatches to JSON parsing and NEVER attempts protobuf decoding. -/
def decodeTrustSnapshot
    (decodeJson : Bytes → Except WireError SignedTrustSnapshot)
    (decodeProto : Bytes → Except WireError SignedTrustSnapshot)
    (bytes : Bytes) : Except WireError SignedTrustSnapshot :=
  if looksLikeJson bytes then
    decodeJson bytes
  else
    decodeProto bytes

/-- Faithful model of `PeerEndpointPublished` wire encoding (`network/wire/src/codec.rs`). -/
def encodePeerEndpoint (e : PeerEndpointPublished) : WirePeerEndpointPublished :=
  { endpointId := e.endpointId
    endpoint := e.endpoint
    transport := e.transport
    isBackupPeer := e.isBackupPeer
    expiresAtMs := e.expiresAtMs
    replicaStorageClass := e.replicaStorageClass
    replicaRetentionHint := e.replicaRetentionHint }

/-- Faithful model of `PeerEndpointPublished` decoding (`network/wire/src/codec.rs:748-767`),
    which strips whitespace-only `replica_storage_class` and `replica_retention_hint` via
    `.filter(|value| !value.trim().is_empty())`. -/
def decodePeerEndpoint
    (validateStorageClass : String → Option String)
    (w : WirePeerEndpointPublished) : Except WireError PeerEndpointPublished := do
  let filteredClass := w.replicaStorageClass.filter (fun v => !isTrimmedEmpty v)
  let decodedClass ← match filteredClass with
    | none => Except.ok none
    | some raw =>
        match validateStorageClass raw with
        | some valid => Except.ok (some valid)
        | none => Except.error (WireError.invalidReplicaStorageClass raw)
  let filteredHint := w.replicaRetentionHint.filter (fun v => !isTrimmedEmpty v)
  Except.ok
    { endpointId := w.endpointId
      endpoint := w.endpoint
      transport := w.transport
      isBackupPeer := w.isBackupPeer
      expiresAtMs := w.expiresAtMs
      replicaStorageClass := decodedClass
      replicaRetentionHint := filteredHint }

end CurrentModel

namespace TargetModel

/-- 8-byte explicit magic prefix `b"CHFTTS01"` from Contract C1. -/
def trustSnapshotMagic : Bytes :=
  [0x43, 0x48, 0x46, 0x54, 0x54, 0x53, 0x30, 0x31]

/-- Contract C1 encoder prefixes protobuf wire payloads with `b"CHFTTS01"`. -/
def encodeTrustSnapshotV2 (s : SignedTrustSnapshot) : Bytes :=
  trustSnapshotMagic ++ CurrentModel.encodeTrustSnapshot s

/-- Contract C1 decoder checks `b"CHFTTS01"` first; for unprefixed legacy payloads,
    attempts protobuf decoding BEFORE falling back to JSON. -/
def decodeTrustSnapshotV2
    (decodeJson : Bytes → Except WireError SignedTrustSnapshot)
    (decodeProto : Bytes → Except WireError SignedTrustSnapshot)
    (bytes : Bytes) : Except WireError SignedTrustSnapshot :=
  if bytes.take trustSnapshotMagic.length == trustSnapshotMagic then
    decodeProto (bytes.drop trustSnapshotMagic.length)
  else
    match decodeProto bytes with
    | .ok snap => .ok snap
    | .error _ => decodeJson bytes

/-- Contract C1 `PeerEndpointPublished` decoder preserves raw string values without
    `.trim().is_empty()` mutation. -/
def decodePeerEndpointV2
    (validateStorageClass : String → Option String)
    (w : WirePeerEndpointPublished) : Except WireError PeerEndpointPublished := do
  let decodedClass ← match w.replicaStorageClass with
    | none => Except.ok none
    | some raw =>
        match validateStorageClass raw with
        | some valid => Except.ok (some valid)
        | none => Except.error (WireError.invalidReplicaStorageClass raw)
  Except.ok
    { endpointId := w.endpointId
      endpoint := w.endpoint
      transport := w.transport
      isBackupPeer := w.isBackupPeer
      expiresAtMs := w.expiresAtMs
      replicaStorageClass := decodedClass
      replicaRetentionHint := w.replicaRetentionHint }

end TargetModel

end ChaftFormal.WireCodecBijection
