------------------------- MODULE MirrorReplication -------------------------
EXTENDS Naturals, FiniteSets, TLC

CONSTANTS
    MODE,       \* "RED" (current mirror.rs + network/sync) or "GREEN"
    MaxTicks    \* Bound on mirror ticks (e.g. 3)

ASSUME MODE \in {"RED", "GREEN"}
ASSUME MaxTicks >= 2

Events == {"e_root", "e_mid", "e_leaf"}
Blobs == {"b_leaf"}
Peers == {"p1", "p2"}
HealthStates == {"unknown", "healthy", "degraded"}

ParentsOf(e) ==
    CASE e = "e_root" -> {}
      [] e = "e_mid"  -> {"e_root"}
      [] e = "e_leaf" -> {"e_mid"}
      [] OTHER        -> {}

\* Events persisted in store whose causal parents are not all present locally
UnresolvedGaps(store) ==
    {e \in store : ~(ParentsOf(e) \subseteq store)}

\* Events whose full causal ancestor chain is present locally (materialized)
MaterializedEvents(store) ==
    {e \in store :
        /\ (e = "e_root") => ("e_root" \in store)
        /\ (e = "e_mid")  => ({"e_root", "e_mid"} \subseteq store)
        /\ (e = "e_leaf") => ({"e_root", "e_mid", "e_leaf"} \subseteq store)}

\* Attachment blobs referenced by materialized local events
RequiredBlobs(store) ==
    IF "e_leaf" \in MaterializedEvents(store) THEN Blobs ELSE {}

VARIABLES
    localEvents,             \* SUBSET Events: events persisted in local EventStore
    remoteEvents,            \* SUBSET Events: peer inventory
    localBlobs,              \* SUBSET Blobs: complete blobs persisted in local BlobStore
    peerBlobs,               \* [Peers -> SUBSET Blobs]: blobs held by each peer
    tick,                    \* 0..MaxTicks
    reportedGapCount,        \* Last gap_count written to mirror-status.json
    reportedMissingBlobCount,\* Last missing_blob_count written to mirror-status.json
    reportedHealth           \* Last health written to mirror-status.json

vars == <<localEvents, remoteEvents, localBlobs, peerBlobs, tick, reportedGapCount, reportedMissingBlobCount, reportedHealth>>

TypeOK ==
    /\ localEvents \subseteq Events
    /\ remoteEvents \subseteq Events
    /\ localBlobs \subseteq Blobs
    /\ peerBlobs \in [Peers -> SUBSET Blobs]
    /\ tick \in 0..MaxTicks
    /\ reportedGapCount \in 0..Cardinality(Events)
    /\ reportedMissingBlobCount \in 0..Cardinality(Blobs)
    /\ reportedHealth \in HealthStates

Init ==
    /\ localEvents = {}
    /\ remoteEvents = {"e_leaf"}  \* Peer initially advertises event with missing parent
    /\ localBlobs = {}
    /\ peerBlobs = [p \in Peers |-> {}]
    /\ tick = 0
    /\ reportedGapCount = 0
    /\ reportedMissingBlobCount = 0
    /\ reportedHealth = "unknown"

(*
 * mirror_workspace_from_peer_set_once (apps/chaft-node/src/mirror.rs)
 * calling pull_workspace_from_peer_with_inventory (network/sync/src/lib.rs).
 *
 * In RED mode:
 *   1) When delta = remoteEvents \ localEvents is empty (`requested_event_ids.is_empty()`),
 *      pull returns MaterializationReport::default() with gaps = [] (gap_count = 0).
 *      mirror.rs overwrites gap_count = 0 and writes health = "healthy" even when
 *      localEvents still contains unresolved DAG gaps from an earlier tick.
 *   2) Multi-peer blob sync only inspects/retains the last peer pass instead of
 *      aggregating across all reachable peers, missing blobs present on other peers.
 *
 * In GREEN mode:
 *   1) Mirror evaluates unresolved DAG gaps over the full materialized local store
 *      on every tick regardless of whether new remote delta arrived.
 *   2) Mirror inspects and pulls missing attachment blobs across all reachable peers,
 *      and accurately reports remaining missing blobs in mirror health.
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
           required == RequiredBlobs(newLocal)
           availableFromPeers ==
               IF MODE = "RED"
               THEN peerBlobs["p1"]
               ELSE UNION {peerBlobs[p] : p \in Peers}
           newLocalBlobs == localBlobs \cup (required \cap availableFromPeers)
           computedMissingBlobs == Cardinality(required \ newLocalBlobs)
           computedHealth ==
               IF (computedGaps > 0 \/ computedMissingBlobs > 0)
               THEN "degraded"
               ELSE "healthy"
       IN
       /\ localEvents' = newLocal
       /\ localBlobs' = newLocalBlobs
       /\ tick' = tick + 1
       /\ reportedGapCount' = computedGaps
       /\ reportedMissingBlobCount' = computedMissingBlobs
       /\ reportedHealth' = computedHealth
       /\ UNCHANGED <<remoteEvents, peerBlobs>>

(*
 * Peer may eventually receive missing ancestors so DAG can heal on a subsequent tick.
 *)
PeerReceiveAncestor(e) ==
    /\ e \in Events \ remoteEvents
    /\ remoteEvents' = remoteEvents \cup {e}
    /\ UNCHANGED <<localEvents, localBlobs, peerBlobs, tick, reportedGapCount, reportedMissingBlobCount, reportedHealth>>

(*
 * A configured/discovered peer may hold or receive attachment blobs asynchronously.
 *)
PeerReceiveBlob(p, b) ==
    /\ p \in Peers
    /\ b \in Blobs \ peerBlobs[p]
    /\ peerBlobs' = [peerBlobs EXCEPT ![p] = @ \cup {b}]
    /\ UNCHANGED <<localEvents, remoteEvents, localBlobs, tick, reportedGapCount, reportedMissingBlobCount, reportedHealth>>

Next ==
    \/ MirrorTick
    \/ \E e \in Events : PeerReceiveAncestor(e)
    \/ \E p \in Peers, b \in Blobs : PeerReceiveBlob(p, b)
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

\* A mirror must never report "healthy" while materialized attachment blobs are missing locally.
HealthyImpliesNoMissingBlobs ==
    (tick > 0 /\ reportedHealth = "healthy") => (RequiredBlobs(localEvents) \subseteq localBlobs)

\* Reported missing_blob_count must always equal the actual missing materialized attachment blobs.
ReportedMissingBlobCountAccurate ==
    (tick > 0) => (reportedMissingBlobCount = Cardinality(RequiredBlobs(localEvents) \ localBlobs))

=============================================================================
