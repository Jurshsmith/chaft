------------------------ MODULE OpenMlsLifecycleTrace ------------------------
EXTENDS OpenMlsLifecycleAndRevocation, Sequences, TraceData

VARIABLE traceIdx

traceVars == <<traceIdx, vars>>

ASSUME MODE = "GREEN"
ASSUME Len(Trace) >= 1

TraceInit ==
    /\ Init
    /\ traceIdx = 1

DispatchStep(rec) ==
    \/ /\ rec.action = "AddMlsMember"
       /\ \E a, t \in Devices :
            /\ rec.actor = a
            /\ rec.target = t
            /\ AddMlsMember(a, t)
            /\ mlsEpoch' = rec.epoch + 1
            /\ mlsLeaves'[t] = 1
    \/ /\ rec.action = "NonCreatorSelfUpdate"
       /\ \E d \in Devices :
            /\ rec.actor = d
            /\ NonCreatorSelfUpdate(d)
            /\ mlsEpoch' = rec.epoch + 1
            /\ ~pcsBlocked'
    \/ /\ rec.action = "ConcurrentCommitsAtSameEpoch"
       /\ ConcurrentCommitsAtSameEpoch
       /\ ~wsForked'
       /\ wsForked' = rec.wsForked
       /\ rec.resolvedEpoch + 1 <= mlsEpoch'
    \/ /\ rec.action = "PublishMismatchedCommit"
       /\ \E o, s, t \in Devices :
            /\ rec.outerAuthor = o
            /\ rec.innerSender = s
            /\ rec.target = t
            /\ PublishMismatchedCommit(o, s, t)
    \/ /\ rec.action = "ApplyGroupCommit"
       /\ \E r \in Devices :
            /\ rec.reader = r
            /\ IF rec.accepted = TRUE
               THEN /\ \E s \in Devices : rec.sender = s /\ (CanManageMls(s) \/ CanSelfUpdate(s))
                    /\ mlsLeaves[r] > 0
                    /\ rbacRole[r] /= "None"
                    /\ mlsEpoch' = rec.epoch + 1
                    /\ UNCHANGED <<rbacRole, mlsLeaves, removedDevices, compromised,
                                   channelMembers, channelForked, wsForked, pcsBlocked,
                                   revocationBlocked, unauthorizedCommitApplied, inFlightCommit>>
                    /\ ~unauthorizedCommitApplied'
               ELSE /\ ApplyGroupCommit(r)
                    /\ ~unauthorizedCommitApplied'
                    /\ mlsEpoch' = mlsEpoch
    \/ /\ rec.action = "RemoveMember"
       /\ \E a, t \in Devices :
            /\ rec.actor = a
            /\ rec.target = t
            /\ RemoveMember(a, t)
            /\ mlsLeaves'[t] = rec.remainingLeaves
            /\ rbacRole'[t] = "None"
    \/ /\ rec.action = "CompromiseDevice"
       /\ \E d \in Devices :
            /\ rec.device = d
            /\ CompromiseDevice(d)
    \/ /\ rec.action = "ForkUnrelatedChannel"
       /\ \E c \in Channels :
            /\ rec.channel = c
            /\ ForkUnrelatedChannel(c)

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
