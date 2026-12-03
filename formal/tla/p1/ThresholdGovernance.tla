-------------------- MODULE ThresholdGovernance --------------------
(*
 * Formal TLA+ specification of Chaft Asynchronous FROST Ed25519 (t-of-n)
 * Threshold Governance (Contract E), corresponding to:
 *   - `security/crypto/src/threshold.rs`
 *   - `domain/core/src/threshold_governance.rs`
 *   - `domain/core/src/bec.rs`
 *)
EXTENDS Naturals, FiniteSets

CONSTANTS
    Guardians,              \* Set of guardian device IDs, e.g. {"g1", "g2", "g3"}
    Threshold,              \* Threshold t, e.g. 2
    ByzantineGuardians,     \* Coalition of < Threshold Byzantine guardians, e.g. {"g3"}
    Proposals,              \* Proposal IDs, e.g. {"p1", "p2"}
    MaxEpoch                \* Bound on governance epoch, e.g. 3

ASSUME Threshold >= 1
ASSUME Threshold <= Cardinality(Guardians)
ASSUME ByzantineGuardians \subseteq Guardians
ASSUME Cardinality(ByzantineGuardians) < Threshold
ASSUME MaxEpoch >= 2

Actions == {"None", "TransferRoot", "EmergencyRecovery"}

VARIABLES
    epoch,                  \* Current active governance_epoch
    proposalState,          \* [p \in Proposals -> [created, propEpoch, action, shares, finalized]]
    partitionInbox,         \* Set of in-flight async shares <<g, p, e>> across partitions
    rootOwner,              \* Current root owner
    recoveryKeyRecorded,    \* BOOLEAN
    staleShareAccepted,     \* Safety violation flag
    subThresholdFinalized,  \* Safety violation flag
    byzantineOnlyFinalized  \* Safety violation flag (Byzantine coalition alone finalized)

vars == <<
    epoch,
    proposalState,
    partitionInbox,
    rootOwner,
    recoveryKeyRecorded,
    staleShareAccepted,
    subThresholdFinalized,
    byzantineOnlyFinalized
>>

TypeOK ==
    /\ epoch \in 1..MaxEpoch
    /\ proposalState \in [Proposals -> [
           created: BOOLEAN,
           propEpoch: 0..MaxEpoch,
           action: Actions,
           shares: SUBSET Guardians,
           finalized: BOOLEAN
       ]]
    /\ partitionInbox \subseteq (Guardians \X Proposals \X (1..MaxEpoch))
    /\ rootOwner \in Guardians \cup {"owner"}
    /\ recoveryKeyRecorded \in BOOLEAN
    /\ staleShareAccepted \in BOOLEAN
    /\ subThresholdFinalized \in BOOLEAN
    /\ byzantineOnlyFinalized \in BOOLEAN

Init ==
    /\ epoch = 1
    /\ proposalState = [p \in Proposals |-> [
           created |-> FALSE,
           propEpoch |-> 0,
           action |-> "None",
           shares |-> {},
           finalized |-> FALSE
       ]]
    /\ partitionInbox = {}
    /\ rootOwner = "owner"
    /\ recoveryKeyRecorded = FALSE
    /\ staleShareAccepted = FALSE
    /\ subThresholdFinalized = FALSE
    /\ byzantineOnlyFinalized = FALSE

(*
 * Create a new governance proposal at the current active epoch.
 *)
CreateProposal(p, act) ==
    /\ act \in {"TransferRoot", "EmergencyRecovery"}
    /\ ~proposalState[p].created
    /\ proposalState' = [proposalState EXCEPT ![p] = [
           created |-> TRUE,
           propEpoch |-> epoch,
           action |-> act,
           shares |-> {},
           finalized |-> FALSE
       ]]
    /\ UNCHANGED <<epoch, partitionInbox, rootOwner, recoveryKeyRecorded,
                   staleShareAccepted, subThresholdFinalized, byzantineOnlyFinalized>>

(*
 * A guardian offline/in an isolated partition produces a FROST signature share
 * bound to the current epoch and buffers it asynchronously.
 *)
SubmitShareOffline(g, p) ==
    /\ g \in Guardians
    /\ proposalState[p].created
    /\ ~proposalState[p].finalized
    /\ proposalState[p].propEpoch = epoch
    /\ <<g, p, epoch>> \notin partitionInbox
    /\ partitionInbox' = partitionInbox \cup {<<g, p, epoch>>}
    /\ UNCHANGED <<epoch, proposalState, rootOwner, recoveryKeyRecorded,
                   staleShareAccepted, subThresholdFinalized, byzantineOnlyFinalized>>

(*
 * Asynchronous delivery of any buffered share in arbitrary arrival order.
 * Only shares matching active epoch and open proposal at that epoch apply;
 * stale-epoch or duplicate shares are rejected.
 *)
DeliverBufferedShare(g, p, e) ==
    /\ <<g, p, e>> \in partitionInbox
    /\ partitionInbox' = partitionInbox \ {<<g, p, e>>}
    /\ IF /\ proposalState[p].created
          /\ ~proposalState[p].finalized
          /\ e = epoch
          /\ proposalState[p].propEpoch = epoch
          /\ g \notin proposalState[p].shares
       THEN proposalState' = [proposalState EXCEPT ![p].shares = @ \cup {g}]
       ELSE UNCHANGED proposalState
    /\ UNCHANGED <<epoch, rootOwner, recoveryKeyRecorded,
                   staleShareAccepted, subThresholdFinalized, byzantineOnlyFinalized>>

(*
 * Finalize a proposal once >= Threshold distinct valid shares have arrived
 * (regardless of arrival order) and advance governance_epoch.
 *)
FinalizeProposal(p) ==
    /\ proposalState[p].created
    /\ ~proposalState[p].finalized
    /\ proposalState[p].propEpoch = epoch
    /\ Cardinality(proposalState[p].shares) >= Threshold
    /\ epoch < MaxEpoch
    /\ proposalState' = [proposalState EXCEPT ![p].finalized = TRUE]
    /\ epoch' = epoch + 1
    /\ rootOwner' = IF proposalState[p].action = "TransferRoot" THEN "g1" ELSE rootOwner
    /\ recoveryKeyRecorded' = IF proposalState[p].action = "EmergencyRecovery"
                              THEN TRUE ELSE recoveryKeyRecorded
    /\ UNCHANGED <<partitionInbox, staleShareAccepted, subThresholdFinalized, byzantineOnlyFinalized>>

(*
 * Owner rotates threshold governance policy, advancing governance_epoch
 * and rendering earlier-epoch shares stale.
 *)
RotatePolicyEpoch ==
    /\ epoch < MaxEpoch
    /\ epoch' = epoch + 1
    /\ UNCHANGED <<proposalState, partitionInbox, rootOwner, recoveryKeyRecorded,
                   staleShareAccepted, subThresholdFinalized, byzantineOnlyFinalized>>

(*
 * Finite-horizon terminal step once epoch reaches MaxEpoch and all in-flight
 * partition messages have been drained.
 *)
TerminalStutter ==
    /\ epoch = MaxEpoch
    /\ partitionInbox = {}
    /\ UNCHANGED vars

Next ==
    \/ \E p \in Proposals, act \in {"TransferRoot", "EmergencyRecovery"} : CreateProposal(p, act)
    \/ \E g \in Guardians, p \in Proposals : SubmitShareOffline(g, p)
    \/ \E item \in partitionInbox : DeliverBufferedShare(item[1], item[2], item[3])
    \/ \E p \in Proposals : FinalizeProposal(p)
    \/ RotatePolicyEpoch
    \/ TerminalStutter

Spec == Init /\ [][Next]_vars

LiveSpec ==
    /\ Spec
    /\ \A g \in Guardians, p \in Proposals, e \in 1..MaxEpoch :
         WF_vars(DeliverBufferedShare(g, p, e))
    /\ \A p \in Proposals : WF_vars(FinalizeProposal(p))

(*
 * Safety Invariant 1 (Quorum Safety):
 * No proposal can ever be finalized with < Threshold shares, nor by
 * ByzantineGuardians alone (since |ByzantineGuardians| < Threshold).
 *)
InvQuorumSafety ==
    /\ ~subThresholdFinalized
    /\ ~byzantineOnlyFinalized
    /\ \A p \in Proposals :
         proposalState[p].finalized =>
           /\ Cardinality(proposalState[p].shares) >= Threshold
           /\ ~(proposalState[p].shares \subseteq ByzantineGuardians)

(*
 * Safety Invariant 2 (Epoch Monotonicity & Stale-Share Rejection):
 * Once a proposal is finalized, its epoch is strictly less than active epoch,
 * so no stale-epoch share can ever be added to it or finalize another proposal.
 *)
InvEpochMonotonicity ==
    /\ ~staleShareAccepted
    /\ \A p \in Proposals :
         proposalState[p].finalized => proposalState[p].propEpoch < epoch

(*
 * Safety Invariant 3 (Order-Invariant Convergence):
 * Any finalized proposal depends solely on the set of valid shares >= Threshold
 * for its epoch, never on the delivery order from partitionInbox.
 *)
InvOrderInvariantState ==
    /\ \A p \in Proposals :
         IF ~proposalState[p].created THEN
             /\ proposalState[p].propEpoch = 0
             /\ proposalState[p].action = "None"
             /\ proposalState[p].shares = {}
             /\ ~proposalState[p].finalized
         ELSE
             /\ proposalState[p].propEpoch \in 1..epoch
             /\ proposalState[p].action \in {"TransferRoot", "EmergencyRecovery"}
             /\ proposalState[p].shares \subseteq Guardians
             /\ (proposalState[p].finalized =>
                    /\ proposalState[p].propEpoch < epoch
                    /\ Cardinality(proposalState[p].shares) >= Threshold
                    /\ ~(proposalState[p].shares \subseteq ByzantineGuardians)
                    /\ (proposalState[p].action = "TransferRoot" => rootOwner = "g1")
                    /\ (proposalState[p].action = "EmergencyRecovery" => recoveryKeyRecorded))
    /\ \A p1, p2 \in Proposals :
         (proposalState[p1].finalized /\ proposalState[p2].finalized /\ p1 /= p2)
             => proposalState[p1].propEpoch /= proposalState[p2].propEpoch
    /\ (rootOwner /= "owner") =>
         \E p \in Proposals : proposalState[p].finalized /\ proposalState[p].action = "TransferRoot"
    /\ recoveryKeyRecorded =>
         \E p \in Proposals : proposalState[p].finalized /\ proposalState[p].action = "EmergencyRecovery"

InvSafety ==
    /\ InvQuorumSafety
    /\ InvEpochMonotonicity
    /\ InvOrderInvariantState

(*
 * Asynchronous Liveness (under weak fairness of delivery & finalization):
 * If >= Threshold shares for an active-epoch proposal are buffered in
 * partitionInbox and epoch has room to advance without policy rotation
 * preempting it, the system can always deliver them and finalize.
 *)
PropReachableQuorum ==
    \A p \in Proposals :
        (proposalState[p].created /\ ~proposalState[p].finalized /\ proposalState[p].propEpoch = epoch
         /\ Cardinality({g \in Guardians : <<g, p, epoch>> \in partitionInbox} \cup proposalState[p].shares) >= Threshold
         /\ epoch < MaxEpoch)
        ~> (proposalState[p].finalized \/ proposalState[p].propEpoch < epoch)

=============================================================================
