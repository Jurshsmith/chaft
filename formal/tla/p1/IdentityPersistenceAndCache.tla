-------------------- MODULE IdentityPersistenceAndCache --------------------
(*
 * Formal TLA+ specification of the Argon2id identity KDF cache wipe race,
 * corresponding to `security/identity/src/lib.rs`:
 *   - `IDENTITY_KDF_CACHE` (lines 50-56)
 *   - `clear_identity_kdf_cache` (lines 59-64)
 *   - `derive_encrypted_identity_key` (lines 630-679)
 *
 * Bug SEC-06:
 *   In MODE = "RED", `derive_encrypted_identity_key`:
 *     1. Acquires `IDENTITY_KDF_CACHE` mutex, misses, and drops the mutex.
 *     2. Runs Argon2id outside any lock without capturing a wipe generation/epoch.
 *     3. Re-acquires `IDENTITY_KDF_CACHE` mutex and inserts the derived key.
 *   If `clear_identity_kdf_cache()` executes during step (2), it wipes the
 *   cache and returns, but the in-flight derivation immediately re-inserts the
 *   secret wrapping key into `IDENTITY_KDF_CACHE` after the wipe!
 *)
EXTENDS Naturals

CONSTANTS
    MODE,           \* "RED" (current Chaft) or "GREEN" (fixed)
    MaxClearEpochs  \* Finite bound on wipe operations for TLC

ASSUME MODE \in {"RED", "GREEN"}
ASSUME MaxClearEpochs >= 2

Threads == {"t1", "t2"}
Keys == {"k1"}

VARIABLES
    cache,                  \* Subset of Keys currently in IDENTITY_KDF_CACHE
    cacheEntryEpoch,        \* Function [k \in Keys -> 0..MaxClearEpochs]: clear epoch when derived
    tState,                 \* Per-thread state
    clearCompletedEpoch     \* Monotonic counter of completed clear_identity_kdf_cache() calls

vars == <<cache, cacheEntryEpoch, tState, clearCompletedEpoch>>

TypeOK ==
    /\ cache \subseteq Keys
    /\ cacheEntryEpoch \in [Keys -> 0..MaxClearEpochs]
    /\ tState \in [Threads -> [
           op: {"Idle", "DerivingKdf"},
           key: Keys \cup {"none"},
           startedEpoch: 0..MaxClearEpochs
       ]]
    /\ clearCompletedEpoch \in 0..MaxClearEpochs

Init ==
    /\ cache = {}
    /\ cacheEntryEpoch = [k \in Keys |-> 0]
    /\ tState = [t \in Threads |-> [op |-> "Idle", key |-> "none", startedEpoch |-> 0]]
    /\ clearCompletedEpoch = 0

(*
 * Thread `t` starts `derive_encrypted_identity_key(k)`: locks cache, misses,
 * drops lock, and begins Argon2id derivation outside the mutex.
 *)
StartDeriveMiss(t, k) ==
    /\ tState[t].op = "Idle"
    /\ k \notin cache
    /\ tState' = [tState EXCEPT ![t] = [
           op |-> "DerivingKdf",
           key |-> k,
           startedEpoch |-> clearCompletedEpoch
       ]]
    /\ UNCHANGED <<cache, cacheEntryEpoch, clearCompletedEpoch>>

(*
 * Thread `t` finishes Argon2id, re-acquires `IDENTITY_KDF_CACHE` mutex, and
 * attempts to cache the derived key.
 * In MODE = "RED", insertion is unconditional (re-inserts cleared secrets!).
 * In MODE = "GREEN", insertion checks `startedEpoch == clearCompletedEpoch`.
 *)
FinishDeriveInsert(t) ==
    /\ tState[t].op = "DerivingKdf"
    /\ LET k == tState[t].key
           ep == tState[t].startedEpoch
       IN
       /\ IF MODE = "RED" \/ ep = clearCompletedEpoch THEN
              /\ cache' = cache \cup {k}
              /\ cacheEntryEpoch' = [cacheEntryEpoch EXCEPT ![k] = ep]
          ELSE
              /\ UNCHANGED <<cache, cacheEntryEpoch>>
       /\ tState' = [tState EXCEPT ![t] = [op |-> "Idle", key |-> "none", startedEpoch |-> 0]]
       /\ UNCHANGED clearCompletedEpoch

(*
 * Thread `t` executes `clear_identity_kdf_cache()`: locks cache, clears all
 * entries, increments `clearCompletedEpoch`, and returns.
 *)
ClearKdfCache(t) ==
    /\ tState[t].op = "Idle"
    /\ clearCompletedEpoch < MaxClearEpochs
    /\ cache' = {}
    /\ clearCompletedEpoch' = clearCompletedEpoch + 1
    /\ UNCHANGED <<cacheEntryEpoch, tState>>

DoneStutter ==
    /\ clearCompletedEpoch = MaxClearEpochs
    /\ \A t \in Threads : tState[t].op = "Idle"
    /\ UNCHANGED vars

Next ==
    \/ \E t \in Threads, k \in Keys : StartDeriveMiss(t, k)
    \/ \E t \in Threads : FinishDeriveInsert(t)
    \/ \E t \in Threads : ClearKdfCache(t)
    \/ DoneStutter

Spec == Init /\ [][Next]_vars

(*
 * Safety invariant (SEC-06): No key derived prior to the latest completed
 * `clear_identity_kdf_cache()` call may reside in `IDENTITY_KDF_CACHE`.
 *)
NoStaleKeySurvivesWipe ==
    \A k \in cache : cacheEntryEpoch[k] = clearCompletedEpoch

=============================================================================
