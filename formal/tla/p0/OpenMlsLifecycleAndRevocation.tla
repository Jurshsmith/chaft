------------------- MODULE OpenMlsLifecycleAndRevocation -------------------
(***************************************************************************
 * Formal TLA+ model of OpenMLS group lifecycle, RBAC binding, duplicate-leaf
 * revocation, multi-committer fork resolution, and workspace-wide revocation
 * deadlocks.
 *
 * Models:
 *   SEC-01 : apply_group_commit checks only self_removed, ignoring sender
 *            credential and Add/Remove proposals -> MLS diverges from RBAC
 *   SEC-02 : Duplicate identity leaves allowed on Add while Remove deletes
 *            only first leaf -> removed member retains post-removal key
 *   SEC-03 : Single-committer SPOF blocks non-creator PCS self-update and
 *            immediate merge_pending_commit permanently forks concurrent commits
 *   RUN-02 : Workspace-wide first_forked_channel_id / unrelated private-
 *            channel fork blocks revocation of a compromised member
 ***************************************************************************)
EXTENDS Naturals, FiniteSets

CONSTANTS
    MODE,       \* "RED" or "GREEN"
    Devices,    \* e.g. {"alice", "bob", "eve"}
    Creator,    \* e.g. "alice"
    Channels,   \* e.g. {"c1", "c2"}
    MaxEpoch    \* e.g. 5

ASSUME MODE \in {"RED", "GREEN"}
ASSUME Creator \in Devices
ASSUME MaxEpoch \in Nat /\ MaxEpoch >= 2

VARIABLES
    rbacRole,                   \* [Devices -> {"Owner", "Admin", "Member", "None"}]
    mlsLeaves,                  \* [Devices -> 0..2]
    mlsEpoch,                   \* 1..MaxEpoch
    removedDevices,             \* SUBSET Devices
    compromised,                \* SUBSET Devices
    channelMembers,             \* [Channels -> SUBSET Devices]
    channelForked,              \* [Channels -> BOOLEAN]
    wsForked,                   \* BOOLEAN
    pcsBlocked,                 \* BOOLEAN
    revocationBlocked,          \* BOOLEAN
    unauthorizedCommitApplied,  \* BOOLEAN
    inFlightCommit              \* [active: BOOLEAN, outerAuthor: Devices, innerSender: Devices, kind: STRING, target: Devices]

vars == <<
    rbacRole, mlsLeaves, mlsEpoch, removedDevices, compromised,
    channelMembers, channelForked, wsForked, pcsBlocked,
    revocationBlocked, unauthorizedCommitApplied, inFlightCommit
>>

NoCommit == [
    active |-> FALSE,
    outerAuthor |-> Creator,
    innerSender |-> Creator,
    kind |-> "None",
    target |-> Creator
]

Min2(a, b) == IF a < b THEN a ELSE b

Init ==
    /\ rbacRole = [d \in Devices |->
        IF d = Creator THEN "Owner"
        ELSE IF d = "bob" THEN "Admin"
        ELSE "None"]
    /\ mlsLeaves = [d \in Devices |-> IF d = Creator THEN 1 ELSE 0]
    /\ mlsEpoch = 1
    /\ removedDevices = {}
    /\ compromised = {}
    /\ channelMembers = [c \in Channels |->
        IF c = "c1" THEN {Creator, "bob"} ELSE {Creator}]
    /\ channelForked = [c \in Channels |-> FALSE]
    /\ wsForked = FALSE
    /\ pcsBlocked = FALSE
    /\ revocationBlocked = FALSE
    /\ unauthorizedCommitApplied = FALSE
    /\ inFlightCommit = NoCommit

CanManageMls(actor) ==
    IF MODE = "RED"
    THEN actor = Creator
    ELSE rbacRole[actor] \in {"Owner", "Admin"}

CanSelfUpdate(actor) ==
    IF MODE = "RED"
    THEN actor = Creator /\ mlsLeaves[actor] > 0 /\ rbacRole[actor] /= "None"
    ELSE mlsLeaves[actor] > 0 /\ rbacRole[actor] /= "None"

(* ------------------------------------------------------------------------- *)
(* Add member to workspace MLS group                                         *)
(*   RED  : allows duplicate identity leaves (mlsLeaves[target] up to 2)     *)
(*   GREEN: forbids duplicate identity leaves (requires mlsLeaves[target]=0) *)
(* ------------------------------------------------------------------------- *)
AddMlsMember(actor, target) ==
    /\ CanManageMls(actor)
    /\ target /= Creator
    /\ rbacRole[target] /= "None"
    /\ mlsEpoch < MaxEpoch
    /\ (MODE = "GREEN" => mlsLeaves[target] = 0)
    /\ mlsLeaves[target] < 2
    /\ mlsLeaves' = [mlsLeaves EXCEPT ![target] = mlsLeaves[target] + 1]
    /\ mlsEpoch' = mlsEpoch + 1
    /\ UNCHANGED <<
        rbacRole, removedDevices, compromised, channelMembers, channelForked,
        wsForked, pcsBlocked, revocationBlocked, unauthorizedCommitApplied,
        inFlightCommit
       >>

(* ------------------------------------------------------------------------- *)
(* Remove member from workspace RBAC + MLS group                             *)
(*   RED  : blocked if ANY channel or workspace group is forked (even c2     *)
(*          where target is NOT a member); removes only FIRST leaf!          *)
(*   GREEN: unrelated channels do not block removal; removes ALL leaves!     *)
(* ------------------------------------------------------------------------- *)
RemovalBlockedByFork(target) ==
    IF MODE = "RED"
    THEN wsForked \/ (\E c \in Channels : channelForked[c])
    ELSE wsForked \/ (\E c \in Channels : target \in channelMembers[c] /\ channelForked[c])

RemoveMember(actor, target) ==
    /\ CanManageMls(actor)
    /\ target /= Creator
    /\ rbacRole[target] /= "None"
    /\ ~RemovalBlockedByFork(target)
    /\ rbacRole' = [rbacRole EXCEPT ![target] = "None"]
    /\ removedDevices' = removedDevices \cup {target}
    /\ mlsLeaves' =
        IF mlsLeaves[target] = 0 THEN mlsLeaves
        ELSE IF MODE = "RED"
             THEN [mlsLeaves EXCEPT ![target] = mlsLeaves[target] - 1]
             ELSE [mlsLeaves EXCEPT ![target] = 0]
    /\ mlsEpoch' = Min2(MaxEpoch, mlsEpoch + 1)
    /\ UNCHANGED <<
        compromised, channelMembers, channelForked, wsForked, pcsBlocked,
        revocationBlocked, unauthorizedCommitApplied, inFlightCommit
       >>

AttemptBlockedRemoval(actor, target) ==
    /\ MODE = "RED"
    /\ CanManageMls(actor)
    /\ target /= Creator
    /\ target \in compromised
    /\ rbacRole[target] /= "None"
    /\ RemovalBlockedByFork(target)
    /\ revocationBlocked' = TRUE
    /\ UNCHANGED <<
        rbacRole, mlsLeaves, mlsEpoch, removedDevices, compromised,
        channelMembers, channelForked, wsForked, pcsBlocked,
        unauthorizedCommitApplied, inFlightCommit
       >>

(* ------------------------------------------------------------------------- *)
(* SEC-01: Forged / mismatched outer event vs inner MLS commit proposals     *)
(* ------------------------------------------------------------------------- *)
PublishMismatchedCommit(outerAuthor, innerSender, target) ==
    /\ ~inFlightCommit.active
    /\ rbacRole[outerAuthor] /= "None"
    /\ rbacRole[target] = "None"
    /\ innerSender /= outerAuthor
    /\ inFlightCommit' = [
        active |-> TRUE,
        outerAuthor |-> outerAuthor,
        innerSender |-> innerSender,
        kind |-> "Add",
        target |-> target
       ]
    /\ UNCHANGED <<
        rbacRole, mlsLeaves, mlsEpoch, removedDevices, compromised,
        channelMembers, channelForked, wsForked, pcsBlocked,
        revocationBlocked, unauthorizedCommitApplied
       >>

ApplyGroupCommit(reader) ==
    /\ inFlightCommit.active
    /\ mlsLeaves[reader] > 0
    /\ LET c == inFlightCommit
           selfRemoved == (c.kind = "Remove" /\ c.target = reader)
           validSender == (c.innerSender = c.outerAuthor) /\ CanManageMls(c.innerSender)
           validTarget == (c.kind /= "Add") \/ (rbacRole[c.target] /= "None")
       IN
       IF MODE = "RED"
       THEN \* RED: apply_group_commit checks ONLY self_removed!
            /\ ~selfRemoved
            /\ mlsEpoch < MaxEpoch
            /\ mlsLeaves' = [mlsLeaves EXCEPT ![c.target] = Min2(2, mlsLeaves[c.target] + 1)]
            /\ mlsEpoch' = mlsEpoch + 1
            /\ unauthorizedCommitApplied' = TRUE
            /\ inFlightCommit' = NoCommit
            /\ UNCHANGED <<
                rbacRole, removedDevices, compromised, channelMembers,
                channelForked, wsForked, pcsBlocked, revocationBlocked
               >>
       ELSE \* GREEN: verify sender credential & Add/Remove proposal targets vs RBAC + no duplicate leaves
            /\ LET noDuplicateAdd == (c.kind /= "Add") \/ (mlsLeaves[c.target] = 0)
               IN IF validSender /\ validTarget /\ noDuplicateAdd /\ ~selfRemoved /\ mlsEpoch < MaxEpoch
                  THEN /\ mlsLeaves' = [mlsLeaves EXCEPT ![c.target] = Min2(2, mlsLeaves[c.target] + 1)]
                       /\ mlsEpoch' = mlsEpoch + 1
                  ELSE /\ mlsLeaves' = mlsLeaves
                       /\ mlsEpoch' = mlsEpoch
            /\ inFlightCommit' = NoCommit
            /\ UNCHANGED <<
                rbacRole, removedDevices, compromised, channelMembers,
                channelForked, wsForked, pcsBlocked, revocationBlocked,
                unauthorizedCommitApplied
               >>

(* ------------------------------------------------------------------------- *)
(* SEC-03: Non-creator PCS self-update & concurrent commits at same epoch    *)
(* ------------------------------------------------------------------------- *)
NonCreatorSelfUpdate(d) ==
    /\ d /= Creator
    /\ rbacRole[d] /= "None"
    /\ mlsLeaves[d] > 0
    /\ mlsEpoch < MaxEpoch
    /\ IF CanSelfUpdate(d)
       THEN /\ mlsEpoch' = mlsEpoch + 1
            /\ pcsBlocked' = pcsBlocked
       ELSE /\ mlsEpoch' = mlsEpoch
            /\ pcsBlocked' = TRUE
    /\ UNCHANGED <<
        rbacRole, mlsLeaves, removedDevices, compromised, channelMembers,
        channelForked, wsForked, revocationBlocked, unauthorizedCommitApplied,
        inFlightCommit
       >>

ConcurrentCommitsAtSameEpoch ==
    /\ mlsEpoch < MaxEpoch
    /\ \E d1, d2 \in Devices :
        /\ rbacRole[d1] /= "None" /\ mlsLeaves[d1] > 0
        /\ rbacRole[d2] /= "None" /\ mlsLeaves[d2] > 0
    /\ IF MODE = "RED"
       THEN \* Immediate merge_pending_commit permanently forks workspace group
            /\ wsForked' = TRUE
            /\ mlsEpoch' = mlsEpoch + 1
       ELSE \* Deterministic winner rollback & re-apply converges cleanly
            /\ wsForked' = FALSE
            /\ mlsEpoch' = mlsEpoch + 1
    /\ UNCHANGED <<
        rbacRole, mlsLeaves, removedDevices, compromised, channelMembers,
        channelForked, pcsBlocked, revocationBlocked, unauthorizedCommitApplied,
        inFlightCommit
       >>

(* ------------------------------------------------------------------------- *)
(* RUN-02: Unrelated private channel fork & device compromise                *)
(* ------------------------------------------------------------------------- *)
ForkUnrelatedChannel(c) ==
    /\ c \in Channels
    /\ ~channelForked[c]
    /\ IF MODE = "RED"
       THEN channelForked' = [channelForked EXCEPT ![c] = TRUE]
       ELSE channelForked' = channelForked
    /\ UNCHANGED <<
        rbacRole, mlsLeaves, mlsEpoch, removedDevices, compromised,
        channelMembers, wsForked, pcsBlocked, revocationBlocked,
        unauthorizedCommitApplied, inFlightCommit
       >>

CompromiseDevice(d) ==
    /\ d /= Creator
    /\ rbacRole[d] /= "None"
    /\ d \notin compromised
    /\ compromised' = compromised \cup {d}
    /\ UNCHANGED <<
        rbacRole, mlsLeaves, mlsEpoch, removedDevices, channelMembers,
        channelForked, wsForked, pcsBlocked, revocationBlocked,
        unauthorizedCommitApplied, inFlightCommit
       >>

Idle ==
    UNCHANGED vars

Next ==
    \/ \E a, t \in Devices :
        \/ AddMlsMember(a, t)
        \/ RemoveMember(a, t)
        \/ AttemptBlockedRemoval(a, t)
    \/ \E o, s, t \in Devices : PublishMismatchedCommit(o, s, t)
    \/ \E r \in Devices : ApplyGroupCommit(r)
    \/ \E d \in Devices :
        \/ NonCreatorSelfUpdate(d)
        \/ CompromiseDevice(d)
    \/ ConcurrentCommitsAtSameEpoch
    \/ \E c \in Channels : ForkUnrelatedChannel(c)
    \/ Idle

Spec == Init /\ [][Next]_vars

(* Fairness for liveness checking: if an admin can remove a compromised
   member, the removal eventually occurs. *)
RevokeCompromisedStep ==
    \E a, d \in Devices :
        d \in compromised /\ rbacRole[d] /= "None" /\ RemoveMember(a, d)

LivenessSpec ==
    Spec /\ WF_vars(RevokeCompromisedStep)

(* ------------------------------------------------------------------------- *)
(* Safety Invariants & Liveness Properties                                   *)
(* ------------------------------------------------------------------------- *)

\* SEC-01: MLS group membership never admits unauthorized/non-RBAC devices
Inv_SEC01_NoUnauthorizedCommitApplied ==
    ~unauthorizedCommitApplied

Inv_SEC01_MlsMatchesRbac ==
    /\ ~unauthorizedCommitApplied
    /\ \A d \in Devices : (mlsLeaves[d] > 0) => (rbacRole[d] /= "None")

\* SEC-02: Removed member loses all MLS leaves / post-removal epoch keys
Inv_SEC02_RemovedLosesEpochKey ==
    \A d \in removedDevices : mlsLeaves[d] = 0

\* SEC-03: No permanent MLS fork and non-creator PCS self-update is permitted
Inv_SEC03_NoForkOrPcsFailure ==
    /\ ~wsForked
    /\ ~pcsBlocked

Inv_SEC03a_NoPcsBlock == ~pcsBlocked
Inv_SEC03b_NoPermanentFork == ~wsForked

\* RUN-02 (safety form): Unrelated channel fork never blocks member revocation
Inv_RUN02_NoRevocationDeadlock ==
    ~revocationBlocked

Inv_RUN02_NoUnrelatedChannelBlock ==
    ~(revocationBlocked /\ ~wsForked /\ ~channelForked["c1"] /\ channelForked["c2"])

\* RUN-02 (temporal liveness): Every compromised non-root member is eventually
\* removed from both RBAC and MLS (all leaves deleted).
Prop_RUN02_RevocationLiveness ==
    \A d \in Devices :
        []((d \in compromised /\ d /= Creator /\ rbacRole[d] /= "None")
           => <>(rbacRole[d] = "None" /\ mlsLeaves[d] = 0))

\* SEC-02 (Green): No duplicate device identity leaves exist in the group
Inv_SEC02_NoDuplicateLeaves ==
    \A d \in Devices : mlsLeaves[d] <= 1

\* Monotonic epoch safety
Prop_MonotonicEpoch ==
    [][mlsEpoch' >= mlsEpoch]_vars

\* Combined Red/Green safety invariant
Inv_AllSafety ==
    /\ Inv_SEC01_MlsMatchesRbac
    /\ Inv_SEC02_RemovedLosesEpochKey
    /\ Inv_SEC03_NoForkOrPcsFailure
    /\ Inv_RUN02_NoRevocationDeadlock

Inv_GreenSafety ==
    /\ Inv_AllSafety
    /\ Inv_SEC02_NoDuplicateLeaves

=============================================================================
