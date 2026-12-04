use chaft_types::{
    DeviceId, EventBody, EventId, MessageId, SignableEvent, SignedEvent, WorkspaceId,
};
use rusqlite::{Connection, params};

use super::*;

fn signed_test_event(workspace_id: &WorkspaceId, id_seed: &str, physical_ms: i64) -> SignedEvent {
    let mut signable = SignableEvent::new(
        workspace_id.clone(),
        None,
        DeviceId(format!("dev_{id_seed}")),
        EventBody::WorkspaceCreated {
            name: format!("Workspace {id_seed}"),
        },
    );
    signable.timestamp.physical_ms = physical_ms;
    let mut signed = SignedEvent::from_signed_bytes(signable, vec![1, 2, 3]);
    signed.event_id = EventId(format!("evt_{id_seed}"));
    signed
}

fn insert_raw_event_with_servable_flag(
    store: &EventStore,
    workspace_id: &str,
    event_id: &str,
    physical_ms: i64,
    servable: i64,
) {
    let signed = signed_test_event(&WorkspaceId(workspace_id.to_owned()), event_id, physical_ms);
    let json = serde_json::to_vec(&signed).unwrap();
    store
        .connection
        .execute(
            "
            INSERT INTO events (
                event_id, workspace_id, channel_id, author_device_id,
                physical_ms, logical, self_contained_signature_valid, event_json
            ) VALUES (?1, ?2, NULL, ?3, ?4, 0, ?5, ?6)
            ",
            params![
                event_id,
                workspace_id,
                "dev_raw",
                physical_ms,
                servable,
                json
            ],
        )
        .unwrap();
}

#[test]
fn store_enforces_synchronous_full_in_wal_mode() {
    let tempdir = tempfile::tempdir().unwrap();
    let db_path = tempdir.path().join("wal-full.db");
    let store = EventStore::open(&db_path).unwrap();
    let journal_mode: String = store
        .connection
        .pragma_query_value(None, "journal_mode", |row| row.get(0))
        .unwrap();
    let synchronous: i64 = store
        .connection
        .pragma_query_value(None, "synchronous", |row| row.get(0))
        .unwrap();
    let app_id: i32 = store
        .connection
        .pragma_query_value(None, "application_id", |row| row.get(0))
        .unwrap();
    assert_eq!(journal_mode.to_ascii_lowercase(), "wal");
    assert_eq!(synchronous, 2); // FULL = 2
    assert_eq!(app_id, EVENT_STORE_APPLICATION_ID);
}

#[test]
fn store_verifies_application_id_without_breaking_legacy_v0_canary() {
    let tempdir = tempfile::tempdir().unwrap();

    // 1. Foreign SQLite DB with mismatched application_id is refused without creating WAL.
    let foreign_path = tempdir.path().join("foreign.db");
    {
        let conn = Connection::open(&foreign_path).unwrap();
        conn.pragma_update(None, "application_id", 0x4348_5352_i32)
            .unwrap();
        conn.execute_batch("CREATE TABLE foreign_data (id INTEGER PRIMARY KEY);")
            .unwrap();
    }
    let foreign_before = std::fs::read(&foreign_path).unwrap();
    assert!(matches!(
        EventStore::open(&foreign_path),
        Err(StoreError::UnexpectedApplicationId {
            found: 0x4348_5352,
            expected: EVENT_STORE_APPLICATION_ID,
        })
    ));
    assert_eq!(std::fs::read(&foreign_path).unwrap(), foreign_before);
    assert!(!tempdir.path().join("foreign.db-wal").exists());

    // 2. Managed DB (user_version >= 1) with missing application_id (0) is refused.
    let missing_app_id_path = tempdir.path().join("missing-app-id.db");
    {
        let conn = Connection::open(&missing_app_id_path).unwrap();
        conn.execute_batch("CREATE TABLE events (event_id TEXT PRIMARY KEY);")
            .unwrap();
        conn.pragma_update(None, "user_version", 1).unwrap();
    }
    assert!(matches!(
        EventStore::open(&missing_app_id_path),
        Err(StoreError::UnexpectedApplicationId {
            found: 0,
            expected: EVENT_STORE_APPLICATION_ID,
        })
    ));

    // 3. Unrelated table with user_version == 0 and application_id == 0 is refused.
    let unrelated_path = tempdir.path().join("unrelated.db");
    {
        let conn = Connection::open(&unrelated_path).unwrap();
        conn.execute_batch("CREATE TABLE notes (body TEXT);")
            .unwrap();
    }
    assert!(matches!(
        EventStore::open(&unrelated_path),
        Err(StoreError::UnexpectedApplicationId {
            found: 0,
            expected: EVENT_STORE_APPLICATION_ID,
        })
    ));

    // 4. Legacy canary v0 (user_version == 0, application_id == 0, `events` table) upgrades cleanly.
    let legacy_path = tempdir.path().join("legacy-v0.db");
    {
        let conn = Connection::open(&legacy_path).unwrap();
        conn.execute_batch(
            "
            CREATE TABLE events (
                event_id TEXT PRIMARY KEY NOT NULL,
                workspace_id TEXT NOT NULL,
                channel_id TEXT,
                author_device_id TEXT NOT NULL,
                physical_ms INTEGER NOT NULL,
                logical INTEGER NOT NULL,
                self_contained_signature_valid INTEGER,
                event_json BLOB NOT NULL
            );
            ",
        )
        .unwrap();
    }
    let migrated = EventStore::open(&legacy_path).unwrap();
    assert_eq!(
        migrated.schema_version().unwrap(),
        EVENT_STORE_SCHEMA_VERSION
    );
    let app_id: i32 = migrated
        .connection
        .pragma_query_value(None, "application_id", |row| row.get(0))
        .unwrap();
    assert_eq!(app_id, EVENT_STORE_APPLICATION_ID);
}

#[test]
fn repair_workspace_event_storage_metadata_rolls_back_atomically_on_failure() {
    let store = EventStore::open_in_memory().unwrap();
    let identity = chaft_identity::DeviceIdentity::generate();
    let workspace_id = WorkspaceId::new();
    let valid_a = identity.sign_event(SignableEvent::new(
        workspace_id.clone(),
        None,
        identity.device_id().clone(),
        EventBody::WorkspaceCreated {
            name: "Atomic Repair A".to_owned(),
        },
    ));
    let valid_b = identity.sign_event(SignableEvent::new(
        workspace_id.clone(),
        None,
        identity.device_id().clone(),
        EventBody::DeviceProfileUpdated {
            display_name: "Atomic Repair B".to_owned(),
            avatar_id: String::new(),
        },
    ));
    store.append_event(&valid_a).unwrap();
    store.append_event(&valid_b).unwrap();
    store
        .connection
        .execute("UPDATE events SET self_contained_signature_valid = 0", [])
        .unwrap();

    // Abort on the second UPDATE so an autocommit loop would leave the first row partially repaired.
    let trigger_sql = format!(
        "
        CREATE TRIGGER fail_second_repair_update
        BEFORE UPDATE ON events
        WHEN NEW.event_id = '{}'
        BEGIN
            SELECT RAISE(ABORT, 'injected repair failure');
        END;
        ",
        valid_b.event_id.0
    );
    store.connection.execute_batch(&trigger_sql).unwrap();

    assert!(
        store
            .repair_workspace_event_storage_metadata(&workspace_id.0)
            .is_err()
    );
    assert!(
        store
            .list_servable_event_ids_for_workspace(&workspace_id.0)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn cursor_pagination_avoids_offset_drift_when_earlier_rows_are_promoted() {
    let store = EventStore::open_in_memory().unwrap();
    let ws = "wrk_cursor";
    insert_raw_event_with_servable_flag(&store, ws, "evt_1", 10, 1);
    insert_raw_event_with_servable_flag(&store, ws, "evt_2", 20, 0);
    insert_raw_event_with_servable_flag(&store, ws, "evt_3", 30, 1);
    insert_raw_event_with_servable_flag(&store, ws, "evt_4", 40, 1);
    insert_raw_event_with_servable_flag(&store, ws, "evt_5", 50, 1);

    let first_page = store
        .list_servable_event_ids_for_workspace_after_cursor(ws, None, 2)
        .unwrap();
    assert_eq!(
        first_page.event_ids,
        vec![EventId("evt_1".to_owned()), EventId("evt_3".to_owned())]
    );
    assert!(first_page.next_cursor.is_some());

    // Promote lower rowid (evt_2) between page fetches, matching TrustSnapshotAndSync.tla.
    store
        .connection
        .execute(
            "UPDATE events SET self_contained_signature_valid = 1 WHERE event_id = 'evt_2'",
            [],
        )
        .unwrap();

    let second_page = store
        .list_servable_event_ids_for_workspace_after_cursor(ws, first_page.next_cursor, 2)
        .unwrap();
    assert_eq!(
        second_page.event_ids,
        vec![EventId("evt_4".to_owned()), EventId("evt_5".to_owned())]
    );
    assert_eq!(second_page.next_cursor, None);

    // Global cursor pagination behaves identically across multiple workspaces.
    let global_first = store.list_servable_event_ids_after_cursor(None, 2).unwrap();
    assert_eq!(
        global_first.event_ids,
        vec![EventId("evt_1".to_owned()), EventId("evt_2".to_owned())]
    );
    let global_second = store
        .list_servable_event_ids_after_cursor(global_first.next_cursor, 3)
        .unwrap();
    assert_eq!(
        global_second.event_ids,
        vec![
            EventId("evt_3".to_owned()),
            EventId("evt_4".to_owned()),
            EventId("evt_5".to_owned())
        ]
    );
    assert_eq!(global_second.next_cursor, None);
}

#[test]
fn rbsr_range_listing_and_fingerprints_are_insertion_order_independent() {
    let store_a = EventStore::open_in_memory().unwrap();
    let store_b = EventStore::open_in_memory().unwrap();
    let ws = "wrk_rbsr";

    // Insert the same servable set in opposite insertion orders, plus one unservable event.
    insert_raw_event_with_servable_flag(&store_a, ws, "evt_b", 200, 1);
    insert_raw_event_with_servable_flag(&store_a, ws, "evt_a", 100, 1);
    insert_raw_event_with_servable_flag(&store_a, ws, "evt_c", 200, 1);
    insert_raw_event_with_servable_flag(&store_a, ws, "evt_bad", 150, 0);

    insert_raw_event_with_servable_flag(&store_b, ws, "evt_c", 200, 1);
    insert_raw_event_with_servable_flag(&store_b, ws, "evt_a", 100, 1);
    insert_raw_event_with_servable_flag(&store_b, ws, "evt_b", 200, 1);

    let full_id_fp_a = store_a
        .fingerprint_servable_event_id_range(ws, None, None)
        .unwrap();
    let full_id_fp_b = store_b
        .fingerprint_servable_event_id_range(ws, None, None)
        .unwrap();
    assert_eq!(full_id_fp_a.count, 3);
    assert_eq!(full_id_fp_a, full_id_fp_b);

    let id_slice = store_a
        .list_servable_event_ids_in_id_range(
            ws,
            Some(&EventId("evt_b".to_owned())),
            Some(&EventId("evt_d".to_owned())),
            10,
        )
        .unwrap();
    assert_eq!(
        id_slice,
        vec![EventId("evt_b".to_owned()), EventId("evt_c".to_owned())]
    );

    let bound_fp_a = store_a
        .fingerprint_servable_rbsr_range(ws, None, None)
        .unwrap();
    let bound_fp_b = store_b
        .fingerprint_servable_rbsr_range(ws, None, None)
        .unwrap();
    assert_eq!(bound_fp_a.count, 3);
    assert_eq!(bound_fp_a, bound_fp_b);

    let bounded_items = store_a
        .list_servable_events_in_rbsr_range(
            ws,
            Some(&RbsrBound {
                physical_ms: 200,
                event_id: EventId("evt_b".to_owned()),
            }),
            Some(&RbsrBound {
                physical_ms: 200,
                event_id: EventId("evt_c".to_owned()),
            }),
            10,
        )
        .unwrap();
    assert_eq!(
        bounded_items,
        vec![RbsrBound {
            physical_ms: 200,
            event_id: EventId("evt_b".to_owned()),
        }]
    );

    let _unused = MessageId::new();
}
