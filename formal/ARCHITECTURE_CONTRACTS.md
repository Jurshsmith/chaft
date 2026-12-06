# Chaft Frontier Architecture & Verification Contracts

This document freezes the cross-crate architectural, protocol, and formal verification contracts governing the Chaft hardening and formal verification baseline.

---

## Contract A — Byzantine Eventual Consistency (BEC) & Auth-CRDT (`domain/types`, `domain/core`)

1. **Backwards-Compatible v1 + Canonical v2 Event Envelope (`SignableEvent` / `SignedEvent`):**
   - Preserve exact v1 `serde_json::to_vec` signing bytes and v1 `event_id` derivation (`"evt_" + blake3(signing_bytes || signature)`) whenever `schema_version == 1` so all persisted v1 fixtures and frozen vectors continue to verify.
   - Define `SIGNABLE_EVENT_SCHEMA_VERSION_V2: u32 = 2`.
   - Add additive optional fields on `SignableEvent` with `#[serde(default, skip_serializing_if = "Option::is_none")]`:
     - `author_seq: Option<u64>`
     - `author_prev_event_id: Option<EventId>`
   - Fix existing re-serialization hazards by adding `skip_serializing_if = "String::is_empty"` / `"Vec::is_empty"` ONLY where it does not alter frozen v1 test vectors (keep `raw_signable_bytes` authoritative when verifying historical events).
   - For `schema_version >= 2`:
     - Canonical signing preimage: `b"chaft:v2:event\0" || canonical_json_bytes(signable_event)`.
     - Event ID binds `author_public_key`: `"evt_" + blake3(b"chaft:v2:event_id\0" || u32_le(pk.len) || pk || u32_le(signable.len) || signable || u32_le(sig.len) || sig)`.
   - `HybridTimestamp::now_monotonic()` / `observe(remote)`: thread-safe global HLC state advancing `logical` whenever `physical_ms <= last_physical_ms`, guaranteeing strict monotonicity across rapid sequential events.
   - Strict ID charset validation for newly authored IDs (reject empty strings, whitespace, control characters, `:`, and `"/channel/"` in `workspace_id`, `channel_id`, `message_id`, `device_id`, `person_id`, `invite_id`, `request_id`), while preserving non-empty length validation for legacy reads.

2. **Per-Author Sequence Chain & Cryptographic Equivocation Detection:**
   - When `author_seq` is present, track `(author_device_id, author_seq) -> EventId` and `last_author_seq` in `WorkspaceState`.
   - Two distinct `EventId`s with the same `(author_device_id, author_seq)` (or conflicting `author_prev_event_id` for the same `author_seq`) record `EquivocationEvidence { author_device_id, author_seq, first_event_id, conflicting_event_id }` in `WorkspaceState.equivocations` and flag the author as equivocating.

3. **100% Permutation-Invariant BEC `apply_batch` & `authorize_event_with_history`:**
   - Both `WorkspaceState::apply_batch` and `authorize_event_with_history` MUST use the exact same deterministic causal + canonical scheduling rule, with **zero dependency on input slice order or SQLite `rowid`**.
   - Causally-ready events (all declared `parents` applied) are popped from a min-heap ordered by the total key:
     `(action_priority_class, actor_privilege_rank, physical_ms, logical, event_id)`
     where:
     - `action_priority_class`:
       - `0`: `WorkspaceCreated`
       - `1`: `MemberRemoved` (revocation-dominates concurrent non-causal operations)
       - `2`: `MemberRoleUpdated`, `WorkspaceAccessPolicyUpdated`, `WorkspaceInviteResolved`, `WorkspaceJoinRequestResolved`, `ChannelMemberRemoved`, `ThresholdGovernancePolicyConfigured`, `ThresholdGovernanceProposalCreated`, `ThresholdGovernanceShareSubmitted`, `ThresholdGovernanceFinalized`
       - `3`: `MemberInvited`, `WorkspaceInviteRecorded`, `WorkspaceInviteCapabilityCreated`, `WorkspaceInviteClaimed`, `WorkspaceJoinRequestRecorded`, `ChannelCreated`, `DirectMessageChannelCreated`, `ChannelMemberAdded`, `PersonDeviceLinked`, `OpenMls*`, `ContentKeyEpochPublished`
       - `4`: `MessageCreated*`, `MessageReplyCreated*`, `MessageEdited*`, `MessageDeleted`, `Reaction*`, `ReadMarkerUpdated`, `DeviceProfileUpdated`, `PersonProfileUpdated`, `DeviceKeyPackagePublished`, `PeerEndpointPublished`, `ChannelDetailsUpdated`
       - `5`: `WorkspaceDeleted`
     - `actor_privilege_rank`: `Owner=0`, `Admin=1`, `Member=2`, `Guest=3`, `Unknown=4` (evaluated in the current materialized state; on tie, `physical_ms`, then `logical`, then `event_id`).
   - Authorization-deferred events re-enter the canonical heap whenever any event makes progress.
   - Semantic immutability & privilege invariants:
     - `WorkspaceDeleted` requires the effective primary owner and a complete signed causal history. Subsequent writes are rejected. A trust snapshot alone cannot authorize deletion.
     - `MemberInvited` MUST NOT overwrite an existing member's role (prevents Admin demoting Root/Owner/Admin).
     - `MessageCreated*` and `MessageReplyCreated*` MUST reject duplicate `message_id` (`MessageAlreadyCreated`) and self-reply (`message_id == reply_to_message_id`).
     - `WorkspaceInviteRecorded` and `WorkspaceInviteCapabilityCreated` MUST reject duplicate `invite_id` (`InviteAlreadyCreated`), and `WorkspaceInviteResolved` enforces one-way transitions (never reverting `Accepted` to `Revoked` or re-resolving).
     - `WorkspaceJoinRequestRecorded` MUST reject duplicate `request_id`; `WorkspaceJoinRequestResolved` enforces one-way transitions and consistent metadata.
     - `ChannelMemberAdded`/`Removed` on public channels require at least `Member`/`Admin` (not `Guest`) and verify outer `event.channel_id` consistency.
     - `WorkspaceState::apply_batch` and `authorize_event_with_history` agree on all fatal errors (`InvalidAvatarId`, `PersonDeviceLinkDenied`, etc.).

4. **Trust Snapshot Topological Replay & Dependency Closure:**
   - `trust_snapshot_from_events` builds `TrustSnapshot` directly from `state.access_index` after BEC topological replay (never raw input slice order).
   - `TrustSnapshot` adds `#[serde(default, skip_serializing_if = "Vec::is_empty")]` fields for `invites`, `join_requests`, and `removed_device_ids` while keeping v1 snapshot JSON decoding backwards-compatible.
   - `trust_snapshot_for_events` includes `ChannelCreated.channel_id`, `MessageCreated*.message_id`, ALL existing `person_device_links` sharing `person_id`, and `invite_id`/`request_id` dependencies.

---

## Contract B — Multi-Committer Fork-Resolving MLS (`security/mls`, `runtime/openmls_*`)

1. **Schema Versioning & Compact Encoding:**
   - Bump `PERSISTED_WORKSPACE_GROUP_SCHEMA_VERSION` from `1` to `2`, keeping full read compatibility for v1 persisted group states.
   - Encode `previous_content_keys` and `storage_entries` compactly (raw hex/base64 records) so all `MAX_RETAINED_MLS_CONTENT_KEYS = 8,192` entries stay well under `OPENMLS_PRIVATE_GROUP_STATE_MAX_BYTES = 4 MiB` with zero eviction cliff.
   - Redact private key material in `Debug` implementations and derive/implement `ZeroizeOnDrop` on all persisted key/group structs.

2. **`commit_event_id`-Addressed Epochs & Branch Snapshots:**
   - Address v2 MLS content keys by `(epoch, commit_event_id)`:
     - Workspace: `"openmls:workspace:{group_id}:content:v{epoch}:{commit_event_id}"`
     - Channel: `"openmls:channel:{group_id}:content:v{epoch}:{commit_event_id}"`
     - Keep v1 `"openmls:{scope}:{group_id}:content:v{epoch}"` fully readable for decryption of pre-upgrade content.
   - Retain up to `MAX_RETAINED_MLS_BRANCH_SNAPSHOTS = 16` pre-commit branch snapshots keyed by `(epoch, commit_event_id, group_context_hash)`.

3. **Deterministic Fork Resolution & Non-Creator PCS:**
   - Remove single-creator restriction: any active `Owner`/`Admin` authorized in `domain/core` may commit `Add`/`Remove` proposals; ANY active group member may commit `SelfUpdate` for Post-Compromise Security (PCS).
   - On concurrent commits at base epoch `e`, rank competing valid commits by deterministic canonical winner:
     `(is_removal_commit_first, committer_role_rank, physical_ms, logical, commit_event_id)`
     where `is_removal_commit_first` is `0` for removal commits and `1` otherwise.
   - When a higher-ranked commit `W` supersedes an already-applied sibling `L` at epoch `e`:
     1. Preserve `L`'s exported content key in `previous_content_keys` so messages encrypted under `L` remain decryptable.
     2. Roll back the active ratchet to the retained pre-commit snapshot at epoch `e`.
     3. Apply winning commit `W` (advancing active epoch to `e + 1`).
     4. Re-apply `L`'s still-valid semantic operation (`Add`, `Remove`, or `SelfUpdate`) onto `e + 1` as a fresh follow-up commit when needed.

4. **Strict OpenMLS Validation & Forward Secrecy:**
   - `apply_group_commit` inspects and exposes commit sender identity and all Add/Remove/Update leaf identities; callers verify exact correspondence with the outer Chaft `SignedEvent`.
   - Forbid duplicate identity leaves on `add_member_to_workspace_group`; remove ALL matching leaves on `remove_member_from_group`.
   - Use `tls_deserialize_exact` everywhere (reject trailing bytes).
   - `load_persisted_workspace_group` enforces the same cryptographic/metadata checks as `validate_private_workspace_group_state`.
   - `join_group_from_welcome` validates protocol (`workspace` vs `channel`), expected `group_id`, `ciphersuite`, and leaf identity, and deletes the consumed private KeyPackage bundle on join (RFC 9420 §16.8).
   - On `self_removed`, delete active MLS ratchet state while archiving `previous_content_keys` read-only so pre-removal messages remain decryptable.

---

## Contract C — RBSR, Keyset Pagination & Explicit Wire Framing (`proto`, `network/*`, `storage/store`)

1. **Explicit TrustSnapshot Framing & Codec Bijectivity (`network/wire`):**
   - Prefix newly encoded protobuf `SignedTrustSnapshot` wire payloads with 8-byte magic `b"CHFTTS01"`.
   - `decode_trust_snapshot` checks `b"CHFTTS01"` first; for unprefixed legacy payloads, attempts protobuf `WireSignedTrustSnapshot::decode` FIRST (handling 123-byte `0x0A 0x7B` collisions deterministically), and falls back to `serde_json` only if protobuf decoding fails; verifies `root_event` `event_id` on all branches.
   - Preserve raw `PeerEndpointPublished` strings on decode; strict UTF-8 on `parent_ids`; reject simultaneous `body` + non-empty `body_json`; reject explicit `schema_version == Some(0)`; preserve `raw_signable_bytes`; keep ascending field tags in `WireSyncRequest`.

2. **Range-Based Set Reconciliation (RBSR) & Keyset Pagination:**
   - Extend `proto/chaft/v1/event.proto` and `network/wire/src/messages.rs` additively with `RbsrBound`, `RbsrRange`, `RbsrRangeResult`, `RbsrReconcile`, and keyset cursor fields (`inventory_after_rowid`, `inventory_next_cursor`).
   - Partition local workspace event sets sorted by `(physical_ms, event_id)` using XOR-homomorphic 128-bit BLAKE3-truncated fingerprints backed by SQLite index `idx_events_workspace_rbsr`, exchanging logarithmic range digests and falling back transparently to keyset-paged inventory (`rowid > cursor`) for legacy peers.

3. **Zero-Bypass Network Authorization & Privacy:**
   - Pin every incoming `SignedTrustSnapshot.root_event.event_id` (and `root_author_device_id`) to the local workspace root in `history` (`NET-01`).
   - Reject stale `SignedTrustSnapshot`s that attempt to grant/use authority for any device revoked in local `history` (`NET-02`).
   - On Pull (`network/sync`), persist ONLY applied events and valid causal-gap events; NEVER persist unauthorized/rejected events as servable (`NET-03`).
   - Protect `PutBlobs` manifests against unauthenticated or conflicting overwrites.

---

## Contract D — Dual-Store Atomicity & Storage Format v3 (`storage/store`, `storage/search`, `runtime`)

1. **SQLite Durability & Schema v2:**
   - Set `PRAGMA synchronous = FULL` in WAL mode.
   - Validate `application_id == EVENT_STORE_APPLICATION_ID` when opening existing non-empty Chaft DBs; validate `application_id == SEARCH_INDEX_APPLICATION_ID` in `storage/search`.
   - Include `-wal` sidecar metadata (`len`, `modified`, `ino`) in `VerifiedDbKey`.
   - Make `repair_workspace_event_storage_metadata` run in a single `IMMEDIATE` transaction without downgrading promoted rows (`1 -> 0`).
   - Add atomic batch `append_events(&[SignedEvent])`.
   - Set `EVENT_STORE_SCHEMA_VERSION = 2` (adding `event_json_len` and `idx_events_workspace_rbsr`), `SEARCH_INDEX_SCHEMA_VERSION = 2` (external-content FTS5 + B-tree metadata + per-workspace watermark), `CURRENT_OPENMLS_STORAGE_VERSION = 2`, and `CURRENT_STORAGE_FORMAT_VERSION = 2` while maintaining lossless automatic upgrade from v0/v1 (`upgrade_compatibility.rs`).

2. **Lock-First `PendingCommitSession`:**
   - Acquire `PendingCommitLockGuard` BEFORE reading current key or OpenMLS state; pass the active lock proof into state mutation + SQLite append.
   - Use compact base64/binary `previous_bytes`, generation stamps, parent-dir fsync, and sorted startup reconciliation so zombie markers and >8 MiB JSON blowups cannot occur.
   - Protect `prepare_and_guard_data_dir`, `commit_storage_format_envelope`, `export_encrypted_backup`, and `restore_encrypted_backup` with the same lock; retain genuine pre-migration snapshots across crash loops and include `pending-commits/`.

---

## Contract E — Asynchronous FROST Ed25519 ($t$-of-$n$) Threshold Governance

- Additive `EventBody` variants (and 1:1 protobuf/wire definitions):
  - `ThresholdGovernancePolicyConfigured { policy_id, threshold, guardians, governance_epoch }`
  - `ThresholdGovernanceProposalCreated { proposal_id, action, governance_epoch, expires_at_ms }`
  - `ThresholdGovernanceShareSubmitted { proposal_id, guardian_device_id, commitment_and_share, governance_epoch }`
  - `ThresholdGovernanceFinalized { proposal_id, aggregate_signature, governance_epoch }`
- Safety: no coalition of `< t` guardians can finalize root ownership transfer or emergency guardian recovery; shares from stale governance epochs cannot apply to newer proposals.
- Asynchronous liveness: any $t$ valid shares submitted asynchronously across offline partitions combine deterministically with zero simultaneous online quorum required.
