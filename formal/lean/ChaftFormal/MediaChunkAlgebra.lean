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

namespace GreenModel

/-- Reconciled maximum chunk count in a `BlobDescriptor`: `8 * 1024 = 8,192`.
    Matches `storage/media/src/lib.rs` (`BLOB_DESCRIPTOR_MAX_CHUNKS`). -/
def BLOB_DESCRIPTOR_MAX_CHUNKS : Nat := 8 * 1024

/-- Generous upper bound on JSON wrapper overhead for `BlobDescriptor`
    (`{"hash":"...","byte_len":...,"chunk_size":...,"chunk_hashes":[]}` <= 134 bytes <= 256). -/
def MAX_MANIFEST_JSON_OVERHEAD_BYTES : Nat := 256

/-- Canonical BLAKE3 digest of the empty byte slice `b""`. -/
def emptyBlobHash : String :=
  "af1349b9f5f9a1a6a0404dea36dcc9499bcb25c9adc112b7cc9a93cae41f3262"

theorem emptyBlobHash_valid : isValidHash emptyBlobHash = true := by
  decide

/-- Valid chunk count predicate under the Green model. -/
def validChunkCount (c : Nat) : Prop :=
  c ≤ BLOB_DESCRIPTOR_MAX_CHUNKS

/-- Upper bound on compact `serde_json::to_vec` size for a descriptor with `c` chunks. -/
def maxManifestBytes (c : Nat) : Nat :=
  MAX_MANIFEST_JSON_OVERHEAD_BYTES + c * MIN_JSON_CHUNK_HASH_BYTES

/-- Proof 1: Any valid chunk count produces a manifest guaranteed to fit inside `BLOB_MANIFEST_MAX_BYTES`. -/
theorem green_manifest_fits_cap (c : Nat) (hc : validChunkCount c) :
    maxManifestBytes c ≤ BLOB_MANIFEST_MAX_BYTES := by
  unfold validChunkCount BLOB_DESCRIPTOR_MAX_CHUNKS at hc
  unfold maxManifestBytes MAX_MANIFEST_JSON_OVERHEAD_BYTES MIN_JSON_CHUNK_HASH_BYTES
    BLOB_MANIFEST_MAX_BYTES
  omega

/-- Green `expected_chunk_count` enforcing `byteLen ≤ BLOB_FILE_MAX_BYTES`,
    `1 ≤ chunkSize ≤ BLOB_CHUNK_FILE_MAX_BYTES`, and `chunks ≤ BLOB_DESCRIPTOR_MAX_CHUNKS`. -/
def expectedChunkCount (byteLen chunkSize : Nat) : Option Nat :=
  if byteLen > BLOB_FILE_MAX_BYTES || chunkSize == 0 || chunkSize > BLOB_CHUNK_FILE_MAX_BYTES then
    none
  else
    let chunks := if byteLen == 0 then 0 else ((byteLen - 1) / chunkSize) + 1
    if chunks > BLOB_DESCRIPTOR_MAX_CHUNKS then
      none
    else
      some chunks

/-- Helper returning `true` iff no non-final element in `hashes` equals `lastHash`. -/
def allPrefixDistinctFromLast (lastHash : String) : List String → Bool
  | [] => true
  | [_] => true
  | h :: rest => (h != lastHash) && allPrefixDistinctFromLast lastHash rest

/-- Rejects descriptors where the final shorter tail chunk shares a hash with any full prefix chunk. -/
def hasDuplicateWithDiffLen (d : BlobDescriptor) : Bool :=
  match d.chunkHashes.getLast? with
  | none => false
  | some lastHash =>
      if d.chunkHashes.length ≤ 1 || d.chunkSize == 0 || d.byteLen % d.chunkSize == 0 then
        false
      else
        !allPrefixDistinctFromLast lastHash d.chunkHashes

/-- Green `validate_descriptor` enforcing file cap, 0-byte empty hash, chunk count, valid hashes,
    and no duplicate chunk hash across differing expected chunk lengths. -/
def validateDescriptor (d : BlobDescriptor) : Bool :=
  isValidHash d.hash &&
  decide (d.byteLen ≤ BLOB_FILE_MAX_BYTES) &&
  (if d.byteLen == 0 then d.hash == emptyBlobHash else true) &&
  (expectedChunkCount d.byteLen d.chunkSize == some d.chunkHashes.length) &&
  d.chunkHashes.all isValidHash &&
  !hasDuplicateWithDiffLen d

/-- Proof 2: Any descriptor accepted by `GreenModel.validateDescriptor` fits within `BLOB_FILE_MAX_BYTES`. -/
theorem green_reassembled_fits_file_cap (d : BlobDescriptor) (h : validateDescriptor d = true) :
    d.byteLen ≤ BLOB_FILE_MAX_BYTES := by
  unfold validateDescriptor at h
  simp only [Bool.and_eq_true, decide_eq_true_eq] at h
  exact h.1.1.1.1.2

/-- Exact expected byte length of chunk `idx` for descriptor `d`. -/
def expectedChunkLen (d : BlobDescriptor) (idx : Nat) : Nat :=
  if idx + 1 < d.chunkHashes.length then
    d.chunkSize
  else if idx < d.chunkHashes.length then
    d.byteLen - idx * d.chunkSize
  else
    0

/-- Recursive sum of `expectedChunkLen d i` over `i ∈ [0, n)`. -/
def sumExpectedChunkLen (d : BlobDescriptor) : Nat → Nat
  | 0 => 0
  | n + 1 => sumExpectedChunkLen d n + expectedChunkLen d n

private theorem foldl_add_expectedChunkLen (d : BlobDescriptor) :
    ∀ (n init : Nat),
      (List.range n).foldl (fun acc i => acc + expectedChunkLen d i) init =
        init + sumExpectedChunkLen d n
  | 0, init => by simp [sumExpectedChunkLen]
  | n + 1, init => by
      rw [List.range_succ, List.foldl_append, foldl_add_expectedChunkLen d n init]
      simp [sumExpectedChunkLen, Nat.add_assoc]

/-- Sum of `expectedChunkLen` across `0..d.chunkHashes.length` using `List.range`. -/
def totalExpectedChunkBytes (d : BlobDescriptor) : Nat :=
  (List.range d.chunkHashes.length).foldl (fun acc i => acc + expectedChunkLen d i) 0

private theorem sumExpectedChunkLen_prefix (d : BlobDescriptor) :
    ∀ (m : Nat), m < d.chunkHashes.length →
      sumExpectedChunkLen d m = m * d.chunkSize
  | 0, _ => by simp [sumExpectedChunkLen]
  | m + 1, hm => by
      have hm0 : m < d.chunkHashes.length := by omega
      rw [sumExpectedChunkLen, sumExpectedChunkLen_prefix d m hm0]
      have hLen : expectedChunkLen d m = d.chunkSize := by
        unfold expectedChunkLen
        simp [hm]
      rw [hLen, Nat.succ_mul]

private theorem validateDescriptor_chunkCount (d : BlobDescriptor) (h : validateDescriptor d = true) :
    expectedChunkCount d.byteLen d.chunkSize = some d.chunkHashes.length := by
  unfold validateDescriptor at h
  simp only [Bool.and_eq_true, beq_iff_eq] at h
  exact h.1.1.2

private theorem validateDescriptor_chunkHashes_all_valid
    (d : BlobDescriptor) (h : validateDescriptor d = true) :
    d.chunkHashes.all isValidHash = true := by
  unfold validateDescriptor at h
  simp only [Bool.and_eq_true] at h
  exact h.1.2

private theorem validateDescriptor_noDupDiffLen
    (d : BlobDescriptor) (h : validateDescriptor d = true) :
    hasDuplicateWithDiffLen d = false := by
  unfold validateDescriptor at h
  simp only [Bool.and_eq_true, Bool.not_eq_true'] at h
  exact h.2

/-- Proof 3: Exact sum of `expectedChunkLen` across `0..d.chunkHashes.length` equals `d.byteLen`. -/
theorem green_chunk_sum_identity (d : BlobDescriptor) (h : validateDescriptor d = true) :
    totalExpectedChunkBytes d = d.byteLen := by
  unfold totalExpectedChunkBytes
  rw [foldl_add_expectedChunkLen, Nat.zero_add]
  have hExp := validateDescriptor_chunkCount d h
  unfold expectedChunkCount at hExp
  split at hExp
  · cases hExp
  · rename_i hBounds
    simp only [Bool.or_eq_true, decide_eq_true_eq, beq_iff_eq, not_or] at hBounds
    obtain ⟨⟨_, hCsPos⟩, _⟩ := hBounds
    by_cases hZero : d.byteLen = 0
    · simp only [hZero, beq_self_eq_true, ↓reduceIte] at hExp
      split at hExp
      · cases hExp
      · injection hExp with hChunksEq
        rw [← hChunksEq, sumExpectedChunkLen, hZero]
    · simp only [hZero, beq_iff_eq, ↓reduceIte] at hExp
      split at hExp
      · cases hExp
      · injection hExp with hChunksEq
        let k := (d.byteLen - 1) / d.chunkSize
        have hk : d.chunkHashes.length = k + 1 := hChunksEq.symm
        rw [hk, sumExpectedChunkLen]
        have hkLt : k < d.chunkHashes.length := by omega
        rw [sumExpectedChunkLen_prefix d k hkLt]
        have hLast : expectedChunkLen d k = d.byteLen - k * d.chunkSize := by
          unfold expectedChunkLen
          have hNotLt : ¬ (k + 1 < d.chunkHashes.length) := by omega
          simp [hNotLt, hkLt]
        rw [hLast]
        have hMulLe : k * d.chunkSize ≤ d.byteLen - 1 := by
          dsimp [k]
          exact Nat.div_mul_le_self (d.byteLen - 1) d.chunkSize
        omega

/-- Per-index chunk classification helper for `GreenModel.availability`. -/
def classifyChunks
    (d : BlobDescriptor)
    (onDisk : String → Option Nat)
    (idx : Nat) : List String → List String × List String
  | [] => ([], [])
  | h :: rest =>
      let (availRest, missRest) := classifyChunks d onDisk (idx + 1) rest
      let isPresent :=
        match onDisk h with
        | some actualLen => actualLen == expectedChunkLen d idx
        | none => false
      if isPresent then
        (h :: availRest, missRest)
      else
        (availRest, h :: missRest)

/-- Green `BlobStore::availability` model. -/
def availability (d : BlobDescriptor) (onDisk : String → Option Nat) : BlobAvailability :=
  let (avail, miss) := classifyChunks d onDisk 0 d.chunkHashes
  { hash := d.hash
    hasWholeBlob := false
    descriptor := some d
    availableChunkHashes := avail
    missingChunkHashes := miss }

/-- Green `validate_blob_availability` using `GreenModel.validateDescriptor`. -/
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

private theorem foldl_count_init (hashes : List String) (target : String) (init : Nat) :
    hashes.foldl (fun acc h => if h == target then acc + 1 else acc) init =
      init + countHashOccurrences hashes target := by
  induction hashes generalizing init with
  | nil => simp [countHashOccurrences]
  | cons a rest ih =>
      simp only [countHashOccurrences, List.foldl_cons]
      rw [ih (init := if a == target then init + 1 else init),
        ih (init := if a == target then 1 else 0)]
      cases (a == target) <;> simp <;> omega

private theorem countHashOccurrences_cons (a : String) (l : List String) (target : String) :
    countHashOccurrences (a :: l) target =
      (if a == target then 1 else 0) + countHashOccurrences l target := by
  unfold countHashOccurrences
  simp only [List.foldl_cons]
  rw [foldl_count_init]
  cases (a == target) <;> simp [countHashOccurrences]

private theorem countHashOccurrences_pos_iff_mem (l : List String) (target : String) :
    countHashOccurrences l target > 0 ↔ target ∈ l := by
  induction l with
  | nil => simp [countHashOccurrences]
  | cons a rest ih =>
      rw [countHashOccurrences_cons]
      by_cases hEq : a = target
      · subst hEq
        simp only [beq_self_eq_true, ↓reduceIte, List.mem_cons, true_or, iff_true]
        omega
      · have hBeq : (a == target) = false := beq_false_of_ne hEq
        simp only [hBeq, Bool.false_eq_true, ↓reduceIte, Nat.zero_add, List.mem_cons]
        rw [ih]
        exact ⟨Or.inr, fun hMem => hMem.elim (fun h => absurd h.symm hEq) id⟩

private theorem classifyChunks_count_sum
    (d : BlobDescriptor) (onDisk : String → Option Nat)
    (l : List String) (idx : Nat) (t : String) :
    countHashOccurrences (classifyChunks d onDisk idx l).1 t +
      countHashOccurrences (classifyChunks d onDisk idx l).2 t =
      countHashOccurrences l t := by
  induction l generalizing idx with
  | nil => simp [classifyChunks, countHashOccurrences]
  | cons a rest ih =>
      simp only [classifyChunks]
      have hRest := ih (idx + 1)
      cases hMatch : (match onDisk a with
        | some actualLen => actualLen == expectedChunkLen d idx
        | none => false)
      · simp only [Bool.false_eq_true, ↓reduceIte]
        rw [countHashOccurrences_cons, countHashOccurrences_cons a rest t]
        omega
      · simp only [↓reduceIte]
        rw [countHashOccurrences_cons, countHashOccurrences_cons a rest t]
        omega

private theorem classifyChunks_mem_fst
    (d : BlobDescriptor) (onDisk : String → Option Nat)
    (l : List String) (idx : Nat) {t : String} :
    t ∈ (classifyChunks d onDisk idx l).1 → t ∈ l := by
  induction l generalizing idx with
  | nil => simp [classifyChunks]
  | cons a rest ih =>
      simp only [classifyChunks]
      cases (match onDisk a with
        | some actualLen => actualLen == expectedChunkLen d idx
        | none => false)
      · simp only [Bool.false_eq_true, ↓reduceIte, List.mem_cons]
        intro hMem
        exact Or.inr (ih (idx + 1) hMem)
      · simp only [↓reduceIte, List.mem_cons]
        rintro (rfl | hMem)
        · exact Or.inl rfl
        · exact Or.inr (ih (idx + 1) hMem)

private theorem classifyChunks_mem_snd
    (d : BlobDescriptor) (onDisk : String → Option Nat)
    (l : List String) (idx : Nat) {t : String} :
    t ∈ (classifyChunks d onDisk idx l).2 → t ∈ l := by
  induction l generalizing idx with
  | nil => simp [classifyChunks]
  | cons a rest ih =>
      simp only [classifyChunks]
      cases (match onDisk a with
        | some actualLen => actualLen == expectedChunkLen d idx
        | none => false)
      · simp only [Bool.false_eq_true, ↓reduceIte, List.mem_cons]
        rintro (rfl | hMem)
        · exact Or.inl rfl
        · exact Or.inr (ih (idx + 1) hMem)
      · simp only [↓reduceIte, List.mem_cons]
        intro hMem
        exact Or.inr (ih (idx + 1) hMem)

private theorem allPrefixDistinctFromLast_spec
    (lastHash : String) (l : List String)
    (hAll : allPrefixDistinctFromLast lastHash l = true) :
    ∀ (i : Nat) (hi : i + 1 < l.length), l[i] ≠ lastHash := by
  induction l with
  | nil =>
      intro i hi
      simp at hi
  | cons a rest ih =>
      cases rest with
      | nil =>
          intro i hi
          simp at hi
      | cons b rest' =>
          simp only [allPrefixDistinctFromLast, Bool.and_eq_true, bne_iff_ne] at hAll
          intro i hi
          cases i with
          | zero => exact hAll.1
          | succ j =>
              have hj : j + 1 < (b :: rest').length := by
                simp only [List.length_cons] at hi ⊢
                omega
              exact ih hAll.2 j hj

private theorem getLast?_eq_some_of_pos (l : List String) (h : l.length > 0) :
    ∃ x, l.getLast? = some x ∧ l[l.length - 1]'(Nat.sub_lt h Nat.zero_lt_one) = x := by
  induction l with
  | nil => simp at h
  | cons a rest ih =>
      cases rest with
      | nil => exact ⟨a, rfl, rfl⟩
      | cons b rest' =>
          have hRest : (b :: rest').length > 0 := by simp
          obtain ⟨x, hLast, hIdx⟩ := ih hRest
          refine ⟨x, ?_, ?_⟩
          · simpa [List.getLast?] using hLast
          · simpa [List.length_cons] using hIdx

private theorem mod_eq_zero_last_chunk_len (d : BlobDescriptor) (h : validateDescriptor d = true)
    (hMod : d.byteLen % d.chunkSize = 0) (hPos : d.byteLen > 0) :
    expectedChunkLen d (d.chunkHashes.length - 1) = d.chunkSize := by
  have hExp := validateDescriptor_chunkCount d h
  unfold expectedChunkCount at hExp
  split at hExp
  · cases hExp
  · rename_i hBounds
    simp only [Bool.or_eq_true, decide_eq_true_eq, beq_iff_eq, not_or] at hBounds
    obtain ⟨⟨_, hCsPos⟩, _⟩ := hBounds
    have hZeroB : (d.byteLen == 0) = false := beq_false_of_ne (Nat.ne_of_gt hPos)
    simp only [hZeroB, Bool.false_eq_true, ↓reduceIte] at hExp
    split at hExp
    · cases hExp
    · injection hExp with hChunksEq
      have hLenEq : d.chunkHashes.length = ((d.byteLen - 1) / d.chunkSize) + 1 := hChunksEq.symm
      have hCsPosGt : d.chunkSize > 0 := Nat.pos_of_ne_zero hCsPos
      have hDiv : ∃ q, d.byteLen = d.chunkSize * q ∧ q ≥ 1 := by
        refine ⟨d.byteLen / d.chunkSize, ?_, ?_⟩
        · have := Nat.div_add_mod d.byteLen d.chunkSize
          omega
        · by_cases hq0 : d.byteLen / d.chunkSize = 0
          · exfalso
            have := Nat.div_add_mod d.byteLen d.chunkSize
            rw [hq0, hMod] at this
            simp at this
            omega
          · exact Nat.pos_of_ne_zero hq0
      rcases hDiv with ⟨q, hByteEq, hq⟩
      have hSub : d.byteLen - 1 = d.chunkSize * (q - 1) + (d.chunkSize - 1) := by
        rw [hByteEq]
        cases q with
        | zero => omega
        | succ q' =>
            simp only [Nat.add_sub_cancel]
            rw [Nat.mul_succ]
            omega
      have hDivPred : (d.byteLen - 1) / d.chunkSize = q - 1 := by
        rw [hSub, Nat.add_comm, Nat.mul_comm]
        rw [Nat.add_mul_div_right _ _ hCsPosGt, Nat.div_eq_of_lt (by omega), Nat.zero_add]
      have hLenQ : d.chunkHashes.length = q := by omega
      unfold expectedChunkLen
      have hNotLt : ¬ ((d.chunkHashes.length - 1) + 1 < d.chunkHashes.length) := by omega
      have hLt : d.chunkHashes.length - 1 < d.chunkHashes.length := by omega
      simp only [hNotLt, ↓reduceIte, hLt]
      rw [hLenQ, hByteEq]
      cases q with
      | zero => omega
      | succ q' =>
          simp only [Nat.add_sub_cancel, Nat.mul_succ]
          rw [Nat.mul_comm d.chunkSize q']
          omega

private theorem same_hash_same_expectedChunkLen
    (d : BlobDescriptor) (h : validateDescriptor d = true)
    {i j : Nat} (hi : i < d.chunkHashes.length) (hj : j < d.chunkHashes.length)
    (hSame : d.chunkHashes[i] = d.chunkHashes[j]) :
    expectedChunkLen d i = expectedChunkLen d j := by
  by_cases hZero : d.byteLen = 0
  · have hExp := validateDescriptor_chunkCount d h
    unfold expectedChunkCount at hExp
    simp [hZero] at hExp
    omega
  · have hBytePos : d.byteLen > 0 := Nat.pos_of_ne_zero hZero
    by_cases hMod : d.byteLen % d.chunkSize = 0
    · have hLast := mod_eq_zero_last_chunk_len d h hMod hBytePos
      have hAll : ∀ (k : Nat), k < d.chunkHashes.length → expectedChunkLen d k = d.chunkSize := by
        intro k hk
        by_cases hkLast : k + 1 < d.chunkHashes.length
        · unfold expectedChunkLen
          simp [hkLast]
        · have hkEq : k = d.chunkHashes.length - 1 := by omega
          rw [hkEq]
          exact hLast
      rw [hAll i hi, hAll j hj]
    · by_cases hiLast : i + 1 < d.chunkHashes.length <;> by_cases hjLast : j + 1 < d.chunkHashes.length
      · unfold expectedChunkLen
        simp [hiLast, hjLast]
      · have hjEq : j = d.chunkHashes.length - 1 := by omega
        have hNoDup := validateDescriptor_noDupDiffLen d h
        unfold hasDuplicateWithDiffLen at hNoDup
        obtain ⟨lastHash, hGetLast, hLastIdx⟩ := getLast?_eq_some_of_pos d.chunkHashes (by omega)
        rw [hGetLast] at hNoDup
        have hExp := validateDescriptor_chunkCount d h
        unfold expectedChunkCount at hExp
        split at hExp
        · cases hExp
        · rename_i hBounds
          simp only [Bool.or_eq_true, decide_eq_true_eq, beq_iff_eq, not_or] at hBounds
          have hCsNe : d.chunkSize ≠ 0 := hBounds.1.2
          have hNotLe : ¬ (d.chunkHashes.length ≤ 1) := by omega
          have hCondFalse :
              (decide (d.chunkHashes.length ≤ 1) || d.chunkSize == 0 ||
                d.byteLen % d.chunkSize == 0) = false := by
            simp [hNotLe, hCsNe, hMod]
          simp only [hCondFalse, Bool.false_eq_true, ↓reduceIte, Bool.not_eq_false'] at hNoDup
          have hNe := allPrefixDistinctFromLast_spec lastHash d.chunkHashes hNoDup i hiLast
          exfalso
          apply hNe
          subst hjEq
          rw [hSame, hLastIdx]
      · have hiEq : i = d.chunkHashes.length - 1 := by omega
        have hNoDup := validateDescriptor_noDupDiffLen d h
        unfold hasDuplicateWithDiffLen at hNoDup
        obtain ⟨lastHash, hGetLast, hLastIdx⟩ := getLast?_eq_some_of_pos d.chunkHashes (by omega)
        rw [hGetLast] at hNoDup
        have hExp := validateDescriptor_chunkCount d h
        unfold expectedChunkCount at hExp
        split at hExp
        · cases hExp
        · rename_i hBounds
          simp only [Bool.or_eq_true, decide_eq_true_eq, beq_iff_eq, not_or] at hBounds
          have hCsNe : d.chunkSize ≠ 0 := hBounds.1.2
          have hNotLe : ¬ (d.chunkHashes.length ≤ 1) := by omega
          have hCondFalse :
              (decide (d.chunkHashes.length ≤ 1) || d.chunkSize == 0 ||
                d.byteLen % d.chunkSize == 0) = false := by
            simp [hNotLe, hCsNe, hMod]
          simp only [hCondFalse, Bool.false_eq_true, ↓reduceIte, Bool.not_eq_false'] at hNoDup
          have hNe := allPrefixDistinctFromLast_spec lastHash d.chunkHashes hNoDup j hjLast
          exfalso
          apply hNe
          subst hiEq
          rw [← hSame, hLastIdx]
      · have hij : i = j := by omega
        subst hij
        rfl

private theorem classifyChunks_mem_fst_exists_idx
    (d : BlobDescriptor) (onDisk : String → Option Nat)
    (l : List String) (idx : Nat) {t : String}
    (hMem : t ∈ (classifyChunks d onDisk idx l).1) :
    ∃ (k : Nat) (hk : k < l.length), l[k] = t ∧
      (match onDisk t with
        | some actualLen => actualLen == expectedChunkLen d (idx + k)
        | none => false) = true := by
  induction l generalizing idx with
  | nil => simp [classifyChunks] at hMem
  | cons a rest ih =>
      simp only [classifyChunks] at hMem
      cases hMatch : (match onDisk a with
        | some actualLen => actualLen == expectedChunkLen d idx
        | none => false)
      · simp only [hMatch, Bool.false_eq_true, ↓reduceIte] at hMem
        obtain ⟨k, hk, hEq, hPres⟩ := ih (idx + 1) hMem
        have hAdd : idx + (k + 1) = (idx + 1) + k := by omega
        refine ⟨k + 1, by simp [hk], hEq, ?_⟩
        rw [hAdd]
        exact hPres
      · simp only [hMatch, ↓reduceIte, List.mem_cons] at hMem
        rcases hMem with rfl | hMem
        · refine ⟨0, by simp, rfl, ?_⟩
          simpa using hMatch
        · obtain ⟨k, hk, hEq, hPres⟩ := ih (idx + 1) hMem
          have hAdd : idx + (k + 1) = (idx + 1) + k := by omega
          refine ⟨k + 1, by simp [hk], hEq, ?_⟩
          rw [hAdd]
          exact hPres

private theorem classifyChunks_all_present_imp_miss_zero
    (d : BlobDescriptor) (onDisk : String → Option Nat)
    (l : List String) (idx : Nat) (t : String)
    (hAll : ∀ (k : Nat) (hk : k < l.length), l[k] = t →
      (match onDisk t with
        | some actualLen => actualLen == expectedChunkLen d (idx + k)
        | none => false) = true) :
    countHashOccurrences (classifyChunks d onDisk idx l).2 t = 0 := by
  induction l generalizing idx with
  | nil => simp [classifyChunks, countHashOccurrences]
  | cons a rest ih =>
      simp only [classifyChunks]
      have hRest : countHashOccurrences (classifyChunks d onDisk (idx + 1) rest).2 t = 0 := by
        apply ih (idx + 1)
        intro k hk hEq
        have hAdd : idx + (k + 1) = (idx + 1) + k := by omega
        rw [← hAdd]
        exact hAll (k + 1) (by simp [hk]) hEq
      by_cases hEq : a = t
      · subst hEq
        have hHead := hAll 0 (by simp) rfl
        simp only [Nat.add_zero] at hHead
        simp [hHead, hRest]
      · cases hMatch : (match onDisk a with
          | some actualLen => actualLen == expectedChunkLen d idx
          | none => false)
        · simp only [Bool.false_eq_true, ↓reduceIte]
          rw [countHashOccurrences_cons]
          have hBeq : (a == t) = false := beq_false_of_ne hEq
          simp [hBeq, hRest]
        · simp [hRest]

/-- Proof 4: `GreenModel.availability` ALWAYS satisfies `GreenModel.validateBlobAvailability`
    for every valid descriptor and arbitrary on-disk chunk lengths (zero contradiction). -/
theorem green_availability_always_valid
    (d : BlobDescriptor) (onDisk : String → Option Nat)
    (h : validateDescriptor d = true) :
    validateBlobAvailability (availability d onDisk) = true := by
  unfold validateBlobAvailability availability
  have hHash : isValidHash d.hash = true := by
    unfold validateDescriptor at h
    simp only [Bool.and_eq_true] at h
    exact h.1.1.1.1.1
  simp only [hHash, Bool.not_true, Bool.false_eq_true, ↓reduceIte, bne_self_eq_false,
    Bool.or_self, h, Bool.not_false]
  have hAllValid : d.chunkHashes.all isValidHash = true := validateDescriptor_chunkHashes_all_valid d h
  have hAvailValid : (classifyChunks d onDisk 0 d.chunkHashes).1.all isValidHash = true := by
    rw [List.all_eq_true]
    intro x hx
    rw [List.all_eq_true] at hAllValid
    exact hAllValid x (classifyChunks_mem_fst d onDisk d.chunkHashes 0 hx)
  have hMissValid : (classifyChunks d onDisk 0 d.chunkHashes).2.all isValidHash = true := by
    rw [List.all_eq_true]
    intro x hx
    rw [List.all_eq_true] at hAllValid
    exact hAllValid x (classifyChunks_mem_snd d onDisk d.chunkHashes 0 hx)
  simp only [hAvailValid, hMissValid, Bool.not_true, Bool.or_self, Bool.false_eq_true, ↓reduceIte,
    Bool.and_eq_true]
  refine ⟨⟨?_, ?_⟩, ?_⟩
  · rw [List.all_eq_true]
    intro t ht
    obtain ⟨i, hi, hiEq, hiPres⟩ := classifyChunks_mem_fst_exists_idx d onDisk d.chunkHashes 0 ht
    simp only [Nat.zero_add] at hiPres
    have hMissZero : countHashOccurrences (classifyChunks d onDisk 0 d.chunkHashes).2 t = 0 := by
      apply classifyChunks_all_present_imp_miss_zero
      intro k hk hkEq
      have hSameLen := same_hash_same_expectedChunkLen d h hk hi (by rw [hkEq, hiEq])
      simpa [Nat.zero_add, hSameLen] using hiPres
    have hSum := classifyChunks_count_sum d onDisk d.chunkHashes 0 t
    have hExpPos : countHashOccurrences d.chunkHashes t > 0 :=
      (countHashOccurrences_pos_iff_mem d.chunkHashes t).mpr
        (classifyChunks_mem_fst d onDisk d.chunkHashes 0 ht)
    simp only [Bool.and_eq_true, decide_eq_true_eq, beq_iff_eq]
    refine ⟨⟨hExpPos, hMissZero⟩, ?_⟩
    omega
  · rw [List.all_eq_true]
    intro t ht
    have hSum := classifyChunks_count_sum d onDisk d.chunkHashes 0 t
    have hExpPos : countHashOccurrences d.chunkHashes t > 0 :=
      (countHashOccurrences_pos_iff_mem d.chunkHashes t).mpr
        (classifyChunks_mem_snd d onDisk d.chunkHashes 0 ht)
    simp only [Bool.and_eq_true, decide_eq_true_eq]
    refine ⟨hExpPos, ?_⟩
    omega
  · rw [List.all_eq_true]
    intro t _
    have hSum := classifyChunks_count_sum d onDisk d.chunkHashes 0 t
    simp only [beq_iff_eq]
    exact hSum

/-- Deduplicating filter preserving first-seen order. -/
def dedupFilter (p : String → Bool) (seen : List String) : List String → List String
  | [] => []
  | h :: rest =>
      if !seen.contains h && p h then
        h :: dedupFilter p (h :: seen) rest
      else
        dedupFilter p seen rest

/-- Expected byte length lookup for chunk hash `h` in a validated descriptor `d`. -/
def expectedLenForHash (d : BlobDescriptor) (h : String) : Option Nat :=
  match d.chunkHashes.findIdx? (fun x => x == h) with
  | some idx => some (expectedChunkLen d idx)
  | none => none

/-- Predicate checking whether `h` is present on `localDisk` with its exact expected byte length. -/
def isLocallyPresentValid (localDisk : String → Option Nat) (d : BlobDescriptor) (h : String) : Bool :=
  match localDisk h, expectedLenForHash d h with
  | some actualLen, some expLen => actualLen == expLen
  | _, _ => false

/-- Green `plan_missing_chunks` model. -/
def planMissingChunks (localDisk : String → Option Nat) (remote : BlobAvailability) : List String :=
  if !validateBlobAvailability remote then
    []
  else
    match remote.descriptor with
    | none => []
    | some d => dedupFilter (fun h => !isLocallyPresentValid localDisk d h) [] remote.availableChunkHashes

private theorem list_contains_eq_true_iff (l : List String) (x : String) :
    l.contains x = true ↔ x ∈ l := by
  induction l with
  | nil => simp
  | cons a rest ih =>
      simp only [List.contains_cons, Bool.or_eq_true, beq_iff_eq, List.mem_cons]
      rw [ih]

private theorem dedupFilter_spec (p : String → Bool) (seen l : List String) :
    (∀ h, h ∈ dedupFilter p seen l ↔ h ∈ l ∧ h ∉ seen ∧ p h = true) ∧
      (dedupFilter p seen l).Nodup := by
  induction l generalizing seen with
  | nil => simp [dedupFilter]
  | cons a rest ih =>
      simp only [dedupFilter]
      cases hSeen : seen.contains a <;> cases hPa : p a
      · simp only [Bool.not_false, Bool.and_false, Bool.false_eq_true, ↓reduceIte]
        obtain ⟨hMemRest, hNodupRest⟩ := ih seen
        refine ⟨?_, hNodupRest⟩
        intro h
        rw [hMemRest]
        constructor
        · rintro ⟨hIn, hNotIn, hPh⟩
          exact ⟨List.mem_cons_of_mem a hIn, hNotIn, hPh⟩
        · rintro ⟨hIn, hNotIn, hPh⟩
          simp only [List.mem_cons] at hIn
          rcases hIn with rfl | hIn
          · rw [hPa] at hPh
            cases hPh
          · exact ⟨hIn, hNotIn, hPh⟩
      · simp only [Bool.not_false, Bool.and_true, ↓reduceIte]
        have hNotSeen : a ∉ seen := by
          intro hMem
          have hTrue := (list_contains_eq_true_iff seen a).mpr hMem
          rw [hTrue] at hSeen
          contradiction
        obtain ⟨hMemRest, hNodupRest⟩ := ih (a :: seen)
        refine ⟨?_, ?_⟩
        · intro h
          simp only [List.mem_cons]
          rw [hMemRest]
          constructor
          · rintro (rfl | ⟨hIn, hNotIn, hPh⟩)
            · exact ⟨Or.inl rfl, hNotSeen, hPa⟩
            · refine ⟨Or.inr hIn, ?_, hPh⟩
              intro hContra
              exact hNotIn (List.mem_cons_of_mem a hContra)
          · rintro ⟨rfl | hIn, hNotIn, hPh⟩
            · exact Or.inl rfl
            · by_cases hEq : h = a
              · exact Or.inl hEq
              · right
                refine ⟨hIn, ?_, hPh⟩
                simp [hEq, hNotIn]
        · rw [List.nodup_cons]
          refine ⟨?_, hNodupRest⟩
          intro hMem
          rw [hMemRest] at hMem
          exact hMem.2.1 (by simp)
      · simp only [Bool.not_true, Bool.false_and, Bool.false_eq_true, ↓reduceIte]
        obtain ⟨hMemRest, hNodupRest⟩ := ih seen
        refine ⟨?_, hNodupRest⟩
        intro h
        rw [hMemRest]
        constructor
        · rintro ⟨hIn, hNotIn, hPh⟩
          exact ⟨List.mem_cons_of_mem a hIn, hNotIn, hPh⟩
        · rintro ⟨hIn, hNotIn, hPh⟩
          simp only [List.mem_cons] at hIn
          rcases hIn with rfl | hIn
          · exact absurd ((list_contains_eq_true_iff seen h).mp hSeen) hNotIn
          · exact ⟨hIn, hNotIn, hPh⟩
      · simp only [Bool.not_true, Bool.false_and, Bool.false_eq_true, ↓reduceIte]
        obtain ⟨hMemRest, hNodupRest⟩ := ih seen
        refine ⟨?_, hNodupRest⟩
        intro h
        rw [hMemRest]
        constructor
        · rintro ⟨hIn, hNotIn, hPh⟩
          exact ⟨List.mem_cons_of_mem a hIn, hNotIn, hPh⟩
        · rintro ⟨hIn, hNotIn, hPh⟩
          simp only [List.mem_cons] at hIn
          rcases hIn with rfl | hIn
          · exact absurd ((list_contains_eq_true_iff seen h).mp hSeen) hNotIn
          · exact ⟨hIn, hNotIn, hPh⟩

/-- Proof 5: `GreenModel.planMissingChunks` returns the exact deduplicated missing remote chunks,
    completely disjoint from locally present valid chunks. -/
theorem green_plan_missing_partition
    (localDisk : String → Option Nat) (remote : BlobAvailability) (d : BlobDescriptor)
    (hValid : validateBlobAvailability remote = true)
    (hDesc : remote.descriptor = some d) :
    (∀ h, h ∈ planMissingChunks localDisk remote ↔
      h ∈ remote.availableChunkHashes ∧ isLocallyPresentValid localDisk d h = false) ∧
      (planMissingChunks localDisk remote).Nodup ∧
      (∀ h ∈ planMissingChunks localDisk remote, isLocallyPresentValid localDisk d h = false) := by
  unfold planMissingChunks
  simp only [hValid, Bool.not_true, Bool.false_eq_true, ↓reduceIte, hDesc]
  obtain ⟨hMem, hNodup⟩ :=
    dedupFilter_spec (fun h => !isLocallyPresentValid localDisk d h) [] remote.availableChunkHashes
  refine ⟨?_, hNodup, ?_⟩
  · intro h
    rw [hMem]
    simp
  · intro h hh
    rw [hMem] at hh
    simp only [List.not_mem_nil, not_false_eq_true, Bool.not_eq_true', true_and] at hh
    exact hh.2

/-- Two-character hash prefix directory segment (`hash[..2]`). -/
def hexPrefix2 (hash : String) : String :=
  String.mk (hash.toList.take 2)

/-- Safe relative path segments for whole blobs: `[hash[..2], hash]`. -/
def wholeBlobRelPath (hash : String) : Option (List String) :=
  if isValidHash hash then
    some [hexPrefix2 hash, hash]
  else
    none

/-- Safe relative path segments for chunks: `["chunks", hash[..2], hash]`. -/
def chunkRelPath (hash : String) : Option (List String) :=
  if isValidHash hash then
    some ["chunks", hexPrefix2 hash, hash]
  else
    none

/-- Safe relative path segments for manifests: `["manifests", hash[..2], hash ++ ".json"]`. -/
def manifestRelPath (hash : String) : Option (List String) :=
  if isValidHash hash then
    some ["manifests", hexPrefix2 hash, hash ++ ".json"]
  else
    none

private theorem hexPrefix2_ne_chunks (s : String) : hexPrefix2 s ≠ "chunks" := by
  intro hEq
  have hLen := congrArg (fun x => x.toList.length) hEq
  dsimp only at hLen
  have hLe : (hexPrefix2 s).toList.length ≤ 2 := by
    unfold hexPrefix2
    change (s.toList.take 2).length ≤ 2
    exact List.length_take_le 2 s.toList
  have hSix : ("chunks" : String).toList.length = 6 := by decide
  omega

private theorem hexPrefix2_ne_manifests (s : String) : hexPrefix2 s ≠ "manifests" := by
  intro hEq
  have hLen := congrArg (fun x => x.toList.length) hEq
  dsimp only at hLen
  have hLe : (hexPrefix2 s).toList.length ≤ 2 := by
    unfold hexPrefix2
    change (s.toList.take 2).length ≤ 2
    exact List.length_take_le 2 s.toList
  have hNine : ("manifests" : String).toList.length = 9 := by decide
  omega

/-- Proof 6: Whole-blob, chunk, and manifest relative paths live in pairwise disjoint subtrees
    (distinct top-level directory segments, so no path in one can ever alias or prefix another). -/
theorem green_path_subtree_disjoint
    (h1 h2 : String) (hv1 : isValidHash h1 = true) (hv2 : isValidHash h2 = true) :
    wholeBlobRelPath h1 ≠ chunkRelPath h2 ∧
      wholeBlobRelPath h1 ≠ manifestRelPath h2 ∧
      chunkRelPath h1 ≠ manifestRelPath h2 := by
  unfold wholeBlobRelPath chunkRelPath manifestRelPath
  simp only [hv1, hv2, ↓reduceIte]
  refine ⟨?_, ?_, ?_⟩
  · intro hEq
    injection hEq with hList
    injection hList with hHead _
    exact hexPrefix2_ne_chunks h1 hHead
  · intro hEq
    injection hEq with hList
    injection hList with hHead _
    exact hexPrefix2_ne_manifests h1 hHead
  · intro hEq
    injection hEq with hList
    injection hList with hHead _
    have hNe : ("chunks" : String) ≠ "manifests" := by decide
    exact hNe hHead

end GreenModel

end ChaftFormal.MediaChunkAlgebra
