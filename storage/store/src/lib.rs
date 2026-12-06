use std::{collections::BTreeMap, path::Path};

mod migrations;
mod rbsr;
mod workspace_read_scope;

use chaft_identity::verify_self_contained_event;
use chaft_types::{EventBody, EventId, SignedEvent};
use rusqlite::types::Value;
use rusqlite::{
    Connection, OptionalExtension, Transaction, TransactionBehavior, params, params_from_iter,
};
use thiserror::Error;

pub use migrations::{EVENT_STORE_APPLICATION_ID, EVENT_STORE_SCHEMA_VERSION};
pub use rbsr::{
    RbsrBound, RbsrRangeFingerprint, fingerprint_sorted_event_ids, fingerprint_sorted_rbsr_bounds,
};
pub use workspace_read_scope::ServableInventoryWindow;

#[derive(Debug, Error)]
pub enum StoreError {
    #[error("sqlite error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("event serialization error: {0}")]
    Serde(#[from] serde_json::Error),
    #[error("event JSON is too large ({actual_bytes} bytes, max {max_bytes})")]
    EventJsonTooLarge {
        actual_bytes: usize,
        max_bytes: usize,
    },
    #[error("event store path is required")]
    StorePathRequired,
    #[error("event store path is too large ({actual_bytes} bytes, max {max_bytes})")]
    StorePathTooLarge {
        actual_bytes: usize,
        max_bytes: usize,
    },
    #[error("workspace event history changed while committing an atomic batch")]
    WorkspaceHistoryChanged,
    #[error("event {event_id:?} belongs to {actual_workspace_id:?}, expected {workspace_id:?}")]
    EventWorkspaceMismatch {
        event_id: EventId,
        workspace_id: String,
        actual_workspace_id: String,
    },
    #[error(
        "event store schema version {found} is newer than this build supports (max {max_supported}); please upgrade Chaft"
    )]
    UnsupportedNewerSchema { found: u32, max_supported: u32 },
    #[error("event store integrity check failed: {0}")]
    CorruptDatabase(String),
    #[error(
        "event store SQLite application_id 0x{found:08x} does not match expected 0x{expected:08x}"
    )]
    UnexpectedApplicationId { found: i32, expected: i32 },
}

pub const EVENT_JSON_MAX_BYTES: usize = 16 * 1024 * 1024;
pub const MAX_EVENT_STORE_PAGE_ROWS: usize = 1024;
pub const MAX_EVENT_STORE_CANDIDATE_FILTER_ROWS: usize = 1024;
pub const EVENT_STORE_PATH_MAX_BYTES: usize = 64 * 1024;
const EVENT_JSON_MAX_BYTES_SQL: i64 = EVENT_JSON_MAX_BYTES as i64;

pub struct EventStore {
    connection: Connection,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceEventStorageHealth {
    pub workspace_id: String,
    pub total_event_count: usize,
    pub parseable_event_count: usize,
    pub corrupt_event_count: usize,
    pub signature_valid_metadata_count: usize,
    pub servable_event_count: usize,
    pub poisoned_servable_metadata_count: usize,
    pub promotable_servable_metadata_count: usize,
    pub non_servable_parseable_event_count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceEventStorageRepair {
    pub workspace_id: String,
    pub total_event_count: usize,
    pub parseable_event_count: usize,
    pub corrupt_event_count: usize,
    pub signature_valid_metadata_before_count: usize,
    pub signature_valid_metadata_after_count: usize,
    pub repaired_metadata_count: usize,
    pub promoted_servable_metadata_count: usize,
    pub cleared_unservable_metadata_count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServableEventCursorPage {
    pub event_ids: Vec<EventId>,
    pub next_cursor: Option<u64>,
}

impl EventStore {
    pub fn open(path: impl AsRef<Path>) -> Result<Self, StoreError> {
        let path = path.as_ref();
        validate_event_store_path(path)?;
        let pre_open_cache_key = migrations::verified_db_key(path);
        let connection = Connection::open(path)?;
        connection.pragma_update(None, "busy_timeout", 10_000)?;
        let current_version = migrations::read_user_version(&connection)?;
        if current_version > EVENT_STORE_SCHEMA_VERSION {
            return Err(StoreError::UnsupportedNewerSchema {
                found: current_version,
                max_supported: EVENT_STORE_SCHEMA_VERSION,
            });
        }
        migrations::verify_application_id(&connection, current_version)?;
        let store = Self { connection };
        store.configure()?;
        store.migrate(Some(path), pre_open_cache_key)?;
        Ok(store)
    }

    pub fn open_in_memory() -> Result<Self, StoreError> {
        let connection = Connection::open_in_memory()?;
        let store = Self { connection };
        store.configure()?;
        store.migrate(None, None)?;
        Ok(store)
    }

    fn configure(&self) -> Result<(), StoreError> {
        self.connection.pragma_update(None, "journal_mode", "WAL")?;
        self.connection.pragma_update(None, "foreign_keys", "ON")?;
        self.connection.pragma_update(None, "synchronous", "FULL")?;
        self.connection
            .pragma_update(None, "busy_timeout", 10_000)?;
        self.connection.pragma_update(None, "secure_delete", "ON")?;
        self.connection
            .pragma_update(None, "temp_store", "MEMORY")?;
        Ok(())
    }

    fn migrate(
        &self,
        db_path: Option<&Path>,
        pre_configure_cache_key: Option<migrations::VerifiedDbKey>,
    ) -> Result<(), StoreError> {
        migrations::run_migrations(&self.connection, db_path, pre_configure_cache_key)
    }

    pub fn schema_version(&self) -> Result<u32, StoreError> {
        migrations::read_user_version(&self.connection)
    }

    pub fn snapshot_vacuum_into(&self, destination: impl AsRef<Path>) -> Result<(), StoreError> {
        migrations::snapshot_connection_vacuum_into(&self.connection, destination.as_ref())
    }

    pub fn snapshot_file_without_migration(
        source: impl AsRef<Path>,
        destination: impl AsRef<Path>,
    ) -> Result<(), StoreError> {
        migrations::snapshot_sqlite_file_read_only(source.as_ref(), destination.as_ref())
    }

    pub fn read_file_schema_version_without_migration(
        source: impl AsRef<Path>,
    ) -> Result<u32, StoreError> {
        migrations::read_sqlite_file_schema_version_read_only(source.as_ref())
    }

    pub fn checkpoint_truncate(&self) -> Result<bool, StoreError> {
        migrations::checkpoint_wal_truncate(&self.connection)
    }

    pub fn put_local_state_entry(
        &self,
        namespace: &str,
        entry_key: &str,
        schema_version: u32,
        payload: &[u8],
    ) -> Result<(), StoreError> {
        migrations::put_local_state_entry(
            &self.connection,
            namespace,
            entry_key,
            schema_version,
            payload,
        )
    }

    pub fn get_local_state_entry(
        &self,
        namespace: &str,
        entry_key: &str,
    ) -> Result<Option<(u32, Vec<u8>)>, StoreError> {
        migrations::get_local_state_entry(&self.connection, namespace, entry_key)
    }

    pub fn delete_local_state_entry(
        &self,
        namespace: &str,
        entry_key: &str,
    ) -> Result<(), StoreError> {
        migrations::delete_local_state_entry(&self.connection, namespace, entry_key)
    }

    #[cfg(test)]
    fn backfill_self_contained_signature_valid(&self) -> Result<(), StoreError> {
        migrations::backfill_self_contained_signature_valid_connection(&self.connection)
    }

    pub fn append_event(&self, event: &SignedEvent) -> Result<(), StoreError> {
        let serialized = SerializedEvent::from_event(event)?;
        if serialized.workspace_deletion_candidate {
            let transaction =
                Transaction::new_unchecked(&self.connection, TransactionBehavior::Immediate)?;
            insert_serialized_event(&transaction, &serialized)?;
            transaction.commit()?;
        } else {
            insert_serialized_event(&self.connection, &serialized)?;
        }
        Ok(())
    }

    /// Appends a workspace-local event batch in one SQLite transaction, but
    /// only when the workspace history is still the exact history the caller
    /// used for authorization. All events are serialized and size-validated
    /// before the write transaction begins.
    pub fn append_events_atomically_if_workspace_history_matches(
        &self,
        workspace_id: &str,
        expected_event_ids: &[EventId],
        events: &[SignedEvent],
    ) -> Result<(), StoreError> {
        self.append_events_and_local_state_atomically_if_workspace_history_matches(
            workspace_id,
            expected_event_ids,
            events,
            None,
        )
    }

    pub fn append_events_and_local_state_atomically_if_workspace_history_matches(
        &self,
        workspace_id: &str,
        expected_event_ids: &[EventId],
        events: &[SignedEvent],
        local_state_entry: Option<(&str, &str, u32, &[u8])>,
    ) -> Result<(), StoreError> {
        let serialized = events
            .iter()
            .map(|event| {
                if event.event.workspace_id.0 != workspace_id {
                    return Err(StoreError::EventWorkspaceMismatch {
                        event_id: event.event_id.clone(),
                        workspace_id: workspace_id.to_owned(),
                        actual_workspace_id: event.event.workspace_id.0.clone(),
                    });
                }
                SerializedEvent::from_event(event)
            })
            .collect::<Result<Vec<_>, _>>()?;

        let transaction =
            Transaction::new_unchecked(&self.connection, TransactionBehavior::Immediate)?;
        let current_event_ids =
            list_event_ids_for_workspace_from_connection(&transaction, workspace_id)?;
        if current_event_ids != expected_event_ids {
            return Err(StoreError::WorkspaceHistoryChanged);
        }
        for event in &serialized {
            insert_serialized_event(&transaction, event)?;
        }
        if let Some((namespace, key, schema_version, value_json)) = local_state_entry {
            migrations::put_local_state_entry(
                &transaction,
                namespace,
                key,
                schema_version,
                value_json,
            )?;
        }
        transaction.commit()?;
        Ok(())
    }

    pub fn get_event(&self, event_id: &EventId) -> Result<Option<SignedEvent>, StoreError> {
        let row: Option<(i64, Option<Vec<u8>>)> = self
            .connection
            .query_row(
                "
                SELECT
                    length(event_json),
                    CASE
                        WHEN length(event_json) <= ?2 THEN event_json
                        ELSE NULL
                    END
                FROM events
                WHERE event_id = ?1
                ",
                params![event_id.0, EVENT_JSON_MAX_BYTES_SQL],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;

        row.map(|(actual_bytes, bytes)| {
            let bytes = bounded_event_json_or_error(actual_bytes, bytes)?;
            serde_json::from_slice(&bytes).map_err(StoreError::from)
        })
        .transpose()
    }

    pub fn get_servable_event(
        &self,
        event_id: &EventId,
    ) -> Result<Option<SignedEvent>, StoreError> {
        let bytes: Option<Vec<u8>> = self
            .connection
            .query_row(
                "
                SELECT event_json FROM events
                WHERE event_id = ?1
                  AND self_contained_signature_valid = 1
                  AND length(event_json) <= ?2
                ",
                params![event_id.0, EVENT_JSON_MAX_BYTES_SQL],
                |row| row.get(0),
            )
            .optional()?;

        Ok(bytes.and_then(|bytes| serde_json::from_slice(&bytes).ok()))
    }

    pub fn list_events(&self) -> Result<Vec<SignedEvent>, StoreError> {
        let mut statement = self.connection.prepare(
            "
            SELECT
                length(event_json),
                CASE
                    WHEN length(event_json) <= ?1 THEN event_json
                    ELSE NULL
                END
            FROM events
            ORDER BY rowid ASC
            ",
        )?;
        let rows = statement.query_map(params![EVENT_JSON_MAX_BYTES_SQL], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, Option<Vec<u8>>>(1)?))
        })?;
        let mut events = Vec::new();

        for row in rows {
            let (actual_bytes, bytes) = row?;
            let bytes = bounded_event_json_or_error(actual_bytes, bytes)?;
            events.push(serde_json::from_slice(&bytes)?);
        }

        Ok(events)
    }

    pub fn list_event_ids(&self) -> Result<Vec<EventId>, StoreError> {
        let mut statement = self.connection.prepare(
            "
            SELECT event_id FROM events
            ORDER BY rowid ASC
            ",
        )?;
        let rows = statement.query_map([], |row| row.get::<_, String>(0))?;
        let mut event_ids = Vec::new();

        for row in rows {
            event_ids.push(EventId(row?));
        }

        Ok(event_ids)
    }

    pub fn list_workspace_ids(&self) -> Result<Vec<String>, StoreError> {
        let mut statement = self.connection.prepare(
            "
            SELECT workspace_id FROM events
            GROUP BY workspace_id
            ORDER BY MIN(rowid) ASC
            ",
        )?;
        let rows = statement.query_map([], |row| row.get::<_, String>(0))?;
        let mut workspace_ids = Vec::new();

        for row in rows {
            workspace_ids.push(row?);
        }

        Ok(workspace_ids)
    }

    pub fn count_workspaces(&self) -> Result<usize, StoreError> {
        let count: i64 = self.connection.query_row(
            "
            SELECT COUNT(*) FROM (
                SELECT workspace_id FROM events
                GROUP BY workspace_id
            )
            ",
            [],
            |row| row.get(0),
        )?;
        Ok(count.max(0) as usize)
    }

    pub fn list_workspace_ids_page(
        &self,
        start_index: usize,
        limit: usize,
    ) -> Result<Vec<String>, StoreError> {
        let mut statement = self.connection.prepare(
            "
            SELECT workspace_id FROM events
            GROUP BY workspace_id
            ORDER BY MIN(rowid) ASC
            LIMIT ?1 OFFSET ?2
            ",
        )?;
        let rows = statement.query_map(
            params![
                sqlite_page_limit_value(limit),
                sqlite_page_value(start_index)
            ],
            |row| row.get::<_, String>(0),
        )?;
        let mut workspace_ids = Vec::new();

        for row in rows {
            workspace_ids.push(row?);
        }

        Ok(workspace_ids)
    }

    pub fn list_events_for_workspace(
        &self,
        workspace_id: &str,
    ) -> Result<Vec<SignedEvent>, StoreError> {
        let mut statement = self.connection.prepare(
            "
            SELECT
                length(event_json),
                CASE
                    WHEN length(event_json) <= ?2 THEN event_json
                    ELSE NULL
                END
            FROM events
            WHERE workspace_id = ?1
            ORDER BY rowid ASC
            ",
        )?;
        let rows = statement.query_map(params![workspace_id, EVENT_JSON_MAX_BYTES_SQL], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, Option<Vec<u8>>>(1)?))
        })?;
        let mut events = Vec::new();

        for row in rows {
            let (actual_bytes, bytes) = row?;
            let bytes = bounded_event_json_or_error(actual_bytes, bytes)?;
            events.push(serde_json::from_slice(&bytes)?);
        }

        Ok(events)
    }

    pub fn count_events_for_workspace(&self, workspace_id: &str) -> Result<usize, StoreError> {
        let count: i64 = self.connection.query_row(
            "
            SELECT COUNT(*) FROM events
            WHERE workspace_id = ?1
            ",
            params![workspace_id],
            |row| row.get(0),
        )?;
        Ok(count.max(0) as usize)
    }

    pub fn workspace_event_storage_health(
        &self,
        workspace_id: &str,
    ) -> Result<WorkspaceEventStorageHealth, StoreError> {
        let mut statement = self.connection.prepare(
            "
            SELECT
                length(event_json),
                CASE
                    WHEN length(event_json) <= ?2 THEN event_json
                    ELSE NULL
                END,
                COALESCE(self_contained_signature_valid, 0)
            FROM events
            WHERE workspace_id = ?1
            ORDER BY rowid ASC
            ",
        )?;
        let rows = statement.query_map(params![workspace_id, EVENT_JSON_MAX_BYTES_SQL], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, Option<Vec<u8>>>(1)?,
                row.get::<_, i64>(2)?,
            ))
        })?;

        let mut total_event_count = 0usize;
        let mut parseable_event_count = 0usize;
        let mut corrupt_event_count = 0usize;
        let mut signature_valid_metadata_count = 0usize;
        let mut servable_event_count = 0usize;
        let mut poisoned_servable_metadata_count = 0usize;
        let mut promotable_servable_metadata_count = 0usize;
        let mut non_servable_parseable_event_count = 0usize;

        for row in rows {
            let (actual_bytes, bytes, signature_valid_metadata) = row?;
            let has_signature_valid_metadata = signature_valid_metadata == 1;
            total_event_count += 1;
            if has_signature_valid_metadata {
                signature_valid_metadata_count += 1;
            }

            let Some(bytes) = bounded_event_json_or_none(actual_bytes, bytes) else {
                corrupt_event_count += 1;
                if has_signature_valid_metadata {
                    poisoned_servable_metadata_count += 1;
                }
                continue;
            };

            match serde_json::from_slice::<SignedEvent>(&bytes) {
                Ok(event) => {
                    parseable_event_count += 1;
                    let is_servable = is_servable_event(&event);
                    if is_servable {
                        servable_event_count += 1;
                    } else {
                        non_servable_parseable_event_count += 1;
                    }
                    if has_signature_valid_metadata && !is_servable {
                        poisoned_servable_metadata_count += 1;
                    } else if !has_signature_valid_metadata && is_servable {
                        promotable_servable_metadata_count += 1;
                    }
                }
                Err(_) => {
                    corrupt_event_count += 1;
                    if has_signature_valid_metadata {
                        poisoned_servable_metadata_count += 1;
                    }
                }
            }
        }

        Ok(WorkspaceEventStorageHealth {
            workspace_id: workspace_id.to_owned(),
            total_event_count,
            parseable_event_count,
            corrupt_event_count,
            signature_valid_metadata_count,
            servable_event_count,
            poisoned_servable_metadata_count,
            promotable_servable_metadata_count,
            non_servable_parseable_event_count,
        })
    }

    pub fn repair_workspace_event_storage_metadata(
        &self,
        workspace_id: &str,
    ) -> Result<WorkspaceEventStorageRepair, StoreError> {
        let tx = Transaction::new_unchecked(&self.connection, TransactionBehavior::Immediate)?;
        let mut statement = tx.prepare(
            "
            SELECT
                event_id,
                length(event_json),
                CASE
                    WHEN length(event_json) <= ?2 THEN event_json
                    ELSE NULL
                END,
                COALESCE(self_contained_signature_valid, 0)
            FROM events
            WHERE workspace_id = ?1
            ORDER BY rowid ASC
            ",
        )?;
        let rows = statement.query_map(params![workspace_id, EVENT_JSON_MAX_BYTES_SQL], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, Option<Vec<u8>>>(2)?,
                row.get::<_, i64>(3)?,
            ))
        })?;

        let mut total_event_count = 0usize;
        let mut parseable_event_count = 0usize;
        let mut corrupt_event_count = 0usize;
        let mut signature_valid_metadata_before_count = 0usize;
        let mut signature_valid_metadata_after_count = 0usize;
        let mut promoted_servable_metadata_count = 0usize;
        let mut cleared_unservable_metadata_count = 0usize;
        let mut updates = Vec::new();

        for row in rows {
            let (event_id, actual_bytes, bytes, signature_valid_metadata) = row?;
            let current = signature_valid_metadata == 1;
            total_event_count += 1;
            if current {
                signature_valid_metadata_before_count += 1;
            }

            let repaired = if let Some(bytes) = bounded_event_json_or_none(actual_bytes, bytes) {
                match serde_json::from_slice::<SignedEvent>(&bytes) {
                    Ok(event) => {
                        parseable_event_count += 1;
                        is_servable_event(&event)
                    }
                    Err(_) => {
                        corrupt_event_count += 1;
                        false
                    }
                }
            } else {
                corrupt_event_count += 1;
                false
            };

            if repaired {
                signature_valid_metadata_after_count += 1;
            }
            if current != repaired {
                if repaired {
                    promoted_servable_metadata_count += 1;
                } else {
                    cleared_unservable_metadata_count += 1;
                }
                updates.push((event_id, repaired));
            }
        }
        drop(statement);

        for (event_id, repaired) in &updates {
            tx.execute(
                "
                UPDATE events
                SET self_contained_signature_valid = ?2
                WHERE event_id = ?1
                ",
                params![event_id, bool_to_sqlite_integer(*repaired)],
            )?;
        }
        tx.commit()?;

        Ok(WorkspaceEventStorageRepair {
            workspace_id: workspace_id.to_owned(),
            total_event_count,
            parseable_event_count,
            corrupt_event_count,
            signature_valid_metadata_before_count,
            signature_valid_metadata_after_count,
            repaired_metadata_count: updates.len(),
            promoted_servable_metadata_count,
            cleared_unservable_metadata_count,
        })
    }

    pub fn list_parseable_events_for_workspace(
        &self,
        workspace_id: &str,
    ) -> Result<Vec<SignedEvent>, StoreError> {
        Ok(self
            .list_parseable_events_with_rowids_for_workspace(workspace_id)?
            .into_iter()
            .map(|(_, event)| event)
            .collect())
    }

    pub fn list_parseable_events_with_rowids_for_workspace(
        &self,
        workspace_id: &str,
    ) -> Result<Vec<(i64, SignedEvent)>, StoreError> {
        let mut statement = self.connection.prepare(
            "
            SELECT rowid, event_json FROM events
            WHERE workspace_id = ?1
              AND length(event_json) <= ?2
            ORDER BY rowid ASC
            ",
        )?;
        let rows = statement.query_map(params![workspace_id, EVENT_JSON_MAX_BYTES_SQL], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, Vec<u8>>(1)?))
        })?;
        let mut events = Vec::new();

        for row in rows {
            let (rowid, bytes) = row?;
            if let Ok(event) = serde_json::from_slice(&bytes) {
                events.push((rowid, event));
            }
        }

        Ok(events)
    }

    pub fn list_event_ids_for_workspace(
        &self,
        workspace_id: &str,
    ) -> Result<Vec<EventId>, StoreError> {
        Ok(list_event_ids_for_workspace_from_connection(
            &self.connection,
            workspace_id,
        )?)
    }

    pub fn list_servable_event_ids(&self) -> Result<Vec<EventId>, StoreError> {
        let mut statement = self.connection.prepare(
            "
            SELECT event_id FROM events
            WHERE self_contained_signature_valid = 1
              AND length(event_json) <= ?1
            ORDER BY rowid ASC
            ",
        )?;
        let rows = statement.query_map(params![EVENT_JSON_MAX_BYTES_SQL], |row| {
            row.get::<_, String>(0)
        })?;
        let mut event_ids = Vec::new();

        for row in rows {
            event_ids.push(EventId(row?));
        }

        Ok(event_ids)
    }

    pub fn count_servable_events(&self) -> Result<usize, StoreError> {
        let count: i64 = self.connection.query_row(
            "
            SELECT COUNT(*) FROM events
            WHERE self_contained_signature_valid = 1
              AND length(event_json) <= ?1
            ",
            params![EVENT_JSON_MAX_BYTES_SQL],
            |row| row.get(0),
        )?;
        Ok(count.max(0) as usize)
    }

    pub fn list_servable_event_ids_page(
        &self,
        start_index: usize,
        limit: usize,
    ) -> Result<Vec<EventId>, StoreError> {
        let mut statement = self.connection.prepare(
            "
            SELECT event_id FROM events
            WHERE self_contained_signature_valid = 1
              AND length(event_json) <= ?1
            ORDER BY rowid ASC
            LIMIT ?2 OFFSET ?3
            ",
        )?;
        let rows = statement.query_map(
            params![
                EVENT_JSON_MAX_BYTES_SQL,
                sqlite_page_limit_value(limit),
                sqlite_page_value(start_index)
            ],
            |row| row.get::<_, String>(0),
        )?;
        let mut event_ids = Vec::new();

        for row in rows {
            event_ids.push(EventId(row?));
        }

        Ok(event_ids)
    }

    pub fn count_servable_events_for_workspace(
        &self,
        workspace_id: &str,
    ) -> Result<usize, StoreError> {
        let count: i64 = self.connection.query_row(
            "
            SELECT COUNT(*) FROM events
            WHERE workspace_id = ?1
              AND self_contained_signature_valid = 1
              AND length(event_json) <= ?2
            ",
            params![workspace_id, EVENT_JSON_MAX_BYTES_SQL],
            |row| row.get(0),
        )?;
        Ok(count.max(0) as usize)
    }

    pub fn list_servable_event_ids_for_workspace(
        &self,
        workspace_id: &str,
    ) -> Result<Vec<EventId>, StoreError> {
        let mut statement = self.connection.prepare(
            "
            SELECT event_id FROM events
            WHERE workspace_id = ?1
              AND self_contained_signature_valid = 1
              AND length(event_json) <= ?2
            ORDER BY rowid ASC
            ",
        )?;
        let rows = statement.query_map(params![workspace_id, EVENT_JSON_MAX_BYTES_SQL], |row| {
            row.get::<_, String>(0)
        })?;
        let mut event_ids = Vec::new();

        for row in rows {
            event_ids.push(EventId(row?));
        }

        Ok(event_ids)
    }

    pub fn filter_servable_event_ids_for_workspace(
        &self,
        workspace_id: &str,
        candidate_ids: &[EventId],
    ) -> Result<Vec<EventId>, StoreError> {
        if candidate_ids.is_empty() {
            return Ok(Vec::new());
        }

        let mut event_ids_by_rowid = BTreeMap::new();
        for candidate_chunk in candidate_ids.chunks(MAX_EVENT_STORE_CANDIDATE_FILTER_ROWS) {
            let placeholders = std::iter::repeat_n("?", candidate_chunk.len())
                .collect::<Vec<_>>()
                .join(", ");
            let sql = format!(
                "
                SELECT rowid, event_id FROM events
                WHERE workspace_id = ?
                  AND self_contained_signature_valid = 1
                  AND length(event_json) <= ?
                  AND event_id IN ({placeholders})
                ORDER BY rowid ASC
                "
            );
            let mut query_params = Vec::with_capacity(candidate_chunk.len() + 2);
            query_params.push(Value::Text(workspace_id.to_owned()));
            query_params.push(Value::Integer(EVENT_JSON_MAX_BYTES_SQL));
            query_params.extend(
                candidate_chunk
                    .iter()
                    .map(|event_id| Value::Text(event_id.0.clone())),
            );

            let mut statement = self.connection.prepare(&sql)?;
            let rows = statement.query_map(params_from_iter(query_params), |row| {
                Ok((row.get::<_, i64>(0)?, EventId(row.get::<_, String>(1)?)))
            })?;

            for row in rows {
                let (rowid, event_id) = row?;
                event_ids_by_rowid.insert(rowid, event_id);
            }
        }

        Ok(event_ids_by_rowid.into_values().collect())
    }

    pub fn list_servable_event_ids_for_workspace_page(
        &self,
        workspace_id: &str,
        start_index: usize,
        limit: usize,
    ) -> Result<Vec<EventId>, StoreError> {
        let mut statement = self.connection.prepare(
            "
            SELECT event_id FROM events
            WHERE workspace_id = ?1
              AND self_contained_signature_valid = 1
              AND length(event_json) <= ?2
            ORDER BY rowid ASC
            LIMIT ?3 OFFSET ?4
            ",
        )?;
        let rows = statement.query_map(
            params![
                workspace_id,
                EVENT_JSON_MAX_BYTES_SQL,
                sqlite_page_limit_value(limit),
                sqlite_page_value(start_index)
            ],
            |row| row.get::<_, String>(0),
        )?;
        let mut event_ids = Vec::new();

        for row in rows {
            event_ids.push(EventId(row?));
        }

        Ok(event_ids)
    }

    /// Keyset-paginated listing of servable event IDs across all workspaces with `rowid > after_rowid`.
    /// Eliminates `OFFSET` skip/duplicate drift under concurrent row promotion or repair.
    pub fn list_servable_event_ids_after_cursor(
        &self,
        after_rowid: Option<u64>,
        limit: usize,
    ) -> Result<ServableEventCursorPage, StoreError> {
        let effective_limit = limit.min(MAX_EVENT_STORE_PAGE_ROWS);
        if effective_limit == 0 {
            return Ok(ServableEventCursorPage {
                event_ids: Vec::new(),
                next_cursor: None,
            });
        }
        let after_rowid_sql = match after_rowid {
            None => 0i64,
            Some(cursor) => match i64::try_from(cursor) {
                Ok(value) => value,
                Err(_) => {
                    return Ok(ServableEventCursorPage {
                        event_ids: Vec::new(),
                        next_cursor: None,
                    });
                }
            },
        };
        let mut statement = self.connection.prepare(
            "
            SELECT rowid, event_id FROM events
            WHERE rowid > ?1
              AND self_contained_signature_valid = 1
              AND length(event_json) <= ?2
            ORDER BY rowid ASC
            LIMIT ?3
            ",
        )?;
        let fetch_limit = sqlite_page_value(effective_limit.saturating_add(1));
        let rows = statement.query_map(
            params![after_rowid_sql, EVENT_JSON_MAX_BYTES_SQL, fetch_limit],
            |row| Ok((row.get::<_, i64>(0)?, EventId(row.get::<_, String>(1)?))),
        )?;
        collect_cursor_page(rows, effective_limit)
    }

    /// Keyset-paginated listing of servable event IDs in `workspace_id` with `rowid > after_rowid`.
    /// Eliminates `OFFSET` skip/duplicate drift under concurrent row promotion or repair.
    pub fn list_servable_event_ids_for_workspace_after_cursor(
        &self,
        workspace_id: &str,
        after_rowid: Option<u64>,
        limit: usize,
    ) -> Result<ServableEventCursorPage, StoreError> {
        let effective_limit = limit.min(MAX_EVENT_STORE_PAGE_ROWS);
        if effective_limit == 0 {
            return Ok(ServableEventCursorPage {
                event_ids: Vec::new(),
                next_cursor: None,
            });
        }
        let after_rowid_sql = match after_rowid {
            None => 0i64,
            Some(cursor) => match i64::try_from(cursor) {
                Ok(value) => value,
                Err(_) => {
                    return Ok(ServableEventCursorPage {
                        event_ids: Vec::new(),
                        next_cursor: None,
                    });
                }
            },
        };
        let mut statement = self.connection.prepare(
            "
            SELECT rowid, event_id FROM events
            WHERE workspace_id = ?1
              AND rowid > ?2
              AND self_contained_signature_valid = 1
              AND length(event_json) <= ?3
            ORDER BY rowid ASC
            LIMIT ?4
            ",
        )?;
        let fetch_limit = sqlite_page_value(effective_limit.saturating_add(1));
        let rows = statement.query_map(
            params![
                workspace_id,
                after_rowid_sql,
                EVENT_JSON_MAX_BYTES_SQL,
                fetch_limit
            ],
            |row| Ok((row.get::<_, i64>(0)?, EventId(row.get::<_, String>(1)?))),
        )?;
        collect_cursor_page(rows, effective_limit)
    }

    /// Lists servable event IDs in `workspace_id` ordered lexicographically by `event_id` within
    /// `[lower_inclusive, upper_exclusive)`.
    pub fn list_servable_event_ids_in_id_range(
        &self,
        workspace_id: &str,
        lower_inclusive: Option<&EventId>,
        upper_exclusive: Option<&EventId>,
        limit: usize,
    ) -> Result<Vec<EventId>, StoreError> {
        let effective_limit = limit.min(MAX_EVENT_STORE_PAGE_ROWS);
        if effective_limit == 0 {
            return Ok(Vec::new());
        }
        if let (Some(lower), Some(upper)) = (lower_inclusive, upper_exclusive)
            && lower.0 >= upper.0
        {
            return Ok(Vec::new());
        }
        let mut statement = self.connection.prepare(
            "
            SELECT event_id FROM events
            WHERE workspace_id = ?1
              AND self_contained_signature_valid = 1
              AND length(event_json) <= ?2
              AND (?3 IS NULL OR event_id >= ?3)
              AND (?4 IS NULL OR event_id < ?4)
            ORDER BY event_id ASC
            LIMIT ?5
            ",
        )?;
        let rows = statement.query_map(
            params![
                workspace_id,
                EVENT_JSON_MAX_BYTES_SQL,
                lower_inclusive.map(|id| id.0.as_str()),
                upper_exclusive.map(|id| id.0.as_str()),
                sqlite_page_value(effective_limit),
            ],
            |row| row.get::<_, String>(0),
        )?;
        let mut event_ids = Vec::new();
        for row in rows {
            event_ids.push(EventId(row?));
        }
        Ok(event_ids)
    }

    /// Computes a deterministic RBSR range count and SHA-256 fingerprint over sorted servable
    /// `event_id`s in `workspace_id` within `[lower_inclusive, upper_exclusive)`.
    pub fn fingerprint_servable_event_id_range(
        &self,
        workspace_id: &str,
        lower_inclusive: Option<&EventId>,
        upper_exclusive: Option<&EventId>,
    ) -> Result<RbsrRangeFingerprint, StoreError> {
        if let (Some(lower), Some(upper)) = (lower_inclusive, upper_exclusive)
            && lower.0 >= upper.0
        {
            return Ok(fingerprint_sorted_event_ids(std::iter::empty()));
        }
        let mut statement = self.connection.prepare(
            "
            SELECT event_id FROM events
            WHERE workspace_id = ?1
              AND self_contained_signature_valid = 1
              AND length(event_json) <= ?2
              AND (?3 IS NULL OR event_id >= ?3)
              AND (?4 IS NULL OR event_id < ?4)
            ORDER BY event_id ASC
            ",
        )?;
        let rows = statement.query_map(
            params![
                workspace_id,
                EVENT_JSON_MAX_BYTES_SQL,
                lower_inclusive.map(|id| id.0.as_str()),
                upper_exclusive.map(|id| id.0.as_str()),
            ],
            |row| row.get::<_, String>(0),
        )?;
        let mut event_ids = Vec::new();
        for row in rows {
            event_ids.push(EventId(row?));
        }
        Ok(fingerprint_sorted_event_ids(event_ids.iter()))
    }

    /// Lists servable `(physical_ms, event_id)` bounds in `workspace_id` ordered by
    /// `(physical_ms ASC, event_id ASC)` within `[lower_inclusive, upper_exclusive)`.
    pub fn list_servable_events_in_rbsr_range(
        &self,
        workspace_id: &str,
        lower_inclusive: Option<&RbsrBound>,
        upper_exclusive: Option<&RbsrBound>,
        limit: usize,
    ) -> Result<Vec<RbsrBound>, StoreError> {
        let effective_limit = limit.min(MAX_EVENT_STORE_PAGE_ROWS);
        if effective_limit == 0 {
            return Ok(Vec::new());
        }
        if let (Some(lower), Some(upper)) = (lower_inclusive, upper_exclusive)
            && lower >= upper
        {
            return Ok(Vec::new());
        }
        let (lower_ms, lower_id) = match lower_inclusive {
            Some(bound) => (Some(bound.physical_ms), Some(bound.event_id.0.as_str())),
            None => (None, None),
        };
        let (upper_ms, upper_id) = match upper_exclusive {
            Some(bound) => (Some(bound.physical_ms), Some(bound.event_id.0.as_str())),
            None => (None, None),
        };
        let mut statement = self.connection.prepare(
            "
            SELECT physical_ms, event_id FROM events
            WHERE workspace_id = ?1
              AND self_contained_signature_valid = 1
              AND length(event_json) <= ?2
              AND (?3 IS NULL OR physical_ms > ?3 OR (physical_ms = ?3 AND event_id >= ?4))
              AND (?5 IS NULL OR physical_ms < ?5 OR (physical_ms = ?5 AND event_id < ?6))
            ORDER BY physical_ms ASC, event_id ASC
            LIMIT ?7
            ",
        )?;
        let rows = statement.query_map(
            params![
                workspace_id,
                EVENT_JSON_MAX_BYTES_SQL,
                lower_ms,
                lower_id,
                upper_ms,
                upper_id,
                sqlite_page_value(effective_limit),
            ],
            |row| {
                Ok(RbsrBound {
                    physical_ms: row.get(0)?,
                    event_id: EventId(row.get(1)?),
                })
            },
        )?;
        let mut bounds = Vec::new();
        for row in rows {
            bounds.push(row?);
        }
        Ok(bounds)
    }

    /// Computes a deterministic RBSR range count and SHA-256 fingerprint over servable events in
    /// `workspace_id` ordered by `(physical_ms ASC, event_id ASC)` within
    /// `[lower_inclusive, upper_exclusive)`.
    pub fn fingerprint_servable_rbsr_range(
        &self,
        workspace_id: &str,
        lower_inclusive: Option<&RbsrBound>,
        upper_exclusive: Option<&RbsrBound>,
    ) -> Result<RbsrRangeFingerprint, StoreError> {
        if let (Some(lower), Some(upper)) = (lower_inclusive, upper_exclusive)
            && lower >= upper
        {
            return Ok(fingerprint_sorted_rbsr_bounds(std::iter::empty()));
        }
        let (lower_ms, lower_id) = match lower_inclusive {
            Some(bound) => (Some(bound.physical_ms), Some(bound.event_id.0.as_str())),
            None => (None, None),
        };
        let (upper_ms, upper_id) = match upper_exclusive {
            Some(bound) => (Some(bound.physical_ms), Some(bound.event_id.0.as_str())),
            None => (None, None),
        };
        let mut statement = self.connection.prepare(
            "
            SELECT physical_ms, event_id FROM events
            WHERE workspace_id = ?1
              AND self_contained_signature_valid = 1
              AND length(event_json) <= ?2
              AND (?3 IS NULL OR physical_ms > ?3 OR (physical_ms = ?3 AND event_id >= ?4))
              AND (?5 IS NULL OR physical_ms < ?5 OR (physical_ms = ?5 AND event_id < ?6))
            ORDER BY physical_ms ASC, event_id ASC
            ",
        )?;
        let rows = statement.query_map(
            params![
                workspace_id,
                EVENT_JSON_MAX_BYTES_SQL,
                lower_ms,
                lower_id,
                upper_ms,
                upper_id,
            ],
            |row| {
                Ok(RbsrBound {
                    physical_ms: row.get(0)?,
                    event_id: EventId(row.get(1)?),
                })
            },
        )?;
        let mut bounds = Vec::new();
        for row in rows {
            bounds.push(row?);
        }
        Ok(fingerprint_sorted_rbsr_bounds(bounds.iter()))
    }

    pub fn list_servable_events_for_workspace(
        &self,
        workspace_id: &str,
    ) -> Result<Vec<SignedEvent>, StoreError> {
        let mut statement = self.connection.prepare(
            "
            SELECT event_json FROM events
            WHERE workspace_id = ?1
              AND self_contained_signature_valid = 1
              AND length(event_json) <= ?2
            ORDER BY rowid ASC
            ",
        )?;
        let rows = statement.query_map(params![workspace_id, EVENT_JSON_MAX_BYTES_SQL], |row| {
            row.get::<_, Vec<u8>>(0)
        })?;
        let mut events = Vec::new();

        for row in rows {
            let bytes = row?;
            if let Ok(event) = serde_json::from_slice(&bytes) {
                events.push(event);
            }
        }

        Ok(events)
    }
}

struct SerializedEvent {
    event_id: String,
    workspace_id: String,
    channel_id: Option<String>,
    author_device_id: String,
    physical_ms: i64,
    logical: u32,
    self_contained_signature_valid: i64,
    workspace_deletion_candidate: bool,
    event_json: Vec<u8>,
    raw_signable_bytes: Vec<u8>,
}

impl SerializedEvent {
    fn from_event(event: &SignedEvent) -> Result<Self, StoreError> {
        let event_json = serde_json::to_vec(event)?;
        validate_event_json_size(event_json.len())?;
        let raw_signable_bytes = event.event.signing_bytes();
        let servable = is_servable_event(event);
        Ok(Self {
            event_id: event.event_id.0.clone(),
            workspace_id: event.event.workspace_id.0.clone(),
            channel_id: event.event.channel_id.as_ref().map(|id| id.0.clone()),
            author_device_id: event.event.author_device_id.0.clone(),
            physical_ms: event.event.timestamp.physical_ms,
            logical: event.event.timestamp.logical,
            self_contained_signature_valid: bool_to_sqlite_integer(servable),
            workspace_deletion_candidate: servable
                && matches!(event.event.body, EventBody::WorkspaceDeleted {}),
            event_json,
            raw_signable_bytes,
        })
    }
}

fn insert_serialized_event(
    connection: &Connection,
    event: &SerializedEvent,
) -> Result<(), rusqlite::Error> {
    connection.execute(
        "
        INSERT INTO events (
            event_id,
            workspace_id,
            channel_id,
            author_device_id,
            physical_ms,
            logical,
            self_contained_signature_valid,
            event_json,
            raw_signable_bytes
        ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
        ON CONFLICT(event_id) DO UPDATE SET
            workspace_id = excluded.workspace_id,
            channel_id = excluded.channel_id,
            author_device_id = excluded.author_device_id,
            physical_ms = excluded.physical_ms,
            logical = excluded.logical,
            self_contained_signature_valid = excluded.self_contained_signature_valid,
            event_json = excluded.event_json,
            raw_signable_bytes = excluded.raw_signable_bytes
        WHERE COALESCE(events.self_contained_signature_valid, 0) != 1
          AND excluded.self_contained_signature_valid = 1
        ",
        params![
            event.event_id,
            event.workspace_id,
            event.channel_id,
            event.author_device_id,
            event.physical_ms,
            event.logical,
            event.self_contained_signature_valid,
            event.event_json,
            event.raw_signable_bytes,
        ],
    )?;
    if event.workspace_deletion_candidate {
        workspace_read_scope::record_deletion_candidate(
            connection,
            &event.workspace_id,
            event.physical_ms,
        )?;
    }
    Ok(())
}

fn list_event_ids_for_workspace_from_connection(
    connection: &Connection,
    workspace_id: &str,
) -> Result<Vec<EventId>, rusqlite::Error> {
    let mut statement = connection.prepare(
        "
        SELECT event_id FROM events
        WHERE workspace_id = ?1
        ORDER BY rowid ASC
        ",
    )?;
    let rows = statement.query_map(params![workspace_id], |row| row.get::<_, String>(0))?;
    let mut event_ids = Vec::new();

    for row in rows {
        event_ids.push(EventId(row?));
    }

    Ok(event_ids)
}

fn is_servable_event(event: &SignedEvent) -> bool {
    verify_self_contained_event(event).is_ok()
}

fn bool_to_sqlite_integer(value: bool) -> i64 {
    if value { 1 } else { 0 }
}

fn sqlite_page_value(value: usize) -> i64 {
    value.min(i64::MAX as usize) as i64
}

fn sqlite_page_limit_value(value: usize) -> i64 {
    sqlite_page_value(value.min(MAX_EVENT_STORE_PAGE_ROWS))
}

pub fn validate_signed_event_json_size(event: &SignedEvent) -> Result<(), StoreError> {
    let event_json = serde_json::to_vec(event)?;
    validate_event_json_size(event_json.len())
}

fn sqlite_blob_len_to_usize(actual_bytes: i64) -> usize {
    usize::try_from(actual_bytes.max(0)).unwrap_or(usize::MAX)
}

fn validate_event_json_size(actual_bytes: usize) -> Result<(), StoreError> {
    if actual_bytes > EVENT_JSON_MAX_BYTES {
        return Err(StoreError::EventJsonTooLarge {
            actual_bytes,
            max_bytes: EVENT_JSON_MAX_BYTES,
        });
    }
    Ok(())
}

fn validate_event_store_path(path: &Path) -> Result<(), StoreError> {
    let actual_bytes = path.as_os_str().as_encoded_bytes().len();
    if actual_bytes == 0 {
        return Err(StoreError::StorePathRequired);
    }
    if actual_bytes > EVENT_STORE_PATH_MAX_BYTES {
        return Err(StoreError::StorePathTooLarge {
            actual_bytes,
            max_bytes: EVENT_STORE_PATH_MAX_BYTES,
        });
    }
    Ok(())
}

fn bounded_event_json_or_error(
    actual_bytes: i64,
    bytes: Option<Vec<u8>>,
) -> Result<Vec<u8>, StoreError> {
    let actual_bytes = sqlite_blob_len_to_usize(actual_bytes);
    validate_event_json_size(actual_bytes)?;
    let bytes = bytes.unwrap_or_default();
    validate_event_json_size(bytes.len())?;
    Ok(bytes)
}

fn bounded_event_json_or_none(actual_bytes: i64, bytes: Option<Vec<u8>>) -> Option<Vec<u8>> {
    if sqlite_blob_len_to_usize(actual_bytes) > EVENT_JSON_MAX_BYTES {
        return None;
    }
    bytes.filter(|bytes| bytes.len() <= EVENT_JSON_MAX_BYTES)
}

fn collect_cursor_page<I>(
    rows: I,
    effective_limit: usize,
) -> Result<ServableEventCursorPage, StoreError>
where
    I: Iterator<Item = Result<(i64, EventId), rusqlite::Error>>,
{
    let mut items = Vec::with_capacity(effective_limit.min(MAX_EVENT_STORE_PAGE_ROWS));
    let mut has_more = false;
    for row in rows {
        let item = row?;
        if items.len() == effective_limit {
            has_more = true;
            break;
        }
        items.push(item);
    }
    let next_cursor = if has_more {
        items
            .last()
            .and_then(|(rowid, _)| u64::try_from(*rowid).ok())
    } else {
        None
    };
    let event_ids = items.into_iter().map(|(_, event_id)| event_id).collect();
    Ok(ServableEventCursorPage {
        event_ids,
        next_cursor,
    })
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_hardening;
