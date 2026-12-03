-------------------- MODULE BackupRestoreAtomicity --------------------
(*
 * Formal TLA+ specification of encrypted backup restore directory swap atomicity,
 * corresponding to `runtime/src/full_backup.rs`:
 *   - `restore_encrypted_backup`
 *   - `create_restore_staging_dir`
 *   - `finalize_restore_staging_dir`
 *   - `RestoreStagingGuard::drop`
 *
 * Bug RUN-05 (part 2):
 *   In MODE = "RED", when `target_data_dir` already exists as an empty directory
 *   (`target_existed = TRUE`), `finalize_restore_staging_dir` executes:
 *     1. `fs::remove_dir(target_data_dir)`
 *     2. `fs::rename(&staging_path, target_data_dir)`
 *   Between steps (1) and (2), `target_data_dir` does NOT exist at all (crash
 *   window leaving the target deleted/missing while staging is orphaned or
 *   cleaned up on drop). If `rename` fails, `fs::create_dir` leaves an empty
 *   target while `RestoreStagingGuard` deletes the verified staging dir.
 *)
EXTENDS Naturals

CONSTANT MODE   \* "RED" (current Chaft) or "GREEN" (fixed)

ASSUME MODE \in {"RED", "GREEN"}

VARIABLES
    targetExists,       \* BOOLEAN: whether target_data_dir exists on disk
    targetContent,      \* "None" | "Empty" | "RestoredComplete"
    stagingState,       \* "None" | "Verified" | "Dropped"
    restorePhase        \* "Idle" | "VerifiedStaging" | "TargetRemoved" | "Done" | "FailedCleanly" | "FailedAfterRemove"

vars == <<targetExists, targetContent, stagingState, restorePhase>>

TypeOK ==
    /\ targetExists \in BOOLEAN
    /\ targetContent \in {"None", "Empty", "RestoredComplete"}
    /\ stagingState \in {"None", "Verified", "Dropped"}
    /\ restorePhase \in {"Idle", "VerifiedStaging", "TargetRemoved", "Done", "FailedCleanly", "FailedAfterRemove"}

Init ==
    \* Pre-existing empty target directory (`target_existed = TRUE`)
    /\ targetExists = TRUE
    /\ targetContent = "Empty"
    /\ stagingState = "None"
    /\ restorePhase = "Idle"

CreateAndVerifyStaging ==
    /\ restorePhase = "Idle"
    /\ stagingState' = "Verified"
    /\ restorePhase' = "VerifiedStaging"
    /\ UNCHANGED <<targetExists, targetContent>>

(*
 * RED step 1: `fs::remove_dir(target_data_dir)` removes the pre-existing
 * target directory BEFORE `fs::rename(&staging_path, target_data_dir)`.
 *)
RemoveEmptyTargetDir ==
    /\ MODE = "RED"
    /\ restorePhase = "VerifiedStaging"
    /\ targetExists = TRUE
    /\ targetContent = "Empty"
    /\ targetExists' = FALSE
    /\ targetContent' = "None"
    /\ restorePhase' = "TargetRemoved"
    /\ UNCHANGED stagingState

(*
 * RED step 2a: `fs::rename(&staging_path, target_data_dir)` succeeds.
 *)
RenameAfterRemoveSucceeds ==
    /\ MODE = "RED"
    /\ restorePhase = "TargetRemoved"
    /\ targetExists' = TRUE
    /\ targetContent' = "RestoredComplete"
    /\ stagingState' = "None"
    /\ restorePhase' = "Done"

(*
 * RED step 2b: Crash or `fs::rename` failure during the `remove_dir` -> `rename`
 * window. `RestoreStagingGuard::drop` deletes the verified staging directory,
 * and `let _ = fs::create_dir(target_data_dir)` leaves either no dir or empty dir.
 *)
CrashOrRenameFailureAfterRemove ==
    /\ MODE = "RED"
    /\ restorePhase = "TargetRemoved"
    /\ targetExists' \in BOOLEAN
    /\ targetContent' = IF targetExists' THEN "Empty" ELSE "None"
    /\ stagingState' = "Dropped"
    /\ restorePhase' = "FailedAfterRemove"

(*
 * GREEN: Atomic exchange / single-step swap without exposing an absent target.
 *)
AtomicSwap ==
    /\ MODE = "GREEN"
    /\ restorePhase = "VerifiedStaging"
    /\ targetExists' = TRUE
    /\ targetContent' = "RestoredComplete"
    /\ stagingState' = "None"
    /\ restorePhase' = "Done"

AtomicSwapFailsOrCrashes ==
    /\ MODE = "GREEN"
    /\ restorePhase = "VerifiedStaging"
    /\ targetExists' = TRUE
    /\ targetContent' = "Empty"
    /\ stagingState' = "Dropped"
    /\ restorePhase' = "FailedCleanly"

DoneStutter ==
    /\ restorePhase \in {"Done", "FailedCleanly", "FailedAfterRemove"}
    /\ UNCHANGED vars

Next ==
    \/ CreateAndVerifyStaging
    \/ RemoveEmptyTargetDir
    \/ RenameAfterRemoveSucceeds
    \/ CrashOrRenameFailureAfterRemove
    \/ AtomicSwap
    \/ AtomicSwapFailsOrCrashes
    \/ DoneStutter

Spec == Init /\ [][Next]_vars

(*
 * Safety invariant (RUN-05): A restore into an existing `target_data_dir` must
 * never pass through an unguarded window where `target_data_dir` is deleted
 * or fail after removing the target directory.
 *)
NoTargetAbsenceCrashWindow ==
    /\ restorePhase /= "TargetRemoved"
    /\ restorePhase /= "FailedAfterRemove"
    /\ targetExists = TRUE
    /\ targetContent \in {"Empty", "RestoredComplete"}

=============================================================================
