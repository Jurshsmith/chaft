----------------------- MODULE PendingCommitCrashTrace -----------------------
EXTENDS PendingCommitCrash, TraceData

VARIABLE traceIdx

traceVars == <<traceIdx, vars>>

ASSUME MODE = "GREEN"
ASSUME Len(Trace) >= 1

TraceInit ==
    /\ Init
    /\ traceIdx = 1

DispatchStep(rec) ==
    \/ /\ rec.action = "AcquireLockReadAndBegin"
       /\ \E w \in Writers :
            /\ rec.writer = w
            /\ rec.op = nextOpId
            /\ AcquireLockReadAndBegin(w)
    \/ /\ rec.action = "WriteKeyFile"
       /\ \E w \in Writers :
            /\ rec.writer = w
            /\ rec.op = assignedOp[w]
            /\ WriteKeyFile(w)
            /\ keyCache'.epoch = rec.epoch
            /\ keyCache'.lastOp = rec.op
    \/ /\ rec.action = "AppendEventSuccess"
       /\ \E w \in Writers :
            /\ rec.writer = w
            /\ rec.op = assignedOp[w]
            /\ AppendEventSuccess(w)
            /\ Len(sqliteWal') >= 1
            /\ sqliteWal'[Len(sqliteWal')].ev = rec.op
            /\ sqliteWal'[Len(sqliteWal')].epoch = rec.epoch
    \/ /\ rec.action = "AppendEventFail"
       /\ \E w \in Writers :
            /\ rec.writer = w
            /\ rec.op = assignedOp[w]
            /\ AppendEventFail(w)
    \/ /\ rec.action = "CommitGuard"
       /\ \E w \in Writers :
            /\ rec.writer = w
            /\ rec.op = assignedOp[w]
            /\ CommitGuard(w)
    \/ /\ rec.action = "RollbackGuard"
       /\ \E w \in Writers :
            /\ rec.writer = w
            /\ rec.op = assignedOp[w]
            /\ RollbackGuard(w)
    \/ /\ rec.action = "Crash"
       /\ Crash
    \/ /\ rec.action = "ReconcileMarker"
       /\ \E op \in 1..MaxOps :
            /\ rec.op = op
            /\ EventInWal(op) = rec.eventInWal
            /\ ReconcileMarker(op)
    \/ /\ rec.action = "FinishReconcile"
       /\ FinishReconcile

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
