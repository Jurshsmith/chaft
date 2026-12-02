/-
  MediaChunkAlgebra.lean
  ----------------------
  Formal algebraic model of `storage/media/src/lib.rs` (STO-03):
    - Exact constants: `BLOB_FILE_MAX_BYTES`, `BLOB_MANIFEST_MAX_BYTES`,
      `BLOB_CHUNK_FILE_MAX_BYTES`, `BLOB_DESCRIPTOR_MAX_CHUNKS`, `BLOB_STORE_PATH_MAX_BYTES`
    - `BlobDescriptor`, `BlobAvailability`
    - `CurrentModel.validateDescriptor`, `CurrentModel.availabilityFromDiskChunks`,
      `CurrentModel.validateBlobAvailability`
    - `TargetModel` bounded manifest & chunk-index-aware validation predicates for Wave 2/3.
-/

namespace ChaftFormal.MediaChunkAlgebra

/-- Maximum single-file blob size: `(128 * 1024 * 1024) + 1024 = 134,218,752` bytes. -/
def BLOB_FILE_MAX_BYTES : Nat := (128 * 1024 * 1024) + 1024

/-- Maximum serialized manifest JSON size: `1024 * 1024 = 1,048,576` bytes. -/
def BLOB_MANIFEST_MAX_BYTES : Nat := 1024 * 1024

/-- Maximum single chunk size: `16 * 1024 * 1024 = 16,777,216` bytes. -/
def BLOB_CHUNK_FILE_MAX_BYTES : Nat := 16 * 1024 * 1024

/-- Maximum chunk entries in a `BlobDescriptor`: `16 * 1024 = 16,384`. -/
def BLOB_DESCRIPTOR_MAX_CHUNKS : Nat := 16 * 1024

/-- Maximum blob store path bytes: `64 * 1024 = 65,536`. -/
def BLOB_STORE_PATH_MAX_BYTES : Nat := 64 * 1024

/-- Minimum JSON bytes per chunk hash element in `chunk_hashes`: `"<64 hex chars>",` = 67 bytes. -/
def MIN_JSON_CHUNK_HASH_BYTES : Nat := 67

/-- Minimum JSON wrapper overhead for `BlobDescriptor` (`{"hash":"...","byte_len":...,"chunk_size":...,"chunk_hashes":[]}`). -/
def MIN_MANIFEST_JSON_OVERHEAD_BYTES : Nat := 112

/-- `BlobDescriptor` mirroring `storage/media/src/lib.rs:58-63`. -/
structure BlobDescriptor where
  hash : String
  byteLen : Nat
  chunkSize : Nat
  chunkHashes : List String
  deriving DecidableEq, Repr

/-- `BlobAvailability` mirroring `storage/media/src/lib.rs:66-72`. -/
structure BlobAvailability where
  hash : String
  hasWholeBlob : Bool
  descriptor : Option BlobDescriptor
  availableChunkHashes : List String
  missingChunkHashes : List String
  deriving DecidableEq, Repr

/-- Lowercase hex character check matching `validate_hash` (`b'0'..=b'9' | b'a'..=b'f'`). -/
def isLowerHexChar (c : Char) : Bool :=
  ('0' ≤ c && c ≤ '9') || ('a' ≤ c && c ≤ 'f')

/-- Faithful model of `validate_hash` (`storage/media/src/lib.rs:668-678`). -/
def isValidHash (hash : String) : Bool :=
  hash.length == 64 && hash.toList.all isLowerHexChar

/-- Canonical all-zero 64-char hex digest. -/
def zeroHash64 : String :=
  String.mk (List.replicate 64 '0')

/-- Proof that `zeroHash64` passes `isValidHash`. -/
theorem zeroHash64_valid : isValidHash zeroHash64 = true := by
  decide

/-- Count occurrences of `target` in a list of chunk hashes (`count_chunk_hashes`). -/
def countHashOccurrences (hashes : List String) (target : String) : Nat :=
  hashes.foldl (fun acc h => if h == target then acc + 1 else acc) 0

/-- Lower bound on `serde_json::to_vec(&descriptor).len()` for any `BlobDescriptor`. -/
def minManifestJsonBytes (d : BlobDescriptor) : Nat :=
  MIN_MANIFEST_JSON_OVERHEAD_BYTES + d.chunkHashes.length * MIN_JSON_CHUNK_HASH_BYTES

namespace CurrentModel

/-- Exact Lean model of `expected_chunk_count` (`storage/media/src/lib.rs:824-839`). -/
def expectedChunkCount (byteLen chunkSize : Nat) : Option Nat :=
  if chunkSize == 0 || chunkSize > BLOB_CHUNK_FILE_MAX_BYTES then
    none
  else
    let chunks := if byteLen == 0 then 0 else ((byteLen - 1) / chunkSize) + 1
    if chunks > BLOB_DESCRIPTOR_MAX_CHUNKS then
      none
    else
      some chunks

/-- Exact Lean model of `validate_descriptor` (`storage/media/src/lib.rs:680-690`).
    Notice: does NOT bound `d.byteLen <= BLOB_FILE_MAX_BYTES` and does NOT bound
    serialized manifest size `<= BLOB_MANIFEST_MAX_BYTES`. -/
def validateDescriptor (d : BlobDescriptor) : Bool :=
  isValidHash d.hash &&
  (expectedChunkCount d.byteLen d.chunkSize == some d.chunkHashes.length) &&
  d.chunkHashes.all isValidHash

/-- Exact Lean model of `expected_chunk_byte_len` (`storage/media/src/lib.rs:692-713`),
    assuming `validateDescriptor d = true` and `chunkIndex < d.chunkHashes.length`. -/
def expectedChunkByteLen (d : BlobDescriptor) (chunkIndex : Nat) : Option Nat :=
  if !validateDescriptor d || chunkIndex ≥ d.chunkHashes.length then
    none
  else if chunkIndex + 1 < d.chunkHashes.length then
    some d.chunkSize
  else
    let consumedBefore := chunkIndex * d.chunkSize
    if d.byteLen < consumedBefore then none
    else some (d.byteLen - consumedBefore)

/-- Helper indexing `chunkHashes` alongside their indices to model `BlobStore::availability`. -/
def classifyChunksAux
    (d : BlobDescriptor)
    (storedChunkLen : String → Option Nat)
    (idx : Nat) : List String → List String × List String
  | [] => ([], [])
  | h :: rest =>
      let (availRest, missRest) := classifyChunksAux d storedChunkLen (idx + 1) rest
      let isPresentExpected :=
        match storedChunkLen h, expectedChunkByteLen d idx with
        | some actualLen, some expLen => actualLen == expLen
        | _, _ => false
      if isPresentExpected then
        (h :: availRest, missRest)
      else
        (availRest, h :: missRest)

/-- Exact Lean model of `BlobStore::availability` (`storage/media/src/lib.rs:334-366`)
    when `has_whole_blob = false` and `get_manifest` returns `some d`. -/
def availabilityFromDiskChunks
    (d : BlobDescriptor)
    (storedChunkLen : String → Option Nat) : BlobAvailability :=
  let (avail, miss) := classifyChunksAux d storedChunkLen 0 d.chunkHashes
  { hash := d.hash
    hasWholeBlob := false
    descriptor := some d
    availableChunkHashes := avail
    missingChunkHashes := miss }

/-- Exact Lean model of `validate_blob_availability` (`storage/media/src/lib.rs:590-637`).
    In particular, for every hash `h` in `availableChunkHashes`:
    it requires `missingCount h == 0` AND `availableCount h + missingCount h <= expectedCount h`,
    which rejects any `BlobAvailability` where a repeated hash appears once in `available`
    (e.g. full chunk) and once in `missing` (e.g. uneven tail chunk). -/
def validateBlobAvailability (a : BlobAvailability) : Bool :=
  if !isValidHash a.hash then
    false
  else
    match a.descriptor with
    | none => a.availableChunkHashes.isEmpty && a.missingChunkHashes.isEmpty
    | some d =>
        if !validateDescriptor d || d.hash != a.hash then
          false
        else if !a.availableChunkHashes.all isValidHash || !a.missingChunkHashes.all isValidHash then
          false
        else
          let availOk := a.availableChunkHashes.all (fun h =>
            let exp := countHashOccurrences d.chunkHashes h
            let av := countHashOccurrences a.availableChunkHashes h
            let ms := countHashOccurrences a.missingChunkHashes h
            exp > 0 && ms == 0 && av + ms ≤ exp)
          let missOk := a.missingChunkHashes.all (fun h =>
            let exp := countHashOccurrences d.chunkHashes h
            let ms := countHashOccurrences a.missingChunkHashes h
            exp > 0 && ms ≤ exp)
          let expOk := d.chunkHashes.all (fun h =>
            let exp := countHashOccurrences d.chunkHashes h
            let av := countHashOccurrences a.availableChunkHashes h
            let ms := countHashOccurrences a.missingChunkHashes h
            av + ms == exp)
          availOk && missOk && expOk

end CurrentModel

namespace TargetModel

/-- Target descriptor validation enforcing `byteLen <= BLOB_FILE_MAX_BYTES` and
    bounded manifest JSON size `<= BLOB_MANIFEST_MAX_BYTES`. -/
def validateDescriptorBounded (d : BlobDescriptor) : Bool :=
  CurrentModel.validateDescriptor d &&
  d.byteLen ≤ BLOB_FILE_MAX_BYTES &&
  minManifestJsonBytes d ≤ BLOB_MANIFEST_MAX_BYTES

end TargetModel

end ChaftFormal.MediaChunkAlgebra
