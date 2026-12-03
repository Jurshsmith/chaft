------------------------- MODULE IrohConnectionPool -------------------------
EXTENDS Naturals, Sequences, FiniteSets, TLC

CONSTANTS
    MODE,       \* "RED" (current Chaft client.rs) or "GREEN" (fixed contract)
    Endpoints,  \* Set of endpoint identifiers, e.g. {"ep1", "ep2"}
    Tasks,      \* Set of concurrent async request tasks, e.g. {"t1", "t2"}
    MaxCache,   \* Maximum cached connections (e.g. 1)
    MaxConnId   \* Upper bound on connection IDs (e.g. 4)

ASSUME MODE \in {"RED", "GREEN"}
ASSUME MaxCache >= 1
ASSUME MaxConnId >= 2

ConnIds == 1..MaxConnId
OptConnIds == 0..MaxConnId
OptEndpoints == Endpoints \cup {"NONE"}
OptTasks == Tasks \cup {"NONE"}
TaskPcs == {"idle", "wait_gate", "connecting", "streaming", "stream_failed"}
MaxStreamsPerConn == IF MODE = "RED" THEN Cardinality(Tasks) ELSE 1

VARIABLES
    cache,                \* [Endpoints -> OptConnIds], 0 = absent
    lruOrder,             \* Seq(Endpoints), oldest at head, newest at tail
    connClosed,           \* [ConnIds -> BOOLEAN]
    gates,                \* [Endpoints -> BOOLEAN] (present in native_connection_gates)
    gateOwner,            \* [Endpoints -> OptTasks] (task holding Arc<Mutex<()>> lock)
    taskPc,               \* [Tasks -> TaskPcs]
    taskEp,               \* [Tasks -> OptEndpoints]
    taskGateRef,          \* [Tasks -> OptEndpoints] (Arc strong ref held by task)
    taskConn,             \* [Tasks -> OptConnIds]
    streamPermitsHeld,    \* [ConnIds -> 0..Cardinality(Tasks)]
    nextConnId,           \* 1..(MaxConnId + 1)
    killedByEviction,     \* Ghost flag: LRU eviction closed a conn with active stream
    toctouClosedMismatch  \* Ghost flag: error removal closed a different conn ID

vars == <<
    cache, lruOrder, connClosed, gates, gateOwner,
    taskPc, taskEp, taskGateRef, taskConn, streamPermitsHeld,
    nextConnId, killedByEviction, toctouClosedMismatch
>>

\* Remove an endpoint from a sequence (preserving order of remaining elements)
RECURSIVE RemoveSeq(_, _)
RemoveSeq(seq, elem) ==
    IF Len(seq) = 0 THEN <<>>
    ELSE IF Head(seq) = elem THEN RemoveSeq(Tail(seq), elem)
    ELSE <<Head(seq)>> \o RemoveSeq(Tail(seq), elem)

\* Move endpoint to back of LRU order (NativeConnectionCache::touch)
TouchLru(seq, ep) == RemoveSeq(seq, ep) \o <<ep>>

\* Check whether any task (other than `excl`) holds a gate Arc reference for `ep`
GateRefHeldByOther(ep, excl) ==
    \E u \in Tasks : u /= excl /\ taskGateRef[u] = ep

GateRefHeldByAny(ep) ==
    \E u \in Tasks : taskGateRef[u] = ep

CachedCount(c) ==
    Cardinality({e \in Endpoints : c[e] /= 0})

TypeOK ==
    /\ cache \in [Endpoints -> OptConnIds]
    /\ lruOrder \in Seq(Endpoints)
    /\ connClosed \in [ConnIds -> BOOLEAN]
    /\ gates \in [Endpoints -> BOOLEAN]
    /\ gateOwner \in [Endpoints -> OptTasks]
    /\ taskPc \in [Tasks -> TaskPcs]
    /\ taskEp \in [Tasks -> OptEndpoints]
    /\ taskGateRef \in [Tasks -> OptEndpoints]
    /\ taskConn \in [Tasks -> OptConnIds]
    /\ streamPermitsHeld \in [ConnIds -> 0..Cardinality(Tasks)]
    /\ nextConnId \in 1..(MaxConnId + 1)
    /\ killedByEviction \in BOOLEAN
    /\ toctouClosedMismatch \in BOOLEAN

Init ==
    /\ cache = [e \in Endpoints |-> 0]
    /\ lruOrder = <<>>
    /\ connClosed = [c \in ConnIds |-> FALSE]
    /\ gates = [e \in Endpoints |-> FALSE]
    /\ gateOwner = [e \in Endpoints |-> "NONE"]
    /\ taskPc = [t \in Tasks |-> "idle"]
    /\ taskEp = [t \in Tasks |-> "NONE"]
    /\ taskGateRef = [t \in Tasks |-> "NONE"]
    /\ taskConn = [t \in Tasks |-> 0]
    /\ streamPermitsHeld = [c \in ConnIds |-> 0]
    /\ nextConnId = 1
    /\ killedByEviction = FALSE
    /\ toctouClosedMismatch = FALSE

(*
 * IrohTransport::request_native_endpoint -> native_connection_with_cache_limit
 * Fast path: check cached_live_native_connection(ep).
 *)
StartRequest(t, ep) ==
    /\ taskPc[t] = "idle"
    /\ IF cache[ep] /= 0 /\ ~connClosed[cache[ep]]
       THEN \* Cache hit on live connection -> acquire stream permit, touch LRU, open stream
            /\ (MODE = "RED" \/ streamPermitsHeld[cache[ep]] < MaxStreamsPerConn)
            /\ lruOrder' = TouchLru(lruOrder, ep)
            /\ taskPc' = [taskPc EXCEPT ![t] = "streaming"]
            /\ taskEp' = [taskEp EXCEPT ![t] = ep]
            /\ taskConn' = [taskConn EXCEPT ![t] = cache[ep]]
            /\ streamPermitsHeld' = [streamPermitsHeld EXCEPT ![cache[ep]] = @ + 1]
            /\ UNCHANGED <<cache, connClosed, gates, gateOwner, taskGateRef,
                           nextConnId, killedByEviction, toctouClosedMismatch>>
       ELSE \* Cache miss or stale closed connection -> clean stale entry & acquire gate
            /\ IF cache[ep] /= 0 /\ connClosed[cache[ep]]
               THEN /\ cache' = [cache EXCEPT ![ep] = 0]
                    /\ lruOrder' = RemoveSeq(lruOrder, ep)
                    /\ gates' = [gates EXCEPT ![ep] = TRUE]
               ELSE /\ gates' = [gates EXCEPT ![ep] = TRUE]
                    /\ UNCHANGED <<cache, lruOrder>>
            /\ taskGateRef' = [taskGateRef EXCEPT ![t] = ep]
            /\ taskPc' = [taskPc EXCEPT ![t] = "wait_gate"]
            /\ taskEp' = [taskEp EXCEPT ![t] = ep]
            /\ UNCHANGED <<connClosed, gateOwner, taskConn, streamPermitsHeld, nextConnId,
                           killedByEviction, toctouClosedMismatch>>

(*
 * Task acquires per-endpoint connection_gate.lock().await and re-checks cache.
 *)
AcquireGate(t) ==
    /\ taskPc[t] = "wait_gate"
    /\ LET ep == taskEp[t] IN
       /\ gateOwner[ep] = "NONE"
       /\ IF cache[ep] /= 0 /\ ~connClosed[cache[ep]]
          THEN \* Double-checked cache hit: acquire stream permit, release lock & drop gate ref
               /\ (MODE = "RED" \/ streamPermitsHeld[cache[ep]] < MaxStreamsPerConn)
               /\ lruOrder' = TouchLru(lruOrder, ep)
               /\ taskConn' = [taskConn EXCEPT ![t] = cache[ep]]
               /\ streamPermitsHeld' = [streamPermitsHeld EXCEPT ![cache[ep]] = @ + 1]
               /\ taskPc' = [taskPc EXCEPT ![t] = "streaming"]
               /\ taskGateRef' = [taskGateRef EXCEPT ![t] = "NONE"]
               /\ IF MODE = "GREEN" /\ ~GateRefHeldByOther(ep, t) /\ cache[ep] = 0
                  THEN gates' = [gates EXCEPT ![ep] = FALSE]
                  ELSE UNCHANGED gates
               /\ UNCHANGED <<cache, connClosed, gateOwner, taskEp, nextConnId,
                              killedByEviction, toctouClosedMismatch>>
          ELSE \* Proceed to dial while holding gateOwner[ep]
               /\ gateOwner' = [gateOwner EXCEPT ![ep] = t]
               /\ taskPc' = [taskPc EXCEPT ![t] = "connecting"]
               /\ IF cache[ep] /= 0 /\ connClosed[cache[ep]]
                  THEN /\ cache' = [cache EXCEPT ![ep] = 0]
                       /\ lruOrder' = RemoveSeq(lruOrder, ep)
                  ELSE UNCHANGED <<cache, lruOrder>>
               /\ UNCHANGED <<connClosed, gates, taskEp, taskGateRef, taskConn,
                              streamPermitsHeld, nextConnId, killedByEviction,
                              toctouClosedMismatch>>

(*
 * local.connect(...) succeeds -> NativeConnectionCache::insert(ep, cid, MaxCache)
 * In RED mode:
 *   1. insert() calls remove(ep) + evicts LRU head and calls connection.close()
 *      killing any active in-flight stream on the evicted connection.
 *   2. native_connection_with_cache_limit returns Ok(connection) without removing
 *      gates[ep] after dropping connection_gate.
 *)
ConnectSuccess(t) ==
    /\ taskPc[t] = "connecting"
    /\ nextConnId <= MaxConnId
    /\ LET ep == taskEp[t]
           cid == nextConnId
           preCache == [cache EXCEPT ![ep] = cid]
           preOrder == RemoveSeq(lruOrder, ep) \o <<ep>>
           needEvict == CachedCount(preCache) > MaxCache
           evEp == IF needEvict THEN Head(preOrder) ELSE "NONE"
           evCid == IF needEvict THEN preCache[evEp] ELSE 0
           postCache == IF needEvict THEN [preCache EXCEPT ![evEp] = 0] ELSE preCache
           postOrder == IF needEvict THEN Tail(preOrder) ELSE preOrder
           replacedCid == cache[ep]
           evictedKillsStream ==
               /\ MODE = "RED"
               /\ needEvict
               /\ evCid /= 0
               /\ \E u \in Tasks : taskPc[u] = "streaming" /\ taskConn[u] = evCid
       IN
       /\ cache' = postCache
       /\ lruOrder' = postOrder
       /\ IF MODE = "RED"
          THEN connClosed' = [c \in ConnIds |->
                   connClosed[c]
                   \/ (replacedCid /= 0 /\ c = replacedCid)
                   \/ (needEvict /\ evCid /= 0 /\ c = evCid)]
          ELSE UNCHANGED connClosed
       /\ killedByEviction' = (killedByEviction \/ evictedKillsStream)
       /\ gateOwner' = [gateOwner EXCEPT ![ep] = "NONE"]
       /\ taskGateRef' = [taskGateRef EXCEPT ![t] = "NONE"]
       /\ taskConn' = [taskConn EXCEPT ![t] = cid]
       /\ streamPermitsHeld' = [streamPermitsHeld EXCEPT ![cid] = @ + 1]
       /\ taskPc' = [taskPc EXCEPT ![t] = "streaming"]
       /\ nextConnId' = nextConnId + 1
       /\ IF MODE = "RED"
          THEN \* Line 320-322: only removes gate for evicted endpoints if strong_count == 1
               IF needEvict /\ ~GateRefHeldByOther(evEp, t)
               THEN gates' = [gates EXCEPT ![evEp] = FALSE]
               ELSE UNCHANGED gates
          ELSE \* GREEN: drop gate entries whenever unreferenced and not needed
               gates' = [e \in Endpoints |->
                   IF e = evEp /\ needEvict /\ ~GateRefHeldByOther(evEp, t) THEN FALSE
                   ELSE IF e = ep /\ ~GateRefHeldByOther(ep, t) THEN FALSE
                   ELSE gates[e]]
       /\ UNCHANGED <<taskEp, toctouClosedMismatch>>

(*
 * local.connect(...) fails or times out -> remove_native_connection_gate_if_uncontended.
 *)
ConnectFail(t) ==
    /\ taskPc[t] = "connecting"
    /\ LET ep == taskEp[t] IN
       /\ gateOwner' = [gateOwner EXCEPT ![ep] = "NONE"]
       /\ taskGateRef' = [taskGateRef EXCEPT ![t] = "NONE"]
       /\ taskPc' = [taskPc EXCEPT ![t] = "idle"]
       /\ taskEp' = [taskEp EXCEPT ![t] = "NONE"]
       /\ IF ~GateRefHeldByOther(ep, t)
          THEN gates' = [gates EXCEPT ![ep] = FALSE]
          ELSE UNCHANGED gates
       /\ UNCHANGED <<cache, lruOrder, connClosed, taskConn, streamPermitsHeld, nextConnId,
                      killedByEviction, toctouClosedMismatch>>

(*
 * Async cancellation (Tokio select! / timeout / dropped future) while waiting on
 * gate.lock().await, local.connect().await, or active streaming.
 * In GREEN mode, RAII ConnectionGateGuard and OwnedSemaphorePermit clean both gates
 * and stream permits automatically on Drop.
 *)
AsyncCancel(t) ==
    /\ taskPc[t] \in {"wait_gate", "connecting", "streaming"}
    /\ LET ep == taskEp[t]
           wasStreaming == taskPc[t] = "streaming"
           oldCid == taskConn[t]
       IN
       /\ IF gateOwner[ep] = t
          THEN gateOwner' = [gateOwner EXCEPT ![ep] = "NONE"]
          ELSE UNCHANGED gateOwner
       /\ taskGateRef' = [taskGateRef EXCEPT ![t] = "NONE"]
       /\ taskPc' = [taskPc EXCEPT ![t] = "idle"]
       /\ taskEp' = [taskEp EXCEPT ![t] = "NONE"]
       /\ taskConn' = [taskConn EXCEPT ![t] = 0]
       /\ streamPermitsHeld' = IF wasStreaming /\ oldCid /= 0
                               THEN [streamPermitsHeld EXCEPT ![oldCid] = @ - 1]
                               ELSE streamPermitsHeld
       /\ IF MODE = "GREEN" /\ ~GateRefHeldByOther(ep, t) /\ cache[ep] = 0
          THEN gates' = [gates EXCEPT ![ep] = FALSE]
          ELSE UNCHANGED gates
       /\ UNCHANGED <<cache, lruOrder, connClosed, nextConnId,
                      killedByEviction, toctouClosedMismatch>>

(*
 * Bidirectional stream completes cleanly (only if connection is not closed).
 *)
StreamSucceed(t) ==
    /\ taskPc[t] = "streaming"
    /\ ~connClosed[taskConn[t]]
    /\ streamPermitsHeld' = [streamPermitsHeld EXCEPT ![taskConn[t]] = @ - 1]
    /\ taskPc' = [taskPc EXCEPT ![t] = "idle"]
    /\ taskEp' = [taskEp EXCEPT ![t] = "NONE"]
    /\ taskConn' = [taskConn EXCEPT ![t] = 0]
    /\ UNCHANGED <<cache, lruOrder, connClosed, gates, gateOwner,
                   taskGateRef, nextConnId, killedByEviction, toctouClosedMismatch>>

(*
 * Stream fails (either network/stream error or connection was closed underneath).
 * Leaves task at request_native_endpoint error handler after RAII stream permit drops.
 *)
StreamFail(t) ==
    /\ taskPc[t] = "streaming"
    /\ streamPermitsHeld' = [streamPermitsHeld EXCEPT ![taskConn[t]] = @ - 1]
    /\ taskPc' = [taskPc EXCEPT ![t] = "stream_failed"]
    /\ UNCHANGED <<cache, lruOrder, connClosed, gates, gateOwner,
                   taskEp, taskGateRef, taskConn, nextConnId,
                   killedByEviction, toctouClosedMismatch>>

(*
 * Stream error cache cleanup: in RED mode removes & closes whatever is cached;
 * in GREEN mode does CAS on stable_id without closing active streams.
 *)
RemoveAfterStreamError(t) ==
    /\ taskPc[t] = "stream_failed"
    /\ LET ep == taskEp[t]
           oldCid == taskConn[t]
           curCid == cache[ep]
       IN
       /\ IF MODE = "RED"
          THEN /\ IF curCid /= 0
                  THEN /\ cache' = [cache EXCEPT ![ep] = 0]
                       /\ lruOrder' = RemoveSeq(lruOrder, ep)
                       /\ connClosed' = [connClosed EXCEPT ![curCid] = TRUE]
                       /\ toctouClosedMismatch' = (toctouClosedMismatch \/ (curCid /= oldCid))
                  ELSE UNCHANGED <<cache, lruOrder, connClosed, toctouClosedMismatch>>
               /\ IF ~GateRefHeldByAny(ep)
                  THEN gates' = [gates EXCEPT ![ep] = FALSE]
                  ELSE UNCHANGED gates
          ELSE \* GREEN: CAS check on stable_id
               /\ IF curCid = oldCid /\ curCid /= 0
                  THEN /\ cache' = [cache EXCEPT ![ep] = 0]
                       /\ lruOrder' = RemoveSeq(lruOrder, ep)
                  ELSE UNCHANGED <<cache, lruOrder>>
               /\ IF ~GateRefHeldByAny(ep) /\ (curCid = 0 \/ curCid = oldCid)
                  THEN gates' = [gates EXCEPT ![ep] = FALSE]
                  ELSE UNCHANGED gates
               /\ UNCHANGED <<connClosed, toctouClosedMismatch>>
       /\ taskPc' = [taskPc EXCEPT ![t] = "idle"]
       /\ taskEp' = [taskEp EXCEPT ![t] = "NONE"]
       /\ taskConn' = [taskConn EXCEPT ![t] = 0]
       /\ UNCHANGED <<gateOwner, taskGateRef, streamPermitsHeld, nextConnId, killedByEviction>>

Next ==
    \/ \E t \in Tasks :
        \/ \E ep \in Endpoints : StartRequest(t, ep)
        \/ AcquireGate(t)
        \/ ConnectSuccess(t)
        \/ ConnectFail(t)
        \/ AsyncCancel(t)
        \/ StreamSucceed(t)
        \/ StreamFail(t)
        \/ RemoveAfterStreamError(t)
    \/ /\ nextConnId > MaxConnId
       /\ \A t \in Tasks : taskPc[t] = "idle"
       /\ UNCHANGED vars

Spec == Init /\ [][Next]_vars

\* --- NET-06 Safety Invariants ---

\* 1. LRU eviction must never close a connection with active in-flight streams.
NoActiveStreamKilledByEviction == ~killedByEviction

\* 2. Stream error cleanup must never close a newly dialed replacement connection.
NoToctouReplacementClose == ~toctouClosedMismatch

\* 3. Gate map must not retain orphaned entries when uncached and unreferenced.
NoOrphanedConnectionGate ==
    \A ep \in Endpoints :
        (gates[ep] /\ cache[ep] = 0) => GateRefHeldByAny(ep)

\* 4. Concurrent streams per connection must remain bounded.
BoundedStreamsPerConnection ==
    \A c \in ConnIds : (MODE = "GREEN" => streamPermitsHeld[c] <= MaxStreamsPerConn)

\* 5. Stream permits held must always equal active streaming tasks (zero permit leak).
ZeroStreamPermitLeak ==
    \A c \in ConnIds :
        streamPermitsHeld[c] = Cardinality({t \in Tasks : taskPc[t] = "streaming" /\ taskConn[t] = c})

=============================================================================
