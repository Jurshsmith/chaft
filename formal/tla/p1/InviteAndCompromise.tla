-------------------- MODULE InviteAndCompromise --------------------
(*
 * Formal TLA+ specification of compromise auto-rotation and workspace invite
 * response import, corresponding to:
 *   - `runtime/src/compromise_runtime.rs`:
 *     `automatic_compromise_response_if_needed`, `respond_to_workspace_compromise_report`
 *   - `runtime/src/compromise.rs`:
 *     `CompromiseResponseLedger` (`COMPROMISE_RESPONSE_LEDGER_MAX_ENTRIES = 512`)
 *   - `runtime/src/workspace_invites/mod.rs`:
 *     `import_workspace_invite_response`, `seal_workspace_invite_response`
 *
 * Bug RUN-04:
 *   In MODE = "RED":
 *     1. `automatic_compromise_response_if_needed` reads signals and ledger
 *        WITHOUT holding a lock; concurrent calls both rotate from the same
 *        OpenMLS epoch and fork OpenMLS.
 *     2. `CompromiseResponseLedger::record_response` drains entries FIFO past
 *        `COMPROMISE_RESPONSE_LEDGER_MAX_ENTRIES` (`LedgerCap` in model). Once
 *        an earlier handled `signal_event_id` is evicted, the signal (still in
 *        the event store) appears unhandled again and triggers an infinite
 *        re-rotation loop!
 *     3. `import_workspace_invite_response` has no replay guard (can re-import
 *        a consumed `WorkspaceInviteResponse`), and neither import nor seal
 *        verifies `shared.was_contributory()` on X25519 Diffie-Hellman keys.
 *)
EXTENDS Naturals, Sequences, FiniteSets

CONSTANTS
    MODE,           \* "RED" (current Chaft) or "GREEN" (fixed)
    LedgerCap,      \* Models COMPROMISE_RESPONSE_LEDGER_MAX_ENTRIES (512 in Rust; 2 in _Red.cfg)
    MaxRotations    \* Bound on rotations to keep state space finite

ASSUME MODE \in {"RED", "GREEN"}
ASSUME LedgerCap >= 2
ASSUME MaxRotations >= 3

Workers == {"w1", "w2"}
Signals == {"sig1", "sig2", "sig3"}

VARIABLES
    storeSignals,                   \* Subset of Signals persisted in EventStore
    ledger,                         \* FIFO sequence of handled signal IDs (capped at LedgerCap in RED)
    workerState,                    \* Per-worker state for compromise auto-rotation
    mlsEpoch,                       \* Current active OpenMLS epoch
    mlsForked,                      \* TRUE if two concurrent rotations forked OpenMLS
    rotationCount,                  \* Function [s \in Signals -> Nat] counting rotations per signal
    totalRotations,                 \* Total rotations performed
    inviteResponseImportedCount,    \* Number of times the same WorkspaceInviteResponse was imported
    acceptedLowOrderKey             \* TRUE if non-contributory X25519 key was accepted

vars == <<
    storeSignals,
    ledger,
    workerState,
    mlsEpoch,
    mlsForked,
    rotationCount,
    totalRotations,
    inviteResponseImportedCount,
    acceptedLowOrderKey
>>

Range(seq) == {seq[i] : i \in 1..Len(seq)}

PruneFIFO(seq, k) ==
    IF Len(seq) <= k
    THEN seq
    ELSE SubSeq(seq, Len(seq) - k + 1, Len(seq))

TypeOK ==
    /\ storeSignals \subseteq Signals
    /\ ledger \in Seq(SUBSET Signals)
    /\ workerState \in [Workers -> [
           phase: {"Idle", "ReadSignals"},
           snapshotEpoch: 0..MaxRotations,
           targetSignals: SUBSET Signals
       ]]
    /\ mlsEpoch \in 0..MaxRotations
    /\ mlsForked \in BOOLEAN
    /\ rotationCount \in [Signals -> 0..MaxRotations]
    /\ totalRotations \in 0..MaxRotations
    /\ inviteResponseImportedCount \in 0..2
    /\ acceptedLowOrderKey \in BOOLEAN

Init ==
    /\ storeSignals = {"sig1"}
    /\ ledger = << >>
    /\ workerState = [w \in Workers |-> [phase |-> "Idle", snapshotEpoch |-> 0, targetSignals |-> {}]]
    /\ mlsEpoch = 0
    /\ mlsForked = FALSE
    /\ rotationCount = [s \in Signals |-> 0]
    /\ totalRotations = 0
    /\ inviteResponseImportedCount = 0
    /\ acceptedLowOrderKey = FALSE

(*
 * A new local invalid-signature compromise event arrives in the workspace store.
 *)
CompromiseSignalArrives(s) ==
    /\ s \notin storeSignals
    /\ storeSignals' = storeSignals \cup {s}
    /\ UNCHANGED <<ledger, workerState, mlsEpoch, mlsForked, rotationCount,
                   totalRotations, inviteResponseImportedCount, acceptedLowOrderKey>>

(*
 * Worker `w` scans storeSignals and compromise response ledger.
 * In MODE = "RED", no lock is held between reading and rotating/recording.
 *)
WorkerDetectSignals(w) ==
    /\ workerState[w].phase = "Idle"
    /\ totalRotations < MaxRotations
    /\ LET handled == UNION Range(ledger)
           unhandled == storeSignals \ handled
       IN
       /\ unhandled /= {}
       /\ \/ MODE = "RED"
          \/ \A other \in Workers \ {w} : workerState[other].phase = "Idle"
       /\ workerState' = [workerState EXCEPT ![w] = [
              phase |-> "ReadSignals",
              snapshotEpoch |-> mlsEpoch,
              targetSignals |-> unhandled
          ]]
       /\ UNCHANGED <<storeSignals, ledger, mlsEpoch, mlsForked, rotationCount,
                      totalRotations, inviteResponseImportedCount, acceptedLowOrderKey>>

(*
 * Worker `w` rotates workspace keys / OpenMLS group and writes the ledger.
 *)
WorkerRotateAndRecord(w) ==
    /\ workerState[w].phase = "ReadSignals"
    /\ totalRotations < MaxRotations
    /\ LET targets == workerState[w].targetSignals
           snapEpoch == workerState[w].snapshotEpoch
           appended == Append(ledger, targets)
       IN
       /\ mlsForked' = (mlsForked \/ (snapEpoch /= mlsEpoch))
       /\ mlsEpoch' = mlsEpoch + 1
       /\ totalRotations' = totalRotations + 1
       /\ rotationCount' = [s \in Signals |->
              IF s \in targets THEN rotationCount[s] + 1 ELSE rotationCount[s]]
       /\ ledger' = IF MODE = "RED"
                    THEN PruneFIFO(appended, LedgerCap)
                    ELSE appended
       /\ workerState' = [workerState EXCEPT ![w] = [
              phase |-> "Idle",
              snapshotEpoch |-> 0,
              targetSignals |-> {}
          ]]
       /\ UNCHANGED <<storeSignals, inviteResponseImportedCount, acceptedLowOrderKey>>

(*
 * `import_workspace_invite_response` called on the same WorkspaceInviteResponse.
 *)
ImportValidInviteResponse ==
    /\ inviteResponseImportedCount < 2
    /\ \/ MODE = "RED"
       \/ inviteResponseImportedCount = 0
    /\ inviteResponseImportedCount' = inviteResponseImportedCount + 1
    /\ UNCHANGED <<storeSignals, ledger, workerState, mlsEpoch, mlsForked,
                   rotationCount, totalRotations, acceptedLowOrderKey>>

(*
 * Low-order X25519 public key submitted in WorkspaceInviteClaim / Response.
 *)
ProcessLowOrderX25519Key ==
    /\ MODE = "RED"
    /\ ~acceptedLowOrderKey
    /\ acceptedLowOrderKey' = TRUE
    /\ UNCHANGED <<storeSignals, ledger, workerState, mlsEpoch, mlsForked,
                   rotationCount, totalRotations, inviteResponseImportedCount>>

DoneStutter ==
    /\ \/ totalRotations = MaxRotations
       \/ /\ storeSignals = Signals
          /\ (storeSignals \ UNION Range(ledger)) = {}
          /\ \A w \in Workers : workerState[w].phase = "Idle"
          /\ (MODE = "RED" \/ inviteResponseImportedCount = 1)
    /\ UNCHANGED vars

Next ==
    \/ \E s \in Signals : CompromiseSignalArrives(s)
    \/ \E w \in Workers : WorkerDetectSignals(w)
    \/ \E w \in Workers : WorkerRotateAndRecord(w)
    \/ ImportValidInviteResponse
    \/ ProcessLowOrderX25519Key
    \/ DoneStutter

Spec == Init /\ [][Next]_vars

(*
 * Safety invariants (RUN-04):
 *)
NoOpenMlsFork == ~mlsForked
NoSignalReRotation == \A s \in Signals : rotationCount[s] <= 1
NoInviteResponseReplay == inviteResponseImportedCount <= 1
ContributoryX25519Required == ~acceptedLowOrderKey

InvSafety ==
    /\ NoOpenMlsFork
    /\ NoSignalReRotation
    /\ NoInviteResponseReplay
    /\ ContributoryX25519Required

=============================================================================
