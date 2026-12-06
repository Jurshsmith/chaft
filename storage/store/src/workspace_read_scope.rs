use chaft_types::EventId;
use rusqlite::{Connection, Transaction, TransactionBehavior, params};

use super::{
    EVENT_JSON_MAX_BYTES_SQL, EventStore, MAX_EVENT_STORE_PAGE_ROWS, ServableEventCursorPage,
    StoreError, collect_cursor_page, sqlite_page_value,
};

const DELETION_CANDIDATE_NAMESPACE: &str = "workspace_deletion_candidate";

pub(super) fn record_deletion_candidate(
    connection: &Connection,
    workspace_id: &str,
    physical_ms: i64,
) -> Result<(), rusqlite::Error> {
    connection.execute(
        "
        INSERT INTO local_state_entries (namespace, entry_key, schema_version, payload, updated_at_ms)
        VALUES (?1, ?2, 1, x'7B7D', ?3)
        ON CONFLICT (namespace, entry_key) DO NOTHING
        ",
        params![DELETION_CANDIDATE_NAMESPACE, workspace_id, physical_ms],
    )?;
    Ok(())
}

#[derive(Debug, Clone, Copy)]
pub enum ServableInventoryWindow {
    Offset(usize),
    AfterRowId(u64),
}

impl EventStore {
    /// This is an index of signed candidates. Callers must replay authorization before closing reads.
    pub fn workspace_deletion_candidate_ids(
        &self,
        workspace_id: Option<&str>,
    ) -> Result<Vec<String>, StoreError> {
        let sql = if workspace_id.is_some() {
            "SELECT entry_key FROM local_state_entries WHERE namespace = ?1 AND entry_key = ?2"
        } else {
            "SELECT entry_key FROM local_state_entries WHERE namespace = ?1 AND ?2 IS NULL"
        };
        let mut query = self.connection.prepare(sql)?;
        let rows = query.query_map(params![DELETION_CANDIDATE_NAMESPACE, workspace_id], |row| {
            row.get(0)
        })?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    pub fn event_read_version(&self) -> Result<(i64, u64), StoreError> {
        let external = self
            .connection
            .pragma_query_value(None, "data_version", |row| row.get(0))?;
        Ok((external, self.connection.total_changes()))
    }

    pub fn with_event_read_snapshot<T>(&self, read: impl FnOnce() -> T) -> Result<T, StoreError> {
        let transaction =
            Transaction::new_unchecked(&self.connection, TransactionBehavior::Deferred)?;
        let result = read();
        transaction.commit()?;
        Ok(result)
    }

    /// Pages the filtered SQL result without changing the underlying rowid cursor.
    pub fn filtered_servable_inventory(
        &self,
        workspace_id: Option<&str>,
        window: ServableInventoryWindow,
        limit: usize,
        denied_events: &[EventId],
    ) -> Result<(ServableEventCursorPage, u64), StoreError> {
        const SCOPE: &str = "
            FROM events
            WHERE (?1 IS NULL OR workspace_id = ?1)
              AND self_contained_signature_valid = 1
              AND length(event_json) <= ?2
              AND event_id NOT IN (SELECT value FROM json_each(?3))
        ";
        let denied_events = serde_json::to_string(denied_events)?;
        let total: i64 = self.connection.query_row(
            &format!("SELECT COUNT(*) {SCOPE}"),
            params![workspace_id, EVENT_JSON_MAX_BYTES_SQL, denied_events],
            |row| row.get(0),
        )?;
        let total = total.max(0) as u64;
        let limit = limit.min(MAX_EVENT_STORE_PAGE_ROWS);
        let (cursor, offset, fetch_limit) = match window {
            ServableInventoryWindow::Offset(offset) => (0, sqlite_page_value(offset), limit),
            ServableInventoryWindow::AfterRowId(after) => {
                let Ok(after) = i64::try_from(after) else {
                    return Ok((
                        ServableEventCursorPage {
                            event_ids: Vec::new(),
                            next_cursor: None,
                        },
                        total,
                    ));
                };
                (after, 0, if limit == 0 { 0 } else { limit + 1 })
            }
        };
        let mut query = self.connection.prepare(&format!(
            "SELECT rowid, event_id {SCOPE} AND rowid > ?4 ORDER BY rowid ASC LIMIT ?5 OFFSET ?6"
        ))?;
        let rows = query.query_map(
            params![
                workspace_id,
                EVENT_JSON_MAX_BYTES_SQL,
                denied_events,
                cursor,
                sqlite_page_value(fetch_limit),
                offset,
            ],
            |row| Ok((row.get::<_, i64>(0)?, EventId(row.get::<_, String>(1)?))),
        )?;
        let page = match window {
            ServableInventoryWindow::AfterRowId(_) => collect_cursor_page(rows, limit)?,
            ServableInventoryWindow::Offset(_) => ServableEventCursorPage {
                event_ids: rows
                    .map(|row| row.map(|(_, id)| id))
                    .collect::<Result<_, _>>()?,
                next_cursor: None,
            },
        };
        Ok((page, total))
    }
}
