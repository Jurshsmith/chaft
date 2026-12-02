-------------------- MODULE BlobLifecycleAndGC --------------------
(*
 * Formal TLA+ specification of blob storage, attachment upload, gap-blocked
 * event persistence, and garbage collection, corresponding to:
 *   - `runtime/src/attachment_runtime.rs`: `prune_unreferenced_blobs`,
 *     `seal_and_store_attachments`
 *   - `runtime/src/workspace_actions/membership_and_messages.rs`:
 *     `send_message_with_attachments`
 *   - `storage/media/src/lib.rs`: `prune_unreferenced`,
 *     `remove_stale_temp_artifacts`, `is_stale_blob_temp_artifact`
 *
 * Bug STO-03-GC:
 *   In MODE = "RED", `prune_unreferenced_blobs` has three concurrent/crash-safe
 *   GC hazards:
 *     (a) In-flight upload hazard: `send_message_with_attachments` stores the
 *         encrypted blob via `seal_and_store_attachments` BEFORE appending the
 *         SignedEvent to SQLite `EventStore`; concurrent `prune_unreferenced_blobs`
 *         sees no referencing event and deletes the live blob!
 *     (b) Gap-blocked event hazard: `prune_unreferenced_blobs` calls
 *         `materialized_workspace_events`, which omits persisted gap-blocked
 *         events whose parent events have not yet arrived, deleting their blobs!
 *     (c) Active temp artifact hazard: `is_stale_blob_temp_artifact` deletes
 *         any `.tmp.<pid>.<counter>` file with `pid != process::id()`, even
 *         when that concurrent process is alive and actively writing the temp file!
 *)
EXTENDS FiniteSets

CONSTANT MODE   \* "RED" (current Chaft) or "GREEN" (fixed)

ASSUME MODE \in {"RED", "GREEN"}

Blobs == {"b_committed", "b_gap", "b_inflight"}
Procs == {"p_gc", "p_writer"}

VARIABLES
    storedBlobs,        \* Subset of Blobs currently persisted in BlobStore
    tempFiles,          \* Subset of [blob: Blobs, owner: Procs, active: BOOLEAN]
    persistedEvents,    \* Set of [id: {"e_root", "e_gap", "e_msg"}, materialized: BOOLEAN, blob: Blobs]
    writerPhase         \* "Idle" | "WritingTemp" | "BlobStoredBeforeAppend" | "EventAppended"

vars == <<storedBlobs, tempFiles, persistedEvents, writerPhase>>

TypeOK ==
    /\ storedBlobs \subseteq Blobs
    /\ tempFiles \subseteq [blob: Blobs, owner: Procs, active: BOOLEAN]
    /\ persistedEvents \subseteq [id: {"e_root", "e_gap", "e_msg"}, materialized: BOOLEAN, blob: Blobs]
    /\ writerPhase \in {"Idle", "WritingTemp", "BlobStoredBeforeAppend", "EventAppended"}

Init ==
    /\ storedBlobs = {"b_committed", "b_gap"}
    /\ tempFiles = {}
    /\ persistedEvents = {
           [id |-> "e_root", materialized |-> TRUE,  blob |-> "b_committed"],
           [id |-> "e_gap",  materialized |-> FALSE, blob |-> "b_gap"]
       }
    /\ writerPhase = "Idle"

(*
 * Concurrent writer `p_writer` begins `send_message_with_attachments`:
 * opens `.tmp.<pid>.<counter>` in BlobStore before atomic rename.
 *)
WriterStartTemp ==
    /\ writerPhase = "Idle"
    /\ tempFiles' = tempFiles \cup {[blob |-> "b_inflight", owner |-> "p_writer", active |-> TRUE]}
    /\ writerPhase' = "WritingTemp"
    /\ UNCHANGED <<storedBlobs, persistedEvents>>

(*
 * `p_writer` completes `write_file_atomically` inside `seal_and_store_attachments`,
 * persisting `b_inflight` BEFORE `sign_authorize_and_append_with_history`.
 *)
WriterCommitBlob ==
    /\ writerPhase = "WritingTemp"
    /\ [blob |-> "b_inflight", owner |-> "p_writer", active |-> TRUE] \in tempFiles
    /\ tempFiles' = tempFiles \ {[blob |-> "b_inflight", owner |-> "p_writer", active |-> TRUE]}
    /\ storedBlobs' = storedBlobs \cup {"b_inflight"}
    /\ writerPhase' = "BlobStoredBeforeAppend"
    /\ UNCHANGED persistedEvents

(*
 * `p_writer` appends the SignedEvent referencing `b_inflight` to SQLite EventStore.
 *)
WriterAppendEvent ==
    /\ writerPhase = "BlobStoredBeforeAppend"
    /\ persistedEvents' = persistedEvents \cup
           {[id |-> "e_msg", materialized |-> TRUE, blob |-> "b_inflight"]}
    /\ writerPhase' = "EventAppended"
    /\ UNCHANGED <<storedBlobs, tempFiles>>

(*
 * Missing parent arrives, materializing the gap-blocked event `e_gap`.
 *)
ParentArrivesForGap ==
    /\ [id |-> "e_gap", materialized |-> FALSE, blob |-> "b_gap"] \in persistedEvents
    /\ persistedEvents' =
           (persistedEvents \ {[id |-> "e_gap", materialized |-> FALSE, blob |-> "b_gap"]})
           \cup {[id |-> "e_gap", materialized |-> TRUE, blob |-> "b_gap"]}
    /\ UNCHANGED <<storedBlobs, tempFiles, writerPhase>>

(*
 * `p_gc` executes `prune_unreferenced_blobs`.
 *)
GcPruneUnreferenced ==
    IF MODE = "RED" THEN
        \* RED:
        \*   - Only considers `materialized = TRUE` events (ignores gap-blocked events!)
        \*   - Ignores in-flight uploads (`writerPhase = "BlobStoredBeforeAppend"`)
        \*   - Deletes all temp files whose `owner /= "p_gc"` even when `active = TRUE`
        LET referenced == {ev.blob : ev \in {e \in persistedEvents : e.materialized}}
        IN
        /\ storedBlobs' = storedBlobs \cap referenced
        /\ tempFiles' = {tf \in tempFiles : tf.owner = "p_gc"}
        /\ UNCHANGED <<persistedEvents, writerPhase>>
    ELSE
        \* GREEN:
        \*   - Protects ALL persisted events (materialized + gap-blocked)
        \*   - Protects in-flight attachment uploads via lease / lock
        \*   - Never deletes active temp files of live processes
        LET referenced == {ev.blob : ev \in persistedEvents}
                          \cup (IF writerPhase = "BlobStoredBeforeAppend"
                                THEN {"b_inflight"} ELSE {})
        IN
        /\ storedBlobs' = storedBlobs \cap referenced
        /\ tempFiles' = {tf \in tempFiles : tf.owner = "p_gc" \/ tf.active}
        /\ UNCHANGED <<persistedEvents, writerPhase>>

DoneStutter ==
    /\ writerPhase = "EventAppended"
    /\ [id |-> "e_gap", materialized |-> TRUE, blob |-> "b_gap"] \in persistedEvents
    /\ UNCHANGED vars

Next ==
    \/ WriterStartTemp
    \/ WriterCommitBlob
    \/ WriterAppendEvent
    \/ ParentArrivesForGap
    \/ GcPruneUnreferenced
    \/ DoneStutter

Spec == Init /\ [][Next]_vars

(*
 * Safety invariants (STO-03-GC):
 *)
GapBlobsPreserved ==
    \A ev \in persistedEvents : ev.blob \in storedBlobs

InFlightBlobPreserved ==
    (writerPhase \in {"BlobStoredBeforeAppend", "EventAppended"})
        => ("b_inflight" \in storedBlobs)

ActiveTempPreserved ==
    (writerPhase = "WritingTemp")
        => ([blob |-> "b_inflight", owner |-> "p_writer", active |-> TRUE] \in tempFiles)

NoLiveBlobOrActiveTempDeleted ==
    /\ GapBlobsPreserved
    /\ InFlightBlobPreserved
    /\ ActiveTempPreserved

=============================================================================
