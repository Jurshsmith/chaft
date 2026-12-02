-------------------- MODULE SearchIndexConsistency --------------------
(*
 * Formal TLA+ specification of FTS5 search index consistency with the workspace
 * event log, corresponding to:
 *   - `storage/search/src/lib.rs`: `SearchIndex`, `search_indexed_workspaces`,
 *     `is_workspace_indexed`, `search_limited`, `remove_message`
 *   - `runtime/src/search_runtime.rs`: `search_workspace_messages`,
 *     `reindex_workspace_search_if_key_available`
 *   - `runtime/src/workspace_actions/membership_and_messages.rs`:
 *     `delete_message` (`let _ = self.remove_message_from_search(...)`)
 *   - `network/direct/src/validation.rs`: `authorize_and_store_publish_events`
 *
 * Bug STO-04:
 *   In MODE = "RED":
 *     1. `search_indexed_workspaces` only records a boolean flag, not a
 *        workspace event watermark. Peer push (`authorize_and_store_publish_events`)
 *        appends events to SQLite `EventStore` without invalidating or refreshing
 *        the search watermark, so `search_workspace_messages` skips reindexing
 *        and misses newly pushed live messages (stale index).
 *     2. `search_workspace_messages` filters hits using `applied_event_ids.contains(&hit.event_id)`
 *        without checking `!state.messages[hit.message_id].deleted`. Because the
 *        original `MessageCreated` event remains in `applied_event_ids`, deleted
 *        messages still present in `messages_fts` (e.g. via peer push or ignored
 *        `remove_message_from_search` errors) are returned as search hits!
 *)
EXTENDS Naturals

CONSTANT MODE   \* "RED" (current Chaft) or "GREEN" (fixed)

ASSUME MODE \in {"RED", "GREEN"}

Messages == {"m1", "m2"}

VARIABLES
    storeMessages,          \* Function [m \in Messages -> {"Absent", "Live", "Deleted"}]
    ftsIndexed,             \* Function [m \in Messages -> {"Absent", "Indexed"}]
    workspaceIndexedFlag,   \* Boolean `search_indexed_workspaces` flag (RED)
    storeWatermark,         \* Monotonic EventStore mutation version
    indexWatermark,         \* Watermark recorded in search index (GREEN)
    searchReturned,         \* Subset of Messages returned by last search
    searchPerformed         \* TRUE once search_workspace_messages has executed

vars == <<
    storeMessages,
    ftsIndexed,
    workspaceIndexedFlag,
    storeWatermark,
    indexWatermark,
    searchReturned,
    searchPerformed
>>

TypeOK ==
    /\ storeMessages \in [Messages -> {"Absent", "Live", "Deleted"}]
    /\ ftsIndexed \in [Messages -> {"Absent", "Indexed"}]
    /\ workspaceIndexedFlag \in BOOLEAN
    /\ storeWatermark \in 0..6
    /\ indexWatermark \in 0..6
    /\ searchReturned \subseteq Messages
    /\ searchPerformed \in BOOLEAN

Init ==
    /\ storeMessages = [m \in Messages |-> "Absent"]
    /\ ftsIndexed = [m \in Messages |-> "Absent"]
    /\ workspaceIndexedFlag = TRUE
    /\ storeWatermark = 0
    /\ indexWatermark = 0
    /\ searchReturned = {}
    /\ searchPerformed = FALSE

(*
 * Local send: appends `MessageCreated` to EventStore and indexes plaintext.
 *)
LocalSendMessage(m) ==
    /\ storeMessages[m] = "Absent"
    /\ storeMessages' = [storeMessages EXCEPT ![m] = "Live"]
    /\ ftsIndexed' = [ftsIndexed EXCEPT ![m] = "Indexed"]
    /\ storeWatermark' = storeWatermark + 1
    /\ indexWatermark' =
           IF MODE = "GREEN" /\ indexWatermark = storeWatermark
           THEN storeWatermark + 1
           ELSE indexWatermark
    /\ searchPerformed' = FALSE
    /\ UNCHANGED <<workspaceIndexedFlag, searchReturned>>

(*
 * Peer push (`authorize_and_store_publish_events`): appends `MessageCreated`
 * directly to EventStore without updating `messages_fts` or `indexWatermark`.
 *)
PeerPushNewMessage(m) ==
    /\ storeMessages[m] = "Absent"
    /\ storeMessages' = [storeMessages EXCEPT ![m] = "Live"]
    /\ storeWatermark' = storeWatermark + 1
    /\ searchPerformed' = FALSE
    /\ UNCHANGED <<ftsIndexed, workspaceIndexedFlag, indexWatermark, searchReturned>>

(*
 * Message deleted (either via peer push/pull of `MessageDeleted` without
 * reindex, or local `delete_message` where `let _ = remove_message_from_search`
 * fails/is bypassed): EventStore marks message Deleted, while `messages_fts`
 * may still retain the old row.
 *)
DeleteMessage(m) ==
    /\ storeMessages[m] = "Live"
    /\ storeMessages' = [storeMessages EXCEPT ![m] = "Deleted"]
    /\ storeWatermark' = storeWatermark + 1
    /\ searchPerformed' = FALSE
    /\ UNCHANGED <<ftsIndexed, workspaceIndexedFlag, indexWatermark, searchReturned>>

(*
 * `search_workspace_messages`: checks index freshness and filters hits.
 *)
SearchWorkspaceMessages ==
    IF MODE = "RED" THEN
        \* RED:
        \*   - Checks boolean `workspaceIndexedFlag` (TRUE -> skips reindex!)
        \*   - Filters by `storeMessages[m] /= "Absent"` (author event applied),
        \*     failing to filter out `storeMessages[m] = "Deleted"`!
        /\ searchReturned' = {m \in Messages :
               ftsIndexed[m] = "Indexed" /\ storeMessages[m] /= "Absent"}
        /\ searchPerformed' = TRUE
        /\ UNCHANGED <<storeMessages, ftsIndexed, workspaceIndexedFlag,
                       storeWatermark, indexWatermark>>
    ELSE
        \* GREEN:
        \*   - Checks `indexWatermark = storeWatermark`; if stale, reindexes
        \*     all live non-deleted messages and updates `indexWatermark`.
        \*   - Filters hits strictly against `storeMessages[m] = "Live"`.
        LET refreshedFts ==
                IF indexWatermark /= storeWatermark
                THEN [m \in Messages |->
                        IF storeMessages[m] = "Live" THEN "Indexed" ELSE "Absent"]
                ELSE ftsIndexed
        IN
        /\ ftsIndexed' = refreshedFts
        /\ indexWatermark' = storeWatermark
        /\ searchReturned' = {m \in Messages :
               refreshedFts[m] = "Indexed" /\ storeMessages[m] = "Live"}
        /\ searchPerformed' = TRUE
        /\ UNCHANGED <<storeMessages, workspaceIndexedFlag, storeWatermark>>

DoneStutter ==
    /\ searchPerformed = TRUE
    /\ \A m \in Messages : storeMessages[m] = "Deleted"
    /\ UNCHANGED vars

Next ==
    \/ \E m \in Messages : LocalSendMessage(m)
    \/ \E m \in Messages : PeerPushNewMessage(m)
    \/ \E m \in Messages : DeleteMessage(m)
    \/ SearchWorkspaceMessages
    \/ DoneStutter

Spec == Init /\ [][Next]_vars

(*
 * Safety invariants (STO-04):
 *)
NoDeletedMessagesReturned ==
    searchPerformed => (\A m \in searchReturned : storeMessages[m] /= "Deleted")

NoMissingLiveMessages ==
    searchPerformed => (\A m \in Messages : storeMessages[m] = "Live" => m \in searchReturned)

SearchConsistentWithStore ==
    /\ NoDeletedMessagesReturned
    /\ NoMissingLiveMessages

=============================================================================
