----------------------- MODULE IrohConnectionPoolTrace -----------------------
EXTENDS IrohConnectionPool, TraceData

VARIABLE traceIdx

traceVars == <<traceIdx, vars>>

ASSUME MODE = "GREEN"
ASSUME Len(Trace) >= 1

TraceInit ==
    /\ Init
    /\ traceIdx = 1

DispatchStep(rec) ==
    \/ /\ rec.action = "StartRequest"
       /\ \E t \in Tasks, ep \in Endpoints :
            /\ rec.task = t
            /\ rec.ep = ep
            /\ (cache[ep] /= 0 /\ ~connClosed[cache[ep]]) = rec.cacheHit
            /\ StartRequest(t, ep)
    \/ /\ rec.action = "AcquireGate"
       /\ \E t \in Tasks :
            /\ rec.task = t
            /\ taskEp[t] = rec.ep
            /\ (cache[taskEp[t]] /= 0 /\ ~connClosed[cache[taskEp[t]]]) = rec.cacheHit
            /\ AcquireGate(t)
    \/ /\ rec.action = "ConnectSuccess"
       /\ \E t \in Tasks :
            /\ rec.task = t
            /\ taskEp[t] = rec.ep
            /\ nextConnId = rec.connId
            /\ ConnectSuccess(t)
            /\ cache'[rec.ep] = rec.connId
            /\ (IF rec.evictedEp /= "NONE" THEN cache'[rec.evictedEp] = 0 ELSE TRUE)
            /\ ~killedByEviction'
    \/ /\ rec.action = "ConnectFail"
       /\ \E t \in Tasks :
            /\ rec.task = t
            /\ taskEp[t] = rec.ep
            /\ ConnectFail(t)
    \/ /\ rec.action = "AsyncCancel"
       /\ \E t \in Tasks :
            /\ rec.task = t
            /\ taskEp[t] = rec.ep
            /\ AsyncCancel(t)
    \/ /\ rec.action = "StreamSucceed"
       /\ \E t \in Tasks :
            /\ rec.task = t
            /\ taskEp[t] = rec.ep
            /\ taskConn[t] = rec.connId
            /\ StreamSucceed(t)
    \/ /\ rec.action = "StreamFail"
       /\ \E t \in Tasks :
            /\ rec.task = t
            /\ taskEp[t] = rec.ep
            /\ taskConn[t] = rec.connId
            /\ StreamFail(t)
    \/ /\ rec.action = "RemoveAfterStreamError"
       /\ \E t \in Tasks :
            /\ rec.task = t
            /\ taskEp[t] = rec.ep
            /\ taskConn[t] = rec.connId
            /\ ((cache[taskEp[t]] = taskConn[t] /\ cache[taskEp[t]] /= 0) = rec.removed)
            /\ RemoveAfterStreamError(t)
            /\ ~toctouClosedMismatch'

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
