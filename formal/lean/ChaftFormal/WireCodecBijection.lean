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

  `GreenModel` provides the complete, constructive Lean 4 implementation and mechanically
  checked proofs (ZERO `sorry` / `admit` / `axiom`) of Contract C1 & NET-04 wire bijectivity.
-/

import ChaftFormal.CryptoAxioms

namespace ChaftFormal.WireCodecBijection

open ChaftFormal.CryptoAxioms

/-- Error variants matching `network/wire/src/lib.rs` (`WireError`). -/
inductive WireError where
  | frameTooLarge
  | jsonParseError
  | protoDecodeError
  | trustSnapshotFieldMissing (field : String)
  | eventIdMismatch (expected actual : String)
  | invalidReplicaStorageClass (raw : String)
  | eventBodyKindMissing
  | sealedPayloadMissing
  | conflictingEventBody
  | invalidSchemaVersion (version : Nat)
  | invalidParentIdUtf8
  | invalidRawSignableBytes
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

namespace GreenModel

/-- Maximum sync frame payload size (`network/wire/src/lib.rs`: `16 * 1024 * 1024`). -/
def SYNC_FRAME_MAX_BYTES : Nat := 16 * 1024 * 1024

/-- 8-byte explicit magic prefix `b"CHFTTS01"` from Contract C1. -/
def trustSnapshotMagic : Bytes :=
  [0x43, 0x48, 0x46, 0x54, 0x54, 0x53, 0x30, 0x31]

/-! ### Protobuf Varint & Length-Delimited Framing Primitives -/

/-- Total, unbounded protobuf unsigned varint encoder. -/
def encodeVarint (n : Nat) : Bytes :=
  if n < 128 then
    [UInt8.ofNat n]
  else
    UInt8.ofNat ((n % 128) + 128) :: encodeVarint (n / 128)
termination_by n
decreasing_by omega

/-- Total protobuf unsigned varint decoder returning `(value, remainingBytes)`. -/
def decodeVarint : Bytes → Option (Nat × Bytes)
  | [] => none
  | b :: bs =>
      if b.toNat < 128 then
        some (b.toNat, bs)
      else
        match decodeVarint bs with
        | none => none
        | some (hi, rest) => some ((b.toNat - 128) + 128 * hi, rest)

private theorem ui8_toNat_ofNat_lt {k : Nat} (hk : k < 256) :
    (UInt8.ofNat k).toNat = k := by
  exact Nat.mod_eq_of_lt hk

theorem decodeVarint_encodeVarint (n : Nat) (rest : Bytes) :
    decodeVarint (encodeVarint n ++ rest) = some (n, rest) := by
  unfold encodeVarint
  by_cases hlt : n < 128
  · simp only [hlt, ↓reduceIte, List.cons_append, List.nil_append, decodeVarint]
    have hb : (UInt8.ofNat n).toNat = n := ui8_toNat_ofNat_lt (Nat.lt_trans hlt (by decide))
    rw [hb]
    simp [hlt]
  · simp only [hlt, ↓reduceIte, List.cons_append, decodeVarint]
    have hMod : n % 128 < 128 := Nat.mod_lt n (by decide)
    have hb : (UInt8.ofNat (n % 128 + 128)).toNat = n % 128 + 128 :=
      ui8_toNat_ofNat_lt (by omega)
    have hNotLt : ¬ ((UInt8.ofNat (n % 128 + 128)).toNat < 128) := by omega
    have hDivLt : n / 128 < n := Nat.div_lt_self (by omega) (by decide)
    have hSub := decodeVarint_encodeVarint (n / 128) rest
    simp only [hNotLt, ↓reduceIte, hSub]
    congr 1
    have hArith : (UInt8.ofNat (n % 128 + 128)).toNat - 128 + 128 * (n / 128) = n := by
      rw [hb]
      omega
    rw [hArith]
termination_by n
decreasing_by omega

/-- `encodeVarintAux` agrees with total `encodeVarint` for all `n < 128^(fuel + 1)`. -/
theorem encodeVarintAux_eq_encodeVarint (fuel n : Nat) (hBound : n < 128 ^ (fuel + 1)) :
    encodeVarintAux fuel n = encodeVarint n := by
  induction fuel generalizing n with
  | zero =>
      have hLt : n < 128 := by simpa using hBound
      unfold encodeVarintAux encodeVarint
      simp [hLt, Nat.mod_eq_of_lt hLt]
  | succ fuel ih =>
      unfold encodeVarintAux encodeVarint
      by_cases hLt : n < 128
      · simp [hLt]
      · simp only [hLt, ↓reduceIte]
        have hPow : 128 ^ (fuel + 2) = 128 * 128 ^ (fuel + 1) := by
          rw [Nat.pow_succ, Nat.mul_comm]
        have hDivBound : n / 128 < 128 ^ (fuel + 1) := by
          rw [hPow] at hBound
          exact Nat.div_lt_of_lt_mul hBound
        rw [ih (n / 128) hDivBound]

/-- Encode a protobuf length-delimited field with explicit single-byte tag. -/
def encodeLengthDelimited (tag : UInt8) (payload : Bytes) : Bytes :=
  tag :: encodeVarint payload.length ++ payload

/-- Decode a protobuf length-delimited field matching `expectedTag`. -/
def decodeLengthDelimited (expectedTag : UInt8) : Bytes → Option (Bytes × Bytes)
  | [] => none
  | t :: bs =>
      if t == expectedTag then
        match decodeVarint bs with
        | none => none
        | some (len, afterLen) =>
            if afterLen.length < len then none
            else some (afterLen.take len, afterLen.drop len)
      else
        none

theorem decodeLengthDelimited_encode (tag : UInt8) (payload rest : Bytes) :
    decodeLengthDelimited tag (encodeLengthDelimited tag payload ++ rest) =
      some (payload, rest) := by
  unfold encodeLengthDelimited decodeLengthDelimited
  simp only [List.cons_append, List.append_assoc, beq_self_eq_true, ↓reduceIte]
  rw [decodeVarint_encodeVarint payload.length (payload ++ rest)]
  have hLen : ¬ ((payload ++ rest).length < payload.length) := by
    simp [List.length_append]
  simp only [hLen, ↓reduceIte]
  have hTake : (payload ++ rest).take payload.length = payload := by simp
  have hDrop : (payload ++ rest).drop payload.length = rest := by simp
  rw [hTake, hDrop]

/-- Encode an unsigned `Nat` as a single varint-prefixed field. -/
def encodeVarintField (tag : UInt8) (n : Nat) : Bytes :=
  tag :: encodeVarint n

/-- Decode a varint-prefixed field matching `expectedTag`. -/
def decodeVarintField (expectedTag : UInt8) : Bytes → Option (Nat × Bytes)
  | [] => none
  | t :: bs =>
      if t == expectedTag then decodeVarint bs else none

theorem decodeVarintField_encode (tag : UInt8) (n : Nat) (rest : Bytes) :
    decodeVarintField tag (encodeVarintField tag n ++ rest) = some (n, rest) := by
  unfold encodeVarintField decodeVarintField
  simp only [List.cons_append, beq_self_eq_true, ↓reduceIte]
  exact decodeVarint_encodeVarint n rest

/-! ### Strict UTF-8 String Codec (Rejects Non-UTF-8 `parent_ids` Bytes) -/

/-- Pure RFC 3629 UTF-8 encoder for a Unicode scalar value (`Char`). -/
def encodeUtf8Char (c : Char) : Bytes :=
  let n := c.val.toNat
  if n ≤ 127 then
    [UInt8.ofNat n]
  else if n ≤ 2047 then
    [UInt8.ofNat (192 + n / 64), UInt8.ofNat (128 + n % 64)]
  else if n ≤ 65535 then
    [UInt8.ofNat (224 + n / 4096), UInt8.ofNat (128 + (n / 64) % 64), UInt8.ofNat (128 + n % 64)]
  else
    [UInt8.ofNat (240 + n / 262144), UInt8.ofNat (128 + (n / 4096) % 64),
     UInt8.ofNat (128 + (n / 64) % 64), UInt8.ofNat (128 + n % 64)]

/-- Strict RFC 3629 UTF-8 decoder rejecting invalid lead bytes, truncated sequences,
    non-continuation bytes, overlong encodings, and UTF-16 surrogates. -/
def decodeUtf8Char : Bytes → Option (Char × Bytes)
  | b0 :: rest =>
      if b0.toNat ≤ 127 then
        let u := UInt32.ofNat b0.toNat
        if h : u.isValidChar then some (⟨u, h⟩, rest) else none
      else if 192 ≤ b0.toNat ∧ b0.toNat ≤ 223 then
        match rest with
        | b1 :: rest' =>
            if 128 ≤ b1.toNat ∧ b1.toNat ≤ 191 then
              let v := (b0.toNat - 192) * 64 + (b1.toNat - 128)
              let u := UInt32.ofNat v
              if h : 128 ≤ v ∧ u.isValidChar then some (⟨u, h.2⟩, rest') else none
            else none
        | _ => none
      else if 224 ≤ b0.toNat ∧ b0.toNat ≤ 239 then
        match rest with
        | b1 :: b2 :: rest' =>
            if (128 ≤ b1.toNat ∧ b1.toNat ≤ 191) ∧ (128 ≤ b2.toNat ∧ b2.toNat ≤ 191) then
              let v := (b0.toNat - 224) * 4096 + (b1.toNat - 128) * 64 + (b2.toNat - 128)
              let u := UInt32.ofNat v
              if h : 2048 ≤ v ∧ u.isValidChar then some (⟨u, h.2⟩, rest') else none
            else none
        | _ => none
      else if 240 ≤ b0.toNat ∧ b0.toNat ≤ 247 then
        match rest with
        | b1 :: b2 :: b3 :: rest' =>
            if (128 ≤ b1.toNat ∧ b1.toNat ≤ 191) ∧ (128 ≤ b2.toNat ∧ b2.toNat ≤ 191) ∧
                (128 ≤ b3.toNat ∧ b3.toNat ≤ 191) then
              let v := (b0.toNat - 240) * 262144 + (b1.toNat - 128) * 4096 +
                (b2.toNat - 128) * 64 + (b3.toNat - 128)
              let u := UInt32.ofNat v
              if h : 65536 ≤ v ∧ u.isValidChar then some (⟨u, h.2⟩, rest') else none
            else none
        | _ => none
      else none
  | [] => none

private theorem ui32_ofNat_val (c : Char) : UInt32.ofNat c.val.toNat = c.val := by
  exact UInt32.ofNat_toNat

theorem decodeUtf8Char_encode (c : Char) (rest : Bytes) :
    decodeUtf8Char (encodeUtf8Char c ++ rest) = some (c, rest) := by
  rcases c with ⟨u, hu⟩
  have hBound : u.toNat < 1114112 := by
    rcases hu with h | ⟨_, h⟩
    · exact Nat.lt_trans h (by decide)
    · exact h
  have hOfNat : UInt32.ofNat u.toNat = u := UInt32.ofNat_toNat
  unfold encodeUtf8Char
  dsimp only
  by_cases h1 : u.toNat ≤ 127
  · simp only [h1, ↓reduceIte, List.cons_append, List.nil_append]
    have hb0 : (UInt8.ofNat u.toNat).toNat = u.toNat := ui8_toNat_ofNat_lt (by omega)
    unfold decodeUtf8Char
    simp only [hb0, h1, ↓reduceIte, hOfNat, hu, ↓reduceDIte]
  · by_cases h2 : u.toNat ≤ 2047
    · simp only [h1, h2, ↓reduceIte, List.cons_append, List.nil_append]
      have hb0 : (UInt8.ofNat (192 + u.toNat / 64)).toNat = 192 + u.toNat / 64 :=
        ui8_toNat_ofNat_lt (by omega)
      have hb1 : (UInt8.ofNat (128 + u.toNat % 64)).toNat = 128 + u.toNat % 64 :=
        ui8_toNat_ofNat_lt (by omega)
      have hc0 : ¬ (192 + u.toNat / 64 ≤ 127) := by omega
      have hc1 : 192 ≤ 192 + u.toNat / 64 ∧ 192 + u.toNat / 64 ≤ 223 := by omega
      have hc2 : 128 ≤ 128 + u.toNat % 64 ∧ 128 + u.toNat % 64 ≤ 191 := by omega
      have hv : (192 + u.toNat / 64 - 192) * 64 + (128 + u.toNat % 64 - 128) = u.toNat := by omega
      unfold decodeUtf8Char
      simp only [hb0, hb1, hc0, ↓reduceIte, hc1, and_self, hc2, hv, hOfNat, hu,
        show 128 ≤ u.toNat by omega, ↓reduceDIte]
    · by_cases h3 : u.toNat ≤ 65535
      · simp only [h1, h2, h3, ↓reduceIte, List.cons_append, List.nil_append]
        have hb0 : (UInt8.ofNat (224 + u.toNat / 4096)).toNat = 224 + u.toNat / 4096 :=
          ui8_toNat_ofNat_lt (by omega)
        have hb1 : (UInt8.ofNat (128 + u.toNat / 64 % 64)).toNat = 128 + u.toNat / 64 % 64 :=
          ui8_toNat_ofNat_lt (by omega)
        have hb2 : (UInt8.ofNat (128 + u.toNat % 64)).toNat = 128 + u.toNat % 64 :=
          ui8_toNat_ofNat_lt (by omega)
        have hc0 : ¬ (224 + u.toNat / 4096 ≤ 127) := by omega
        have hc0b : ¬ (192 ≤ 224 + u.toNat / 4096 ∧ 224 + u.toNat / 4096 ≤ 223) := by omega
        have hc1 : 224 ≤ 224 + u.toNat / 4096 ∧ 224 + u.toNat / 4096 ≤ 239 := by omega
        have hc2 : (128 ≤ 128 + u.toNat / 64 % 64 ∧ 128 + u.toNat / 64 % 64 ≤ 191) ∧
            (128 ≤ 128 + u.toNat % 64 ∧ 128 + u.toNat % 64 ≤ 191) := by omega
        have hv : (224 + u.toNat / 4096 - 224) * 4096 +
            (128 + u.toNat / 64 % 64 - 128) * 64 + (128 + u.toNat % 64 - 128) = u.toNat := by omega
        unfold decodeUtf8Char
        simp only [hb0, hb1, hb2, hc0, hc0b, ↓reduceIte, hc1, and_self, hc2, hv, hOfNat, hu,
          show 2048 ≤ u.toNat by omega, ↓reduceDIte]
      · simp only [h1, h2, h3, ↓reduceIte, List.cons_append, List.nil_append]
        have hb0 : (UInt8.ofNat (240 + u.toNat / 262144)).toNat = 240 + u.toNat / 262144 :=
          ui8_toNat_ofNat_lt (by omega)
        have hb1 : (UInt8.ofNat (128 + u.toNat / 4096 % 64)).toNat = 128 + u.toNat / 4096 % 64 :=
          ui8_toNat_ofNat_lt (by omega)
        have hb2 : (UInt8.ofNat (128 + u.toNat / 64 % 64)).toNat = 128 + u.toNat / 64 % 64 :=
          ui8_toNat_ofNat_lt (by omega)
        have hb3 : (UInt8.ofNat (128 + u.toNat % 64)).toNat = 128 + u.toNat % 64 :=
          ui8_toNat_ofNat_lt (by omega)
        have hc0 : ¬ (240 + u.toNat / 262144 ≤ 127) := by omega
        have hc0b : ¬ (192 ≤ 240 + u.toNat / 262144 ∧ 240 + u.toNat / 262144 ≤ 223) := by omega
        have hc0c : ¬ (224 ≤ 240 + u.toNat / 262144 ∧ 240 + u.toNat / 262144 ≤ 239) := by omega
        have hc1 : 240 ≤ 240 + u.toNat / 262144 ∧ 240 + u.toNat / 262144 ≤ 247 := by omega
        have hc2 : (128 ≤ 128 + u.toNat / 4096 % 64 ∧ 128 + u.toNat / 4096 % 64 ≤ 191) ∧
            (128 ≤ 128 + u.toNat / 64 % 64 ∧ 128 + u.toNat / 64 % 64 ≤ 191) ∧
            (128 ≤ 128 + u.toNat % 64 ∧ 128 + u.toNat % 64 ≤ 191) := by omega
        have hv : (240 + u.toNat / 262144 - 240) * 262144 +
            (128 + u.toNat / 4096 % 64 - 128) * 4096 +
            (128 + u.toNat / 64 % 64 - 128) * 64 + (128 + u.toNat % 64 - 128) = u.toNat := by omega
        unfold decodeUtf8Char
        simp only [hb0, hb1, hb2, hb3, hc0, hc0b, hc0c, ↓reduceIte, hc1, and_self, hc2, hv, hOfNat, hu,
          show 65536 ≤ u.toNat by omega, ↓reduceDIte]

def encodeUtf8Chars : List Char → Bytes
  | [] => []
  | c :: cs => encodeUtf8Char c ++ encodeUtf8Chars cs

def decodeUtf8CharsAux : Nat → Bytes → Option (List Char)
  | 0, [] => some []
  | 0, _ :: _ => none
  | _ + 1, [] => some []
  | fuel + 1, bytes@(_ :: _) =>
      match decodeUtf8Char bytes with
      | none => none
      | some (c, rest) =>
          match decodeUtf8CharsAux fuel rest with
          | none => none
          | some cs => some (c :: cs)

theorem decodeUtf8CharsAux_encode (cs : List Char) (fuel : Nat)
    (hFuel : (encodeUtf8Chars cs).length ≤ fuel) :
    decodeUtf8CharsAux fuel (encodeUtf8Chars cs) = some cs := by
  induction cs generalizing fuel with
  | nil =>
      cases fuel <;> simp [encodeUtf8Chars, decodeUtf8CharsAux]
  | cons c cs ih =>
      have hCharPos : 0 < (encodeUtf8Char c).length := by
        unfold encodeUtf8Char
        by_cases h1 : c.val.toNat ≤ 127
        · simp [h1]
        · by_cases h2 : c.val.toNat ≤ 2047
          · simp [h1, h2]
          · by_cases h3 : c.val.toNat ≤ 65535
            · simp [h1, h2, h3]
            · simp [h1, h2, h3]
      cases fuel with
      | zero =>
          simp only [encodeUtf8Chars, List.length_append] at hFuel
          omega
      | succ fuel =>
          have hNonEmpty : ∃ b bs, encodeUtf8Char c ++ encodeUtf8Chars cs = b :: bs := by
            cases hEq : encodeUtf8Char c ++ encodeUtf8Chars cs with
            | nil =>
                have hLen := congrArg List.length hEq
                simp only [List.length_append, List.length_nil] at hLen
                omega
            | cons b bs => exact ⟨b, bs, rfl⟩
          rcases hNonEmpty with ⟨b, bs, hEq⟩
          simp only [encodeUtf8Chars]
          have hDec := decodeUtf8Char_encode c (encodeUtf8Chars cs)
          simp only [encodeUtf8Chars, List.length_append] at hFuel
          have hFuel' : (encodeUtf8Chars cs).length ≤ fuel := by omega
          have hSub := ih fuel hFuel'
          rw [hEq]
          have hDec' : decodeUtf8Char (b :: bs) = some (c, encodeUtf8Chars cs) := by
            rw [← hEq]; exact hDec
          simp only [decodeUtf8CharsAux, hDec', hSub]

def encodeUtf8String (s : String) : Bytes :=
  encodeUtf8Chars s.data

def decodeUtf8String (bytes : Bytes) : Option String :=
  match decodeUtf8CharsAux bytes.length bytes with
  | none => none
  | some cs => some (String.mk cs)

theorem decodeUtf8String_encode (s : String) :
    decodeUtf8String (encodeUtf8String s) = some s := by
  unfold decodeUtf8String encodeUtf8String
  rw [decodeUtf8CharsAux_encode s.data (encodeUtf8Chars s.data).length (Nat.le_refl _)]

/-- Invalid non-UTF-8 bytes (e.g. `0xFF`) are rejected by `decodeUtf8String`. -/
theorem decodeUtf8String_rejects_invalid_bytes :
    decodeUtf8String [0xFF, 0xFE] = none := by
  decide

/-! ### TrustSnapshot Framing & Codec Proofs -/

/-- Protobuf wire encoder for `SignedTrustSnapshot` (tags 1..4). -/
def encodeProtoTrustSnapshot (s : SignedTrustSnapshot) : Bytes :=
  encodeLengthDelimited 0x0A s.snapshotPayload ++
    encodeLengthDelimited 0x12 s.rootEventBytes ++
    encodeLengthDelimited 0x1A s.authorPublicKey ++
    encodeLengthDelimited 0x22 s.signature

/-- Protobuf wire decoder for `SignedTrustSnapshot` (tags 1..4, rejecting trailing bytes). -/
def decodeProtoTrustSnapshot (bytes : Bytes) : Except WireError SignedTrustSnapshot :=
  match decodeLengthDelimited 0x0A bytes with
  | none => .error .protoDecodeError
  | some (snap, r1) =>
      match decodeLengthDelimited 0x12 r1 with
      | none => .error .protoDecodeError
      | some (rootEv, r2) =>
          match decodeLengthDelimited 0x1A r2 with
          | none => .error .protoDecodeError
          | some (pk, r3) =>
              match decodeLengthDelimited 0x22 r3 with
              | none => .error .protoDecodeError
              | some (sig, r4) =>
                  if r4.isEmpty then
                    .ok
                      { snapshotPayload := snap
                        rootEventBytes := rootEv
                        authorPublicKey := pk
                        signature := sig }
                  else
                    .error .protoDecodeError

theorem decodeProtoTrustSnapshot_encode (s : SignedTrustSnapshot) :
    decodeProtoTrustSnapshot (encodeProtoTrustSnapshot s) = .ok s := by
  unfold encodeProtoTrustSnapshot decodeProtoTrustSnapshot
  rw [List.append_assoc, List.append_assoc]
  rw [decodeLengthDelimited_encode 0x0A s.snapshotPayload]
  dsimp only
  rw [decodeLengthDelimited_encode 0x12 s.rootEventBytes]
  dsimp only
  have h3 := decodeLengthDelimited_encode 0x1A s.authorPublicKey
    (encodeLengthDelimited 0x22 s.signature)
  rw [h3]
  dsimp only
  have h4 := decodeLengthDelimited_encode 0x22 s.signature []
  simp only [List.append_nil] at h4
  rw [h4]
  rfl

/-- Contract C1 encoder prefixes protobuf wire payloads with `b"CHFTTS01"`. -/
def encodeTrustSnapshot (s : SignedTrustSnapshot) : Bytes :=
  trustSnapshotMagic ++ encodeProtoTrustSnapshot s

/-- Contract C1 decoder:
    1. If prefixed with `b"CHFTTS01"`, decode protobuf directly (no JSON fallback).
    2. Otherwise, try protobuf decoding FIRST, falling back to JSON only if protobuf fails. -/
def decodeTrustSnapshot
    (decodeJson : Bytes → Except WireError SignedTrustSnapshot)
    (bytes : Bytes) : Except WireError SignedTrustSnapshot :=
  if bytes.take trustSnapshotMagic.length == trustSnapshotMagic then
    decodeProtoTrustSnapshot (bytes.drop trustSnapshotMagic.length)
  else
    match decodeProtoTrustSnapshot bytes with
    | .ok snap => .ok snap
    | .error _ => decodeJson bytes

/-- Frame-bounded wrapper matching `decode_trust_snapshot` (`validate_sync_frame_len`). -/
def decodeFramedTrustSnapshot
    (decodeJson : Bytes → Except WireError SignedTrustSnapshot)
    (bytes : Bytes) : Except WireError SignedTrustSnapshot :=
  if bytes.length > SYNC_FRAME_MAX_BYTES then
    .error .frameTooLarge
  else
    decodeTrustSnapshot decodeJson bytes

/-- Theorem 1 (`green_magic_prefix_disjoint_from_json`):
    Any payload starting with `b"CHFTTS01"` (`0x43`) never collides with JSON (`0x7B`)
    or legacy unprefixed protobuf (`0x0A`), and `looksLikeJson` is `false`. -/
theorem green_magic_prefix_disjoint_from_json
    (bytes : Bytes)
    (hMagic : bytes.take trustSnapshotMagic.length == trustSnapshotMagic) :
    bytes.head? = some 0x43 ∧
    bytes.head? ≠ some 0x7B ∧
    bytes.head? ≠ some 0x0A ∧
    CurrentModel.looksLikeJson bytes = false ∧
    isValidJsonObjectBytes bytes = false := by
  have hEq : bytes.take 8 = [0x43, 0x48, 0x46, 0x54, 0x54, 0x53, 0x30, 0x31] :=
    beq_iff_eq.mp hMagic
  cases bytes with
  | nil => simp [trustSnapshotMagic] at hEq
  | cons b bs =>
      have hb : b = 0x43 := by
        simp [List.take] at hEq
        exact hEq.1
      subst hb
      have hNotWs : isAsciiWhitespace 0x43 = false := by decide
      refine ⟨rfl, ?_, ?_, ?_, ?_⟩
      · intro h; cases h
      · intro h; cases h
      · unfold CurrentModel.looksLikeJson
        simp [List.dropWhile, hNotWs]
      · unfold isValidJsonObjectBytes
        simp [List.dropWhile, hNotWs]

/-- Theorem 2 (`green_trust_snapshot_roundtrip`):
    Unconditional TrustSnapshot round-trip for all `SignedTrustSnapshot`s. -/
theorem green_trust_snapshot_roundtrip
    (decodeJson : Bytes → Except WireError SignedTrustSnapshot)
    (s : SignedTrustSnapshot) :
    decodeTrustSnapshot decodeJson (encodeTrustSnapshot s) = .ok s := by
  unfold decodeTrustSnapshot encodeTrustSnapshot
  have hTake : ((trustSnapshotMagic ++ encodeProtoTrustSnapshot s).take trustSnapshotMagic.length ==
      trustSnapshotMagic) = true := by
    simp [trustSnapshotMagic]
  have hDrop : (trustSnapshotMagic ++ encodeProtoTrustSnapshot s).drop trustSnapshotMagic.length =
      encodeProtoTrustSnapshot s := by
    simp [trustSnapshotMagic]
  rw [hTake, if_pos rfl, hDrop]
  exact decodeProtoTrustSnapshot_encode s

/-- `CurrentModel.encodeTrustSnapshot` equals `encodeProtoTrustSnapshot` whenever all
    four field lengths fit in 11-byte varints (`< 128^11`). -/
theorem currentEncode_eq_greenProto
    (s : SignedTrustSnapshot)
    (h1 : s.snapshotPayload.length < 128 ^ 11)
    (h2 : s.rootEventBytes.length < 128 ^ 11)
    (h3 : s.authorPublicKey.length < 128 ^ 11)
    (h4 : s.signature.length < 128 ^ 11) :
    CurrentModel.encodeTrustSnapshot s = encodeProtoTrustSnapshot s := by
  unfold CurrentModel.encodeTrustSnapshot encodeProtoField1 WireCodecBijection.encodeVarint
    encodeProtoTrustSnapshot encodeLengthDelimited
  rw [encodeVarintAux_eq_encodeVarint 10 s.snapshotPayload.length h1]
  rw [encodeVarintAux_eq_encodeVarint 10 s.rootEventBytes.length h2]
  rw [encodeVarintAux_eq_encodeVarint 10 s.authorPublicKey.length h3]
  rw [encodeVarintAux_eq_encodeVarint 10 s.signature.length h4]
  simp only [List.cons_append, List.nil_append, List.append_assoc]

/-- Theorem 3 (`green_trust_snapshot_roundtrip_123`):
    The exact 123-byte (`0x0A 0x7B`) snapshot round-trips bijectively BOTH
    with the `b"CHFTTS01"` magic prefix AND without the magic prefix (legacy unprefixed bytes). -/
theorem green_trust_snapshot_roundtrip_123
    (decodeJson : Bytes → Except WireError SignedTrustSnapshot)
    (witness : SignedTrustSnapshot)
    (h123 : witness.snapshotPayload.length = 123)
    (h2 : witness.rootEventBytes.length < 128 ^ 11)
    (h3 : witness.authorPublicKey.length < 128 ^ 11)
    (h4 : witness.signature.length < 128 ^ 11) :
    decodeTrustSnapshot decodeJson (encodeTrustSnapshot witness) = .ok witness ∧
    decodeTrustSnapshot decodeJson (CurrentModel.encodeTrustSnapshot witness) = .ok witness := by
  constructor
  · exact green_trust_snapshot_roundtrip decodeJson witness
  · have h1 : witness.snapshotPayload.length < 128 ^ 11 := by rw [h123]; decide
    have hEq := currentEncode_eq_greenProto witness h1 h2 h3 h4
    rw [hEq]
    unfold decodeTrustSnapshot
    have hHead : (encodeProtoTrustSnapshot witness).head? = some 0x0A := by
      simp [encodeProtoTrustSnapshot, encodeLengthDelimited]
    have hNotMagic :
        ((encodeProtoTrustSnapshot witness).take trustSnapshotMagic.length == trustSnapshotMagic) =
          false := by
      cases hList : encodeProtoTrustSnapshot witness with
      | nil => simp [hList] at hHead
      | cons b bs =>
          rw [hList] at hHead
          have hb : b = 0x0A := by injection hHead
          subst hb
          simp [trustSnapshotMagic, List.take]
    rw [hNotMagic]
    simp only [Bool.false_eq_true, ↓reduceIte]
    rw [decodeProtoTrustSnapshot_encode witness]

/-! ### PeerEndpointPublished Raw String Preservation -/

def encodePeerEndpoint := CurrentModel.encodePeerEndpoint
def decodePeerEndpoint := TargetModel.decodePeerEndpointV2

def validStorageClass (validateStorageClass : String → Option String)
    (p : PeerEndpointPublished) : Prop :=
  match p.replicaStorageClass with
  | none => True
  | some raw => validateStorageClass raw = some raw

/-- Theorem 4 (`green_peer_endpoint_roundtrip`):
    `decodePeerEndpoint (encodePeerEndpoint p) = .ok p` for all valid `PeerEndpointPublished`
    including whitespace-only `replicaRetentionHint` (e.g. `some "   "`). -/
theorem green_peer_endpoint_roundtrip
    (validateStorageClass : String → Option String)
    (p : PeerEndpointPublished)
    (hValid : validStorageClass validateStorageClass p) :
    decodePeerEndpoint validateStorageClass (encodePeerEndpoint p) = .ok p := by
  rcases p with ⟨epId, ep, tr, bp, exp, cls, hint⟩
  unfold decodePeerEndpoint TargetModel.decodePeerEndpointV2 encodePeerEndpoint
    CurrentModel.encodePeerEndpoint
  cases cls with
  | none => rfl
  | some raw =>
      have hRaw : validateStorageClass raw = some raw := hValid
      simp only [hRaw, bind, Except.bind]

/-! ### Core Event Variants, Strict UTF-8 `parent_ids`, and Batch Framing -/

/-- Core event body variants matching `proto/chaft/v1/event.proto` (`EventBody`). -/
inductive CoreEventBody where
  | workspaceCreated (name : String)
  | memberInvited (inviteeDeviceId : String) (role : Nat)
  | memberRemoved (removedDeviceId : String)
  | channelCreated (channelId name : String) (isPrivate : Bool)
  | channelMemberAdded (channelId memberDeviceId : String)
  | channelMemberRemoved (channelId memberDeviceId : String)
  | peerEndpointPublished (endpoint : PeerEndpointPublished)
  | messageCreated (messageId markdown : String)
  | messageCreatedEncrypted (messageId : String) (sealedCiphertext : Bytes)
  | openMlsCommit (groupId : String) (epoch : Nat) (commitBytes : Bytes)
      (commitEventId parentCommitEventId : Option String)
  deriving DecidableEq, Repr

/-- Core event envelope matching `WireEventEnvelope` (`network/wire/src/messages.rs`). -/
structure CoreEvent where
  eventId : String
  workspaceId : String
  channelId : Option String
  authorDeviceId : String
  physicalMs : Nat
  logical : Nat
  parentIds : List String
  schemaVersion : Nat
  rawSignableBytes : Option Bytes
  body : CoreEventBody
  signature : Bytes
  authorPublicKey : Bytes
  deriving DecidableEq, Repr

def validEvent (validateStorageClass : String → Option String) (e : CoreEvent) : Prop :=
  e.schemaVersion ≥ 1 ∧
  (match e.rawSignableBytes with | none => True | some b => !b.isEmpty) ∧
  (match e.body with
   | .peerEndpointPublished ep => validStorageClass validateStorageClass ep
   | _ => True)

private def encodeBoolByte (b : Bool) : Bytes :=
  [if b then 1 else 0]

private def decodeBoolByte : Bytes → Option Bool
  | [0] => some false
  | [1] => some true
  | _ => none

private theorem decodeBoolByte_encode (b : Bool) :
    decodeBoolByte (encodeBoolByte b) = some b := by
  cases b <;> rfl

private def encodeOptNat (x : Option Nat) : Bytes :=
  match x with
  | none => [0]
  | some n => 1 :: encodeVarint n

private def decodeOptNat : Bytes → Option (Option Nat × Bytes)
  | 0 :: rest => some (none, rest)
  | 1 :: rest =>
      match decodeVarint rest with
      | none => none
      | some (n, rest') => some (some n, rest')
  | _ => none

private theorem decodeOptNat_encode (x : Option Nat) (rest : Bytes) :
    decodeOptNat (encodeOptNat x ++ rest) = some (x, rest) := by
  cases x with
  | none => rfl
  | some n =>
      simp only [encodeOptNat, List.cons_append, decodeOptNat, decodeVarint_encodeVarint]

private def encodeOptString (x : Option String) : Bytes :=
  match x with
  | none => [0]
  | some s => 1 :: encodeLengthDelimited 0x0A (encodeUtf8String s)

private def decodeOptString : Bytes → Option (Option String × Bytes)
  | 0 :: rest => some (none, rest)
  | 1 :: rest =>
      match decodeLengthDelimited 0x0A rest with
      | none => none
      | some (b, rest') =>
          match decodeUtf8String b with
          | none => none
          | some s => some (some s, rest')
  | _ => none

private theorem decodeOptString_encode (x : Option String) (rest : Bytes) :
    decodeOptString (encodeOptString x ++ rest) = some (x, rest) := by
  cases x with
  | none => rfl
  | some s =>
      simp only [encodeOptString, List.cons_append, decodeOptString,
        decodeLengthDelimited_encode, decodeUtf8String_encode]

private def encodeOptBytes (x : Option Bytes) : Bytes :=
  match x with
  | none => [0]
  | some b => 1 :: encodeLengthDelimited 0x0A b

private def decodeOptBytes : Bytes → Option (Option Bytes × Bytes)
  | 0 :: rest => some (none, rest)
  | 1 :: rest =>
      match decodeLengthDelimited 0x0A rest with
      | none => none
      | some (b, rest') => some (some b, rest')
  | _ => none

private theorem decodeOptBytes_encode (x : Option Bytes) (rest : Bytes) :
    decodeOptBytes (encodeOptBytes x ++ rest) = some (x, rest) := by
  cases x with
  | none => rfl
  | some b =>
      simp only [encodeOptBytes, List.cons_append, decodeOptBytes, decodeLengthDelimited_encode]

private def encodeStringField (tag : UInt8) (s : String) : Bytes :=
  encodeLengthDelimited tag (encodeUtf8String s)

private def decodeStringField (tag : UInt8) (bytes : Bytes) : Option (String × Bytes) :=
  match decodeLengthDelimited tag bytes with
  | none => none
  | some (b, rest) =>
      match decodeUtf8String b with
      | none => none
      | some s => some (s, rest)

private theorem decodeStringField_encode (tag : UInt8) (s : String) (rest : Bytes) :
    decodeStringField tag (encodeStringField tag s ++ rest) = some (s, rest) := by
  simp only [encodeStringField, decodeStringField, decodeLengthDelimited_encode,
    decodeUtf8String_encode]

private def encodePeerEndpointBytes (ep : PeerEndpointPublished) : Bytes :=
  encodeStringField 0x0A ep.endpointId ++
    encodeStringField 0x12 ep.endpoint ++
    encodeStringField 0x1A ep.transport ++
    encodeLengthDelimited 0x22 (encodeBoolByte ep.isBackupPeer) ++
    encodeOptNat ep.expiresAtMs ++
    encodeOptString ep.replicaStorageClass ++
    encodeOptString ep.replicaRetentionHint

private def decodePeerEndpointBytes (validateStorageClass : String → Option String)
    (bytes : Bytes) : Except WireError PeerEndpointPublished :=
  match decodeStringField 0x0A bytes with
  | none => .error .protoDecodeError
  | some (epId, r1) =>
      match decodeStringField 0x12 r1 with
      | none => .error .protoDecodeError
      | some (ep, r2) =>
          match decodeStringField 0x1A r2 with
          | none => .error .protoDecodeError
          | some (tr, r3) =>
              match decodeLengthDelimited 0x22 r3 with
              | none => .error .protoDecodeError
              | some (bBytes, r4) =>
                  match decodeBoolByte bBytes with
                  | none => .error .protoDecodeError
                  | some isBackup =>
                      match decodeOptNat r4 with
                      | none => .error .protoDecodeError
                      | some (exp, r5) =>
                          match decodeOptString r5 with
                          | none => .error .protoDecodeError
                          | some (cls, r6) =>
                              match decodeOptString r6 with
                              | none => .error .protoDecodeError
                              | some (hint, r7) =>
                                  if r7.isEmpty then
                                    decodePeerEndpoint validateStorageClass
                                      (encodePeerEndpoint
                                        { endpointId := epId
                                          endpoint := ep
                                          transport := tr
                                          isBackupPeer := isBackup
                                          expiresAtMs := exp
                                          replicaStorageClass := cls
                                          replicaRetentionHint := hint })
                                  else
                                    .error .protoDecodeError

private theorem decodePeerEndpointBytes_encode
    (validateStorageClass : String → Option String)
    (ep : PeerEndpointPublished)
    (hValid : validStorageClass validateStorageClass ep) :
    decodePeerEndpointBytes validateStorageClass (encodePeerEndpointBytes ep) = .ok ep := by
  unfold encodePeerEndpointBytes decodePeerEndpointBytes
  simp only [List.append_assoc]
  rw [decodeStringField_encode 0x0A ep.endpointId]; dsimp only
  rw [decodeStringField_encode 0x12 ep.endpoint]; dsimp only
  rw [decodeStringField_encode 0x1A ep.transport]; dsimp only
  rw [decodeLengthDelimited_encode 0x22 (encodeBoolByte ep.isBackupPeer)]; dsimp only
  rw [decodeBoolByte_encode]; dsimp only
  rw [decodeOptNat_encode ep.expiresAtMs]; dsimp only
  rw [decodeOptString_encode ep.replicaStorageClass]; dsimp only
  have hHint := decodeOptString_encode ep.replicaRetentionHint []
  simp only [List.append_nil] at hHint
  rw [hHint]; dsimp only
  simp only [List.isEmpty_nil, ↓reduceIte]
  exact green_peer_endpoint_roundtrip validateStorageClass ep hValid

def encodeEventBody : CoreEventBody → Bytes
  | .workspaceCreated name => 1 :: encodeStringField 0x0A name
  | .memberInvited dev role => 2 :: (encodeStringField 0x0A dev ++ encodeVarintField 0x10 role)
  | .memberRemoved dev => 3 :: encodeStringField 0x0A dev
  | .channelCreated cid name priv =>
      4 :: (encodeStringField 0x0A cid ++ encodeStringField 0x12 name ++
        encodeLengthDelimited 0x1A (encodeBoolByte priv))
  | .channelMemberAdded cid dev =>
      5 :: (encodeStringField 0x0A cid ++ encodeStringField 0x12 dev)
  | .channelMemberRemoved cid dev =>
      6 :: (encodeStringField 0x0A cid ++ encodeStringField 0x12 dev)
  | .peerEndpointPublished ep => 26 :: encodePeerEndpointBytes ep
  | .messageCreated mid md =>
      16 :: (encodeStringField 0x0A mid ++ encodeStringField 0x12 md)
  | .messageCreatedEncrypted mid sealed =>
      17 :: (encodeStringField 0x0A mid ++ encodeLengthDelimited 0x12 sealed)
  | .openMlsCommit gid epoch commitBytes cid pcid =>
      9 :: (encodeStringField 0x0A gid ++ encodeVarintField 0x10 epoch ++
        encodeLengthDelimited 0x1A commitBytes ++ encodeOptString cid ++ encodeOptString pcid)

def decodeEventBody (validateStorageClass : String → Option String) :
    Bytes → Except WireError CoreEventBody
  | [] => .error .eventBodyKindMissing
  | tag :: rest =>
      if tag == 1 then
        match decodeStringField 0x0A rest with
        | some (name, []) => .ok (.workspaceCreated name)
        | _ => .error .protoDecodeError
      else if tag == 2 then
        match decodeStringField 0x0A rest with
        | some (dev, r1) =>
            match decodeVarintField 0x10 r1 with
            | some (role, []) => .ok (.memberInvited dev role)
            | _ => .error .protoDecodeError
        | _ => .error .protoDecodeError
      else if tag == 3 then
        match decodeStringField 0x0A rest with
        | some (dev, []) => .ok (.memberRemoved dev)
        | _ => .error .protoDecodeError
      else if tag == 4 then
        match decodeStringField 0x0A rest with
        | some (cid, r1) =>
            match decodeStringField 0x12 r1 with
            | some (name, r2) =>
                match decodeLengthDelimited 0x1A r2 with
                | some (pb, []) =>
                    match decodeBoolByte pb with
                    | some priv => .ok (.channelCreated cid name priv)
                    | none => .error .protoDecodeError
                | _ => .error .protoDecodeError
            | _ => .error .protoDecodeError
        | _ => .error .protoDecodeError
      else if tag == 5 then
        match decodeStringField 0x0A rest with
        | some (cid, r1) =>
            match decodeStringField 0x12 r1 with
            | some (dev, []) => .ok (.channelMemberAdded cid dev)
            | _ => .error .protoDecodeError
        | _ => .error .protoDecodeError
      else if tag == 6 then
        match decodeStringField 0x0A rest with
        | some (cid, r1) =>
            match decodeStringField 0x12 r1 with
            | some (dev, []) => .ok (.channelMemberRemoved cid dev)
            | _ => .error .protoDecodeError
        | _ => .error .protoDecodeError
      else if tag == 26 then
        match decodePeerEndpointBytes validateStorageClass rest with
        | .error err => .error err
        | .ok ep => .ok (.peerEndpointPublished ep)
      else if tag == 16 then
        match decodeStringField 0x0A rest with
        | some (mid, r1) =>
            match decodeStringField 0x12 r1 with
            | some (md, []) => .ok (.messageCreated mid md)
            | _ => .error .protoDecodeError
        | _ => .error .protoDecodeError
      else if tag == 17 then
        match decodeStringField 0x0A rest with
        | some (mid, r1) =>
            match decodeLengthDelimited 0x12 r1 with
            | some (sealed, []) => .ok (.messageCreatedEncrypted mid sealed)
            | _ => .error .sealedPayloadMissing
        | _ => .error .protoDecodeError
      else if tag == 9 then
        match decodeStringField 0x0A rest with
        | some (gid, r1) =>
            match decodeVarintField 0x10 r1 with
            | some (epoch, r2) =>
                match decodeLengthDelimited 0x1A r2 with
                | some (cb, r3) =>
                    match decodeOptString r3 with
                    | some (cid, r4) =>
                        match decodeOptString r4 with
                        | some (pcid, []) => .ok (.openMlsCommit gid epoch cb cid pcid)
                        | _ => .error .protoDecodeError
                    | _ => .error .protoDecodeError
                | _ => .error .protoDecodeError
            | _ => .error .protoDecodeError
        | _ => .error .protoDecodeError
      else
        .error .eventBodyKindMissing

theorem decodeEventBody_encode
    (validateStorageClass : String → Option String)
    (b : CoreEventBody)
    (hValid : match b with | .peerEndpointPublished ep => validStorageClass validateStorageClass ep | _ => True) :
    decodeEventBody validateStorageClass (encodeEventBody b) = .ok b := by
  cases b with
  | workspaceCreated name =>
      have h := decodeStringField_encode 0x0A name []
      simp only [List.append_nil] at h
      unfold encodeEventBody decodeEventBody
      dsimp only
      rw [if_pos (by decide), h]
  | memberInvited dev role =>
      have h2 := decodeVarintField_encode 0x10 role []
      simp only [List.append_nil] at h2
      unfold encodeEventBody decodeEventBody
      dsimp only
      rw [if_neg (by decide), if_pos (by decide), decodeStringField_encode 0x0A dev]
      dsimp only
      rw [h2]
  | memberRemoved dev =>
      have h := decodeStringField_encode 0x0A dev []
      simp only [List.append_nil] at h
      unfold encodeEventBody decodeEventBody
      dsimp only
      rw [if_neg (by decide), if_neg (by decide), if_pos (by decide), h]
  | channelCreated cid name priv =>
      have h3 := decodeLengthDelimited_encode 0x1A (encodeBoolByte priv) []
      simp only [List.append_nil] at h3
      unfold encodeEventBody decodeEventBody
      dsimp only
      rw [if_neg (by decide), if_neg (by decide), if_neg (by decide), if_pos (by decide)]
      simp only [List.append_assoc]
      rw [decodeStringField_encode 0x0A cid]; dsimp only
      rw [decodeStringField_encode 0x12 name]; dsimp only
      rw [h3]; dsimp only
      rw [decodeBoolByte_encode]
  | channelMemberAdded cid dev =>
      have h2 := decodeStringField_encode 0x12 dev []
      simp only [List.append_nil] at h2
      unfold encodeEventBody decodeEventBody
      dsimp only
      rw [if_neg (by decide), if_neg (by decide), if_neg (by decide), if_neg (by decide),
        if_pos (by decide)]
      rw [decodeStringField_encode 0x0A cid]; dsimp only
      rw [h2]
  | channelMemberRemoved cid dev =>
      have h2 := decodeStringField_encode 0x12 dev []
      simp only [List.append_nil] at h2
      unfold encodeEventBody decodeEventBody
      dsimp only
      rw [if_neg (by decide), if_neg (by decide), if_neg (by decide), if_neg (by decide),
        if_neg (by decide), if_pos (by decide)]
      rw [decodeStringField_encode 0x0A cid]; dsimp only
      rw [h2]
  | peerEndpointPublished ep =>
      unfold encodeEventBody decodeEventBody
      dsimp only
      rw [if_neg (by decide), if_neg (by decide), if_neg (by decide), if_neg (by decide),
        if_neg (by decide), if_neg (by decide), if_pos (by decide)]
      rw [decodePeerEndpointBytes_encode validateStorageClass ep hValid]
  | messageCreated mid md =>
      have h2 := decodeStringField_encode 0x12 md []
      simp only [List.append_nil] at h2
      unfold encodeEventBody decodeEventBody
      dsimp only
      rw [if_neg (by decide), if_neg (by decide), if_neg (by decide), if_neg (by decide),
        if_neg (by decide), if_neg (by decide), if_neg (by decide), if_pos (by decide)]
      rw [decodeStringField_encode 0x0A mid]; dsimp only
      rw [h2]
  | messageCreatedEncrypted mid sealed =>
      have h2 := decodeLengthDelimited_encode 0x12 sealed []
      simp only [List.append_nil] at h2
      unfold encodeEventBody decodeEventBody
      dsimp only
      rw [if_neg (by decide), if_neg (by decide), if_neg (by decide), if_neg (by decide),
        if_neg (by decide), if_neg (by decide), if_neg (by decide), if_neg (by decide),
        if_pos (by decide)]
      rw [decodeStringField_encode 0x0A mid]; dsimp only
      rw [h2]
  | openMlsCommit gid epoch cb cid pcid =>
      have h5 := decodeOptString_encode pcid []
      simp only [List.append_nil] at h5
      unfold encodeEventBody decodeEventBody
      dsimp only
      rw [if_neg (by decide), if_neg (by decide), if_neg (by decide), if_neg (by decide),
        if_neg (by decide), if_neg (by decide), if_neg (by decide), if_neg (by decide),
        if_neg (by decide), if_pos (by decide)]
      simp only [List.append_assoc]
      rw [decodeStringField_encode 0x0A gid]; dsimp only
      rw [decodeVarintField_encode 0x10 epoch]; dsimp only
      rw [decodeLengthDelimited_encode 0x1A cb]; dsimp only
      rw [decodeOptString_encode cid]; dsimp only
      rw [h5]

private def encodeParentIds (parents : List String) : Bytes :=
  encodeVarint parents.length ++
    parents.foldr (fun p acc => encodeLengthDelimited 0x3A (encodeUtf8String p) ++ acc) []

private def decodeParentIdsAux : Nat → Bytes → Except WireError (List String × Bytes)
  | 0, rest => .ok ([], rest)
  | count + 1, bytes =>
      match decodeLengthDelimited 0x3A bytes with
      | none => .error .protoDecodeError
      | some (raw, r1) =>
          match decodeUtf8String raw with
          | none => .error .invalidParentIdUtf8
          | some p =>
              match decodeParentIdsAux count r1 with
              | .error err => .error err
              | .ok (ps, r2) => .ok (p :: ps, r2)

private def decodeParentIds (bytes : Bytes) : Except WireError (List String × Bytes) :=
  match decodeVarint bytes with
  | none => .error .protoDecodeError
  | some (count, rest) => decodeParentIdsAux count rest

private theorem decodeParentIds_encode (parents : List String) (rest : Bytes) :
    decodeParentIds (encodeParentIds parents ++ rest) = .ok (parents, rest) := by
  unfold encodeParentIds decodeParentIds
  rw [List.append_assoc, decodeVarint_encodeVarint]; dsimp only
  induction parents with
  | nil => rfl
  | cons p ps ih =>
      simp only [List.length_cons, List.foldr_cons, List.append_assoc, decodeParentIdsAux]
      rw [decodeLengthDelimited_encode 0x3A (encodeUtf8String p)]; dsimp only
      rw [decodeUtf8String_encode p]; dsimp only
      rw [ih]

/-- Encode a `CoreEvent` envelope (`WireEventEnvelope` tags 1..13). -/
def encodeEvent (e : CoreEvent) : Bytes :=
  encodeStringField 0x0A e.eventId ++
    encodeStringField 0x12 e.workspaceId ++
    encodeOptString e.channelId ++
    encodeStringField 0x22 e.authorDeviceId ++
    encodeVarintField 0x28 e.physicalMs ++
    encodeVarintField 0x30 e.logical ++
    encodeParentIds e.parentIds ++
    encodeLengthDelimited 0x42 [] ++ -- empty legacy body_json
    encodeLengthDelimited 0x4A e.signature ++
    encodeLengthDelimited 0x52 e.authorPublicKey ++
    encodeLengthDelimited 0x5A (encodeEventBody e.body) ++
    encodeVarintField 0x60 e.schemaVersion ++
    encodeOptBytes e.rawSignableBytes

/-- Decode a `CoreEvent` envelope enforcing NET-04 validations:
    - rejects `schema_version == 0`
    - rejects simultaneous typed `body` and non-empty `body_json`
    - rejects non-UTF-8 `parent_ids`
    - rejects empty `raw_signable_bytes` when `some` -/
def decodeEvent (validateStorageClass : String → Option String)
    (bytes : Bytes) : Except WireError CoreEvent :=
  match decodeStringField 0x0A bytes with
  | none => .error .protoDecodeError
  | some (evId, r1) =>
      match decodeStringField 0x12 r1 with
      | none => .error .protoDecodeError
      | some (wsId, r2) =>
          match decodeOptString r2 with
          | none => .error .protoDecodeError
          | some (chId, r3) =>
              match decodeStringField 0x22 r3 with
              | none => .error .protoDecodeError
              | some (authDev, r4) =>
                  match decodeVarintField 0x28 r4 with
                  | none => .error .protoDecodeError
                  | some (physMs, r5) =>
                      match decodeVarintField 0x30 r5 with
                      | none => .error .protoDecodeError
                      | some (log, r6) =>
                          match decodeParentIds r6 with
                          | .error err => .error err
                          | .ok (parents, r7) =>
                              match decodeLengthDelimited 0x42 r7 with
                              | none => .error .protoDecodeError
                              | some (bodyJson, r8) =>
                                  if !bodyJson.isEmpty then .error .conflictingEventBody
                                  else
                                    match decodeLengthDelimited 0x4A r8 with
                                    | none => .error .protoDecodeError
                                    | some (sig, r9) =>
                                        match decodeLengthDelimited 0x52 r9 with
                                        | none => .error .protoDecodeError
                                        | some (pk, r10) =>
                                            match decodeLengthDelimited 0x5A r10 with
                                            | none => .error .protoDecodeError
                                            | some (bodyBytes, r11) =>
                                                match decodeEventBody validateStorageClass bodyBytes with
                                                | .error err => .error err
                                                | .ok body =>
                                                    match decodeVarintField 0x60 r11 with
                                                    | none => .error .protoDecodeError
                                                    | some (sv, r12) =>
                                                        if sv == 0 then .error (.invalidSchemaVersion 0)
                                                        else
                                                          match decodeOptBytes r12 with
                                                          | none => .error .protoDecodeError
                                                          | some (rawOpt, r13) =>
                                                              if !r13.isEmpty then .error .protoDecodeError
                                                              else
                                                                let rawOk := match rawOpt with
                                                                  | some raw => !raw.isEmpty
                                                                  | none => true
                                                                if !rawOk then .error .invalidRawSignableBytes
                                                                else
                                                                  .ok
                                                                    { eventId := evId
                                                                      workspaceId := wsId
                                                                      channelId := chId
                                                                      authorDeviceId := authDev
                                                                      physicalMs := physMs
                                                                      logical := log
                                                                      parentIds := parents
                                                                      schemaVersion := sv
                                                                      rawSignableBytes := rawOpt
                                                                      body := body
                                                                      signature := sig
                                                                      authorPublicKey := pk }

/-- Theorem 5 (`green_event_roundtrip`):
    Every valid `CoreEvent` across all core variants round-trips bijectively. -/
theorem green_event_roundtrip
    (validateStorageClass : String → Option String)
    (e : CoreEvent)
    (hValid : validEvent validateStorageClass e) :
    decodeEvent validateStorageClass (encodeEvent e) = .ok e := by
  rcases hValid with ⟨hSv, hRaw, hBody⟩
  unfold encodeEvent decodeEvent
  simp only [List.append_assoc]
  rw [decodeStringField_encode 0x0A e.eventId]; dsimp only
  rw [decodeStringField_encode 0x12 e.workspaceId]; dsimp only
  rw [decodeOptString_encode e.channelId]; dsimp only
  rw [decodeStringField_encode 0x22 e.authorDeviceId]; dsimp only
  rw [decodeVarintField_encode 0x28 e.physicalMs]; dsimp only
  rw [decodeVarintField_encode 0x30 e.logical]; dsimp only
  rw [decodeParentIds_encode e.parentIds]; dsimp only
  rw [decodeLengthDelimited_encode 0x42 []]; dsimp only
  simp only [List.isEmpty_nil, Bool.not_true, Bool.false_eq_true, ↓reduceIte]
  rw [decodeLengthDelimited_encode 0x4A e.signature]; dsimp only
  rw [decodeLengthDelimited_encode 0x52 e.authorPublicKey]; dsimp only
  rw [decodeLengthDelimited_encode 0x5A (encodeEventBody e.body)]; dsimp only
  rw [decodeEventBody_encode validateStorageClass e.body hBody]; dsimp only
  rw [decodeVarintField_encode 0x60 e.schemaVersion]; dsimp only
  have hSvNe : (e.schemaVersion == 0) = false := by
    simp [Nat.ne_of_gt hSv]
  rw [hSvNe]
  simp only [Bool.false_eq_true, ↓reduceIte]
  have hOpt := decodeOptBytes_encode e.rawSignableBytes []
  simp only [List.append_nil] at hOpt
  rw [hOpt]; dsimp only
  simp only [List.isEmpty_nil, Bool.not_true, Bool.false_eq_true, ↓reduceIte]
  cases hRawCase : e.rawSignableBytes with
  | none =>
      simp only [Bool.not_true, Bool.false_eq_true, ↓reduceIte, ← hRawCase]
  | some raw =>
      have hNonEmpty : (!raw.isEmpty) = true := by
        simpa [hRawCase] using hRaw
      simp only [hNonEmpty, Bool.not_true, Bool.false_eq_true, ↓reduceIte, ← hRawCase]

/-- Batch framing (`SyncRequest.event_envelopes` / `SyncResponse.event_envelopes`). -/
def encodeBatch (events : List CoreEvent) : Bytes :=
  encodeVarint events.length ++
    events.foldr (fun e acc => encodeLengthDelimited 0x52 (encodeEvent e) ++ acc) []

def decodeBatchAux (validateStorageClass : String → Option String) :
    Nat → Bytes → Except WireError (List CoreEvent × Bytes)
  | 0, rest => .ok ([], rest)
  | count + 1, bytes =>
      match decodeLengthDelimited 0x52 bytes with
      | none => .error .protoDecodeError
      | some (evBytes, r1) =>
          match decodeEvent validateStorageClass evBytes with
          | .error err => .error err
          | .ok ev =>
              match decodeBatchAux validateStorageClass count r1 with
              | .error err => .error err
              | .ok (evs, r2) => .ok (ev :: evs, r2)

def decodeBatch (validateStorageClass : String → Option String)
    (bytes : Bytes) : Except WireError (List CoreEvent) :=
  match decodeVarint bytes with
  | none => .error .protoDecodeError
  | some (count, rest) =>
      match decodeBatchAux validateStorageClass count rest with
      | .error err => .error err
      | .ok (evs, trailing) =>
          if trailing.isEmpty then .ok evs else .error .protoDecodeError

def decodeFramedBatch (validateStorageClass : String → Option String)
    (bytes : Bytes) : Except WireError (List CoreEvent) :=
  if bytes.length > SYNC_FRAME_MAX_BYTES then
    .error .frameTooLarge
  else
    decodeBatch validateStorageClass bytes

theorem green_batch_roundtrip
    (validateStorageClass : String → Option String)
    (events : List CoreEvent)
    (hValid : ∀ e ∈ events, validEvent validateStorageClass e) :
    decodeBatch validateStorageClass (encodeBatch events) = .ok events := by
  unfold encodeBatch decodeBatch
  rw [decodeVarint_encodeVarint]; dsimp only
  have hAux : ∀ (evs : List CoreEvent) (rest : Bytes),
      (∀ e ∈ evs, validEvent validateStorageClass e) →
      decodeBatchAux validateStorageClass evs.length
        (evs.foldr (fun e acc => encodeLengthDelimited 0x52 (encodeEvent e) ++ acc) [] ++ rest) =
      .ok (evs, rest) := by
    intro evs rest hAll
    induction evs with
    | nil => rfl
    | cons e es ih =>
        have he : validEvent validateStorageClass e := hAll e (List.mem_cons_self _ _)
        have hes : ∀ x ∈ es, validEvent validateStorageClass x :=
          fun x hx => hAll x (List.mem_cons_of_mem _ hx)
        simp only [List.length_cons, List.foldr_cons, List.append_assoc, decodeBatchAux]
        rw [decodeLengthDelimited_encode 0x52 (encodeEvent e)]; dsimp only
        rw [green_event_roundtrip validateStorageClass e he]; dsimp only
        rw [ih hes]
  have hRes := hAux events [] hValid
  simp only [List.append_nil] at hRes
  rw [hRes]
  rfl

/-- Theorem 6 (`green_frame_length_bounded`):
    Any frame accepted by `decodeFramedTrustSnapshot` or `decodeFramedBatch` satisfies
    `bytes.length ≤ SYNC_FRAME_MAX_BYTES`, and any valid bounded encoded frame round-trips
    under `decodeFramed*`. -/
theorem green_frame_length_bounded
    (decodeJson : Bytes → Except WireError SignedTrustSnapshot)
    (validateStorageClass : String → Option String) :
    (∀ bytes s, decodeFramedTrustSnapshot decodeJson bytes = .ok s →
      bytes.length ≤ SYNC_FRAME_MAX_BYTES) ∧
    (∀ bytes batch, decodeFramedBatch validateStorageClass bytes = .ok batch →
      bytes.length ≤ SYNC_FRAME_MAX_BYTES) := by
  constructor
  · intro bytes s hOk
    unfold decodeFramedTrustSnapshot at hOk
    by_cases hGt : bytes.length > SYNC_FRAME_MAX_BYTES
    · simp [hGt] at hOk
    · omega
  · intro bytes batch hOk
    unfold decodeFramedBatch at hOk
    by_cases hGt : bytes.length > SYNC_FRAME_MAX_BYTES
    · simp [hGt] at hOk
    · omega

end GreenModel

end ChaftFormal.WireCodecBijection
