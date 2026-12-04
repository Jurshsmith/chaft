-------------------- MODULE InviteAndCompromise --------------------
(*
 * Formal TLA+ specification of compromise auto-rotation and workspace invite
 * response import, corresponding to:
 *   - `runtime/src/compromise_runtime.rs`:
 *     `automatic_compromise_response_if_needed`, `respond_to_workspace_compromise_report`
 *   - `runtime/src/compromise.rs`:
 *     `CompromiseResponseLedger` (`COMPROMISE_RESPONSE_LEDGER_MAX_ENTRIES = 512`)
 *   - `runtime/src/workspace_invites/mod.rs`:
 *     `claim_workspace_invite`, `import_workspace_invite_response`,
 *     `seal_workspace_invite_response`, `verify_workspace_invite_claim`
 *   - `runtime/src/local_secret_store.rs` & `runtime/src/recovery_bundle.rs`:
 *     non-downgrade when `identity_passphrase.is_some()`
 *)
EXTENDS Naturals, Sequences, FiniteSets

CONSTANTS
    MODE,           \* "RED" (current Chaft) or "GREEN" (fixed)
    LedgerCap,      \* Models COMPROMISE_RESPONSE_LEDGER_MAX_ENTRIES (512 in Rust; 2 in _Red/_Green.cfg)
    MaxRotations    \* Bound on rotations to keep state space finite

ASSUME MODE \in {"RED", "GREEN"}
ASSUME LedgerCap >= 2
ASSUME MaxRotations >= 3

Workers == {"w1", "w2"}
Signals == {"sig1", "sig2", "sig3"}

VARIABLES
    storeSignals,                   \* Subset of Signals persisted in EventStore
    signalOrder,                    \* Sequence of arrived Signals in SQLite rowid order
    ledger,                         \* Bounded FIFO sequence of handled signal IDs (<= LedgerCap)
    handledWatermark,               \* Monotonic SQLite ordinal watermark for handled signals (GREEN)
    workerState,                    \* Per-worker state for compromise auto-rotation
    mlsEpoch,                       \* Current active OpenMLS epoch
    mlsForked,                      \* TRUE if two concurrent rotations forked OpenMLS
    rotationCount,                  \* Function [s \in Signals -> Nat] counting rotations per signal
    totalRotations,                 \* Total rotations performed
    inviteResponseImportedCount,    \* Number of times the same WorkspaceInviteResponse was imported
    acceptedLowOrderKey,            \* TRUE if non-contributory X25519 key was accepted
    claimReplayAccepted,            \* TRUE if replayed/provenance-swapped claim was accepted
    acceptedPlaintextDowngrade,     \* TRUE if plaintext secret/recovery accepted under passphrase
    lowOrderKeyAttempted,           \* Bounded flag: low-order key check exercised
    claimReplayAttempted,           \* Bounded flag: replay/swap check exercised
    plaintextDowngradeAttempted     \* Bounded flag: plaintext downgrade check exercised

vars == <<
    storeSignals,
    signalOrder,
    ledger,
    handledWatermark,
    workerState,
    mlsEpoch,
    mlsForked,
    rotationCount,
    totalRotations,
    inviteResponseImportedCount,
    acceptedLowOrderKey,
    claimReplayAccepted,
    acceptedPlaintextDowngrade,
    lowOrderKeyAttempted,
    claimReplayAttempted,
    plaintextDowngradeAttempted
>>

Range(seq) == {seq[i] : i \in 1..Len(seq)}

Max(a, b) == IF a >= b THEN a ELSE b

PruneFIFO(seq, k) ==
    IF Len(seq) <= k
    THEN seq
    ELSE SubSeq(seq, Len(seq) - k + 1, Len(seq))

TypeOK ==
    /\ storeSignals \subseteq Signals
    /\ signalOrder \in Seq(Signals)
    /\ Len(signalOrder) <= Cardinality(Signals)
    /\ ledger \in Seq(SUBSET Signals)
    /\ Len(ledger) <= LedgerCap
    /\ handledWatermark \in 0..Cardinality(Signals)
    /\ workerState \in [Workers -> [
           phase: {"Idle", "ReadSignals"},
           snapshotEpoch: 0..MaxRotations,
           snapshotSeqLen: 0..Cardinality(Signals),
           targetSignals: SUBSET Signals
       ]]
    /\ mlsEpoch \in 0..MaxRotations
    /\ mlsForked \in BOOLEAN
    /\ rotationCount \in [Signals -> 0..MaxRotations]
    /\ totalRotations \in 0..MaxRotations
    /\ inviteResponseImportedCount \in 0..2
    /\ acceptedLowOrderKey \in BOOLEAN
    /\ claimReplayAccepted \in BOOLEAN
    /\ acceptedPlaintextDowngrade \in BOOLEAN
    /\ lowOrderKeyAttempted \in BOOLEAN
    /\ claimReplayAttempted \in BOOLEAN
    /\ plaintextDowngradeAttempted \in BOOLEAN

Init ==
    /\ storeSignals = {"sig1"}
    /\ signalOrder = <<"sig1">>
    /\ ledger = << >>
    /\ handledWatermark = 0
    /\ workerState = [w \in Workers |-> [
           phase |-> "Idle",
           snapshotEpoch |-> 0,
           snapshotSeqLen |-> 0,
           targetSignals |-> {}
       ]]
    /\ mlsEpoch = 0
    /\ mlsForked = FALSE
    /\ rotationCount = [s \in Signals |-> 0]
    /\ totalRotations = 0
    /\ inviteResponseImportedCount = 0
    /\ acceptedLowOrderKey = FALSE
    /\ claimReplayAccepted = FALSE
    /\ acceptedPlaintextDowngrade = FALSE
    /\ lowOrderKeyAttempted = FALSE
    /\ claimReplayAttempted = FALSE
    /\ plaintextDowngradeAttempted = FALSE

(*
 * A new local invalid-signature compromise event arrives in the workspace store.
 *)
CompromiseSignalArrives(s) ==
    /\ s \notin storeSignals
    /\ storeSignals' = storeSignals \cup {s}
    /\ signalOrder' = Append(signalOrder, s)
    /\ UNCHANGED <<ledger, handledWatermark, workerState, mlsEpoch, mlsForked,
                   rotationCount, totalRotations, inviteResponseImportedCount,
                   acceptedLowOrderKey, claimReplayAccepted, acceptedPlaintextDowngrade,
                   lowOrderKeyAttempted, claimReplayAttempted, plaintextDowngradeAttempted>>

(*
 * Worker `w` scans storeSignals and compromise response ledger.
 * In MODE = "GREEN", worker holds the compromise lock and checks both
 * the bounded ledger and the monotonic SQLite watermark `handledWatermark`.
 *)
WorkerDetectSignals(w) ==
    /\ workerState[w].phase = "Idle"
    /\ totalRotations < MaxRotations
    /\ LET watermarkHandled ==
               IF MODE = "GREEN"
               THEN {signalOrder[i] : i \in 1..handledWatermark}
               ELSE {}
           handled == (UNION Range(ledger)) \cup watermarkHandled
           unhandled == storeSignals \ handled
       IN
       /\ unhandled /= {}
       /\ \/ MODE = "RED"
          \/ \A other \in Workers \ {w} : workerState[other].phase = "Idle"
       /\ workerState' = [workerState EXCEPT ![w] = [
              phase |-> "ReadSignals",
              snapshotEpoch |-> mlsEpoch,
              snapshotSeqLen |-> Len(signalOrder),
              targetSignals |-> unhandled
          ]]
       /\ UNCHANGED <<storeSignals, signalOrder, ledger, handledWatermark,
                      mlsEpoch, mlsForked, rotationCount, totalRotations,
                      inviteResponseImportedCount, acceptedLowOrderKey,
                      claimReplayAccepted, acceptedPlaintextDowngrade,
                      lowOrderKeyAttempted, claimReplayAttempted,
                      plaintextDowngradeAttempted>>

(*
 * Worker `w` rotates workspace keys / OpenMLS group and writes the bounded ledger.
 * In MODE = "GREEN", ledger stays bounded at LedgerCap while `handledWatermark`
 * advances monotonically to `snapshotSeqLen` so evicted entries never re-trigger.
 *)
WorkerRotateAndRecord(w) ==
    /\ workerState[w].phase = "ReadSignals"
    /\ totalRotations < MaxRotations
    /\ LET targets == workerState[w].targetSignals
           snapEpoch == workerState[w].snapshotEpoch
           snapSeqLen == workerState[w].snapshotSeqLen
           appended == Append(ledger, targets)
       IN
       /\ mlsForked' = (mlsForked \/ (snapEpoch /= mlsEpoch))
       /\ mlsEpoch' = mlsEpoch + 1
       /\ totalRotations' = totalRotations + 1
       /\ rotationCount' = [s \in Signals |->
              IF s \in targets THEN rotationCount[s] + 1 ELSE rotationCount[s]]
       /\ ledger' = PruneFIFO(appended, LedgerCap)
       /\ handledWatermark' =
              IF MODE = "GREEN"
              THEN Max(handledWatermark, snapSeqLen)
              ELSE handledWatermark
       /\ workerState' = [workerState EXCEPT ![w] = [
              phase |-> "Idle",
              snapshotEpoch |-> 0,
              snapshotSeqLen |-> 0,
              targetSignals |-> {}
          ]]
       /\ UNCHANGED <<storeSignals, signalOrder, inviteResponseImportedCount,
                      acceptedLowOrderKey, claimReplayAccepted,
                      acceptedPlaintextDowngrade, lowOrderKeyAttempted,
                      claimReplayAttempted, plaintextDowngradeAttempted>>

(*
 * `import_workspace_invite_response` called on the same WorkspaceInviteResponse.
 * In MODE = "GREEN", `response_imported` receipt guard rejects replay.
 *)
ImportValidInviteResponse ==
    /\ inviteResponseImportedCount < 2
    /\ \/ MODE = "RED"
       \/ inviteResponseImportedCount = 0
    /\ inviteResponseImportedCount' = inviteResponseImportedCount + 1
    /\ UNCHANGED <<storeSignals, signalOrder, ledger, handledWatermark,
                   workerState, mlsEpoch, mlsForked, rotationCount, totalRotations,
                   acceptedLowOrderKey, claimReplayAccepted, acceptedPlaintextDowngrade,
                   lowOrderKeyAttempted, claimReplayAttempted, plaintextDowngradeAttempted>>

(*
 * Low-order / non-contributory X25519 public key submitted in Claim / Response.
 * In MODE = "GREEN", `shared.was_contributory()` check rejects it.
 *)
ProcessLowOrderX25519Key ==
    /\ ~lowOrderKeyAttempted
    /\ lowOrderKeyAttempted' = TRUE
    /\ acceptedLowOrderKey' = (IF MODE = "RED" THEN TRUE ELSE FALSE)
    /\ UNCHANGED <<storeSignals, signalOrder, ledger, handledWatermark,
                   workerState, mlsEpoch, mlsForked, rotationCount, totalRotations,
                   inviteResponseImportedCount, claimReplayAccepted,
                   acceptedPlaintextDowngrade, claimReplayAttempted,
                   plaintextDowngradeAttempted>>

(*
 * Replayed claim nonce / request_id or provenance-swapped claim submitted.
 * In MODE = "GREEN", claim history + digest guard rejects it.
 *)
ProcessReplayedOrSwappedClaim ==
    /\ ~claimReplayAttempted
    /\ claimReplayAttempted' = TRUE
    /\ claimReplayAccepted' = (IF MODE = "RED" THEN TRUE ELSE FALSE)
    /\ UNCHANGED <<storeSignals, signalOrder, ledger, handledWatermark,
                   workerState, mlsEpoch, mlsForked, rotationCount, totalRotations,
                   inviteResponseImportedCount, acceptedLowOrderKey,
                   acceptedPlaintextDowngrade, lowOrderKeyAttempted,
                   plaintextDowngradeAttempted>>

(*
 * Attempted plaintext fallback for local secret / recovery under `identity_passphrase.is_some()`.
 * In MODE = "GREEN", strict passphrase enforcement rejects plaintext downgrade.
 *)
AttemptPlaintextDowngradeWithPassphrase ==
    /\ ~plaintextDowngradeAttempted
    /\ plaintextDowngradeAttempted' = TRUE
    /\ acceptedPlaintextDowngrade' = (IF MODE = "RED" THEN TRUE ELSE FALSE)
    /\ UNCHANGED <<storeSignals, signalOrder, ledger, handledWatermark,
                   workerState, mlsEpoch, mlsForked, rotationCount, totalRotations,
                   inviteResponseImportedCount, acceptedLowOrderKey,
                   claimReplayAccepted, lowOrderKeyAttempted, claimReplayAttempted>>

DoneStutter ==
    /\ \/ totalRotations = MaxRotations
       \/ /\ storeSignals = Signals
          /\ (storeSignals \ ((UNION Range(ledger)) \cup
                 (IF MODE = "GREEN"
                  THEN {signalOrder[i] : i \in 1..handledWatermark}
                  ELSE {}))) = {}
          /\ \A w \in Workers : workerState[w].phase = "Idle"
          /\ (MODE = "RED" \/ inviteResponseImportedCount = 1)
    /\ UNCHANGED vars

Next ==
    \/ \E s \in Signals : CompromiseSignalArrives(s)
    \/ \E w \in Workers : WorkerDetectSignals(w)
    \/ \E w \in Workers : WorkerRotateAndRecord(w)
    \/ ImportValidInviteResponse
    \/ ProcessLowOrderX25519Key
    \/ ProcessReplayedOrSwappedClaim
    \/ AttemptPlaintextDowngradeWithPassphrase
    \/ DoneStutter

Spec == Init /\ [][Next]_vars

(*
 * Safety invariants (RUN-03 & RUN-04):
 *)
NoOpenMlsFork == ~mlsForked
NoSignalReRotation == \A s \in Signals : rotationCount[s] <= 1
NoInviteResponseReplay == inviteResponseImportedCount <= 1
ContributoryX25519Required == ~acceptedLowOrderKey
NoClaimReplayOrProvenanceSwap == ~claimReplayAccepted
NoPlaintextDowngradeWithPassphrase == ~acceptedPlaintextDowngrade
LedgerBounded == Len(ledger) <= LedgerCap

InvSafety ==
    /\ NoOpenMlsFork
    /\ NoSignalReRotation
    /\ NoInviteResponseReplay
    /\ ContributoryX25519Required
    /\ NoClaimReplayOrProvenanceSwap
    /\ NoPlaintextDowngradeWithPassphrase
    /\ LedgerBounded

=============================================================================
