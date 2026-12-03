----------------------- MODULE TrustSnapshotAndSync -----------------------
(***************************************************************************
 * Formal TLA+ specification for Chaft P0 Trust Snapshot Authorization,
 * Pull Sync Persistence, and SQLite Event Pagination (Wave 1-5).
 *
 * Models both current buggy behavior (MODE = "RED") and hardened
 * Contract C/D behavior (MODE = "GREEN") for:
 *   - NET-01: Forged-root SignedTrustSnapshot authorization bypass
 *             (network/direct/src/validation.rs)
 *   - NET-02: Revoked-member stale SignedTrustSnapshot authorization bypass
 *             (network/direct/src/validation.rs)
 *   - NET-03: Viral unauthorized event persistence on Pull
 *             (network/sync/src/lib.rs)
 *   - STO-02: OFFSET pagination skip/duplicate under concurrent promotion
 *             or non-transactional repair downgrade (storage/store/src/lib.rs)
 ***************************************************************************)
EXTENDS Integers, Sequences, FiniteSets

CONSTANT MODE

ASSUME MODE \in {"RED", "GREEN"}

ServerRootId == "r_victim"
ServerRootAuthor == "Owner"

SyncPeers == {"PeerA", "PeerB", "PeerC"}
TableRowIds == 1..5
PageLimit == 2
RbsrBuckets == {"b1", "b2"}
RbsrRemoteSet == {"b1", "b2"}
RbsrLocalBase == {"b1"}

VARIABLES
    \* NET-01 / NET-02: Direct PublishEvents server history, pinned root & revocation state
    serverEvents,
    forgedSnapshotMinted,
    pinnedRoot,
    monotonicRevoked,
    \* NET-03: Pull sync servable event sets per peer
    peerServable,
    \* RBSR: Range-Based Set Reconciliation state
    rbsrRanges,
    rbsrDiscovered,
    rbsrDone,
    \* STO-02: SQLite events table servable flags and pagination cursor/offset state
    rowServable,
    alwaysServable,
    pageDone,
    pageOffset,
    pageCursor,
    observedRowIds

vars == <<
    serverEvents,
    forgedSnapshotMinted,
    pinnedRoot,
    monotonicRevoked,
    peerServable,
    rbsrRanges,
    rbsrDiscovered,
    rbsrDone,
    rowServable,
    alwaysServable,
    pageDone,
    pageOffset,
    pageCursor,
    observedRowIds
>>

-----------------------------------------------------------------------------
(* Type invariant *)

TypeOK ==
    /\ serverEvents \subseteq {"e_root", "e_invite_m", "e_remove_m", "e_atk_pub", "e_rev_pub"}
    /\ forgedSnapshotMinted \in BOOLEAN
    /\ pinnedRoot \in {"NONE", "r_victim", "r_forged"}
    /\ monotonicRevoked \subseteq {"MemberM"}
    /\ peerServable \in [SyncPeers -> SUBSET {"e_sync_root", "e_unauth_bad"}]
    /\ rbsrRanges \subseteq (RbsrBuckets \cup {"ALL"})
    /\ rbsrDiscovered \subseteq RbsrBuckets
    /\ rbsrDone \in BOOLEAN
    /\ rowServable \in [TableRowIds -> BOOLEAN]
    /\ alwaysServable \subseteq TableRowIds
    /\ pageDone \in BOOLEAN
    /\ pageOffset \in 0..8
    /\ pageCursor \in 0..5
    /\ observedRowIds \in Seq(TableRowIds)

-----------------------------------------------------------------------------
(* NET-01 & NET-02: History and SignedTrustSnapshot authorization *)

HistoryAuthorizes(hist, author) ==
    \/ author = "Owner"
    \/ (author = "MemberM" /\ "e_invite_m" \in hist /\ "e_remove_m" \notin hist)

HistoryRevoked(hist, author) ==
    author = "MemberM" /\ "e_remove_m" \in hist

AvailableSnapshots ==
    {"s_legit"} \cup (IF forgedSnapshotMinted THEN {"s_forged"} ELSE {})

SnapshotRootId(s) == IF s = "s_legit" THEN "r_victim" ELSE "r_forged"
SnapshotRootAuthor(s) == IF s = "s_legit" THEN "Owner" ELSE "Attacker"
SnapshotRoles(s) == IF s = "s_legit" THEN {"Owner", "MemberM"} ELSE {"Attacker"}

\* Models authorize_with_history_or_snapshot (network/direct/src/validation.rs)
AuthorizeWithHistoryOrSnapshot(hist, pinRoot, revokedSet, snap, author) ==
    IF MODE = "RED" THEN
        IF HistoryAuthorizes(hist, author) THEN TRUE
        \* RED: self-contained snapshot signature passed, falls back without pinning
        \* snapshot root to local history root (NET-01) or rejecting revoked authors (NET-02).
        ELSE author \in SnapshotRoles(snap)
    ELSE
        \* GREEN: always enforce pinned root AND monotonic revocation before
        \* accepting either history or snapshot authority.
        /\ author \notin revokedSet
        /\ ~HistoryRevoked(hist, author)
        /\ SnapshotRootId(snap) = pinRoot
        /\ SnapshotRootAuthor(snap) = ServerRootAuthor
        /\ (HistoryAuthorizes(hist, author) \/ author \in SnapshotRoles(snap))

-----------------------------------------------------------------------------
(* NET-03: Pull sync WorkspaceState preview & persistence *)

\* WorkspaceState::apply_batch accepts authorized/gap events ("e_sync_root")
\* and rejects unauthorized events ("e_unauth_bad").
SyncAuthorizedEvents(evts) == evts \ {"e_unauth_bad"}

-----------------------------------------------------------------------------
(* STO-02: Ordered SQLite rowid pagination helpers *)

RECURSIVE ServableRowSeqFrom(_, _)
ServableRowSeqFrom(i, rServ) ==
    IF i > 5 THEN <<>>
    ELSE IF rServ[i] THEN <<i>> \o ServableRowSeqFrom(i + 1, rServ)
    ELSE ServableRowSeqFrom(i + 1, rServ)

Min(a, b) == IF a < b THEN a ELSE b

OffsetSlice(seq, off, lim) ==
    IF off >= Len(seq) THEN <<>>
    ELSE SubSeq(seq, off + 1, Min(Len(seq), off + lim))

KeysetSlice(rServ, cur, lim) ==
    LET eligible == ServableRowSeqFrom(cur + 1, rServ)
    IN IF Len(eligible) = 0 THEN <<>>
       ELSE SubSeq(eligible, 1, Min(Len(eligible), lim))

-----------------------------------------------------------------------------
(* Initial state & transitions *)

Init ==
    /\ serverEvents = {"e_root", "e_invite_m"}
    /\ forgedSnapshotMinted = FALSE
    /\ pinnedRoot = ServerRootId
    /\ monotonicRevoked = {}
    /\ peerServable = [p \in SyncPeers |->
           IF p = "PeerB" THEN {"e_sync_root", "e_unauth_bad"}
                          ELSE {"e_sync_root"}]
    /\ rbsrRanges = {"ALL"}
    /\ rbsrDiscovered = {}
    /\ rbsrDone = FALSE
    /\ rowServable = [r \in TableRowIds |-> IF r = 2 THEN FALSE ELSE TRUE]
    /\ alwaysServable = {r \in TableRowIds : r # 2}
    /\ pageDone = FALSE
    /\ pageOffset = 0
    /\ pageCursor = 0
    /\ observedRowIds = <<>>

\* --- NET-01 / NET-02 actions ---

OwnerRevokesMemberM ==
    /\ "e_remove_m" \notin serverEvents
    /\ serverEvents' = serverEvents \cup {"e_remove_m"}
    /\ monotonicRevoked' = IF MODE = "GREEN"
                           THEN monotonicRevoked \cup {"MemberM"}
                           ELSE monotonicRevoked
    /\ UNCHANGED <<forgedSnapshotMinted, pinnedRoot, peerServable, rbsrRanges,
                 rbsrDiscovered, rbsrDone, rowServable, alwaysServable, pageDone,
                 pageOffset, pageCursor, observedRowIds>>

AttackerForgesSnapshot ==
    /\ ~forgedSnapshotMinted
    /\ forgedSnapshotMinted' = TRUE
    /\ UNCHANGED <<serverEvents, pinnedRoot, monotonicRevoked, peerServable,
                 rbsrRanges, rbsrDiscovered, rbsrDone, rowServable,
                 alwaysServable, pageDone, pageOffset, pageCursor, observedRowIds>>

AttackerPublishesWithSnapshot ==
    /\ "e_atk_pub" \notin serverEvents
    /\ \E s \in AvailableSnapshots :
           AuthorizeWithHistoryOrSnapshot(serverEvents, pinnedRoot, monotonicRevoked, s, "Attacker")
    /\ serverEvents' = serverEvents \cup {"e_atk_pub"}
    /\ UNCHANGED <<forgedSnapshotMinted, pinnedRoot, monotonicRevoked, peerServable,
                 rbsrRanges, rbsrDiscovered, rbsrDone, rowServable,
                 alwaysServable, pageDone, pageOffset, pageCursor, observedRowIds>>

RevokedMemberPublishesWithSnapshot ==
    /\ "e_remove_m" \in serverEvents
    /\ "e_rev_pub" \notin serverEvents
    /\ \E s \in AvailableSnapshots :
           AuthorizeWithHistoryOrSnapshot(serverEvents, pinnedRoot, monotonicRevoked, s, "MemberM")
    /\ serverEvents' = serverEvents \cup {"e_rev_pub"}
    /\ UNCHANGED <<forgedSnapshotMinted, pinnedRoot, monotonicRevoked, peerServable,
                 rbsrRanges, rbsrDiscovered, rbsrDone, rowServable,
                 alwaysServable, pageDone, pageOffset, pageCursor, observedRowIds>>

RejectForgedPublish ==
    /\ forgedSnapshotMinted
    /\ ~AuthorizeWithHistoryOrSnapshot(serverEvents, pinnedRoot, monotonicRevoked, "s_forged", "Attacker")
    /\ UNCHANGED vars

RejectRevokedPublish ==
    /\ "e_remove_m" \in serverEvents
    /\ ~AuthorizeWithHistoryOrSnapshot(serverEvents, pinnedRoot, monotonicRevoked, "s_legit", "MemberM")
    /\ UNCHANGED vars

\* --- NET-03 actions ---

PullPeerAFromPeerB ==
    LET missing == peerServable["PeerB"] \ peerServable["PeerA"]
        toPersist == IF MODE = "RED" THEN missing ELSE SyncAuthorizedEvents(missing)
    IN
    /\ missing # {}
    /\ toPersist # {}
    /\ peerServable' = [peerServable EXCEPT !["PeerA"] = @ \cup toPersist]
    /\ UNCHANGED <<serverEvents, forgedSnapshotMinted, pinnedRoot, monotonicRevoked,
                 rbsrRanges, rbsrDiscovered, rbsrDone, rowServable,
                 alwaysServable, pageDone, pageOffset, pageCursor, observedRowIds>>

PullPeerCFromPeerA ==
    LET missing == peerServable["PeerA"] \ peerServable["PeerC"]
        toPersist == IF MODE = "RED" THEN missing ELSE SyncAuthorizedEvents(missing)
    IN
    /\ missing # {}
    /\ toPersist # {}
    /\ peerServable' = [peerServable EXCEPT !["PeerC"] = @ \cup toPersist]
    /\ UNCHANGED <<serverEvents, forgedSnapshotMinted, pinnedRoot, monotonicRevoked,
                 rbsrRanges, rbsrDiscovered, rbsrDone, rowServable,
                 alwaysServable, pageDone, pageOffset, pageCursor, observedRowIds>>

\* --- RBSR actions ---

RbsrStep ==
    /\ ~rbsrDone
    /\ IF "ALL" \in rbsrRanges
       THEN /\ rbsrRanges' = (rbsrRanges \ {"ALL"}) \cup RbsrBuckets
            /\ UNCHANGED <<rbsrDiscovered, rbsrDone>>
       ELSE \E b \in rbsrRanges :
            LET nextRanges == rbsrRanges \ {b}
                inRemote == b \in RbsrRemoteSet
                inLocal == b \in RbsrLocalBase
            IN
            /\ rbsrRanges' = nextRanges
            /\ rbsrDiscovered' = IF inRemote /\ ~inLocal
                                 THEN rbsrDiscovered \cup {b}
                                 ELSE rbsrDiscovered
            /\ rbsrDone' = (nextRanges = {})
    /\ UNCHANGED <<serverEvents, forgedSnapshotMinted, pinnedRoot, monotonicRevoked,
                 peerServable, rowServable, alwaysServable, pageDone, pageOffset,
                 pageCursor, observedRowIds>>

\* --- STO-02 actions ---

FetchNextPage ==
    /\ ~pageDone
    /\ LET page == IF MODE = "RED"
                   THEN OffsetSlice(ServableRowSeqFrom(1, rowServable), pageOffset, PageLimit)
                   ELSE KeysetSlice(rowServable, pageCursor, PageLimit)
           newCursor == IF Len(page) = 0 THEN pageCursor ELSE page[Len(page)]
           isDone == Len(page) < PageLimit
       IN
       /\ observedRowIds' = observedRowIds \o page
       /\ pageDone' = isDone
       /\ pageOffset' = IF MODE = "RED" /\ ~isDone THEN pageOffset + PageLimit ELSE pageOffset
       /\ pageCursor' = IF MODE = "GREEN" THEN newCursor ELSE pageCursor
    /\ UNCHANGED <<serverEvents, forgedSnapshotMinted, pinnedRoot, monotonicRevoked,
                 peerServable, rbsrRanges, rbsrDiscovered, rbsrDone,
                 rowServable, alwaysServable>>

PromoteLowerRow ==
    /\ ~rowServable[2]
    /\ rowServable' = [rowServable EXCEPT ![2] = TRUE]
    /\ UNCHANGED <<serverEvents, forgedSnapshotMinted, pinnedRoot, monotonicRevoked,
                 peerServable, rbsrRanges, rbsrDiscovered, rbsrDone,
                 alwaysServable, pageDone, pageOffset, pageCursor, observedRowIds>>

RepairDowngradeRow ==
    /\ MODE = "RED"
    /\ rowServable[1]
    /\ rowServable' = [rowServable EXCEPT ![1] = FALSE]
    /\ alwaysServable' = alwaysServable \ {1}
    /\ UNCHANGED <<serverEvents, forgedSnapshotMinted, pinnedRoot, monotonicRevoked,
                 peerServable, rbsrRanges, rbsrDiscovered, rbsrDone,
                 pageDone, pageOffset, pageCursor, observedRowIds>>

Stutter == UNCHANGED vars

Next ==
    \/ OwnerRevokesMemberM
    \/ AttackerForgesSnapshot
    \/ AttackerPublishesWithSnapshot
    \/ RevokedMemberPublishesWithSnapshot
    \/ RejectForgedPublish
    \/ RejectRevokedPublish
    \/ PullPeerAFromPeerB
    \/ PullPeerCFromPeerA
    \/ RbsrStep
    \/ FetchNextPage
    \/ PromoteLowerRow
    \/ RepairDowngradeRow
    \/ Stutter

Spec == Init /\ [][Next]_vars

-----------------------------------------------------------------------------
(* Safety invariants *)

\* NET-01: Attacker without history membership cannot inject events via forged-root snapshot.
InvNET01 == "e_atk_pub" \notin serverEvents
InvNET01_PinnedRoot == pinnedRoot = ServerRootId

\* NET-02: Once MemberM is revoked in history, monotonic state records it and stale snapshots cannot authorize MemberM.
InvNET02 == ("e_remove_m" \in serverEvents) => ("e_rev_pub" \notin serverEvents)
InvNET02_MonotonicRevoked == ("e_remove_m" \in serverEvents) => ("MemberM" \in monotonicRevoked)

\* NET-03: Unauthorized events never persist as servable on PeerA or propagate virally to PeerC.
InvNET03 == "e_unauth_bad" \notin peerServable["PeerC"]
InvNET03_NoHonestPersist ==
    /\ "e_unauth_bad" \notin peerServable["PeerA"]
    /\ "e_unauth_bad" \notin peerServable["PeerC"]

\* RBSR: Completed range-based set reconciliation discovers exact symmetric delta.
InvRbsrConvergence ==
    rbsrDone => ((RbsrLocalBase \cup rbsrDiscovered) = RbsrRemoteSet)

\* STO-02: Pagination never observes duplicate rowids and never skips any always-servable row.
NoDuplicateObserved ==
    \A i, j \in 1..Len(observedRowIds) : i # j => observedRowIds[i] # observedRowIds[j]

NoSkippedAlwaysServable ==
    pageDone => (\A r \in alwaysServable : \E i \in 1..Len(observedRowIds) : observedRowIds[i] = r)

InvSTO02 == NoDuplicateObserved /\ NoSkippedAlwaysServable

=============================================================================
