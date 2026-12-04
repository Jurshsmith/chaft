-------------------- MODULE BlobLifecycleAndGC --------------------
(*
 * Formal TLA+ specification of blob storage, attachment upload, gap-blocked
 * event persistence, in-flight transfers, and garbage collection, corresponding to:
 *   - `runtime/src/attachment_runtime.rs`: `prune_unreferenced_blobs`,
 *     `seal_and_store_attachments_pinned`
 *   - `runtime/src/blob_transfer_runtime.rs`: `pin_blob_for_gc`,
 *     `in_flight_blob_transfer_hashes`, `active_blob_gc_pin_hashes`
 *   - `runtime/src/workspace_actions/membership_and_messages.rs`:
 *     `send_message_with_attachments`
 *   - `storage/media/src/lib.rs`: `prune_unreferenced`,
 *     `remove_stale_temp_artifacts`
 *)
EXTENDS FiniteSets

CONSTANT MODE   \* "RED" (current Chaft) or "GREEN" (fixed)

ASSUME MODE \in {"RED", "GREEN"}

Blobs == {"b_committed", "b_gap", "b_inflight", "b_transfer"}
Procs == {"p_gc", "p_writer"}
EventIds == {"e_root", "e_gap", "e_msg", "e_transfer"}

VARIABLES
    storedBlobs,        \* Subset of Blobs currently persisted in BlobStore
    tempFiles,          \* Subset of [blob: Blobs, owner: Procs, active: BOOLEAN]
    persistedEvents,    \* Set of [id: EventIds, materialized: BOOLEAN, blob: Blobs]
    writerPhase,        \* "Idle" | "WritingTemp" | "BlobStoredBeforeAppend" | "EventAppended"
    transferPhase,      \* "Idle" | "InProgress" | "Committed"
    activePins          \* Active GC pin/lease set protecting in-flight uploads and transfers

vars == <<storedBlobs, tempFiles, persistedEvents, writerPhase, transferPhase, activePins>>

TypeOK ==
    /\ storedBlobs \subseteq Blobs
    /\ tempFiles \subseteq [blob: Blobs, owner: Procs, active: BOOLEAN]
    /\ persistedEvents \subseteq [id: EventIds, materialized: BOOLEAN, blob: Blobs]
    /\ writerPhase \in {"Idle", "WritingTemp", "BlobStoredBeforeAppend", "EventAppended"}
    /\ transferPhase \in {"Idle", "InProgress", "Committed"}
    /\ activePins \subseteq Blobs

Init ==
    /\ storedBlobs = {"b_committed", "b_gap"}
    /\ tempFiles = {}
    /\ persistedEvents = {
           [id |-> "e_root", materialized |-> TRUE,  blob |-> "b_committed"],
           [id |-> "e_gap",  materialized |-> FALSE, blob |-> "b_gap"]
       }
    /\ writerPhase = "Idle"
    /\ transferPhase = "Idle"
    /\ activePins = {}

(*
 * Concurrent writer `p_writer` begins `send_message_with_attachments`:
 * in GREEN, acquires GC pin for `b_inflight` before opening temp / storing blob.
 *)
WriterStartTemp ==
    /\ writerPhase = "Idle"
    /\ tempFiles' = tempFiles \cup {[blob |-> "b_inflight", owner |-> "p_writer", active |-> TRUE]}
    /\ writerPhase' = "WritingTemp"
    /\ activePins' = IF MODE = "GREEN" THEN activePins \cup {"b_inflight"} ELSE activePins
    /\ UNCHANGED <<storedBlobs, persistedEvents, transferPhase>>

(*
 * `p_writer` completes `write_file_atomically` inside `seal_and_store_attachments_pinned`,
 * persisting `b_inflight` BEFORE `sign_authorize_and_append_with_history`.
 *)
WriterCommitBlob ==
    /\ writerPhase = "WritingTemp"
    /\ [blob |-> "b_inflight", owner |-> "p_writer", active |-> TRUE] \in tempFiles
    /\ tempFiles' = tempFiles \ {[blob |-> "b_inflight", owner |-> "p_writer", active |-> TRUE]}
    /\ storedBlobs' = storedBlobs \cup {"b_inflight"}
    /\ writerPhase' = "BlobStoredBeforeAppend"
    /\ UNCHANGED <<persistedEvents, transferPhase, activePins>>

(*
 * `p_writer` appends the SignedEvent referencing `b_inflight` to SQLite EventStore
 * and releases the upload GC pin.
 *)
WriterAppendEvent ==
    /\ writerPhase = "BlobStoredBeforeAppend"
    /\ persistedEvents' = persistedEvents \cup
           {[id |-> "e_msg", materialized |-> TRUE, blob |-> "b_inflight"]}
    /\ writerPhase' = "EventAppended"
    /\ activePins' = activePins \ {"b_inflight"}
    /\ UNCHANGED <<storedBlobs, tempFiles, transferPhase>>

(*
 * Concurrent in-flight blob transfer (`BlobTransferStatus::InProgress` / GC pin).
 *)
StartInFlightTransfer ==
    /\ transferPhase = "Idle"
    /\ storedBlobs' = storedBlobs \cup {"b_transfer"}
    /\ transferPhase' = "InProgress"
    /\ activePins' = IF MODE = "GREEN" THEN activePins \cup {"b_transfer"} ELSE activePins
    /\ UNCHANGED <<tempFiles, persistedEvents, writerPhase>>

FinishInFlightTransfer ==
    /\ transferPhase = "InProgress"
    /\ persistedEvents' = persistedEvents \cup
           {[id |-> "e_transfer", materialized |-> TRUE, blob |-> "b_transfer"]}
    /\ transferPhase' = "Committed"
    /\ activePins' = activePins \ {"b_transfer"}
    /\ UNCHANGED <<storedBlobs, tempFiles, writerPhase>>

(*
 * Missing parent arrives, materializing the gap-blocked event `e_gap`.
 *)
ParentArrivesForGap ==
    /\ [id |-> "e_gap", materialized |-> FALSE, blob |-> "b_gap"] \in persistedEvents
    /\ persistedEvents' =
           (persistedEvents \ {[id |-> "e_gap", materialized |-> FALSE, blob |-> "b_gap"]})
           \cup {[id |-> "e_gap", materialized |-> TRUE, blob |-> "b_gap"]}
    /\ UNCHANGED <<storedBlobs, tempFiles, writerPhase, transferPhase, activePins>>

(*
 * `p_gc` executes `prune_unreferenced_blobs`.
 *)
GcPruneUnreferenced ==
    IF MODE = "RED" THEN
        \* RED:
        \*   - Only considers `materialized = TRUE` events (ignores gap-blocked events!)
        \*   - Ignores in-flight uploads and active transfer pins
        \*   - Deletes all temp files whose `owner /= "p_gc"` even when `active = TRUE`
        LET referenced == {ev.blob : ev \in {e \in persistedEvents : e.materialized}}
        IN
        /\ storedBlobs' = storedBlobs \cap referenced
        /\ tempFiles' = {tf \in tempFiles : tf.owner = "p_gc"}
        /\ UNCHANGED <<persistedEvents, writerPhase, transferPhase, activePins>>
    ELSE
        \* GREEN:
        \*   - Protects ALL persisted events (materialized + gap-blocked + unapplied)
        \*   - Protects ALL active in-flight upload pins and in-flight transfer leases
        \*   - Never deletes active temp files of live processes
        LET referenced == {ev.blob : ev \in persistedEvents} \cup activePins
        IN
        /\ storedBlobs' = storedBlobs \cap referenced
        /\ tempFiles' = {tf \in tempFiles : tf.owner = "p_gc" \/ tf.active}
        /\ UNCHANGED <<persistedEvents, writerPhase, transferPhase, activePins>>

DoneStutter ==
    /\ writerPhase = "EventAppended"
    /\ transferPhase = "Committed"
    /\ [id |-> "e_gap", materialized |-> TRUE, blob |-> "b_gap"] \in persistedEvents
    /\ UNCHANGED vars

Next ==
    \/ WriterStartTemp
    \/ WriterCommitBlob
    \/ WriterAppendEvent
    \/ StartInFlightTransfer
    \/ FinishInFlightTransfer
    \/ ParentArrivesForGap
    \/ GcPruneUnreferenced
    \/ DoneStutter

Spec == Init /\ [][Next]_vars

(*
 * Safety invariants (STO-03-GC & RUN-05):
 *)
GapBlobsPreserved ==
    \A ev \in persistedEvents : ev.blob \in storedBlobs

InFlightBlobPreserved ==
    (writerPhase \in {"BlobStoredBeforeAppend", "EventAppended"})
        => ("b_inflight" \in storedBlobs)

InFlightTransferPreserved ==
    (transferPhase \in {"InProgress", "Committed"})
        => ("b_transfer" \in storedBlobs)

ActiveTempPreserved ==
    (writerPhase = "WritingTemp")
        => ([blob |-> "b_inflight", owner |-> "p_writer", active |-> TRUE] \in tempFiles)

NoLiveBlobOrActiveTempDeleted ==
    /\ GapBlobsPreserved
    /\ InFlightBlobPreserved
    /\ InFlightTransferPreserved
    /\ ActiveTempPreserved

=============================================================================
