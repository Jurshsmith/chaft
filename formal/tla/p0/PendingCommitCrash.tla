------------------------ MODULE PendingCommitCrash ------------------------
(***************************************************************************
 * Formal TLA+ model of Chaft dual-store crash & lock atomicity:
 *   - SQLite WAL event store (synchronous = NORMAL in RED vs FULL in GREEN)
 *   - OpenMLS / key file writes (atomic temp+fsync+rename)
 *   - PendingKeyCommitGuard marker files (un-fsynced unlink in RED vs
 *     parent-dir fsync + pre-lock guard acquisition in GREEN)
 *
 * Models:
 *   STO-01 : synchronous=NORMAL WAL split leaves key epoch > SQLite epoch
 *   RUN-01a: Pre-lock key read allows concurrent writer to clobber epoch
 *   RUN-01b: Un-fsynced marker unlink produces zombie marker on crash that
 *            rolls back newer committed key state on next LocalRuntime::open
 ***************************************************************************)
EXTENDS Naturals, Sequences, FiniteSets

CONSTANTS
    MODE,       \* "RED" or "GREEN"
    Writers,    \* e.g. {"w1", "w2"}
    MaxOps      \* e.g. 2

ASSUME MODE \in {"RED", "GREEN"}
ASSUME MaxOps \in Nat /\ MaxOps >= 1

VARIABLES
    nextOpId,           \* Next unique event/op id in 1..(MaxOps + 1)
    lockHolder,         \* Writers \cup {"none"}
    reconciling,        \* TRUE during startup reconcile_pending_key_commits
    pc,                 \* [Writers -> {"idle", "read_prelock", "marker_written", "key_written", "appended", "failed_append"}]
    readEpoch,          \* [Writers -> 0..MaxOps]
    assignedOp,         \* [Writers -> 0..MaxOps]
    keyCache,           \* [epoch: 0..MaxOps, lastOp: 0..MaxOps]
    keyDurable,         \* [epoch: 0..MaxOps, lastOp: 0..MaxOps]
    markersCache,       \* [1..MaxOps -> {"none"} \cup [prevEpoch: 0..MaxOps, prevOp: 0..MaxOps]]
    markersDurable,     \* [1..MaxOps -> {"none"} \cup [prevEpoch: 0..MaxOps, prevOp: 0..MaxOps]]
    sqliteWal,          \* Seq([ev: 1..MaxOps, epoch: 1..MaxOps])
    sqliteDurableLen    \* 0..MaxOps, prefix of sqliteWal durable on disk

vars == <<
    nextOpId, lockHolder, reconciling, pc, readEpoch, assignedOp,
    keyCache, keyDurable, markersCache, markersDurable,
    sqliteWal, sqliteDurableLen
>>

NoMarker == [present |-> FALSE, prevEpoch |-> 0, prevOp |-> 0]

EventInWal(op) ==
    \E i \in 1..Len(sqliteWal) : sqliteWal[i].ev = op

Init ==
    /\ nextOpId = 1
    /\ lockHolder = "none"
    /\ reconciling = FALSE
    /\ pc = [w \in Writers |-> "idle"]
    /\ readEpoch = [w \in Writers |-> 0]
    /\ assignedOp = [w \in Writers |-> 0]
    /\ keyCache = [epoch |-> 0, lastOp |-> 0]
    /\ keyDurable = [epoch |-> 0, lastOp |-> 0]
    /\ markersCache = [op \in 1..MaxOps |-> NoMarker]
    /\ markersDurable = [op \in 1..MaxOps |-> NoMarker]
    /\ sqliteWal = << >>
    /\ sqliteDurableLen = 0

(* ------------------------------------------------------------------------- *)
(* RED: Caller reads key state BEFORE acquiring PendingCommitLockGuard       *)
(* ------------------------------------------------------------------------- *)
ReadKeyPreLock(w) ==
    /\ MODE = "RED"
    /\ ~reconciling
    /\ pc[w] = "idle"
    /\ readEpoch' = [readEpoch EXCEPT ![w] = keyCache.epoch]
    /\ pc' = [pc EXCEPT ![w] = "read_prelock"]
    /\ UNCHANGED <<
        nextOpId, lockHolder, reconciling, assignedOp,
        keyCache, keyDurable, markersCache, markersDurable,
        sqliteWal, sqliteDurableLen
       >>

(* RED: Acquire lock and write fsynced marker after already reading stale key *)
BeginAfterPreLockRead(w) ==
    /\ MODE = "RED"
    /\ ~reconciling
    /\ pc[w] = "read_prelock"
    /\ lockHolder = "none"
    /\ nextOpId <= MaxOps
    /\ LET op == nextOpId
           rec == [present |-> TRUE, prevEpoch |-> keyCache.epoch, prevOp |-> keyCache.lastOp]
       IN
       /\ lockHolder' = w
       /\ nextOpId' = nextOpId + 1
       /\ assignedOp' = [assignedOp EXCEPT ![w] = op]
       /\ markersCache' = [markersCache EXCEPT ![op] = rec]
       \* write_secret_file fsyncs file + parent dir -> immediately durable
       /\ markersDurable' = [markersDurable EXCEPT ![op] = rec]
       /\ pc' = [pc EXCEPT ![w] = "marker_written"]
       /\ UNCHANGED <<
            reconciling, readEpoch, keyCache, keyDurable,
            sqliteWal, sqliteDurableLen
          >>

(* ------------------------------------------------------------------------- *)
(* GREEN: Acquire PendingCommitLockGuard BEFORE reading key state & marker   *)
(* ------------------------------------------------------------------------- *)
AcquireLockReadAndBegin(w) ==
    /\ MODE = "GREEN"
    /\ ~reconciling
    /\ pc[w] = "idle"
    /\ lockHolder = "none"
    /\ nextOpId <= MaxOps
    /\ LET op == nextOpId
           rec == [present |-> TRUE, prevEpoch |-> keyCache.epoch, prevOp |-> keyCache.lastOp]
       IN
       /\ lockHolder' = w
       /\ readEpoch' = [readEpoch EXCEPT ![w] = keyCache.epoch]
       /\ nextOpId' = nextOpId + 1
       /\ assignedOp' = [assignedOp EXCEPT ![w] = op]
       /\ markersCache' = [markersCache EXCEPT ![op] = rec]
       /\ markersDurable' = [markersDurable EXCEPT ![op] = rec]
       /\ pc' = [pc EXCEPT ![w] = "marker_written"]
       /\ UNCHANGED <<
            reconciling, keyCache, keyDurable,
            sqliteWal, sqliteDurableLen
          >>

(* ------------------------------------------------------------------------- *)
(* Mutate key/MLS file (write_secret_file: temp + fsync + rename + dir sync) *)
(* ------------------------------------------------------------------------- *)
WriteKeyFile(w) ==
    /\ ~reconciling
    /\ lockHolder = w
    /\ pc[w] = "marker_written"
    /\ readEpoch[w] + 1 <= MaxOps
    /\ LET newKey == [epoch |-> readEpoch[w] + 1, lastOp |-> assignedOp[w]]
       IN
       /\ keyCache' = newKey
       /\ keyDurable' = newKey
       /\ pc' = [pc EXCEPT ![w] = "key_written"]
       /\ UNCHANGED <<
            nextOpId, lockHolder, reconciling, readEpoch, assignedOp,
            markersCache, markersDurable, sqliteWal, sqliteDurableLen
          >>

(* ------------------------------------------------------------------------- *)
(* Append event to SQLite WAL                                                *)
(*   RED  : synchronous = NORMAL -> WAL entry is volatile until checkpoint   *)
(*   GREEN: synchronous = FULL   -> WAL entry is immediately durable         *)
(* ------------------------------------------------------------------------- *)
AppendEventSuccess(w) ==
    /\ ~reconciling
    /\ lockHolder = w
    /\ pc[w] = "key_written"
    /\ LET entry == [ev |-> assignedOp[w], epoch |-> keyCache.epoch]
           newWal == Append(sqliteWal, entry)
       IN
       /\ sqliteWal' = newWal
       /\ sqliteDurableLen' = IF MODE = "GREEN" THEN Len(newWal) ELSE sqliteDurableLen
       /\ pc' = [pc EXCEPT ![w] = "appended"]
       /\ UNCHANGED <<
            nextOpId, lockHolder, reconciling, readEpoch, assignedOp,
            keyCache, keyDurable, markersCache, markersDurable
          >>

AppendEventFail(w) ==
    /\ ~reconciling
    /\ lockHolder = w
    /\ pc[w] = "key_written"
    /\ pc' = [pc EXCEPT ![w] = "failed_append"]
    /\ UNCHANGED <<
        nextOpId, lockHolder, reconciling, readEpoch, assignedOp,
        keyCache, keyDurable, markersCache, markersDurable,
        sqliteWal, sqliteDurableLen
       >>

(* ------------------------------------------------------------------------- *)
(* PendingKeyCommitGuard::commit() and rollback()                            *)
(*   RED  : fs::remove_file without parent-dir fsync (durable marker stays!) *)
(*   GREEN: remove_file + sync_secret_parent_directory (durable removed)     *)
(* ------------------------------------------------------------------------- *)
CommitGuard(w) ==
    /\ ~reconciling
    /\ lockHolder = w
    /\ pc[w] = "appended"
    /\ LET op == assignedOp[w]
       IN
       /\ markersCache' = [markersCache EXCEPT ![op] = NoMarker]
       /\ markersDurable' = IF MODE = "GREEN"
                            THEN [markersDurable EXCEPT ![op] = NoMarker]
                            ELSE markersDurable
       /\ lockHolder' = "none"
       /\ pc' = [pc EXCEPT ![w] = "idle"]
       /\ readEpoch' = [readEpoch EXCEPT ![w] = 0]
       /\ assignedOp' = [assignedOp EXCEPT ![w] = 0]
       /\ UNCHANGED <<
            nextOpId, reconciling, keyCache, keyDurable,
            sqliteWal, sqliteDurableLen
          >>

RollbackGuard(w) ==
    /\ ~reconciling
    /\ lockHolder = w
    /\ pc[w] = "failed_append"
    /\ LET op == assignedOp[w]
           rec == markersCache[op]
           restored == [epoch |-> rec.prevEpoch, lastOp |-> rec.prevOp]
       IN
       /\ rec.present
       /\ keyCache' = restored
       /\ keyDurable' = restored
       /\ markersCache' = [markersCache EXCEPT ![op] = NoMarker]
       /\ markersDurable' = IF MODE = "GREEN"
                            THEN [markersDurable EXCEPT ![op] = NoMarker]
                            ELSE markersDurable
       /\ lockHolder' = "none"
       /\ pc' = [pc EXCEPT ![w] = "idle"]
       /\ readEpoch' = [readEpoch EXCEPT ![w] = 0]
       /\ assignedOp' = [assignedOp EXCEPT ![w] = 0]
       /\ UNCHANGED <<
            nextOpId, reconciling, sqliteWal, sqliteDurableLen
          >>

(* ------------------------------------------------------------------------- *)
(* OS background page-cache writeback (independent of SQLite WAL in NORMAL)  *)
(* ------------------------------------------------------------------------- *)
OsFlushDirEntry(op) ==
    /\ ~reconciling
    /\ markersCache[op] /= markersDurable[op]
    /\ markersDurable' = [markersDurable EXCEPT ![op] = markersCache[op]]
    /\ UNCHANGED <<
        nextOpId, lockHolder, reconciling, pc, readEpoch, assignedOp,
        keyCache, keyDurable, markersCache, sqliteWal, sqliteDurableLen
       >>

SqliteFlushWal ==
    /\ ~reconciling
    /\ sqliteDurableLen < Len(sqliteWal)
    /\ sqliteDurableLen' = Len(sqliteWal)
    /\ UNCHANGED <<
        nextOpId, lockHolder, reconciling, pc, readEpoch, assignedOp,
        keyCache, keyDurable, markersCache, markersDurable, sqliteWal
       >>

(* ------------------------------------------------------------------------- *)
(* Power loss / crash and reboot reconciliation (LocalRuntime::open)         *)
(* ------------------------------------------------------------------------- *)
Crash ==
    /\ ~reconciling
    /\ sqliteWal' = SubSeq(sqliteWal, 1, sqliteDurableLen)
    /\ markersCache' = markersDurable
    /\ keyCache' = keyDurable
    /\ lockHolder' = "none"
    /\ pc' = [w \in Writers |-> "idle"]
    /\ readEpoch' = [w \in Writers |-> 0]
    /\ assignedOp' = [w \in Writers |-> 0]
    /\ reconciling' = TRUE
    /\ UNCHANGED <<nextOpId, keyDurable, markersDurable, sqliteDurableLen>>

ReconcileMarker(op) ==
    /\ reconciling
    /\ markersCache[op].present
    /\ LET rec == markersCache[op]
       IN
       /\ IF EventInWal(op)
          THEN /\ keyCache' = keyCache
               /\ keyDurable' = keyDurable
          ELSE /\ keyCache' = [epoch |-> rec.prevEpoch, lastOp |-> rec.prevOp]
               /\ keyDurable' = [epoch |-> rec.prevEpoch, lastOp |-> rec.prevOp]
       /\ markersCache' = [markersCache EXCEPT ![op] = NoMarker]
       /\ markersDurable' = IF MODE = "GREEN"
                            THEN [markersDurable EXCEPT ![op] = NoMarker]
                            ELSE markersDurable
       /\ UNCHANGED <<
            nextOpId, lockHolder, reconciling, pc, readEpoch, assignedOp,
            sqliteWal, sqliteDurableLen
          >>

FinishReconcile ==
    /\ reconciling
    /\ \A op \in 1..MaxOps : ~markersCache[op].present
    /\ reconciling' = FALSE
    /\ UNCHANGED <<
        nextOpId, lockHolder, pc, readEpoch, assignedOp,
        keyCache, keyDurable, markersCache, markersDurable,
        sqliteWal, sqliteDurableLen
       >>

Next ==
    \/ \E w \in Writers :
        \/ ReadKeyPreLock(w)
        \/ BeginAfterPreLockRead(w)
        \/ AcquireLockReadAndBegin(w)
        \/ WriteKeyFile(w)
        \/ AppendEventSuccess(w)
        \/ AppendEventFail(w)
        \/ CommitGuard(w)
        \/ RollbackGuard(w)
    \/ \E op \in 1..MaxOps :
        \/ OsFlushDirEntry(op)
        \/ ReconcileMarker(op)
    \/ SqliteFlushWal
    \/ Crash
    \/ FinishReconcile

Spec == Init /\ [][Next]_vars

(* ------------------------------------------------------------------------- *)
(* Safety Invariants                                                         *)
(* ------------------------------------------------------------------------- *)
Quiescent == ~reconciling /\ lockHolder = "none"

\* STO-01: Key file epoch must never exceed committed SQLite event count
Inv_STO01_NoKeyAheadOfStore ==
    Quiescent => (keyCache.epoch <= Len(sqliteWal) /\ keyDurable.epoch <= Len(sqliteWal))

\* RUN-01a: No two committed events may claim the same epoch / clobber each other
Inv_RUN01a_NoPreLockClobber ==
    \A i, j \in 1..Len(sqliteWal) : (i /= j) => (sqliteWal[i].epoch /= sqliteWal[j].epoch)

\* RUN-01b: Zombie marker must never roll back newer committed key state
Inv_RUN01b_NoZombieRollback ==
    (Quiescent /\ (\A i, j \in 1..Len(sqliteWal) : (i /= j) => (sqliteWal[i].epoch /= sqliteWal[j].epoch)))
    => (keyCache.epoch >= Len(sqliteWal) /\ keyDurable.epoch >= Len(sqliteWal))

\* Combined P0 Dual-Store Atomicity invariant (used in Red & Green configs)
Inv_DualStoreConsistency ==
    /\ Inv_STO01_NoKeyAheadOfStore
    /\ Inv_RUN01a_NoPreLockClobber
    /\ Inv_RUN01b_NoZombieRollback

=============================================================================
