use std::path::PathBuf;

use chaft_identity::DeviceIdentity;
use chaft_types::{
    ChannelId, DeviceId, EventBody, MessageId, SignableEvent, SignedEvent, WorkspaceId,
};

use super::*;

fn assert_store_path_too_large<T>(result: Result<T, StoreError>) {
    match result {
        Err(StoreError::StorePathTooLarge {
            actual_bytes,
            max_bytes,
        }) if actual_bytes > EVENT_STORE_PATH_MAX_BYTES
            && max_bytes == EVENT_STORE_PATH_MAX_BYTES => {}
        Ok(_) => panic!("expected oversized event store path error, got ok"),
        Err(error) => panic!("expected oversized event store path error, got {error}"),
    }
}

#[test]
fn event_store_rejects_blank_path_before_sqlite_open() {
    assert!(matches!(
        EventStore::open(PathBuf::new()),
        Err(StoreError::StorePathRequired)
    ));
}

#[test]
fn event_store_rejects_oversized_path_before_sqlite_open() {
    assert_store_path_too_large(EventStore::open(PathBuf::from(
        "e".repeat(EVENT_STORE_PATH_MAX_BYTES + 1),
    )));
}

#[test]
fn stores_and_reads_event() {
    let store = EventStore::open_in_memory().unwrap();
    let event = SignableEvent::new(
        WorkspaceId::new(),
        Some(ChannelId::new()),
        DeviceId("dev_test".to_owned()),
        EventBody::MessageCreated {
            message_id: MessageId::new(),
            markdown: "stored".to_owned(),
            attachments: Vec::new(),
        },
    );
    let signed = SignedEvent::from_signed_bytes(event, vec![4, 5, 6]);

    store.append_event(&signed).unwrap();

    assert_eq!(store.get_event(&signed.event_id).unwrap(), Some(signed));
    assert_eq!(store.list_events().unwrap().len(), 1);
}

#[test]
fn atomic_workspace_batch_rolls_back_every_event_when_a_later_insert_fails() {
    let store = EventStore::open_in_memory().unwrap();
    let workspace_id = WorkspaceId::new();
    let first = SignedEvent::from_signed_bytes(
        SignableEvent::new(
            workspace_id.clone(),
            None,
            DeviceId("dev_atomic_first".to_owned()),
            EventBody::DeviceProfileUpdated {
                display_name: "first".to_owned(),
                avatar_id: String::new(),
            },
        ),
        vec![1],
    );
    let second = SignedEvent::from_signed_bytes(
        SignableEvent::new(
            workspace_id.clone(),
            None,
            DeviceId("dev_atomic_fail".to_owned()),
            EventBody::DeviceProfileUpdated {
                display_name: "second".to_owned(),
                avatar_id: String::new(),
            },
        ),
        vec![2],
    );
    store
        .connection
        .execute_batch(
            "
            CREATE TRIGGER fail_atomic_event_insert
            BEFORE INSERT ON events
            WHEN NEW.author_device_id = 'dev_atomic_fail'
            BEGIN
                SELECT RAISE(ABORT, 'injected atomic batch failure');
            END;
            ",
        )
        .unwrap();

    assert!(matches!(
        store.append_events_atomically_if_workspace_history_matches(
            &workspace_id.0,
            &[],
            &[first, second],
        ),
        Err(StoreError::Sqlite(_))
    ));
    assert!(
        store
            .list_event_ids_for_workspace(&workspace_id.0)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn atomic_workspace_batch_rejects_a_stale_history_without_writing() {
    let store = EventStore::open_in_memory().unwrap();
    let workspace_id = WorkspaceId::new();
    let existing = SignedEvent::from_signed_bytes(
        SignableEvent::new(
            workspace_id.clone(),
            None,
            DeviceId("dev_existing".to_owned()),
            EventBody::DeviceProfileUpdated {
                display_name: "existing".to_owned(),
                avatar_id: String::new(),
            },
        ),
        vec![1],
    );
    let candidate = SignedEvent::from_signed_bytes(
        SignableEvent::new(
            workspace_id.clone(),
            None,
            DeviceId("dev_candidate".to_owned()),
            EventBody::DeviceProfileUpdated {
                display_name: "candidate".to_owned(),
                avatar_id: String::new(),
            },
        ),
        vec![2],
    );
    store.append_event(&existing).unwrap();

    assert!(matches!(
        store.append_events_atomically_if_workspace_history_matches(
            &workspace_id.0,
            &[],
            &[candidate],
        ),
        Err(StoreError::WorkspaceHistoryChanged)
    ));
    assert_eq!(
        store.list_event_ids_for_workspace(&workspace_id.0).unwrap(),
        vec![existing.event_id]
    );
}

#[test]
fn lists_events_in_insertion_order() {
    let store = EventStore::open_in_memory().unwrap();
    let workspace_id = WorkspaceId::new();
    let first = SignedEvent::from_signed_bytes(
        SignableEvent::new(
            workspace_id.clone(),
            None,
            DeviceId("dev_test".to_owned()),
            EventBody::WorkspaceCreated {
                name: "Chaft".to_owned(),
            },
        ),
        vec![1],
    );
    let second = SignedEvent::from_signed_bytes(
        SignableEvent::new(
            workspace_id,
            Some(ChannelId::new()),
            DeviceId("dev_test".to_owned()),
            EventBody::MessageCreated {
                message_id: MessageId::new(),
                markdown: "second".to_owned(),
                attachments: Vec::new(),
            },
        ),
        vec![2],
    );

    store.append_event(&first).unwrap();
    store.append_event(&second).unwrap();

    let listed = store.list_events().unwrap();

    assert_eq!(listed[0].event_id, first.event_id);
    assert_eq!(listed[1].event_id, second.event_id);
    assert_eq!(
        store.list_event_ids().unwrap(),
        vec![first.event_id, second.event_id]
    );
}

#[test]
fn lists_event_ids_without_deserializing_event_json() {
    let store = EventStore::open_in_memory().unwrap();
    let workspace_id = WorkspaceId::new();
    store
        .connection
        .execute(
            "
            INSERT INTO events (
                event_id,
                workspace_id,
                channel_id,
                author_device_id,
                physical_ms,
                logical,
                event_json
            ) VALUES (?1, ?2, NULL, ?3, 1, 0, ?4)
            ",
            params![
                "evt_corrupt",
                workspace_id.0,
                "dev_test",
                b"{not valid json}".as_slice()
            ],
        )
        .unwrap();

    assert_eq!(
        store.list_event_ids().unwrap(),
        vec![EventId("evt_corrupt".to_owned())]
    );
    assert_eq!(
        store.list_event_ids_for_workspace(&workspace_id.0).unwrap(),
        vec![EventId("evt_corrupt".to_owned())]
    );
    assert_eq!(
        store.count_events_for_workspace(&workspace_id.0).unwrap(),
        1
    );
    assert!(store.list_servable_event_ids().unwrap().is_empty());
    assert!(
        store
            .list_servable_event_ids_for_workspace(&workspace_id.0)
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        store
            .get_servable_event(&EventId("evt_corrupt".to_owned()))
            .unwrap(),
        None
    );
    assert!(store.list_events().is_err());
}

#[test]
fn oversized_event_json_rows_are_bounded_and_repairable() {
    let store = EventStore::open_in_memory().unwrap();
    let workspace_id = WorkspaceId::new();
    let event_id = EventId("evt_oversized".to_owned());
    store
        .connection
        .execute(
            "
            INSERT INTO events (
                event_id,
                workspace_id,
                channel_id,
                author_device_id,
                physical_ms,
                logical,
                self_contained_signature_valid,
                event_json
            ) VALUES (?1, ?2, NULL, ?3, 1, 0, 1, zeroblob(?4))
            ",
            params![
                event_id.0.as_str(),
                workspace_id.0.as_str(),
                "dev_test",
                EVENT_JSON_MAX_BYTES_SQL + 1
            ],
        )
        .unwrap();

    assert_eq!(
        store.list_event_ids_for_workspace(&workspace_id.0).unwrap(),
        vec![event_id.clone()]
    );
    assert!(matches!(
        store.get_event(&event_id),
        Err(StoreError::EventJsonTooLarge {
            actual_bytes,
            max_bytes: EVENT_JSON_MAX_BYTES,
        }) if actual_bytes == EVENT_JSON_MAX_BYTES + 1
    ));
    assert!(matches!(
        store.list_events_for_workspace(&workspace_id.0),
        Err(StoreError::EventJsonTooLarge {
            actual_bytes,
            max_bytes: EVENT_JSON_MAX_BYTES,
        }) if actual_bytes == EVENT_JSON_MAX_BYTES + 1
    ));
    assert_eq!(store.get_servable_event(&event_id).unwrap(), None);
    assert!(
        store
            .list_parseable_events_for_workspace(&workspace_id.0)
            .unwrap()
            .is_empty()
    );
    assert!(
        store
            .list_servable_event_ids_for_workspace(&workspace_id.0)
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        store
            .count_servable_events_for_workspace(&workspace_id.0)
            .unwrap(),
        0
    );

    let health = store
        .workspace_event_storage_health(&workspace_id.0)
        .unwrap();
    assert_eq!(health.total_event_count, 1);
    assert_eq!(health.parseable_event_count, 0);
    assert_eq!(health.corrupt_event_count, 1);
    assert_eq!(health.signature_valid_metadata_count, 1);
    assert_eq!(health.poisoned_servable_metadata_count, 1);

    let repaired = store
        .repair_workspace_event_storage_metadata(&workspace_id.0)
        .unwrap();
    assert_eq!(repaired.total_event_count, 1);
    assert_eq!(repaired.parseable_event_count, 0);
    assert_eq!(repaired.corrupt_event_count, 1);
    assert_eq!(repaired.signature_valid_metadata_before_count, 1);
    assert_eq!(repaired.signature_valid_metadata_after_count, 0);
    assert_eq!(repaired.repaired_metadata_count, 1);
    assert_eq!(repaired.cleared_unservable_metadata_count, 1);
    assert_eq!(
        store.list_event_ids_for_workspace(&workspace_id.0).unwrap(),
        vec![event_id]
    );
}

#[test]
fn append_rejects_oversized_event_json() {
    let store = EventStore::open_in_memory().unwrap();
    let signed = SignedEvent::from_signed_bytes(
        SignableEvent::new(
            WorkspaceId::new(),
            Some(ChannelId::new()),
            DeviceId("dev_test".to_owned()),
            EventBody::MessageCreated {
                message_id: MessageId::new(),
                markdown: "x".repeat(EVENT_JSON_MAX_BYTES),
                attachments: Vec::new(),
            },
        ),
        vec![1, 2, 3],
    );

    assert!(matches!(
        store.append_event(&signed),
        Err(StoreError::EventJsonTooLarge {
            actual_bytes,
            max_bytes: EVENT_JSON_MAX_BYTES,
        }) if actual_bytes > EVENT_JSON_MAX_BYTES
    ));
    assert!(store.list_event_ids().unwrap().is_empty());
}

#[test]
fn lists_events_for_one_workspace_in_insertion_order() {
    let store = EventStore::open_in_memory().unwrap();
    let first_workspace_id = WorkspaceId::new();
    let second_workspace_id = WorkspaceId::new();
    let first = SignedEvent::from_signed_bytes(
        SignableEvent::new(
            first_workspace_id.clone(),
            None,
            DeviceId("dev_test".to_owned()),
            EventBody::WorkspaceCreated {
                name: "First".to_owned(),
            },
        ),
        vec![1],
    );
    let second = SignedEvent::from_signed_bytes(
        SignableEvent::new(
            second_workspace_id,
            None,
            DeviceId("dev_test".to_owned()),
            EventBody::WorkspaceCreated {
                name: "Second".to_owned(),
            },
        ),
        vec![2],
    );
    let third = SignedEvent::from_signed_bytes(
        SignableEvent::new(
            first_workspace_id.clone(),
            Some(ChannelId::new()),
            DeviceId("dev_test".to_owned()),
            EventBody::MessageCreated {
                message_id: MessageId::new(),
                markdown: "first workspace message".to_owned(),
                attachments: Vec::new(),
            },
        ),
        vec![3],
    );

    store.append_event(&first).unwrap();
    store.append_event(&second).unwrap();
    store.append_event(&third).unwrap();

    let listed = store
        .list_events_for_workspace(&first_workspace_id.0)
        .unwrap();

    assert_eq!(
        listed
            .iter()
            .map(|event| &event.event_id)
            .collect::<Vec<_>>(),
        vec![&first.event_id, &third.event_id]
    );
    assert_eq!(
        store
            .list_event_ids_for_workspace(&first_workspace_id.0)
            .unwrap(),
        vec![first.event_id, third.event_id]
    );
}

#[test]
fn servable_event_ids_exclude_invalid_self_contained_signatures() {
    let store = EventStore::open_in_memory().unwrap();
    let identity = DeviceIdentity::generate();
    let workspace_id = WorkspaceId::new();
    let valid = identity.sign_event(SignableEvent::new(
        workspace_id.clone(),
        None,
        identity.device_id().clone(),
        EventBody::WorkspaceCreated {
            name: "Valid".to_owned(),
        },
    ));
    let mut forged = identity.sign_event(SignableEvent::new(
        workspace_id.clone(),
        None,
        identity.device_id().clone(),
        EventBody::DeviceProfileUpdated {
            display_name: "Mallory".to_owned(),
            avatar_id: String::new(),
        },
    ));
    forged.signature[0] ^= 0x01;

    store.append_event(&valid).unwrap();
    store.append_event(&forged).unwrap();

    assert_eq!(
        store.list_event_ids_for_workspace(&workspace_id.0).unwrap(),
        vec![valid.event_id.clone(), forged.event_id]
    );
    assert_eq!(
        store
            .list_servable_event_ids_for_workspace(&workspace_id.0)
            .unwrap(),
        vec![valid.event_id]
    );
}

#[test]
fn pages_servable_event_ids_and_counts_without_deserializing_event_json() {
    let store = EventStore::open_in_memory().unwrap();
    let identity = DeviceIdentity::generate();
    let first_workspace_id = WorkspaceId::new();
    let second_workspace_id = WorkspaceId::new();
    let first = identity.sign_event(SignableEvent::new(
        first_workspace_id.clone(),
        None,
        identity.device_id().clone(),
        EventBody::WorkspaceCreated {
            name: "First".to_owned(),
        },
    ));
    let second = identity.sign_event(SignableEvent::new(
        first_workspace_id.clone(),
        Some(ChannelId::new()),
        identity.device_id().clone(),
        EventBody::MessageCreated {
            message_id: MessageId::new(),
            markdown: "hello".to_owned(),
            attachments: Vec::new(),
        },
    ));
    let third = identity.sign_event(SignableEvent::new(
        second_workspace_id,
        None,
        identity.device_id().clone(),
        EventBody::WorkspaceCreated {
            name: "Second".to_owned(),
        },
    ));

    store.append_event(&first).unwrap();
    store.append_event(&second).unwrap();
    store.append_event(&third).unwrap();
    store
        .connection
        .execute(
            "
            INSERT INTO events (
                event_id,
                workspace_id,
                channel_id,
                author_device_id,
                physical_ms,
                logical,
                self_contained_signature_valid,
                event_json
            ) VALUES (?1, ?2, NULL, ?3, 4, 0, 0, ?4)
            ",
            params![
                "evt_corrupt_same_workspace",
                first_workspace_id.0.clone(),
                "dev_test",
                b"{not valid json}".as_slice()
            ],
        )
        .unwrap();

    assert_eq!(store.count_servable_events().unwrap(), 3);
    assert_eq!(
        store.list_servable_event_ids_page(1, 2).unwrap(),
        vec![second.event_id.clone(), third.event_id]
    );
    assert_eq!(
        store
            .count_servable_events_for_workspace(&first_workspace_id.0)
            .unwrap(),
        2
    );
    assert_eq!(
        store
            .list_servable_event_ids_for_workspace_page(&first_workspace_id.0, 1, 1)
            .unwrap(),
        vec![second.event_id]
    );
    assert!(
        store
            .list_events_for_workspace(&first_workspace_id.0)
            .is_err()
    );
}

#[test]
fn filters_servable_workspace_candidates_without_deserializing_event_json() {
    let store = EventStore::open_in_memory().unwrap();
    let identity = DeviceIdentity::generate();
    let workspace_id = WorkspaceId::new();
    let other_workspace_id = WorkspaceId::new();
    let first = identity.sign_event(SignableEvent::new(
        workspace_id.clone(),
        None,
        identity.device_id().clone(),
        EventBody::WorkspaceCreated {
            name: "First".to_owned(),
        },
    ));
    let second = identity.sign_event(SignableEvent::new(
        workspace_id.clone(),
        Some(ChannelId::new()),
        identity.device_id().clone(),
        EventBody::MessageCreated {
            message_id: MessageId::new(),
            markdown: "hello".to_owned(),
            attachments: Vec::new(),
        },
    ));
    let other = identity.sign_event(SignableEvent::new(
        other_workspace_id,
        None,
        identity.device_id().clone(),
        EventBody::WorkspaceCreated {
            name: "Other".to_owned(),
        },
    ));
    let mut forged = identity.sign_event(SignableEvent::new(
        workspace_id.clone(),
        None,
        identity.device_id().clone(),
        EventBody::DeviceProfileUpdated {
            display_name: "Forged".to_owned(),
            avatar_id: String::new(),
        },
    ));
    forged.signature[0] ^= 0x01;

    store.append_event(&first).unwrap();
    store.append_event(&other).unwrap();
    store.append_event(&forged).unwrap();
    store.append_event(&second).unwrap();
    store
        .connection
        .execute(
            "
            INSERT INTO events (
                event_id,
                workspace_id,
                channel_id,
                author_device_id,
                physical_ms,
                logical,
                self_contained_signature_valid,
                event_json
            ) VALUES (?1, ?2, NULL, ?3, 5, 0, 0, ?4)
            ",
            params![
                "evt_corrupt_candidate",
                workspace_id.0.clone(),
                "dev_test",
                b"{not valid json}".as_slice()
            ],
        )
        .unwrap();

    let filtered = store
        .filter_servable_event_ids_for_workspace(
            &workspace_id.0,
            &[
                EventId("evt_missing_candidate".to_owned()),
                other.event_id.clone(),
                forged.event_id.clone(),
                EventId("evt_corrupt_candidate".to_owned()),
                second.event_id.clone(),
                first.event_id.clone(),
            ],
        )
        .unwrap();

    assert_eq!(filtered, vec![first.event_id, second.event_id]);
    assert!(store.list_events_for_workspace(&workspace_id.0).is_err());
}

#[test]
fn filter_servable_workspace_candidates_chunks_oversized_inputs_in_store_order() {
    let store = EventStore::open_in_memory().unwrap();
    let workspace_id = "wrk_filter_candidates";
    let oversized_count = MAX_EVENT_STORE_CANDIDATE_FILTER_ROWS + 3;

    for index in 0..oversized_count {
        store
            .connection
            .execute(
                "
                INSERT INTO events (
                    event_id,
                    workspace_id,
                    channel_id,
                    author_device_id,
                    physical_ms,
                    logical,
                    self_contained_signature_valid,
                    event_json
                ) VALUES (?1, ?2, NULL, ?3, ?4, 0, 1, ?5)
                ",
                params![
                    format!("evt_filter_{index:04}"),
                    workspace_id,
                    "dev_test",
                    index as i64,
                    b"{not valid json}".as_slice()
                ],
            )
            .unwrap();
    }
    store
        .connection
        .execute(
            "
            INSERT INTO events (
                event_id,
                workspace_id,
                channel_id,
                author_device_id,
                physical_ms,
                logical,
                self_contained_signature_valid,
                event_json
            ) VALUES (?1, ?2, NULL, ?3, ?4, 0, 1, ?5)
            ",
            params![
                "evt_filter_other_workspace",
                "wrk_other_filter_candidates",
                "dev_test",
                oversized_count as i64,
                b"{not valid json}".as_slice()
            ],
        )
        .unwrap();

    let mut candidates = (0..oversized_count)
        .rev()
        .map(|index| EventId(format!("evt_filter_{index:04}")))
        .collect::<Vec<_>>();
    candidates.insert(0, EventId("evt_filter_0001".to_owned()));
    candidates.push(EventId("evt_missing_filter_candidate".to_owned()));
    candidates.push(EventId("evt_filter_other_workspace".to_owned()));

    let filtered = store
        .filter_servable_event_ids_for_workspace(workspace_id, &candidates)
        .unwrap();

    assert_eq!(filtered.len(), oversized_count);
    assert_eq!(filtered[0], EventId("evt_filter_0000".to_owned()));
    assert_eq!(
        filtered[MAX_EVENT_STORE_CANDIDATE_FILTER_ROWS],
        EventId(format!(
            "evt_filter_{:04}",
            MAX_EVENT_STORE_CANDIDATE_FILTER_ROWS
        ))
    );
    assert_eq!(
        filtered.last().unwrap(),
        &EventId(format!("evt_filter_{:04}", oversized_count - 1))
    );
}

#[test]
fn valid_append_repairs_existing_invalid_row_with_same_event_id() {
    let store = EventStore::open_in_memory().unwrap();
    let identity = DeviceIdentity::generate();
    let workspace_id = WorkspaceId::new();
    let valid = identity.sign_event(SignableEvent::new(
        workspace_id.clone(),
        None,
        identity.device_id().clone(),
        EventBody::WorkspaceCreated {
            name: "Repairable".to_owned(),
        },
    ));
    let mut poisoned = valid.clone();
    poisoned.signature[0] ^= 0x01;

    store.append_event(&poisoned).unwrap();
    assert!(
        store
            .list_servable_event_ids_for_workspace(&workspace_id.0)
            .unwrap()
            .is_empty()
    );

    store.append_event(&valid).unwrap();

    assert_eq!(
        store.get_event(&valid.event_id).unwrap(),
        Some(valid.clone())
    );
    assert_eq!(
        store
            .list_servable_event_ids_for_workspace(&workspace_id.0)
            .unwrap(),
        vec![valid.event_id]
    );
}

#[test]
fn servable_events_for_workspace_skip_corrupt_rows() {
    let store = EventStore::open_in_memory().unwrap();
    let identity = DeviceIdentity::generate();
    let workspace_id = WorkspaceId::new();
    let valid = identity.sign_event(SignableEvent::new(
        workspace_id.clone(),
        None,
        identity.device_id().clone(),
        EventBody::WorkspaceCreated {
            name: "Scoped".to_owned(),
        },
    ));
    let mut forged = identity.sign_event(SignableEvent::new(
        workspace_id.clone(),
        None,
        identity.device_id().clone(),
        EventBody::DeviceProfileUpdated {
            display_name: "Forged".to_owned(),
            avatar_id: String::new(),
        },
    ));
    forged.signature[0] ^= 0x01;

    store.append_event(&valid).unwrap();
    store.append_event(&forged).unwrap();
    store
        .connection
        .execute(
            "
            INSERT INTO events (
                event_id,
                workspace_id,
                channel_id,
                author_device_id,
                physical_ms,
                logical,
                self_contained_signature_valid,
                event_json
            ) VALUES (?1, ?2, NULL, ?3, 2, 0, 0, ?4)
            ",
            params![
                "evt_corrupt_same_workspace",
                workspace_id.0.as_str(),
                "dev_test",
                b"{not valid json}".as_slice()
            ],
        )
        .unwrap();
    store
        .connection
        .execute(
            "
            INSERT INTO events (
                event_id,
                workspace_id,
                channel_id,
                author_device_id,
                physical_ms,
                logical,
                self_contained_signature_valid,
                event_json
            ) VALUES (?1, ?2, NULL, ?3, 3, 0, 1, ?4)
            ",
            params![
                "evt_corrupt_poisoned_metadata",
                workspace_id.0.as_str(),
                "dev_test",
                b"{not valid json}".as_slice()
            ],
        )
        .unwrap();

    assert!(store.list_events_for_workspace(&workspace_id.0).is_err());
    assert_eq!(
        store
            .list_parseable_events_for_workspace(&workspace_id.0)
            .unwrap(),
        vec![valid.clone(), forged]
    );
    assert_eq!(
        store
            .get_servable_event(&EventId("evt_corrupt_poisoned_metadata".to_owned()))
            .unwrap(),
        None
    );
    assert_eq!(
        store
            .list_servable_events_for_workspace(&workspace_id.0)
            .unwrap(),
        vec![valid]
    );
}

#[test]
fn workspace_event_storage_health_counts_corrupt_and_poisoned_rows() {
    let store = EventStore::open_in_memory().unwrap();
    let identity = DeviceIdentity::generate();
    let workspace_id = WorkspaceId::new();
    let valid = identity.sign_event(SignableEvent::new(
        workspace_id.clone(),
        None,
        identity.device_id().clone(),
        EventBody::WorkspaceCreated {
            name: "Healthy".to_owned(),
        },
    ));
    let mut forged = identity.sign_event(SignableEvent::new(
        workspace_id.clone(),
        None,
        identity.device_id().clone(),
        EventBody::DeviceProfileUpdated {
            display_name: "Forged".to_owned(),
            avatar_id: String::new(),
        },
    ));
    forged.signature[0] ^= 0x01;

    store.append_event(&valid).unwrap();
    store.append_event(&forged).unwrap();
    store
        .connection
        .execute(
            "
            UPDATE events
            SET self_contained_signature_valid = 0
            WHERE event_id = ?1
            ",
            params![valid.event_id.0.as_str()],
        )
        .unwrap();
    store
        .connection
        .execute(
            "
            UPDATE events
            SET self_contained_signature_valid = 1
            WHERE event_id = ?1
            ",
            params![forged.event_id.0.as_str()],
        )
        .unwrap();
    store
        .connection
        .execute(
            "
            INSERT INTO events (
                event_id,
                workspace_id,
                channel_id,
                author_device_id,
                physical_ms,
                logical,
                self_contained_signature_valid,
                event_json
            ) VALUES (?1, ?2, NULL, ?3, 2, 0, 0, ?4)
            ",
            params![
                "evt_corrupt",
                workspace_id.0.as_str(),
                "dev_test",
                b"{not valid json}".as_slice()
            ],
        )
        .unwrap();
    store
        .connection
        .execute(
            "
            INSERT INTO events (
                event_id,
                workspace_id,
                channel_id,
                author_device_id,
                physical_ms,
                logical,
                self_contained_signature_valid,
                event_json
            ) VALUES (?1, ?2, NULL, ?3, 3, 0, 1, ?4)
            ",
            params![
                "evt_corrupt_poisoned_metadata",
                workspace_id.0.as_str(),
                "dev_test",
                b"{not valid json}".as_slice()
            ],
        )
        .unwrap();

    let health = store
        .workspace_event_storage_health(&workspace_id.0)
        .unwrap();

    assert_eq!(health.workspace_id, workspace_id.0);
    assert_eq!(health.total_event_count, 4);
    assert_eq!(health.parseable_event_count, 2);
    assert_eq!(health.corrupt_event_count, 2);
    assert_eq!(health.signature_valid_metadata_count, 2);
    assert_eq!(health.servable_event_count, 1);
    assert_eq!(health.poisoned_servable_metadata_count, 2);
    assert_eq!(health.promotable_servable_metadata_count, 1);
    assert_eq!(health.non_servable_parseable_event_count, 1);
}

#[test]
fn repairs_workspace_event_storage_metadata_without_deleting_rows() {
    let store = EventStore::open_in_memory().unwrap();
    let identity = DeviceIdentity::generate();
    let workspace_id = WorkspaceId::new();
    let valid = identity.sign_event(SignableEvent::new(
        workspace_id.clone(),
        None,
        identity.device_id().clone(),
        EventBody::WorkspaceCreated {
            name: "Repair".to_owned(),
        },
    ));

    store.append_event(&valid).unwrap();
    store
        .connection
        .execute(
            "
            UPDATE events
            SET self_contained_signature_valid = 0
            WHERE event_id = ?1
            ",
            params![valid.event_id.0.as_str()],
        )
        .unwrap();
    store
        .connection
        .execute(
            "
            INSERT INTO events (
                event_id,
                workspace_id,
                channel_id,
                author_device_id,
                physical_ms,
                logical,
                self_contained_signature_valid,
                event_json
            ) VALUES (?1, ?2, NULL, ?3, 2, 0, 1, ?4)
            ",
            params![
                "evt_corrupt_poisoned_metadata",
                workspace_id.0.as_str(),
                "dev_test",
                b"{not valid json}".as_slice()
            ],
        )
        .unwrap();

    assert!(
        store
            .list_servable_event_ids_for_workspace(&workspace_id.0)
            .unwrap()
            .contains(&EventId("evt_corrupt_poisoned_metadata".to_owned()))
    );
    assert!(
        !store
            .list_servable_event_ids_for_workspace(&workspace_id.0)
            .unwrap()
            .contains(&valid.event_id)
    );

    let repaired = store
        .repair_workspace_event_storage_metadata(&workspace_id.0)
        .unwrap();

    assert_eq!(repaired.workspace_id, workspace_id.0);
    assert_eq!(repaired.total_event_count, 2);
    assert_eq!(repaired.parseable_event_count, 1);
    assert_eq!(repaired.corrupt_event_count, 1);
    assert_eq!(repaired.signature_valid_metadata_before_count, 1);
    assert_eq!(repaired.signature_valid_metadata_after_count, 1);
    assert_eq!(repaired.repaired_metadata_count, 2);
    assert_eq!(repaired.promoted_servable_metadata_count, 1);
    assert_eq!(repaired.cleared_unservable_metadata_count, 1);
    assert_eq!(
        store
            .list_event_ids_for_workspace(&workspace_id.0)
            .unwrap()
            .len(),
        2
    );
    assert_eq!(
        store
            .list_servable_event_ids_for_workspace(&workspace_id.0)
            .unwrap(),
        vec![valid.event_id]
    );
}

#[test]
fn invalid_append_does_not_replace_existing_valid_row() {
    let store = EventStore::open_in_memory().unwrap();
    let identity = DeviceIdentity::generate();
    let workspace_id = WorkspaceId::new();
    let valid = identity.sign_event(SignableEvent::new(
        workspace_id.clone(),
        None,
        identity.device_id().clone(),
        EventBody::WorkspaceCreated {
            name: "Durable".to_owned(),
        },
    ));
    let mut poisoned = valid.clone();
    poisoned.signature[0] ^= 0x01;

    store.append_event(&valid).unwrap();
    store.append_event(&poisoned).unwrap();

    assert_eq!(
        store.get_event(&valid.event_id).unwrap(),
        Some(valid.clone())
    );
    assert_eq!(
        store
            .list_servable_event_ids_for_workspace(&workspace_id.0)
            .unwrap(),
        vec![valid.event_id]
    );
}

#[test]
fn servable_event_id_backfill_handles_legacy_rows() {
    let store = EventStore::open_in_memory().unwrap();
    let identity = DeviceIdentity::generate();
    let workspace_id = WorkspaceId::new();
    let valid = identity.sign_event(SignableEvent::new(
        workspace_id.clone(),
        None,
        identity.device_id().clone(),
        EventBody::WorkspaceCreated {
            name: "Legacy valid".to_owned(),
        },
    ));
    let mut forged = identity.sign_event(SignableEvent::new(
        workspace_id.clone(),
        None,
        identity.device_id().clone(),
        EventBody::DeviceProfileUpdated {
            display_name: "Legacy forged".to_owned(),
            avatar_id: String::new(),
        },
    ));
    forged.signature[0] ^= 0x01;

    store.append_event(&valid).unwrap();
    store.append_event(&forged).unwrap();
    store
        .connection
        .execute(
            "
            UPDATE events
            SET self_contained_signature_valid = NULL
            ",
            [],
        )
        .unwrap();

    store.backfill_self_contained_signature_valid().unwrap();

    assert_eq!(
        store
            .list_servable_event_ids_for_workspace(&workspace_id.0)
            .unwrap(),
        vec![valid.event_id]
    );
}

#[test]
fn lists_workspace_ids_by_first_seen_order() {
    let store = EventStore::open_in_memory().unwrap();
    let first_workspace_id = WorkspaceId::new();
    let second_workspace_id = WorkspaceId::new();
    let first = SignedEvent::from_signed_bytes(
        SignableEvent::new(
            first_workspace_id.clone(),
            None,
            DeviceId("dev_test".to_owned()),
            EventBody::WorkspaceCreated {
                name: "First".to_owned(),
            },
        ),
        vec![1],
    );
    let second = SignedEvent::from_signed_bytes(
        SignableEvent::new(
            second_workspace_id.clone(),
            None,
            DeviceId("dev_test".to_owned()),
            EventBody::WorkspaceCreated {
                name: "Second".to_owned(),
            },
        ),
        vec![2],
    );
    let third = SignedEvent::from_signed_bytes(
        SignableEvent::new(
            first_workspace_id.clone(),
            Some(ChannelId::new()),
            DeviceId("dev_test".to_owned()),
            EventBody::MessageCreated {
                message_id: MessageId::new(),
                markdown: "first workspace message".to_owned(),
                attachments: Vec::new(),
            },
        ),
        vec![3],
    );

    store.append_event(&first).unwrap();
    store.append_event(&second).unwrap();
    store.append_event(&third).unwrap();

    assert_eq!(
        store.list_workspace_ids().unwrap(),
        vec![first_workspace_id.0, second_workspace_id.0]
    );
}

#[test]
fn pages_workspace_ids_and_counts_without_deserializing_event_json() {
    let store = EventStore::open_in_memory().unwrap();
    for index in 0..4 {
        store
            .connection
            .execute(
                "
                INSERT INTO events (
                    event_id,
                    workspace_id,
                    channel_id,
                    author_device_id,
                    physical_ms,
                    logical,
                    event_json
                ) VALUES (?1, ?2, NULL, ?3, ?4, 0, ?5)
                ",
                params![
                    format!("evt_corrupt_{index}"),
                    format!("wrk_corrupt_{index}"),
                    "dev_test",
                    index as i64,
                    b"{not valid json}".as_slice()
                ],
            )
            .unwrap();
    }

    assert_eq!(store.count_workspaces().unwrap(), 4);
    assert_eq!(
        store.list_workspace_ids_page(1, 2).unwrap(),
        vec!["wrk_corrupt_1".to_owned(), "wrk_corrupt_2".to_owned()]
    );
    assert_eq!(
        store.list_workspace_ids_page(4, 2).unwrap(),
        Vec::<String>::new()
    );
    assert!(store.list_events().is_err());
}

#[test]
fn page_helpers_clamp_oversized_limits_before_sqlite() {
    let store = EventStore::open_in_memory().unwrap();
    let oversized_count = MAX_EVENT_STORE_PAGE_ROWS + 3;
    for index in 0..oversized_count {
        store
            .connection
            .execute(
                "
                INSERT INTO events (
                    event_id,
                    workspace_id,
                    channel_id,
                    author_device_id,
                    physical_ms,
                    logical,
                    self_contained_signature_valid,
                    event_json
                ) VALUES (?1, ?2, NULL, ?3, ?4, 0, 1, ?5)
                ",
                params![
                    format!("evt_global_{index:04}"),
                    format!("wrk_global_{index:04}"),
                    "dev_test",
                    index as i64,
                    b"{not valid json}".as_slice()
                ],
            )
            .unwrap();
    }

    let workspace_ids = store.list_workspace_ids_page(0, usize::MAX).unwrap();
    let event_ids = store.list_servable_event_ids_page(0, usize::MAX).unwrap();

    assert_eq!(workspace_ids.len(), MAX_EVENT_STORE_PAGE_ROWS);
    assert_eq!(workspace_ids[0], "wrk_global_0000");
    assert_eq!(
        workspace_ids.last().unwrap(),
        &format!("wrk_global_{:04}", MAX_EVENT_STORE_PAGE_ROWS - 1)
    );
    assert_eq!(event_ids.len(), MAX_EVENT_STORE_PAGE_ROWS);
    assert_eq!(event_ids[0], EventId("evt_global_0000".to_owned()));
    assert_eq!(
        event_ids.last().unwrap(),
        &EventId(format!("evt_global_{:04}", MAX_EVENT_STORE_PAGE_ROWS - 1))
    );

    for index in 0..oversized_count {
        store
            .connection
            .execute(
                "
                INSERT INTO events (
                    event_id,
                    workspace_id,
                    channel_id,
                    author_device_id,
                    physical_ms,
                    logical,
                    self_contained_signature_valid,
                    event_json
                ) VALUES (?1, ?2, NULL, ?3, ?4, 0, 1, ?5)
                ",
                params![
                    format!("evt_workspace_{index:04}"),
                    "wrk_shared",
                    "dev_test",
                    index as i64,
                    b"{not valid json}".as_slice()
                ],
            )
            .unwrap();
    }

    let workspace_event_ids = store
        .list_servable_event_ids_for_workspace_page("wrk_shared", 0, usize::MAX)
        .unwrap();
    let workspace_event_tail = store
        .list_servable_event_ids_for_workspace_page(
            "wrk_shared",
            MAX_EVENT_STORE_PAGE_ROWS,
            usize::MAX,
        )
        .unwrap();

    assert_eq!(workspace_event_ids.len(), MAX_EVENT_STORE_PAGE_ROWS);
    assert_eq!(
        workspace_event_ids[0],
        EventId("evt_workspace_0000".to_owned())
    );
    assert_eq!(
        workspace_event_ids.last().unwrap(),
        &EventId(format!(
            "evt_workspace_{:04}",
            MAX_EVENT_STORE_PAGE_ROWS - 1
        ))
    );
    assert_eq!(
        workspace_event_tail.len(),
        oversized_count - MAX_EVENT_STORE_PAGE_ROWS
    );
    assert_eq!(
        workspace_event_tail[0],
        EventId(format!("evt_workspace_{:04}", MAX_EVENT_STORE_PAGE_ROWS))
    );
}

#[test]
fn open_refuses_newer_schema_without_mutating_database_bytes_or_creating_wal() {
    let tempdir = tempfile::tempdir().unwrap();
    let db_path = tempdir.path().join("future.db");
    {
        let conn = Connection::open(&db_path).unwrap();
        conn.execute_batch("CREATE TABLE future_table (id INTEGER PRIMARY KEY);")
            .unwrap();
        conn.pragma_update(None, "user_version", 99).unwrap();
    }
    let bytes_before = std::fs::read(&db_path).unwrap();
    let wal_path = tempdir.path().join("future.db-wal");
    assert!(!wal_path.exists());

    assert!(matches!(
        EventStore::open(&db_path),
        Err(StoreError::UnsupportedNewerSchema {
            found: 99,
            max_supported: EVENT_STORE_SCHEMA_VERSION,
        })
    ));
    assert_eq!(std::fs::read(&db_path).unwrap(), bytes_before);
    assert!(!wal_path.exists());
}

#[test]
fn checkpoint_truncate_reports_false_when_reader_holds_wal_and_true_when_idle() {
    let tempdir = tempfile::tempdir().unwrap();
    let db_path = tempdir.path().join("checkpoint.db");
    let store = EventStore::open(&db_path).unwrap();

    let first = SignedEvent::from_signed_bytes(
        SignableEvent::new(
            WorkspaceId::new(),
            None,
            DeviceId("dev_cp".to_owned()),
            EventBody::WorkspaceCreated {
                name: "Checkpoint".to_owned(),
            },
        ),
        vec![1],
    );
    store.append_event(&first).unwrap();

    // Open a concurrent read transaction so WAL cannot be truncated.
    let reader = Connection::open(&db_path).unwrap();
    reader.execute_batch("BEGIN DEFERRED;").unwrap();
    let _count: i64 = reader
        .query_row("SELECT COUNT(*) FROM events", [], |row| row.get(0))
        .unwrap();

    let second = SignedEvent::from_signed_bytes(
        SignableEvent::new(
            WorkspaceId::new(),
            None,
            DeviceId("dev_cp".to_owned()),
            EventBody::WorkspaceCreated {
                name: "Checkpoint 2".to_owned(),
            },
        ),
        vec![2],
    );
    store.append_event(&second).unwrap();
    // Use a short busy_timeout in this unit test so the blocked TRUNCATE returns immediately.
    store
        .connection
        .pragma_update(None, "busy_timeout", 25)
        .unwrap();
    // With an active reader pinning an older snapshot, TRUNCATE cannot finish cleanly.
    assert!(!store.checkpoint_truncate().unwrap());

    reader.execute_batch("COMMIT;").unwrap();
    drop(reader);
    assert!(store.checkpoint_truncate().unwrap());
}

#[test]
fn snapshot_file_without_migration_recovers_uncheckpointed_crash_wal() {
    let tempdir = tempfile::tempdir().unwrap();
    let live_db = tempdir.path().join("live.db");
    let crashed_dir = tempdir.path().join("crashed");
    std::fs::create_dir_all(&crashed_dir).unwrap();
    let crashed_db = crashed_dir.join("events.db");
    let snapshot_db = tempdir.path().join("snapshot.db");

    let event = SignedEvent::from_signed_bytes(
        SignableEvent::new(
            WorkspaceId::new(),
            None,
            DeviceId("dev_wal".to_owned()),
            EventBody::WorkspaceCreated {
                name: "Unrecovered WAL".to_owned(),
            },
        ),
        vec![9, 8, 7],
    );

    let store = EventStore::open(&live_db).unwrap();
    store
        .connection
        .pragma_update(None, "wal_autocheckpoint", 0)
        .unwrap();
    store.append_event(&event).unwrap();
    // Copy .db and .db-wal (without .db-shm) while the live connection holds WAL open,
    // simulating an unclean process crash leaving an unrecovered WAL file.
    std::fs::copy(&live_db, &crashed_db).unwrap();
    std::fs::copy(
        tempdir.path().join("live.db-wal"),
        crashed_dir.join("events.db-wal"),
    )
    .unwrap();
    drop(store);

    EventStore::snapshot_file_without_migration(&crashed_db, &snapshot_db).unwrap();
    let reopened = EventStore::open(&snapshot_db).unwrap();
    assert_eq!(reopened.get_event(&event.event_id).unwrap(), Some(event));
}

#[test]
fn read_file_schema_version_recovers_crash_wal_without_mutating_source() {
    let tmp = tempfile::tempdir().unwrap();
    let live = tmp.path().join("live.db");
    let crashed = tmp.path().join("crashed.db");
    let crashed_wal = tmp.path().join("crashed.db-wal");
    let crashed_shm = tmp.path().join("crashed.db-shm");

    let store = EventStore::open(&live).unwrap();
    let conn = &store.connection;
    conn.pragma_update(None, "wal_autocheckpoint", 0).unwrap();
    for expected in [1u32, 99u32] {
        conn.pragma_update(None, "user_version", expected).unwrap();
        std::fs::copy(&live, &crashed).unwrap();
        std::fs::copy(tmp.path().join("live.db-wal"), &crashed_wal).unwrap();
        let db_before = std::fs::read(&crashed).unwrap();
        let wal_before = std::fs::read(&crashed_wal).unwrap();
        let found = EventStore::read_file_schema_version_without_migration(&crashed).unwrap();
        assert_eq!(found, expected);
        assert_eq!(std::fs::read(&crashed).unwrap(), db_before);
        assert_eq!(std::fs::read(&crashed_wal).unwrap(), wal_before);
        assert!(!crashed_shm.exists());
    }
}
