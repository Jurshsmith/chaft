------------------------- MODULE MirrorReplication -------------------------
EXTENDS Naturals, FiniteSets, TLC

CONSTANTS
    MODE,       \* "RED" (current mirror.rs + network/sync) or "GREEN"
    MaxTicks    \* Bound on mirror ticks (e.g. 3)

ASSUME MODE \in {"RED", "GREEN"}
ASSUME MaxTicks >= 2

Events == {"e_root", "e_mid", "e_leaf"}
HealthStates == {"unknown", "healthy", "degraded"}

ParentsOf(e) ==
    CASE e = "e_root" -> {}
      [] e = "e_mid"  -> {"e_root"}
      [] e = "e_leaf" -> {"e_mid"}
      [] OTHER        -> {}

\* Events persisted in store whose causal parents are not all present locally
UnresolvedGaps(store) ==
    {e \in store : ~(ParentsOf(e) \subseteq store)}

VARIABLES
    localEvents,       \* SUBSET Events: events persisted in local EventStore
    remoteEvents,      \* SUBSET Events: peer inventory
    tick,              \* 0..MaxTicks
    reportedGapCount,  \* Last gap_count written to mirror-status.json
    reportedHealth     \* Last health written to mirror-status.json

vars == <<localEvents, remoteEvents, tick, reportedGapCount, reportedHealth>>

TypeOK ==
    /\ localEvents \subseteq Events
    /\ remoteEvents \subseteq Events
    /\ tick \in 0..MaxTicks
    /\ reportedGapCount \in 0..Cardinality(Events)
    /\ reportedHealth \in HealthStates

Init ==
    /\ localEvents = {}
    /\ remoteEvents = {"e_leaf"}  \* Peer initially advertises event with missing parent
    /\ tick = 0
    /\ reportedGapCount = 0
    /\ reportedHealth = "unknown"

(*
 * mirror_workspace_once (apps/chaft-node/src/mirror.rs:963-1032)
 * calling pull_workspace_from_peer_with_inventory (network/sync/src/lib.rs:165-254).
 *
 * In RED mode:
 *   When delta = remoteEvents \ localEvents is empty (`requested_event_ids.is_empty()`),
 *   pull returns MaterializationReport::default() with gaps = [] (gap_count = 0).
 *   mirror.rs overwrites gap_count = 0 and writes health = "healthy" even when
 *   localEvents still contains unresolved DAG gaps from an earlier tick!
 *
 * In GREEN mode:
 *   Mirror evaluates unresolved DAG gaps over the full materialized local store
 *   on every tick regardless of whether new remote delta arrived.
 *)
MirrorTick ==
    /\ tick < MaxTicks
    /\ LET delta == remoteEvents \ localEvents
           newLocal == localEvents \cup delta
           actualGaps == Cardinality(UnresolvedGaps(newLocal))
           computedGaps ==
               IF MODE = "RED"
               THEN (IF delta = {} THEN 0 ELSE actualGaps)
               ELSE actualGaps
           computedHealth == IF computedGaps > 0 THEN "degraded" ELSE "healthy"
       IN
       /\ localEvents' = newLocal
       /\ tick' = tick + 1
       /\ reportedGapCount' = computedGaps
       /\ reportedHealth' = computedHealth
       /\ UNCHANGED remoteEvents

(*
 * Peer may eventually receive missing ancestors so DAG can heal on a subsequent tick.
 *)
PeerReceiveAncestor(e) ==
    /\ e \in Events \ remoteEvents
    /\ remoteEvents' = remoteEvents \cup {e}
    /\ UNCHANGED <<localEvents, tick, reportedGapCount, reportedHealth>>

Next ==
    \/ MirrorTick
    \/ \E e \in Events : PeerReceiveAncestor(e)
    \/ /\ tick = MaxTicks
       /\ remoteEvents = Events
       /\ UNCHANGED vars

Spec == Init /\ [][Next]_vars

\* --- APP-01 Safety Invariants ---

\* A mirror must never report "healthy" while unresolved DAG gaps exist in localEvents.
HealthyImpliesNoUnresolvedGaps ==
    (tick > 0 /\ reportedHealth = "healthy") => (Cardinality(UnresolvedGaps(localEvents)) = 0)

\* Reported gap_count must always equal the actual unresolved DAG gaps in localEvents.
ReportedGapCountAccurate ==
    (tick > 0) => (reportedGapCount = Cardinality(UnresolvedGaps(localEvents)))

=============================================================================
