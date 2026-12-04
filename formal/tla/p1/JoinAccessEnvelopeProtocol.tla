--------------------- MODULE JoinAccessEnvelopeProtocol ---------------------
EXTENDS Naturals, FiniteSets, TLC

CONSTANTS
    MODE,       \* "RED" (current join_request_outbox.rs / join_response_outbox.rs) or "GREEN"
    EntryIds,   \* e.g. {"e1"}
    Workers,    \* e.g. {"w1", "w2"}
    MaxGen      \* Upper bound on payload generations (e.g. 4)

ASSUME MODE \in {"RED", "GREEN"}
ASSUME MaxGen >= 2

Statuses == {"Pending", "Delivered", "Failed", "Acknowledged"}
TerminalStatuses == {"Delivered", "Acknowledged"}
OptWorkers == Workers \cup {"NONE"}
WorkerPcs == {"idle", "queue_write", "mark_write"}

DiskEntryType == [exists: BOOLEAN, status: Statuses, payloadGen: 0..MaxGen]

VARIABLES
    disk,              \* [EntryIds -> DiskEntryType]
    lockOwner,         \* [EntryIds -> OptWorkers] (used in GREEN mode only)
    workerPc,          \* [Workers -> WorkerPcs]
    workerEntry,       \* [Workers -> EntryIds]
    workerBuf,         \* [Workers -> DiskEntryType]
    workerTargetStatus,\* [Workers -> Statuses]
    workerNewGen,      \* [Workers -> 0..MaxGen]
    nextGen,           \* [EntryIds -> 1..(MaxGen + 1)]
    deliveredGen,      \* [EntryIds -> 0..MaxGen] (highest gen truly delivered)
    ackedGen,          \* [EntryIds -> 0..MaxGen] (highest gen acknowledged via Ack)
    silentMessageLoss, \* Ghost flag: ListDue deleted an undelivered/unacked gen
    ackResurrected     \* Ghost flag: MarkWrite recreated an already-acked entry

vars == <<
    disk, lockOwner, workerPc, workerEntry, workerBuf,
    workerTargetStatus, workerNewGen, nextGen,
    deliveredGen, ackedGen, silentMessageLoss, ackResurrected
>>

Max2(a, b) == IF a >= b THEN a ELSE b

TypeOK ==
    /\ disk \in [EntryIds -> DiskEntryType]
    /\ lockOwner \in [EntryIds -> OptWorkers]
    /\ workerPc \in [Workers -> WorkerPcs]
    /\ workerEntry \in [Workers -> EntryIds]
    /\ workerBuf \in [Workers -> DiskEntryType]
    /\ workerTargetStatus \in [Workers -> Statuses]
    /\ workerNewGen \in [Workers -> 0..MaxGen]
    /\ nextGen \in [EntryIds -> 1..(MaxGen + 1)]
    /\ deliveredGen \in [EntryIds -> 0..MaxGen]
    /\ ackedGen \in [EntryIds -> 0..MaxGen]
    /\ silentMessageLoss \in BOOLEAN
    /\ ackResurrected \in BOOLEAN

Init ==
    /\ disk = [id \in EntryIds |-> [exists |-> FALSE, status |-> "Pending", payloadGen |-> 0]]
    /\ lockOwner = [id \in EntryIds |-> "NONE"]
    /\ workerPc = [w \in Workers |-> "idle"]
    /\ workerEntry = [w \in Workers |-> CHOOSE id \in EntryIds : TRUE]
    /\ workerBuf = [w \in Workers |-> [exists |-> FALSE, status |-> "Pending", payloadGen |-> 0]]
    /\ workerTargetStatus = [w \in Workers |-> "Pending"]
    /\ workerNewGen = [w \in Workers |-> 0]
    /\ nextGen = [id \in EntryIds |-> 1]
    /\ deliveredGen = [id \in EntryIds |-> 0]
    /\ ackedGen = [id \in EntryIds |-> 0]
    /\ silentMessageLoss = FALSE
    /\ ackResurrected = FALSE

(*
 * queue_join_{request,response}_outbox_entry step 1:
 * Reads existing entry (without holding any cross-call lock in RED mode).
 *)
QueueRead(w, id) ==
    /\ workerPc[w] = "idle"
    /\ nextGen[id] <= MaxGen
    /\ MODE = "GREEN" => lockOwner[id] = "NONE"
    /\ lockOwner' = IF MODE = "GREEN"
                    THEN [lockOwner EXCEPT ![id] = w]
                    ELSE lockOwner
    /\ workerPc' = [workerPc EXCEPT ![w] = "queue_write"]
    /\ workerEntry' = [workerEntry EXCEPT ![w] = id]
    /\ workerBuf' = [workerBuf EXCEPT ![w] = disk[id]]
    /\ workerNewGen' = [workerNewGen EXCEPT ![w] = nextGen[id]]
    /\ nextGen' = [nextGen EXCEPT ![id] = nextGen[id] + 1]
    /\ UNCHANGED <<disk, workerTargetStatus, deliveredGen, ackedGen,
                   silentMessageLoss, ackResurrected>>

(*
 * queue_join_{request,response}_outbox_entry step 2:
 * In RED mode: preserves `existing.status` (lines 318-321 / 301-304), so
 * re-queueing an existing Delivered/Acknowledged entry leaves it terminal!
 * In GREEN mode: resets status to "Pending" under lock.
 *)
QueueWrite(w) ==
    /\ workerPc[w] = "queue_write"
    /\ LET id == workerEntry[w]
           existing == workerBuf[w]
           gen == workerNewGen[w]
           newStatus == IF MODE = "RED"
                        THEN (IF existing.exists THEN existing.status ELSE "Pending")
                        ELSE "Pending"
       IN
       /\ disk' = [disk EXCEPT ![id] = [exists |-> TRUE, status |-> newStatus, payloadGen |-> gen]]
       /\ lockOwner' = IF MODE = "GREEN"
                       THEN [lockOwner EXCEPT ![id] = "NONE"]
                       ELSE lockOwner
       /\ workerPc' = [workerPc EXCEPT ![w] = "idle"]
       /\ UNCHANGED <<workerEntry, workerBuf, workerTargetStatus, workerNewGen,
                      nextGen, deliveredGen, ackedGen,
                      silentMessageLoss, ackResurrected>>

(*
 * mark_join_{request,response}_outbox_entry step 1:
 * Reads existing entry from disk. Only succeeds if file exists.
 *)
MarkRead(w, id, targetStatus) ==
    /\ workerPc[w] = "idle"
    /\ disk[id].exists = TRUE
    /\ targetStatus \in {"Pending", "Delivered", "Failed", "Acknowledged"}
    /\ MODE = "GREEN" => lockOwner[id] = "NONE"
    /\ lockOwner' = IF MODE = "GREEN"
                    THEN [lockOwner EXCEPT ![id] = w]
                    ELSE lockOwner
    /\ workerPc' = [workerPc EXCEPT ![w] = "mark_write"]
    /\ workerEntry' = [workerEntry EXCEPT ![w] = id]
    /\ workerBuf' = [workerBuf EXCEPT ![w] = disk[id]]
    /\ workerTargetStatus' = [workerTargetStatus EXCEPT ![w] = targetStatus]
    /\ UNCHANGED <<disk, workerNewGen, nextGen, deliveredGen, ackedGen,
                   silentMessageLoss, ackResurrected>>

(*
 * mark_join_{request,response}_outbox_entry step 2:
 * Writes mutated entry via temp file + fs::rename.
 * In RED mode: rename unconditionally creates/overwrites final_path even if
 * Ack deleted the entry in between MarkRead and MarkWrite!
 *)
MarkWrite(w) ==
    /\ workerPc[w] = "mark_write"
    /\ LET id == workerEntry[w]
           readEntry == workerBuf[w]
           tStatus == workerTargetStatus[w]
           wasAcked == (~disk[id].exists /\ ackedGen[id] >= readEntry.payloadGen)
       IN
       /\ IF MODE = "RED"
          THEN /\ disk' = [disk EXCEPT ![id] = [
                       exists |-> TRUE,
                       status |-> tStatus,
                       payloadGen |-> readEntry.payloadGen
                   ]]
               /\ ackResurrected' = (ackResurrected \/ wasAcked)
               /\ IF tStatus \in TerminalStatuses /\ ~wasAcked
                  THEN deliveredGen' = [deliveredGen EXCEPT ![id] = Max2(deliveredGen[id], readEntry.payloadGen)]
                  ELSE UNCHANGED deliveredGen
          ELSE \* GREEN: locked + only update if still exists with matching gen
               /\ IF disk[id].exists /\ disk[id].payloadGen = readEntry.payloadGen
                  THEN /\ disk' = [disk EXCEPT ![id] = [
                               exists |-> TRUE,
                               status |-> tStatus,
                               payloadGen |-> readEntry.payloadGen
                           ]]
                       /\ IF tStatus \in TerminalStatuses
                          THEN deliveredGen' = [deliveredGen EXCEPT ![id] = Max2(deliveredGen[id], readEntry.payloadGen)]
                          ELSE UNCHANGED deliveredGen
                  ELSE UNCHANGED <<disk, deliveredGen>>
               /\ UNCHANGED ackResurrected
       /\ lockOwner' = IF MODE = "GREEN"
                       THEN [lockOwner EXCEPT ![id] = "NONE"]
                       ELSE lockOwner
       /\ workerPc' = [workerPc EXCEPT ![w] = "idle"]
       /\ UNCHANGED <<workerEntry, workerBuf, workerTargetStatus, workerNewGen,
                      nextGen, ackedGen, silentMessageLoss>>

(*
 * runtime_ack_join_{request,response}_outbox_entry_result:
 * Removes the outbox entry file on disk.
 *)
Ack(w, id) ==
    /\ workerPc[w] = "idle"
    /\ disk[id].exists = TRUE
    /\ MODE = "GREEN" => lockOwner[id] = "NONE"
    /\ ackedGen' = [ackedGen EXCEPT ![id] = Max2(ackedGen[id], disk[id].payloadGen)]
    /\ disk' = [disk EXCEPT ![id].exists = FALSE]
    /\ UNCHANGED <<lockOwner, workerPc, workerEntry, workerBuf,
                   workerTargetStatus, workerNewGen, nextGen,
                   deliveredGen, silentMessageLoss, ackResurrected>>

(*
 * runtime_list_due_join_{request,response}_outbox_result:
 * Scans disk; if entry has terminal status (Delivered or Acknowledged),
 * immediately deletes the file (`fs::remove_file`).
 * If the deleted payloadGen was never delivered or acked, that payload is silently lost!
 *)
ListDueScan(id) ==
    /\ disk[id].exists = TRUE
    /\ disk[id].status \in TerminalStatuses
    /\ MODE = "GREEN" => lockOwner[id] = "NONE"
    /\ LET gen == disk[id].payloadGen
           lost == (gen > deliveredGen[id] /\ gen > ackedGen[id])
       IN
       /\ disk' = [disk EXCEPT ![id].exists = FALSE]
       /\ silentMessageLoss' = (silentMessageLoss \/ lost)
       /\ UNCHANGED <<lockOwner, workerPc, workerEntry, workerBuf,
                      workerTargetStatus, workerNewGen, nextGen,
                      deliveredGen, ackedGen, ackResurrected>>

Next ==
    \/ \E w \in Workers, id \in EntryIds :
        \/ QueueRead(w, id)
        \/ \E st \in {"Pending", "Delivered", "Failed", "Acknowledged"} : MarkRead(w, id, st)
        \/ Ack(w, id)
    \/ \E w \in Workers :
        \/ QueueWrite(w)
        \/ MarkWrite(w)
    \/ \E id \in EntryIds : ListDueScan(id)
    \/ /\ \A id \in EntryIds : nextGen[id] > MaxGen /\ ~disk[id].exists
       /\ \A w \in Workers : workerPc[w] = "idle"
       /\ UNCHANGED vars

Spec == Init /\ [][Next]_vars

\* --- FFI-01 Safety Invariants ---

\* 1. Re-queueing must never preserve stale terminal status and cause list_due to drop it.
NoSilentRequeueLoss == ~silentMessageLoss

\* 2. An acknowledged entry must never be resurrected on disk by a racing mark().
NoAckResurrection ==
    /\ ~ackResurrected
    /\ \A id \in EntryIds :
        disk[id].exists => disk[id].payloadGen > ackedGen[id]

=============================================================================
