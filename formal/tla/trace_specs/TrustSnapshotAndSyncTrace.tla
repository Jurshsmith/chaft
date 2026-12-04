---------------------- MODULE TrustSnapshotAndSyncTrace ----------------------
EXTENDS TrustSnapshotAndSync, TraceData

VARIABLE traceIdx

traceVars == <<traceIdx, vars>>

ASSUME MODE = "GREEN"
ASSUME Len(Trace) >= 1

TraceInit ==
    /\ Init
    /\ traceIdx = 1

DispatchStep(rec) ==
    \/ /\ rec.action = "OwnerRevokesMemberM"
       /\ OwnerRevokesMemberM
       /\ "MemberM" \in monotonicRevoked'
    \/ /\ rec.action = "AttackerForgesSnapshot"
       /\ AttackerForgesSnapshot
       /\ forgedSnapshotMinted'
    \/ /\ rec.action = "AttackerPublishesWithSnapshot"
       /\ AttackerPublishesWithSnapshot
    \/ /\ rec.action = "RevokedMemberPublishesWithSnapshot"
       /\ RevokedMemberPublishesWithSnapshot
    \/ /\ rec.action = "RejectForgedPublish"
       /\ RejectForgedPublish
    \/ /\ rec.action = "RejectRevokedPublish"
       /\ RejectRevokedPublish
    \/ /\ rec.action = "PullPeerAFromPeerB"
       /\ PullPeerAFromPeerB
    \/ /\ rec.action = "PullPeerCFromPeerA"
       /\ PullPeerCFromPeerA
    \/ /\ rec.action = "RbsrStep"
       /\ RbsrStep
    \/ /\ rec.action = "FetchNextPage"
       /\ FetchNextPage
    \/ /\ rec.action = "PromoteLowerRow"
       /\ PromoteLowerRow

TraceStep ==
    /\ traceIdx <= Len(Trace)
    /\ DispatchStep(Trace[traceIdx])
    /\ traceIdx' = traceIdx + 1

Done ==
    /\ traceIdx > Len(Trace)
    /\ UNCHANGED traceVars

TraceNext ==
    \/ TraceStep
    \/ Done

TraceSpec ==
    /\ TraceInit
    /\ [][TraceNext]_traceVars
    /\ WF_traceVars(TraceStep)

TraceCompleted == <>(traceIdx > Len(Trace))

=============================================================================
