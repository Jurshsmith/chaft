-------------------- MODULE StorageUpgradeAndMigrations --------------------
(*
 * Formal TLA+ specification of Chaft storage format upgrades and pre-upgrade
 * snapshot retention, corresponding to `runtime/src/storage_format.rs`:
 *   - `prepare_and_guard_data_dir`
 *   - `create_pre_upgrade_snapshot`
 *   - `prune_old_pre_upgrade_snapshots` (`MAX_RETAINED_PRE_UPGRADE_SNAPSHOTS = 3`)
 *   - `commit_storage_format_envelope`
 *
 * Bug RUN-05 (part 1):
 *   In MODE = "RED", `prepare_and_guard_data_dir` creates a new pre-upgrade
 *   snapshot on every startup where `storage-format.json` or SQLite schema
 *   predates the target version, and immediately prunes snapshots to the newest
 *   `MAX_RETAINED_PRE_UPGRADE_SNAPSHOTS = 3`. A crash loop of > 3 restarts before
 *   `commit_storage_format_envelope` completes evicts the genuine pre-migration
 *   snapshot (the oldest one), leaving only post-attempt snapshots.
 *)
EXTENDS Naturals, Sequences

CONSTANTS
    MODE,                   \* "RED" (current Chaft) or "GREEN" (fixed)
    MaxRetainedSnapshots,   \* 3 (MAX_RETAINED_PRE_UPGRADE_SNAPSHOTS)
    MaxRetries              \* Bound on crash-restart cycles for finite TLC checking

ASSUME MODE \in {"RED", "GREEN"}
ASSUME MaxRetainedSnapshots = 3
ASSUME MaxRetries >= 4

VARIABLES
    dbSchema,                   \* Current SQLite schema version on disk (1 -> 2)
    dbDataTag,                  \* "genuine_v1" or "migrated_or_partial"
    envelopeFormatVersion,      \* Current storage-format.json version (1 -> 2)
    snapshots,                  \* Sequence of [id |-> Nat, tag |-> {"genuine_v1", "post_attempt"}]
    nextSnapId,                 \* Monotonic snapshot ID counter
    phase,                      \* "Idle" | "Prepared" | "MigratingDb" | "Committed" | "Crashed"
    retryCount,                 \* Number of crashes observed so far
    genuineSnapshotCreated      \* TRUE once the initial genuine v1 snapshot is created

vars == <<
    dbSchema,
    dbDataTag,
    envelopeFormatVersion,
    snapshots,
    nextSnapId,
    phase,
    retryCount,
    genuineSnapshotCreated
>>

TargetFormatVersion == 2
TargetDbSchema == 2

TypeOK ==
    /\ dbSchema \in {1, 2}
    /\ dbDataTag \in {"genuine_v1", "migrated_or_partial"}
    /\ envelopeFormatVersion \in {1, 2}
    /\ snapshots \in Seq([id: Nat, tag: {"genuine_v1", "post_attempt"}])
    /\ nextSnapId \in Nat
    /\ phase \in {"Idle", "Prepared", "MigratingDb", "Committed", "Crashed"}
    /\ retryCount \in 0..MaxRetries
    /\ genuineSnapshotCreated \in BOOLEAN

Init ==
    /\ dbSchema = 1
    /\ dbDataTag = "genuine_v1"
    /\ envelopeFormatVersion = 1
    /\ snapshots = << >>
    /\ nextSnapId = 1
    /\ phase = "Idle"
    /\ retryCount = 0
    /\ genuineSnapshotCreated = FALSE

(*
 * Helper: prune sequence to at most `k` trailing entries (FIFO eviction from head),
 * matching `prune_old_pre_upgrade_snapshots` sorting chronologically and deleting
 * `&snapshots[..remove_count]`.
 *)
PruneFIFO(seq, k) ==
    IF Len(seq) <= k
    THEN seq
    ELSE SubSeq(seq, Len(seq) - k + 1, Len(seq))

HasGenuineSnapshot(seq) ==
    \E i \in 1..Len(seq) : seq[i].tag = "genuine_v1"

(*
 * `prepare_and_guard_data_dir`: runs on startup before SQLite migrations and
 * before `commit_storage_format_envelope`.
 *)
PrepareAndGuard ==
    /\ phase \in {"Idle", "Crashed"}
    /\ retryCount < MaxRetries
    /\ LET needsUpgradeSnapshot ==
               \/ envelopeFormatVersion < TargetFormatVersion
               \/ dbSchema < TargetDbSchema
       IN
       IF ~needsUpgradeSnapshot THEN
           /\ phase' = "Prepared"
           /\ UNCHANGED <<dbSchema, dbDataTag, envelopeFormatVersion,
                          snapshots, nextSnapId, retryCount, genuineSnapshotCreated>>
       ELSE IF MODE = "RED" THEN
           \* Current buggy behavior: unconditionally creates a new snapshot on
           \* every startup and prunes to `MaxRetainedSnapshots` oldest-first.
           LET tag == IF dbDataTag = "genuine_v1" THEN "genuine_v1" ELSE "post_attempt"
               newSnap == [id |-> nextSnapId, tag |-> tag]
               appended == Append(snapshots, newSnap)
           IN
           /\ snapshots' = PruneFIFO(appended, MaxRetainedSnapshots)
           /\ nextSnapId' = nextSnapId + 1
           /\ genuineSnapshotCreated' = (genuineSnapshotCreated \/ tag = "genuine_v1")
           /\ phase' = "Prepared"
           /\ UNCHANGED <<dbSchema, dbDataTag, envelopeFormatVersion, retryCount>>
       ELSE
           \* GREEN behavior: preserve an existing genuine pre-upgrade snapshot
           \* across retries (never evict the pinned pre-migration snapshot).
           LET tag == IF dbDataTag = "genuine_v1" THEN "genuine_v1" ELSE "post_attempt"
               newSnap == [id |-> nextSnapId, tag |-> tag]
           IN
           /\ IF ~HasGenuineSnapshot(snapshots)
              THEN snapshots' = Append(snapshots, newSnap)
              ELSE snapshots' = snapshots
           /\ nextSnapId' = nextSnapId + 1
           /\ genuineSnapshotCreated' = TRUE
           /\ phase' = "Prepared"
           /\ UNCHANGED <<dbSchema, dbDataTag, envelopeFormatVersion, retryCount>>

(*
 * SQLite migration executes after `prepare_and_guard_data_dir`, mutating the
 * on-disk database before `commit_storage_format_envelope` writes the envelope.
 *)
RunDbMigration ==
    /\ phase = "Prepared"
    /\ dbDataTag' = "migrated_or_partial"
    /\ dbSchema' \in {1, TargetDbSchema}
    /\ phase' = "MigratingDb"
    /\ UNCHANGED <<envelopeFormatVersion, snapshots, nextSnapId,
                   retryCount, genuineSnapshotCreated>>

(*
 * Crash or migration failure after `prepare_and_guard_data_dir` and/or during
 * SQLite migration, before `commit_storage_format_envelope` completes.
 *)
CrashBeforeCommit ==
    /\ phase \in {"Prepared", "MigratingDb"}
    /\ retryCount < MaxRetries
    /\ retryCount' = retryCount + 1
    /\ phase' = "Crashed"
    /\ UNCHANGED <<dbSchema, dbDataTag, envelopeFormatVersion,
                   snapshots, nextSnapId, genuineSnapshotCreated>>

(*
 * `commit_storage_format_envelope`: finalizes storage-format.json once DB
 * migration has succeeded.
 *)
CommitEnvelope ==
    /\ phase = "MigratingDb"
    /\ dbSchema = TargetDbSchema
    /\ envelopeFormatVersion' = TargetFormatVersion
    /\ phase' = "Committed"
    /\ UNCHANGED <<dbSchema, dbDataTag, snapshots, nextSnapId,
                   retryCount, genuineSnapshotCreated>>

DoneStutter ==
    /\ \/ phase = "Committed"
       \/ (phase = "Crashed" /\ retryCount = MaxRetries)
    /\ UNCHANGED vars

Next ==
    \/ PrepareAndGuard
    \/ RunDbMigration
    \/ CrashBeforeCommit
    \/ CommitEnvelope
    \/ DoneStutter

Spec == Init /\ [][Next]_vars

(*
 * Core invariant (RUN-05): Once a pre-upgrade snapshot has been created for an
 * in-progress migration (`envelopeFormatVersion < TargetFormatVersion`), the
 * genuine pre-migration snapshot MUST remain retained across crash-restart retries.
 *)
GenuinePreMigrationSnapshotPreserved ==
    (genuineSnapshotCreated /\ envelopeFormatVersion < TargetFormatVersion)
        => HasGenuineSnapshot(snapshots)

=============================================================================
