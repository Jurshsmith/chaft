# Chaft Formal Verification & Hardening Ledger

Status legend: `OPEN` → `RED_REPRODUCED` → `GREEN_PROVED` → `BRIDGE_VERIFIED`

| Bug ID | Scope | Summary | Red Artifact | Rust Fix | Green Proof | Bridge / Conformance |
| --- | --- | --- | --- | --- | --- | --- |
| DOM-01 | `domain/core` | `trust_snapshot_from_events` raw-order replay + `MemberInvited` escalation | `RED_REPRODUCED` ([DOM-01.txt](counterexamples/DOM-01.txt)) | `domain/core/src/{authorize,access_index,state,bec}.rs` | `GREEN_PROVED` ([DomainCoreAuth.lean](lean/ChaftFormal/DomainCoreAuth.lean)) | - |
| DOM-02 | `domain/core` | `trust_snapshot_for_events` missing `ChannelCreated` & `PersonDeviceLinked` deps | `RED_REPRODUCED` ([DOM-02.txt](counterexamples/DOM-02.txt)) | `domain/core/src/authorize.rs` | `GREEN_PROVED` ([DomainCoreAuth.lean](lean/ChaftFormal/DomainCoreAuth.lean)) | - |
| DOM-03 | `domain/core` | Missing `message_id` / `invite_id` / `request_id` uniqueness | `RED_REPRODUCED` ([DOM-03.txt](counterexamples/DOM-03.txt)) | `domain/core/src/{access_index,authorize}.rs` | `GREEN_PROVED` ([DomainCoreAuth.lean](lean/ChaftFormal/DomainCoreAuth.lean)) | - |
| DOM-04 | `domain/core` | Non-confluent `rowid`-dependent `apply_batch` vs `authorize_event_with_history` | `RED_REPRODUCED` ([DOM-04.txt](counterexamples/DOM-04.txt)) | `domain/core/src/{bec,state,authorize}.rs` | `GREEN_PROVED` ([DomainCoreAuth.lean](lean/ChaftFormal/DomainCoreAuth.lean)) | - |
| DOM-05 | `domain/types` | `event_id` missing pubkey, static HLC `logical: 0`, loose ID charset | `OPEN` (Wave 2 target) | `domain/types/src/{ids,endpoints,events}.rs` | `GREEN_PROVED` ([DomainCoreAuth.lean](lean/ChaftFormal/DomainCoreAuth.lean)) | - |
| SEC-01 | `security/mls` | `apply_group_commit` ignores sender & proposals | `RED_REPRODUCED` ([SEC-01.txt](counterexamples/SEC-01.txt)) | - | - | - |
| SEC-02 | `security/mls` | Duplicate identity leaves break revocation | `RED_REPRODUCED` ([SEC-02.txt](counterexamples/SEC-02.txt)) | - | - | - |
| SEC-03 | `security/mls` | Single-committer SPOF & fatal fork | `RED_REPRODUCED` ([SEC-03.txt](counterexamples/SEC-03.txt)) | - | - | - |
| SEC-04 | `security/mls` | Welcome confusion, trailing TLS bytes, 4 MiB retention cliff, unredacted `Debug` | `RED_REPRODUCED` ([SEC-04.txt](counterexamples/SEC-04.txt)) | - | - | - |
| SEC-05 | `security/crypto` | Colon-delimited AAD injection & self-AAD footgun | `RED_REPRODUCED` ([SEC-05.txt](counterexamples/SEC-05.txt)) | `security/crypto/src/lib.rs` | `GREEN_PROVED` ([CryptoDomainSeparation.lean](lean/ChaftFormal/CryptoDomainSeparation.lean)) | - |
| SEC-06 | `security/identity` | KDF cache wipe race, silent plaintext downgrade, empty-parent save, `chmod` TOCTOU | `RED_REPRODUCED` ([SEC-06.txt](counterexamples/SEC-06.txt)) | `security/identity/src/{kdf_cache,persistence,verification}.rs` | `GREEN_PROVED` ([IdentityPersistenceAndCache_Green.cfg](tla/p1/IdentityPersistenceAndCache_Green.cfg)) | - |
| STO-01 | `storage/store` | `synchronous=NORMAL` WAL split & `-wal`-blind quick-check cache | `RED_REPRODUCED` ([STO-01.txt](counterexamples/STO-01.txt)) | - | - | - |
| STO-02 | `storage/store` | Non-tx repair downgrade, `application_id` unchecked, `OFFSET` drift | `RED_REPRODUCED` ([STO-02.txt](counterexamples/STO-02.txt)) | - | - | - |
| STO-03 | `storage/media` | `16384*67 > 1 MiB` manifest cliff, 256 GiB cap gap, corrupt-skip, unsafe GC | `RED_REPRODUCED` ([STO-03.txt](counterexamples/STO-03.txt), [STO-03-GC.txt](counterexamples/STO-03-GC.txt)) | `storage/media/src/lib.rs` (Wave 3D adds runtime GC pin) | `RED_REPRODUCED` (media algebra proved in [MediaChunkAlgebra.lean](lean/ChaftFormal/MediaChunkAlgebra.lean); runtime GC pending Wave 3D) | - |
| STO-04 | `storage/search` | Stale/deleted search hits, FTS5 integrity unchecked, unquoted prefix DoS | `RED_REPRODUCED` ([STO-04.txt](counterexamples/STO-04.txt)) | - | - | - |
| NET-01 | `network/direct` | Forged-root `SignedTrustSnapshot` auth bypass | `RED_REPRODUCED` ([NET-01.txt](counterexamples/NET-01.txt)) | - | - | - |
| NET-02 | `network/direct` | Revoked-member stale `SignedTrustSnapshot` bypass | `RED_REPRODUCED` ([NET-02.txt](counterexamples/NET-02.txt)) | - | - | - |
| NET-03 | `network/sync` | Viral unauthorized event persistence on Pull | `RED_REPRODUCED` ([NET-03.txt](counterexamples/NET-03.txt)) | - | - | - |
| NET-04 | `network/wire` | `0x0A 0x7B` JSON/proto collision, `PeerEndpointPublished` mutation, lossy `parent_ids` | `RED_REPRODUCED` ([NET-04.txt](counterexamples/NET-04.txt)) | `network/wire/src/codec/**`, `proto/chaft/v1/event.proto` | `GREEN_PROVED` ([WireCodecBijection.lean](lean/ChaftFormal/WireCodecBijection.lean)) | - |
| NET-05 | `network/direct,sync` | Manifest overwrite DoS, $O(M^2 H)$ mutex stall, EOF bisection, poison `FetchJoinResponses` | `OPEN` (Wave 3 target) | - | - | - |
| NET-06 | `network/iroh` | LRU/error `.close()` kills live streams, gate leak, unbounded streams, missing `PeerId`/`online()` | `RED_REPRODUCED` ([NET-06.txt](counterexamples/NET-06.txt)) | - | - | - |
| RUN-01 | `runtime` | Pre-lock read fork & zombie `PendingKeyCommitGuard` rollback | `RED_REPRODUCED` ([RUN-01.txt](counterexamples/RUN-01.txt)) | - | - | - |
| RUN-02 | `runtime` | OpenMLS KeyPackage leak, revocation deadlocks, stale epoch writes | `RED_REPRODUCED` ([RUN-02.txt](counterexamples/RUN-02.txt)) | - | - | - |
| RUN-03 | `runtime` | Path traversal / key downgrade, missing X25519 `was_contributory()`, replay | `RED_REPRODUCED` (`InviteAndCompromise.tla`) | - | - | - |
| RUN-04 | `runtime` | Unlocked compromise auto-rotation & 512-entry FIFO re-rotation loop | `RED_REPRODUCED` ([RUN-04.txt](counterexamples/RUN-04.txt)) | - | - | - |
| RUN-05 | `runtime` | Crash-loop snapshot eviction, GC vs in-flight/gap blobs, secret plaintext fallback | `RED_REPRODUCED` ([RUN-05.txt](counterexamples/RUN-05.txt), [STO-03-GC.txt](counterexamples/STO-03-GC.txt)) | - | - | - |
| VM-01 | `application/view-model` | Forged/unapplied events leak into `ChannelSnapshot.access_history` | `RED_REPRODUCED` ([VM-01.txt](counterexamples/VM-01.txt)) | `application/view-model/src/{projection,timeline/activity}.rs` | `GREEN_PROVED` ([ViewModelProjection.lean](lean/ChaftFormal/ViewModelProjection.lean)) | - |
| VM-02 | `application/view-model` | Broken `day_boundary` pagination across `MissingHistoryGap` | `RED_REPRODUCED` ([VM-02.txt](counterexamples/VM-02.txt)) | `application/view-model/src/timeline/{window,render}.rs` | `GREEN_PROVED` ([ViewModelProjection.lean](lean/ChaftFormal/ViewModelProjection.lean)) | - |
| VM-03 | `application/view-model` | Private-channel `gaps` & `invalid_signatures` leak in `WorkspaceSnapshot` | `RED_REPRODUCED` ([VM-03.txt](counterexamples/VM-03.txt)) | `application/view-model/src/timeline/window.rs` | `GREEN_PROVED` ([ViewModelProjection.lean](lean/ChaftFormal/ViewModelProjection.lean)) | - |
| FFI-01 | `bindings/ffi` | Outbox re-queue terminal status loss, `ack`-vs-`mark` race, `workspace_id` gap | `RED_REPRODUCED` ([FFI-01.txt](counterexamples/FFI-01.txt)) | - | - | - |
| FFI-02 | `bindings/ffi` | 18 missing field bounds, unzeroized `chaft_string_free`, unbounded threads | `OPEN` (Wave 4 target) | - | - | - |
| APP-01 | `apps/chaft-node` | `mirror.rs` false `"healthy"` on Tick 2 & multi-peer blob lag | `RED_REPRODUCED` ([APP-01.txt](counterexamples/APP-01.txt)) | - | - | - |
| APP-02 | `apps/chaft-node,cli` | Divergent `inboxes.rs` & CLI join commands hardcoded to TCP-only | `OPEN` (Wave 4 target) | - | - | - |
