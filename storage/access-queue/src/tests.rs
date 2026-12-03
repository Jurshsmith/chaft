use std::{fs, sync::Arc, thread};

use serde::{Deserialize, Serialize};
use tempfile::tempdir;

use super::*;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct TestOutboxEntry {
    entry_id: String,
    created_at_unix_ms: u64,
    updated_at_unix_ms: u64,
    status: OutboxStatus,
    payload: String,
}

impl OutboxRecord for TestOutboxEntry {
    fn entry_id(&self) -> &str {
        &self.entry_id
    }

    fn status(&self) -> OutboxStatus {
        self.status
    }

    fn set_status(&mut self, status: OutboxStatus) {
        self.status = status;
    }

    fn created_at_unix_ms(&self) -> u64 {
        self.created_at_unix_ms
    }

    fn updated_at_unix_ms(&self) -> u64 {
        self.updated_at_unix_ms
    }

    fn is_due(&self, _now_unix_ms: u64) -> bool {
        matches!(self.status, OutboxStatus::Pending | OutboxStatus::Failed)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct TestInboxEntry {
    entry_id: String,
    workspace_id: Option<String>,
    received_at_unix_ms: u64,
    payload_text: String,
}

impl InboxRecord for TestInboxEntry {
    fn entry_id(&self) -> &str {
        &self.entry_id
    }

    fn workspace_id(&self) -> Option<&str> {
        self.workspace_id.as_deref()
    }

    fn received_at_unix_ms(&self) -> u64 {
        self.received_at_unix_ms
    }

    fn payload_text(&self) -> &str {
        &self.payload_text
    }
}

fn outbox_cfg(max_entries: usize) -> AccessOutboxConfig {
    AccessOutboxConfig {
        dir_name: "test-outbox",
        max_entries,
        max_entry_bytes: 4096,
        max_entry_id_bytes: DEFAULT_MAX_ENTRY_ID_BYTES,
        quarantine_invalid: false,
    }
}

fn inbox_cfg(max_entries: usize) -> AccessInboxConfig {
    AccessInboxConfig {
        dir_name: "test-inbox",
        max_entries,
        max_entry_bytes: 4096,
        max_entry_id_bytes: DEFAULT_MAX_ENTRY_ID_BYTES,
    }
}

#[test]
fn requeue_resets_terminal_status_to_pending_and_bumps_generation() {
    let dir = tempdir().expect("tempdir");
    let outbox = AccessOutbox::new(dir.path(), outbox_cfg(16)).expect("open outbox");

    let first = outbox
        .queue(
            "req_1",
            |_| {
                Ok(TestOutboxEntry {
                    entry_id: "req_1".to_owned(),
                    created_at_unix_ms: 10,
                    updated_at_unix_ms: 10,
                    status: OutboxStatus::Pending,
                    payload: "v1".to_owned(),
                })
            },
            |_| Ok(()),
        )
        .expect("queue v1");
    assert_eq!(first.payload_gen, 1);
    assert_eq!(first.entry.status, OutboxStatus::Pending);

    let marked = outbox
        .mark(
            "req_1",
            Some(first.payload_gen),
            |entry: &mut TestOutboxEntry| {
                entry.status = OutboxStatus::Delivered;
                entry.updated_at_unix_ms = 20;
                Ok(())
            },
            |_| Ok(()),
        )
        .expect("mark delivered");
    assert_eq!(marked.entry.status, OutboxStatus::Delivered);

    let requeued = outbox
        .queue(
            "req_1",
            |existing| {
                assert!(existing.is_some());
                Ok(TestOutboxEntry {
                    entry_id: "req_1".to_owned(),
                    created_at_unix_ms: existing
                        .map_or(30, |e: &TestOutboxEntry| e.created_at_unix_ms),
                    updated_at_unix_ms: 30,
                    status: OutboxStatus::Delivered, // Verify AccessOutbox forces Pending.
                    payload: "v2".to_owned(),
                })
            },
            |_| Ok(()),
        )
        .expect("requeue v2");
    assert_eq!(requeued.payload_gen, 2);
    assert_eq!(requeued.entry.status, OutboxStatus::Pending);
    assert_eq!(requeued.entry.created_at_unix_ms, 10);

    // list_due must preserve the re-queued Pending entry instead of dropping it.
    let due = outbox
        .list_due::<TestOutboxEntry, _>(100, 10, |_| Ok(()))
        .expect("list due");
    assert_eq!(due.len(), 1);
    assert_eq!(due[0].payload, "v2");
    assert_eq!(due[0].status, OutboxStatus::Pending);
}

#[test]
fn mark_refuses_to_resurrect_acked_or_superseded_entries() {
    let dir = tempdir().expect("tempdir");
    let outbox = AccessOutbox::new(dir.path(), outbox_cfg(16)).expect("open outbox");

    let g1 = outbox
        .queue(
            "req_ack",
            |_| {
                Ok(TestOutboxEntry {
                    entry_id: "req_ack".to_owned(),
                    created_at_unix_ms: 1,
                    updated_at_unix_ms: 1,
                    status: OutboxStatus::Pending,
                    payload: "v1".to_owned(),
                })
            },
            |_| Ok(()),
        )
        .expect("queue g1");

    outbox.ack("req_ack").expect("ack");

    let err = outbox
        .mark(
            "req_ack",
            Some(g1.payload_gen),
            |entry: &mut TestOutboxEntry| {
                entry.status = OutboxStatus::Delivered;
                Ok(())
            },
            |_| Ok(()),
        )
        .expect_err("mark after ack must fail");
    assert!(matches!(err, AccessQueueError::EntryNotFound { .. }));

    // Re-queueing after ack gets strictly higher generation (> g1.payload_gen).
    let g2 = outbox
        .queue(
            "req_ack",
            |_| {
                Ok(TestOutboxEntry {
                    entry_id: "req_ack".to_owned(),
                    created_at_unix_ms: 2,
                    updated_at_unix_ms: 2,
                    status: OutboxStatus::Pending,
                    payload: "v2".to_owned(),
                })
            },
            |_| Ok(()),
        )
        .expect("queue g2");
    assert!(g2.payload_gen > g1.payload_gen);

    // Stale expected_gen from g1 must be rejected.
    let stale_err = outbox
        .mark(
            "req_ack",
            Some(g1.payload_gen),
            |entry: &mut TestOutboxEntry| {
                entry.status = OutboxStatus::Failed;
                Ok(())
            },
            |_| Ok(()),
        )
        .expect_err("stale generation mark must fail");
    assert!(matches!(
        stale_err,
        AccessQueueError::StaleGeneration { .. }
    ));

    // Explicitly marked Acknowledged entries also cannot be un-acked via mark.
    outbox
        .mark(
            "req_ack",
            Some(g2.payload_gen),
            |entry: &mut TestOutboxEntry| {
                entry.status = OutboxStatus::Acknowledged;
                Ok(())
            },
            |_| Ok(()),
        )
        .expect("mark acknowledged");
    let res_err = outbox
        .mark(
            "req_ack",
            None,
            |entry: &mut TestOutboxEntry| {
                entry.status = OutboxStatus::Pending;
                Ok(())
            },
            |_| Ok(()),
        )
        .expect_err("mark on acknowledged entry must fail");
    assert!(matches!(
        res_err,
        AccessQueueError::EntryAlreadyAcknowledged { .. }
    ));
}

#[test]
fn bounded_outbox_evicts_terminal_first_and_never_drops_pending() {
    let dir = tempdir().expect("tempdir");
    let outbox = AccessOutbox::new(dir.path(), outbox_cfg(3)).expect("open outbox");

    // Oldest entry is Pending (created_at = 1).
    outbox
        .queue(
            "req_pending_oldest",
            |_| {
                Ok(TestOutboxEntry {
                    entry_id: "req_pending_oldest".to_owned(),
                    created_at_unix_ms: 1,
                    updated_at_unix_ms: 1,
                    status: OutboxStatus::Pending,
                    payload: "keep".to_owned(),
                })
            },
            |_| Ok(()),
        )
        .expect("queue pending");

    // Two newer entries are Delivered.
    for (id, ts) in [("req_del_1", 10u64), ("req_del_2", 20u64)] {
        outbox
            .queue(
                id,
                |_| {
                    Ok(TestOutboxEntry {
                        entry_id: id.to_owned(),
                        created_at_unix_ms: ts,
                        updated_at_unix_ms: ts,
                        status: OutboxStatus::Pending,
                        payload: "done".to_owned(),
                    })
                },
                |_| Ok(()),
            )
            .expect("queue terminal");
        outbox
            .mark(
                id,
                None,
                |entry: &mut TestOutboxEntry| {
                    entry.status = OutboxStatus::Delivered;
                    entry.updated_at_unix_ms = ts;
                    Ok(())
                },
                |_| Ok(()),
            )
            .expect("mark delivered");
    }

    // Queueing a 4th item evicts req_del_1 (oldest terminal), keeping req_pending_oldest.
    outbox
        .queue(
            "req_pending_new",
            |_| {
                Ok(TestOutboxEntry {
                    entry_id: "req_pending_new".to_owned(),
                    created_at_unix_ms: 30,
                    updated_at_unix_ms: 30,
                    status: OutboxStatus::Pending,
                    payload: "new".to_owned(),
                })
            },
            |_| Ok(()),
        )
        .expect("queue 4th item by evicting terminal");

    let listed = outbox
        .list::<TestOutboxEntry, _>(10, |_| Ok(()))
        .expect("list");
    let ids: Vec<&str> = listed.iter().map(|e| e.entry_id.as_str()).collect();
    assert_eq!(
        ids,
        vec!["req_pending_oldest", "req_del_2", "req_pending_new"]
    );

    // Prune remaining terminal entry and fill all 3 slots with Pending.
    assert_eq!(
        outbox
            .prune::<TestOutboxEntry, _>(|_| Ok(()))
            .expect("prune"),
        1
    );
    outbox
        .queue(
            "req_pending_3",
            |_| {
                Ok(TestOutboxEntry {
                    entry_id: "req_pending_3".to_owned(),
                    created_at_unix_ms: 40,
                    updated_at_unix_ms: 40,
                    status: OutboxStatus::Pending,
                    payload: "third".to_owned(),
                })
            },
            |_| Ok(()),
        )
        .expect("queue 3rd pending");

    // 4th Pending entry when full of active entries must be rejected cleanly.
    let full_err = outbox
        .queue(
            "req_pending_overflow",
            |_| {
                Ok(TestOutboxEntry {
                    entry_id: "req_pending_overflow".to_owned(),
                    created_at_unix_ms: 50,
                    updated_at_unix_ms: 50,
                    status: OutboxStatus::Pending,
                    payload: "overflow".to_owned(),
                })
            },
            |_| Ok(()),
        )
        .expect_err("full active outbox must reject growth");
    assert!(matches!(
        full_err,
        AccessQueueError::QueueFull { max_entries: 3 }
    ));
}

#[test]
fn validates_paths_identifiers_and_rejects_symlinks() {
    assert!(matches!(
        validate_entry_id("", DEFAULT_MAX_ENTRY_ID_BYTES),
        Err(AccessQueueError::EmptyEntryId)
    ));
    for bad in [
        "..",
        ".",
        "../escape",
        "a/b",
        "a\\b",
        "bad\0id",
        "bad id",
        "_queue",
    ] {
        assert!(
            matches!(
                validate_entry_id(bad, DEFAULT_MAX_ENTRY_ID_BYTES),
                Err(AccessQueueError::InvalidEntryId)
            ),
            "expected InvalidEntryId for {bad:?}"
        );
    }
    assert!(matches!(
        validate_entry_id(
            &"a".repeat(DEFAULT_MAX_ENTRY_ID_BYTES + 1),
            DEFAULT_MAX_ENTRY_ID_BYTES
        ),
        Err(AccessQueueError::InvalidEntryId)
    ));
    for bad_ws in [
        "",
        " ",
        "wrk/../x",
        "wrk/1",
        "wrk\\1",
        "wrk\0",
        &"w".repeat(200),
    ] {
        assert!(
            matches!(
                validate_workspace_id(bad_ws),
                Err(AccessQueueError::InvalidWorkspaceId)
            ),
            "expected InvalidWorkspaceId for {bad_ws:?}"
        );
    }

    let dir = tempdir().expect("tempdir");
    assert!(matches!(
        AccessOutbox::new(&dir.path().join(".."), outbox_cfg(4)),
        Err(AccessQueueError::UnsafePath { .. })
    ));

    #[cfg(unix)]
    {
        let real_target = dir.path().join("real-target");
        fs::create_dir_all(&real_target).expect("create target");
        let symlink_queue_dir = dir.path().join("test-outbox");
        std::os::unix::fs::symlink(&real_target, &symlink_queue_dir).expect("create dir symlink");
        let outbox = AccessOutbox::new(dir.path(), outbox_cfg(4)).expect("new");
        let err = outbox
            .queue(
                "req_sym",
                |_| {
                    Ok(TestOutboxEntry {
                        entry_id: "req_sym".to_owned(),
                        created_at_unix_ms: 1,
                        updated_at_unix_ms: 1,
                        status: OutboxStatus::Pending,
                        payload: "x".to_owned(),
                    })
                },
                |_| Ok(()),
            )
            .expect_err("symlink queue dir must be rejected");
        assert!(matches!(err, AccessQueueError::SymlinkRejected { .. }));
    }
}

#[test]
fn concurrent_workers_serialize_queue_mark_ack_and_list_due() {
    let dir = tempdir().expect("tempdir");
    let outbox = Arc::new(AccessOutbox::new(dir.path(), outbox_cfg(64)).expect("open outbox"));

    let mut handles = Vec::new();
    for worker_idx in 0..8u64 {
        let outbox = Arc::clone(&outbox);
        handles.push(thread::spawn(move || {
            for step in 0..10u64 {
                let id = "req_shared";
                let queued = outbox
                    .queue(
                        id,
                        |existing| {
                            Ok(TestOutboxEntry {
                                entry_id: id.to_owned(),
                                created_at_unix_ms: existing
                                    .map_or(1, |e: &TestOutboxEntry| e.created_at_unix_ms),
                                updated_at_unix_ms: worker_idx * 100 + step,
                                status: OutboxStatus::Pending,
                                payload: format!("w{worker_idx}-s{step}"),
                            })
                        },
                        |_| Ok(()),
                    )
                    .expect("queue");
                let _ = outbox.mark(
                    id,
                    Some(queued.payload_gen),
                    |entry: &mut TestOutboxEntry| {
                        entry.status = OutboxStatus::Delivered;
                        Ok(())
                    },
                    |_| Ok(()),
                );
                if step % 3 == 0 {
                    outbox.ack(id).expect("ack");
                }
                let _ = outbox
                    .list_due::<TestOutboxEntry, _>(u64::MAX, 10, |_| Ok(()))
                    .expect("list_due");
            }
        }));
    }
    for handle in handles {
        handle.join().expect("worker join");
    }
}

#[test]
fn inbox_supports_idempotency_conflict_detection_and_oldest_eviction() {
    let dir = tempdir().expect("tempdir");
    let inbox = AccessInbox::new(dir.path(), inbox_cfg(2)).expect("open inbox");

    let e1 = inbox
        .submit(
            "req_1",
            Some("wrk_1"),
            "payload_1",
            || {
                Ok(TestInboxEntry {
                    entry_id: "req_1".to_owned(),
                    workspace_id: Some("wrk_1".to_owned()),
                    received_at_unix_ms: 1,
                    payload_text: "payload_1".to_owned(),
                })
            },
            |_| Ok(()),
        )
        .expect("submit 1");
    assert_eq!(e1.entry_id, "req_1");

    // Identical re-submit is idempotent.
    let e1_dup = inbox
        .submit(
            "req_1",
            Some("wrk_1"),
            "payload_1",
            || -> Result<TestInboxEntry, AccessQueueError> {
                unreachable!("should return existing")
            },
            |_| Ok(()),
        )
        .expect("idempotent submit");
    assert_eq!(e1_dup, e1);

    // Conflicting re-submit fails.
    let conflict = inbox
        .submit(
            "req_1",
            Some("wrk_1"),
            "payload_other",
            || {
                Ok(TestInboxEntry {
                    entry_id: "req_1".to_owned(),
                    workspace_id: Some("wrk_1".to_owned()),
                    received_at_unix_ms: 2,
                    payload_text: "payload_other".to_owned(),
                })
            },
            |_| Ok(()),
        )
        .expect_err("conflict");
    assert!(matches!(conflict, AccessQueueError::EntryConflict { .. }));

    // Fill 2nd slot, then 3rd evicts oldest (req_1).
    inbox
        .submit(
            "req_2",
            Some("wrk_1"),
            "payload_2",
            || {
                Ok(TestInboxEntry {
                    entry_id: "req_2".to_owned(),
                    workspace_id: Some("wrk_1".to_owned()),
                    received_at_unix_ms: 2,
                    payload_text: "payload_2".to_owned(),
                })
            },
            |_| Ok(()),
        )
        .expect("submit 2");
    inbox
        .submit(
            "req_3",
            Some("wrk_1"),
            "payload_3",
            || {
                Ok(TestInboxEntry {
                    entry_id: "req_3".to_owned(),
                    workspace_id: Some("wrk_1".to_owned()),
                    received_at_unix_ms: 3,
                    payload_text: "payload_3".to_owned(),
                })
            },
            |_| Ok(()),
        )
        .expect("submit 3");

    let listed = inbox
        .list_matching::<TestInboxEntry, _, _>(10, |_| Ok(()), |_| Ok(true))
        .expect("list");
    let ids: Vec<&str> = listed.iter().map(|e| e.entry_id.as_str()).collect();
    assert_eq!(ids, vec!["req_3", "req_2"]);
}
