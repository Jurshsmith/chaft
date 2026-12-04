use std::path::Path;

use chaft_types::{ChannelId, EventId, MessageId, WorkspaceId};
use rusqlite::{Connection, ErrorCode, Transaction, TransactionBehavior, params};
use thiserror::Error;

pub const SEARCH_INDEX_PATH_MAX_BYTES: usize = 64 * 1024;
pub const MAX_SEARCH_HIT_LIMIT: usize = 512;
pub const SEARCH_INDEX_APPLICATION_ID: i32 = 0x4348_5352; // "CHSR"
pub const SEARCH_INDEX_SCHEMA_VERSION: u32 = 2;
const DEFAULT_SEARCH_HIT_LIMIT: usize = 50;
const MAX_SEARCH_QUERY_TERMS: usize = 16;
const MIN_PREFIX_WILDCARD_CHARS: usize = 3;

#[derive(Debug, Error)]
pub enum SearchError {
    #[error("sqlite error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("search index path is required")]
    SearchPathRequired,
    #[error("search index path is too large ({actual_bytes} bytes, max {max_bytes})")]
    SearchPathTooLarge {
        actual_bytes: usize,
        max_bytes: usize,
    },
    #[error(
        "search index schema version {found} is newer than this build supports (max {max_supported})"
    )]
    UnsupportedNewerSchema { found: u32, max_supported: u32 },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchHit {
    pub event_id: EventId,
    pub message_id: MessageId,
    pub channel_id: ChannelId,
    pub markdown: String,
    pub markdown_char_count: usize,
    pub markdown_truncated: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchIndexEntry {
    pub channel_id: ChannelId,
    pub message_id: MessageId,
    pub event_id: EventId,
    pub physical_ms: i64,
    pub markdown: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceSearchWatermark {
    pub workspace_id: WorkspaceId,
    pub event_count: u64,
    pub fingerprint: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SearchIndexMutation {
    Upsert(SearchIndexEntry),
    Remove { message_id: MessageId },
}

pub struct SearchIndex {
    connection: Connection,
}

impl SearchIndex {
    pub fn open(path: impl AsRef<Path>) -> Result<Self, SearchError> {
        let path = path.as_ref();
        validate_search_index_path(path)?;
        let connection = Connection::open(path)?;
        let index = Self { connection };
        index.preflight_schema_header()?;
        index.configure()?;
        index.migrate()?;
        Ok(index)
    }

    pub fn open_or_rebuild(path: impl AsRef<Path>) -> Result<(Self, bool), SearchError> {
        let path = path.as_ref();
        validate_search_index_path(path)?;
        match Self::open(path) {
            Ok(index) => Ok((index, false)),
            Err(error) if is_rebuildable_search_error(&error) => {
                for suffix in ["", "-wal", "-shm"] {
                    let candidate = if suffix.is_empty() {
                        path.to_path_buf()
                    } else {
                        let mut os = path.as_os_str().to_os_string();
                        os.push(suffix);
                        std::path::PathBuf::from(os)
                    };
                    let _ = std::fs::remove_file(candidate);
                }
                let index = Self::open(path)?;
                Ok((index, true))
            }
            Err(error) => Err(error),
        }
    }

    pub fn schema_version(&self) -> Result<u32, SearchError> {
        let version: i64 = self
            .connection
            .pragma_query_value(None, "user_version", |row| row.get(0))?;
        Ok(version.max(0) as u32)
    }

    pub fn open_in_memory() -> Result<Self, SearchError> {
        let connection = Connection::open_in_memory()?;
        let index = Self { connection };
        index.preflight_schema_header()?;
        index.configure()?;
        index.migrate()?;
        Ok(index)
    }

    fn preflight_schema_header(&self) -> Result<(), SearchError> {
        self.connection
            .pragma_update(None, "busy_timeout", 10_000)?;
        let user_version: i64 =
            self.connection
                .pragma_query_value(None, "user_version", |row| row.get(0))?;
        if user_version < 0 || user_version > i64::from(SEARCH_INDEX_SCHEMA_VERSION) {
            let found = u32::try_from(user_version).unwrap_or(u32::MAX);
            return Err(SearchError::UnsupportedNewerSchema {
                found,
                max_supported: SEARCH_INDEX_SCHEMA_VERSION,
            });
        }
        if user_version > 0 {
            let app_id: i64 =
                self.connection
                    .pragma_query_value(None, "application_id", |row| row.get(0))?;
            if app_id != 0 && app_id != i64::from(SEARCH_INDEX_APPLICATION_ID) {
                return Err(SearchError::Sqlite(rusqlite::Error::SqliteFailure(
                    rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_CORRUPT),
                    Some(format!("unexpected search index application_id {app_id}")),
                )));
            }
        }
        Ok(())
    }

    fn configure(&self) -> Result<(), SearchError> {
        self.connection
            .pragma_update(None, "busy_timeout", 10_000)?;
        self.connection.pragma_update(None, "journal_mode", "WAL")?;
        self.connection
            .pragma_update(None, "synchronous", "NORMAL")?;
        self.connection.pragma_update(None, "secure_delete", "ON")?;
        self.connection
            .pragma_update(None, "temp_store", "MEMORY")?;
        Ok(())
    }

    /// Runs SQLite `PRAGMA quick_check(1)` and FTS5 `integrity-check` against `messages_fts`.
    pub fn verify_integrity(&self) -> Result<(), SearchError> {
        let integrity: String = self
            .connection
            .query_row("PRAGMA quick_check(1)", [], |row| row.get(0))?;
        if !integrity.eq_ignore_ascii_case("ok") {
            return Err(SearchError::Sqlite(rusqlite::Error::SqliteFailure(
                rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_CORRUPT),
                Some(integrity),
            )));
        }
        if self.messages_table_exists()? {
            self.verify_fts_integrity()?;
        }
        Ok(())
    }

    fn verify_fts_integrity(&self) -> Result<(), SearchError> {
        self.connection.execute(
            "INSERT INTO messages_fts(messages_fts) VALUES('integrity-check')",
            [],
        )?;
        Ok(())
    }

    fn messages_table_exists(&self) -> Result<bool, SearchError> {
        let exists: i64 = self.connection.query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'messages_fts')",
            [],
            |row| row.get(0),
        )?;
        Ok(exists != 0)
    }

    fn table_has_column_in_tx(
        tx: &Transaction<'_>,
        table: &str,
        expected_column: &str,
    ) -> Result<bool, SearchError> {
        let mut statement = tx.prepare(&format!("PRAGMA table_info({table})"))?;
        let columns = statement.query_map([], |row| row.get::<_, String>(1))?;
        for column in columns {
            if column? == expected_column {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn migrate(&self) -> Result<(), SearchError> {
        self.verify_integrity()?;
        let tx = Transaction::new_unchecked(&self.connection, TransactionBehavior::Immediate)?;
        let user_version: i64 = tx.pragma_query_value(None, "user_version", |row| row.get(0))?;
        if user_version < 0 || user_version > i64::from(SEARCH_INDEX_SCHEMA_VERSION) {
            let found = u32::try_from(user_version).unwrap_or(u32::MAX);
            return Err(SearchError::UnsupportedNewerSchema {
                found,
                max_supported: SEARCH_INDEX_SCHEMA_VERSION,
            });
        }
        if user_version > 0 {
            let app_id: i64 = tx.pragma_query_value(None, "application_id", |row| row.get(0))?;
            if app_id != 0 && app_id != i64::from(SEARCH_INDEX_APPLICATION_ID) {
                return Err(SearchError::Sqlite(rusqlite::Error::SqliteFailure(
                    rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_CORRUPT),
                    Some(format!("unexpected search index application_id {app_id}")),
                )));
            }
        }
        if !Self::messages_table_is_current_in_tx(&tx)? {
            Self::migrate_legacy_messages_table_in_tx(&tx)?;
        } else {
            Self::create_messages_table_in_tx(&tx)?;
        }
        Self::create_indexed_workspaces_table_in_tx(&tx)?;
        tx.execute(
            "INSERT INTO messages_fts(messages_fts) VALUES('integrity-check')",
            [],
        )?;
        if user_version < i64::from(SEARCH_INDEX_SCHEMA_VERSION) {
            tx.pragma_update(None, "application_id", SEARCH_INDEX_APPLICATION_ID)?;
            tx.pragma_update(None, "user_version", i64::from(SEARCH_INDEX_SCHEMA_VERSION))?;
        }
        tx.commit()?;
        Ok(())
    }

    fn create_indexed_workspaces_table_in_tx(tx: &Transaction<'_>) -> Result<(), SearchError> {
        tx.execute_batch(
            "
            CREATE TABLE IF NOT EXISTS search_indexed_workspaces (
                workspace_id TEXT PRIMARY KEY NOT NULL,
                event_count INTEGER NOT NULL DEFAULT 0,
                fingerprint TEXT NOT NULL DEFAULT ''
            );
            ",
        )?;
        if !Self::table_has_column_in_tx(tx, "search_indexed_workspaces", "event_count")? {
            tx.execute_batch(
                "ALTER TABLE search_indexed_workspaces ADD COLUMN event_count INTEGER NOT NULL DEFAULT 0;",
            )?;
        }
        if !Self::table_has_column_in_tx(tx, "search_indexed_workspaces", "fingerprint")? {
            tx.execute_batch(
                "ALTER TABLE search_indexed_workspaces ADD COLUMN fingerprint TEXT NOT NULL DEFAULT '';",
            )?;
        }
        Ok(())
    }

    fn create_messages_table_in_tx(tx: &Transaction<'_>) -> Result<(), SearchError> {
        tx.execute_batch(
            "
            CREATE VIRTUAL TABLE IF NOT EXISTS messages_fts USING fts5(
                event_id UNINDEXED,
                message_id UNINDEXED,
                workspace_id UNINDEXED,
                channel_id UNINDEXED,
                physical_ms UNINDEXED,
                markdown
            );
            ",
        )?;
        Ok(())
    }

    fn migrate_legacy_messages_table_in_tx(tx: &Transaction<'_>) -> Result<(), SearchError> {
        tx.execute_batch(
            "
            DROP TABLE IF EXISTS temp.legacy_messages_fts;
            CREATE TEMP TABLE legacy_messages_fts AS
                SELECT event_id, message_id, workspace_id, channel_id, markdown
                FROM messages_fts;
            DROP TABLE messages_fts;
            CREATE VIRTUAL TABLE messages_fts USING fts5(
                event_id UNINDEXED,
                message_id UNINDEXED,
                workspace_id UNINDEXED,
                channel_id UNINDEXED,
                physical_ms UNINDEXED,
                markdown
            );
            INSERT INTO messages_fts(
                event_id,
                message_id,
                workspace_id,
                channel_id,
                physical_ms,
                markdown
            )
                SELECT event_id, message_id, workspace_id, channel_id, 0, markdown
                FROM temp.legacy_messages_fts;
            DROP TABLE temp.legacy_messages_fts;
            ",
        )?;
        Ok(())
    }

    fn messages_table_is_current_in_tx(tx: &Transaction<'_>) -> Result<bool, SearchError> {
        let mut statement = tx.prepare("PRAGMA table_xinfo(messages_fts)")?;
        let rows = statement.query_map([], |row| row.get::<_, String>(1))?;
        let mut saw_table = false;
        for row in rows {
            saw_table = true;
            if row? == "physical_ms" {
                return Ok(true);
            }
        }
        Ok(!saw_table)
    }

    pub fn index_message(
        &self,
        workspace_id: &WorkspaceId,
        channel_id: &ChannelId,
        message_id: &MessageId,
        event_id: &EventId,
        physical_ms: i64,
        markdown: &str,
    ) -> Result<(), SearchError> {
        let tx = Transaction::new_unchecked(&self.connection, TransactionBehavior::Immediate)?;
        tx.execute(
            "DELETE FROM messages_fts WHERE event_id = ?1 OR (workspace_id = ?2 AND message_id = ?3)",
            params![event_id.0, workspace_id.0, message_id.0],
        )?;
        if !markdown.trim().is_empty() {
            tx.execute(
                "
                INSERT INTO messages_fts(
                    event_id,
                    message_id,
                    workspace_id,
                    channel_id,
                    physical_ms,
                    markdown
                )
                VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                ",
                params![
                    event_id.0,
                    message_id.0,
                    workspace_id.0,
                    channel_id.0,
                    physical_ms,
                    markdown
                ],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn clear_workspace(&self, workspace_id: &WorkspaceId) -> Result<(), SearchError> {
        let tx = Transaction::new_unchecked(&self.connection, TransactionBehavior::Immediate)?;
        tx.execute(
            "DELETE FROM messages_fts WHERE workspace_id = ?1",
            params![workspace_id.0],
        )?;
        tx.execute(
            "DELETE FROM search_indexed_workspaces WHERE workspace_id = ?1",
            params![workspace_id.0],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn mark_workspace_indexed(&self, workspace_id: &WorkspaceId) -> Result<(), SearchError> {
        self.connection.execute(
            "
            INSERT OR IGNORE INTO search_indexed_workspaces (workspace_id, event_count, fingerprint)
            VALUES (?1, 0, '')
            ",
            params![workspace_id.0],
        )?;
        Ok(())
    }

    pub fn is_workspace_indexed(&self, workspace_id: &WorkspaceId) -> Result<bool, SearchError> {
        let indexed: i64 = self.connection.query_row(
            "
            SELECT EXISTS(
                SELECT 1
                FROM search_indexed_workspaces
                WHERE workspace_id = ?1
            )
            ",
            params![workspace_id.0],
            |row| row.get(0),
        )?;
        Ok(indexed != 0)
    }

    /// Reads the persisted indexed watermark (`event_count` + `fingerprint`) for `workspace_id`.
    pub fn workspace_watermark(
        &self,
        workspace_id: &WorkspaceId,
    ) -> Result<Option<WorkspaceSearchWatermark>, SearchError> {
        use rusqlite::OptionalExtension;
        let row: Option<(i64, String)> = self
            .connection
            .query_row(
                "
                SELECT event_count, fingerprint
                FROM search_indexed_workspaces
                WHERE workspace_id = ?1
                ",
                params![workspace_id.0],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        Ok(
            row.map(|(event_count, fingerprint)| WorkspaceSearchWatermark {
                workspace_id: workspace_id.clone(),
                event_count: event_count.max(0) as u64,
                fingerprint,
            }),
        )
    }

    /// Returns `true` iff `workspace_id` has a persisted watermark matching both
    /// `expected_event_count` and `expected_fingerprint`.
    pub fn is_workspace_current(
        &self,
        workspace_id: &WorkspaceId,
        expected_event_count: u64,
        expected_fingerprint: &str,
    ) -> Result<bool, SearchError> {
        Ok(self.workspace_watermark(workspace_id)?.is_some_and(|wm| {
            wm.event_count == expected_event_count && wm.fingerprint == expected_fingerprint
        }))
    }

    pub fn replace_workspace_messages(
        &self,
        workspace_id: &WorkspaceId,
        entries: &[SearchIndexEntry],
    ) -> Result<(), SearchError> {
        self.replace_workspace_messages_with_watermark(
            workspace_id,
            entries,
            entries.len() as u64,
            "",
        )
    }

    /// Atomically replaces all indexed messages for `workspace_id` and records its
    /// event watermark (`event_count`, `fingerprint`).
    pub fn replace_workspace_messages_with_watermark(
        &self,
        workspace_id: &WorkspaceId,
        entries: &[SearchIndexEntry],
        event_count: u64,
        fingerprint: &str,
    ) -> Result<(), SearchError> {
        let tx = Transaction::new_unchecked(&self.connection, TransactionBehavior::Immediate)?;
        tx.execute(
            "DELETE FROM messages_fts WHERE workspace_id = ?1",
            params![workspace_id.0],
        )?;
        {
            let mut insert = tx.prepare(
                "
                INSERT INTO messages_fts(
                    event_id,
                    message_id,
                    workspace_id,
                    channel_id,
                    physical_ms,
                    markdown
                )
                VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                ",
            )?;
            for entry in entries {
                if entry.markdown.trim().is_empty() {
                    continue;
                }
                insert.execute(params![
                    entry.event_id.0,
                    entry.message_id.0,
                    workspace_id.0,
                    entry.channel_id.0,
                    entry.physical_ms,
                    entry.markdown,
                ])?;
            }
        }
        tx.execute(
            "
            INSERT INTO search_indexed_workspaces (workspace_id, event_count, fingerprint)
            VALUES (?1, ?2, ?3)
            ON CONFLICT(workspace_id) DO UPDATE SET
                event_count = excluded.event_count,
                fingerprint = excluded.fingerprint
            ",
            params![
                workspace_id.0,
                i64::try_from(event_count).unwrap_or(i64::MAX),
                fingerprint
            ],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Atomically applies a mutation and advances the workspace watermark iff the persisted
    /// watermark in `search_indexed_workspaces` matches `expected_prior_*`; otherwise clears any
    /// stale watermark so the next query triggers a deterministic reindex.
    pub fn apply_mutation_checking_watermark(
        &self,
        workspace_id: &WorkspaceId,
        mutation: &SearchIndexMutation,
        expected_prior_event_count: u64,
        expected_prior_fingerprint: &str,
        new_event_count: u64,
        new_fingerprint: &str,
    ) -> Result<(), SearchError> {
        use rusqlite::OptionalExtension;
        let tx = Transaction::new_unchecked(&self.connection, TransactionBehavior::Immediate)?;
        let prior_row: Option<(i64, String)> = tx
            .query_row(
                "
                SELECT event_count, fingerprint
                FROM search_indexed_workspaces
                WHERE workspace_id = ?1
                ",
                params![workspace_id.0],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        let prior_matches = prior_row.is_some_and(|(count, fp)| {
            count.max(0) as u64 == expected_prior_event_count && fp == expected_prior_fingerprint
        });
        Self::apply_mutation_in_tx(&tx, workspace_id, mutation)?;
        if prior_matches {
            tx.execute(
                "
                INSERT INTO search_indexed_workspaces (workspace_id, event_count, fingerprint)
                VALUES (?1, ?2, ?3)
                ON CONFLICT(workspace_id) DO UPDATE SET
                    event_count = excluded.event_count,
                    fingerprint = excluded.fingerprint
                ",
                params![
                    workspace_id.0,
                    i64::try_from(new_event_count).unwrap_or(i64::MAX),
                    new_fingerprint
                ],
            )?;
        } else {
            tx.execute(
                "DELETE FROM search_indexed_workspaces WHERE workspace_id = ?1",
                params![workspace_id.0],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn clear_workspace_watermark(&self, workspace_id: &WorkspaceId) -> Result<(), SearchError> {
        self.connection.execute(
            "DELETE FROM search_indexed_workspaces WHERE workspace_id = ?1",
            params![workspace_id.0],
        )?;
        Ok(())
    }

    fn apply_mutation_in_tx(
        tx: &Transaction<'_>,
        workspace_id: &WorkspaceId,
        mutation: &SearchIndexMutation,
    ) -> Result<(), SearchError> {
        match mutation {
            SearchIndexMutation::Upsert(entry) => {
                tx.execute(
                    "DELETE FROM messages_fts WHERE event_id = ?1 OR (workspace_id = ?2 AND message_id = ?3)",
                    params![entry.event_id.0, workspace_id.0, entry.message_id.0],
                )?;
                if !entry.markdown.trim().is_empty() {
                    tx.execute(
                        "
                        INSERT INTO messages_fts(
                            event_id,
                            message_id,
                            workspace_id,
                            channel_id,
                            physical_ms,
                            markdown
                        )
                        VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                        ",
                        params![
                            entry.event_id.0,
                            entry.message_id.0,
                            workspace_id.0,
                            entry.channel_id.0,
                            entry.physical_ms,
                            entry.markdown,
                        ],
                    )?;
                }
            }
            SearchIndexMutation::Remove { message_id } => {
                tx.execute(
                    "DELETE FROM messages_fts WHERE workspace_id = ?1 AND message_id = ?2",
                    params![workspace_id.0, message_id.0],
                )?;
            }
        }
        Ok(())
    }

    /// Incrementally applies edits/deletes/inserts for `workspace_id` and advances its persisted
    /// watermark in one immediate SQLite transaction.
    pub fn reconcile_workspace_mutations(
        &self,
        workspace_id: &WorkspaceId,
        mutations: &[SearchIndexMutation],
        event_count: u64,
        fingerprint: &str,
    ) -> Result<(), SearchError> {
        let tx = Transaction::new_unchecked(&self.connection, TransactionBehavior::Immediate)?;
        for mutation in mutations {
            Self::apply_mutation_in_tx(&tx, workspace_id, mutation)?;
        }
        tx.execute(
            "
            INSERT INTO search_indexed_workspaces (workspace_id, event_count, fingerprint)
            VALUES (?1, ?2, ?3)
            ON CONFLICT(workspace_id) DO UPDATE SET
                event_count = excluded.event_count,
                fingerprint = excluded.fingerprint
            ",
            params![
                workspace_id.0,
                i64::try_from(event_count).unwrap_or(i64::MAX),
                fingerprint
            ],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn remove_message(
        &self,
        workspace_id: &WorkspaceId,
        message_id: &MessageId,
    ) -> Result<(), SearchError> {
        self.connection.execute(
            "DELETE FROM messages_fts WHERE workspace_id = ?1 AND message_id = ?2",
            params![workspace_id.0, message_id.0],
        )?;
        Ok(())
    }

    pub fn search(
        &self,
        workspace_id: &WorkspaceId,
        query: &str,
    ) -> Result<Vec<SearchHit>, SearchError> {
        self.search_limited(workspace_id, query, DEFAULT_SEARCH_HIT_LIMIT)
    }

    pub fn search_limited(
        &self,
        workspace_id: &WorkspaceId,
        query: &str,
        limit: usize,
    ) -> Result<Vec<SearchHit>, SearchError> {
        if limit == 0 {
            return Ok(Vec::new());
        }
        let Some(query) = normalize_query(query) else {
            return Ok(Vec::new());
        };
        let limit = limit.min(MAX_SEARCH_HIT_LIMIT) as i64;

        let mut statement = self.connection.prepare(
            "
            SELECT
                event_id,
                message_id,
                channel_id,
                snippet(messages_fts, -1, '', '', '...', 64) AS markdown_snippet,
                length(markdown) AS markdown_char_count,
                snippet(messages_fts, -1, '', '', '...', 64) <> markdown AS markdown_truncated
            FROM messages_fts
            WHERE workspace_id = ?1 AND messages_fts MATCH ?2
            ORDER BY CAST(physical_ms AS INTEGER) DESC, event_id ASC
            LIMIT ?3
            ",
        )?;
        let rows = statement.query_map(params![workspace_id.0, query, limit], |row| {
            Ok(SearchHit {
                event_id: EventId(row.get(0)?),
                message_id: MessageId(row.get(1)?),
                channel_id: ChannelId(row.get(2)?),
                markdown: row.get(3)?,
                markdown_char_count: row.get::<_, i64>(4)?.max(0) as usize,
                markdown_truncated: row.get::<_, bool>(5)?,
            })
        })?;

        let mut hits = Vec::new();
        for row in rows {
            hits.push(row?);
        }
        Ok(hits)
    }
}

fn is_rebuildable_search_error(error: &SearchError) -> bool {
    match error {
        SearchError::UnsupportedNewerSchema { .. } => true,
        SearchError::Sqlite(rusqlite::Error::SqliteFailure(ffi_err, _)) => matches!(
            ffi_err.code,
            ErrorCode::DatabaseCorrupt | ErrorCode::NotADatabase
        ),
        _ => false,
    }
}

fn validate_search_index_path(path: &Path) -> Result<(), SearchError> {
    let actual_bytes = path.as_os_str().as_encoded_bytes().len();
    if actual_bytes == 0 {
        return Err(SearchError::SearchPathRequired);
    }
    if actual_bytes > SEARCH_INDEX_PATH_MAX_BYTES {
        return Err(SearchError::SearchPathTooLarge {
            actual_bytes,
            max_bytes: SEARCH_INDEX_PATH_MAX_BYTES,
        });
    }
    Ok(())
}

pub fn query_has_search_terms(query: &str) -> bool {
    normalize_query(query).is_some()
}

fn normalize_query(query: &str) -> Option<String> {
    let mut terms = Vec::new();
    let mut current = String::new();
    for character in query.chars() {
        if character.is_alphanumeric() {
            current.extend(character.to_lowercase());
        } else if !current.is_empty() {
            terms.push(std::mem::take(&mut current));
            if terms.len() >= MAX_SEARCH_QUERY_TERMS {
                break;
            }
        }
    }
    if !current.is_empty() && terms.len() < MAX_SEARCH_QUERY_TERMS {
        terms.push(current);
    }

    if terms.is_empty() {
        return None;
    }

    let quoted = terms
        .into_iter()
        .map(|term| {
            let escaped = term.replace('"', "\"\"");
            if term.chars().count() >= MIN_PREFIX_WILDCARD_CHARS {
                format!("\"{escaped}\"*")
            } else {
                format!("\"{escaped}\"")
            }
        })
        .collect::<Vec<_>>();
    Some(quoted.join(" "))
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    fn assert_search_path_too_large<T>(result: Result<T, SearchError>) {
        match result {
            Err(SearchError::SearchPathTooLarge {
                actual_bytes,
                max_bytes,
            }) if actual_bytes > SEARCH_INDEX_PATH_MAX_BYTES
                && max_bytes == SEARCH_INDEX_PATH_MAX_BYTES => {}
            Ok(_) => panic!("expected oversized search index path error, got ok"),
            Err(error) => panic!("expected oversized search index path error, got {error}"),
        }
    }

    #[test]
    fn search_index_rejects_blank_path_before_sqlite_open() {
        assert!(matches!(
            SearchIndex::open(PathBuf::new()),
            Err(SearchError::SearchPathRequired)
        ));
    }

    #[test]
    fn search_index_rejects_oversized_path_before_sqlite_open() {
        assert_search_path_too_large(SearchIndex::open(PathBuf::from(
            "s".repeat(SEARCH_INDEX_PATH_MAX_BYTES + 1),
        )));
    }

    #[test]
    fn indexes_and_searches_messages() {
        let index = SearchIndex::open_in_memory().unwrap();
        let workspace_id = WorkspaceId::new();
        let channel_id = ChannelId::new();
        let message_id = MessageId::new();
        let event_id = EventId("evt_message".to_owned());

        index
            .index_message(
                &workspace_id,
                &channel_id,
                &message_id,
                &event_id,
                1_000,
                "local first peer to peer chat",
            )
            .unwrap();

        let hits = index.search(&workspace_id, "peer").unwrap();

        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].event_id, event_id);
        assert_eq!(hits[0].message_id, message_id);
    }

    #[test]
    fn search_index_persists_to_disk_and_sanitizes_query() {
        let tempdir = tempfile::tempdir().unwrap();
        let path = tempdir.path().join("search.db");
        let workspace_id = WorkspaceId::new();
        let channel_id = ChannelId::new();
        let message_id = MessageId::new();
        let event_id = EventId("evt_search".to_owned());

        let index = SearchIndex::open(&path).unwrap();
        index
            .index_message(
                &workspace_id,
                &channel_id,
                &message_id,
                &event_id,
                1_000,
                "fast local workspace search",
            )
            .unwrap();
        drop(index);

        let reopened = SearchIndex::open(&path).unwrap();
        let hits = reopened.search(&workspace_id, "\"local\"!").unwrap();

        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].event_id, event_id);
        assert!(reopened.search(&workspace_id, "!!!").unwrap().is_empty());
    }

    #[test]
    fn query_term_detection_matches_search_normalization() {
        assert!(!query_has_search_terms(""));
        assert!(!query_has_search_terms(" \t !!! --- "));
        assert!(query_has_search_terms("peer"));
        assert!(query_has_search_terms("\"peer\" sync"));
        assert!(query_has_search_terms("こんにちは"));
    }

    #[test]
    fn open_migrates_legacy_search_table_without_physical_ms() {
        let tempdir = tempfile::tempdir().unwrap();
        let path = tempdir.path().join("search.db");
        let workspace_id = WorkspaceId::new();
        let channel_id = ChannelId::new();

        {
            let connection = Connection::open(&path).unwrap();
            connection
                .execute_batch(
                    "
                    CREATE VIRTUAL TABLE messages_fts USING fts5(
                        event_id UNINDEXED,
                        message_id UNINDEXED,
                        workspace_id UNINDEXED,
                        channel_id UNINDEXED,
                        markdown
                    );
                    INSERT INTO messages_fts(
                        event_id,
                        message_id,
                        workspace_id,
                        channel_id,
                        markdown
                    )
                    VALUES (
                        'evt_legacy',
                        'msg_legacy',
                        'wrk_legacy',
                        'chn_legacy',
                        'legacy needle'
                    );
                    ",
                )
                .unwrap();
        }

        let index = SearchIndex::open(&path).unwrap();
        let legacy_hits = index
            .search(&WorkspaceId("wrk_legacy".to_owned()), "legacy")
            .unwrap();
        assert_eq!(legacy_hits.len(), 1);
        assert_eq!(legacy_hits[0].event_id, EventId("evt_legacy".to_owned()));

        index
            .index_message(
                &workspace_id,
                &channel_id,
                &MessageId("msg_new".to_owned()),
                &EventId("evt_new".to_owned()),
                10,
                "new needle",
            )
            .unwrap();

        let hits = index.search(&workspace_id, "new").unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].event_id, EventId("evt_new".to_owned()));
    }

    #[test]
    fn search_limit_is_configurable() {
        let index = SearchIndex::open_in_memory().unwrap();
        let workspace_id = WorkspaceId::new();
        let channel_id = ChannelId::new();

        for index_value in 0..3 {
            index
                .index_message(
                    &workspace_id,
                    &channel_id,
                    &MessageId(format!("msg_{index_value}")),
                    &EventId(format!("evt_{index_value}")),
                    i64::from(index_value),
                    "needle bounded search",
                )
                .unwrap();
        }

        let hits = index.search_limited(&workspace_id, "needle", 2).unwrap();

        assert_eq!(hits.len(), 2);
        assert!(
            index
                .search_limited(&workspace_id, "needle", 0)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn search_limited_clamps_oversized_limits_to_newest_rows() {
        let index = SearchIndex::open_in_memory().unwrap();
        let workspace_id = WorkspaceId::new();
        let channel_id = ChannelId::new();

        for index_value in 0..(MAX_SEARCH_HIT_LIMIT + 5) {
            index
                .index_message(
                    &workspace_id,
                    &channel_id,
                    &MessageId(format!("msg_{index_value:04}")),
                    &EventId(format!("evt_{index_value:04}")),
                    index_value as i64,
                    "needle capped result",
                )
                .unwrap();
        }

        let hits = index
            .search_limited(&workspace_id, "needle", usize::MAX)
            .unwrap();

        assert_eq!(hits.len(), MAX_SEARCH_HIT_LIMIT);
        assert_eq!(
            hits[0].event_id,
            EventId(format!("evt_{:04}", MAX_SEARCH_HIT_LIMIT + 4))
        );
        assert_eq!(
            hits.last().unwrap().event_id,
            EventId("evt_0005".to_owned())
        );
    }

    #[test]
    fn search_supports_prefix_terms_for_incremental_ui() {
        let index = SearchIndex::open_in_memory().unwrap();
        let workspace_id = WorkspaceId::new();
        let channel_id = ChannelId::new();

        index
            .index_message(
                &workspace_id,
                &channel_id,
                &MessageId("msg_peer".to_owned()),
                &EventId("evt_peer".to_owned()),
                2_000,
                "peer sync feels instant",
            )
            .unwrap();
        index
            .index_message(
                &workspace_id,
                &channel_id,
                &MessageId("msg_other".to_owned()),
                &EventId("evt_other".to_owned()),
                1_000,
                "local draft cache",
            )
            .unwrap();

        let hits = index.search_limited(&workspace_id, "pee ins", 10).unwrap();

        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].event_id, EventId("evt_peer".to_owned()));
    }

    #[test]
    fn search_returns_bounded_snippet_metadata_for_long_matches() {
        let index = SearchIndex::open_in_memory().unwrap();
        let workspace_id = WorkspaceId::new();
        let channel_id = ChannelId::new();
        let long_prefix = (0..120)
            .map(|index| format!("prefix{index}"))
            .collect::<Vec<_>>()
            .join(" ");
        let long_suffix = (0..120)
            .map(|index| format!("suffix{index}"))
            .collect::<Vec<_>>()
            .join(" ");
        let markdown = format!("{long_prefix} needle-search-context {long_suffix}");

        index
            .index_message(
                &workspace_id,
                &channel_id,
                &MessageId("msg_long".to_owned()),
                &EventId("evt_long".to_owned()),
                1_000,
                &markdown,
            )
            .unwrap();

        let hits = index.search_limited(&workspace_id, "needle", 10).unwrap();

        assert_eq!(hits.len(), 1);
        assert!(hits[0].markdown.contains("needle-search-context"));
        assert!(hits[0].markdown.len() < markdown.len());
        assert_eq!(hits[0].markdown_char_count, markdown.chars().count());
        assert!(hits[0].markdown_truncated);
    }

    #[test]
    fn search_limited_returns_newest_indexed_hits_first() {
        let index = SearchIndex::open_in_memory().unwrap();
        let workspace_id = WorkspaceId::new();
        let channel_id = ChannelId::new();

        for (event_id, physical_ms) in [("evt_oldest", 2), ("evt_newest", 10), ("evt_middle", 9)] {
            index
                .index_message(
                    &workspace_id,
                    &channel_id,
                    &MessageId(format!("msg_{event_id}")),
                    &EventId(event_id.to_owned()),
                    physical_ms,
                    "needle ordered result",
                )
                .unwrap();
        }

        let hits = index.search_limited(&workspace_id, "needle", 2).unwrap();

        assert_eq!(
            hits.iter()
                .map(|hit| hit.event_id.0.as_str())
                .collect::<Vec<_>>(),
            vec!["evt_newest", "evt_middle"]
        );
    }

    #[test]
    fn removes_one_message_from_workspace_index() {
        let index = SearchIndex::open_in_memory().unwrap();
        let workspace_id = WorkspaceId::new();
        let other_workspace_id = WorkspaceId::new();
        let channel_id = ChannelId::new();
        let message_id = MessageId("msg_remove".to_owned());
        let other_message_id = MessageId("msg_keep".to_owned());

        index
            .index_message(
                &workspace_id,
                &channel_id,
                &message_id,
                &EventId("evt_remove".to_owned()),
                1_000,
                "needle removed",
            )
            .unwrap();
        index
            .index_message(
                &workspace_id,
                &channel_id,
                &other_message_id,
                &EventId("evt_keep".to_owned()),
                2_000,
                "needle kept",
            )
            .unwrap();
        index
            .index_message(
                &other_workspace_id,
                &channel_id,
                &message_id,
                &EventId("evt_other".to_owned()),
                3_000,
                "needle other workspace",
            )
            .unwrap();

        index.remove_message(&workspace_id, &message_id).unwrap();

        let workspace_hits = index.search(&workspace_id, "needle").unwrap();
        let other_hits = index.search(&other_workspace_id, "needle").unwrap();
        assert_eq!(workspace_hits.len(), 1);
        assert_eq!(workspace_hits[0].message_id, other_message_id);
        assert_eq!(other_hits.len(), 1);
        assert_eq!(other_hits[0].message_id, message_id);
    }

    #[test]
    fn open_or_rebuild_recreates_newer_schema_and_corrupt_index_only() {
        let tempdir = tempfile::tempdir().unwrap();
        let db_path = tempdir.path().join("search.db");

        // 1. Newer schema version returns UnsupportedNewerSchema from open() and rebuilds via open_or_rebuild().
        {
            let conn = Connection::open(&db_path).unwrap();
            conn.pragma_update(None, "user_version", 99).unwrap();
        }
        assert!(matches!(
            SearchIndex::open(&db_path),
            Err(SearchError::UnsupportedNewerSchema {
                found: 99,
                max_supported: SEARCH_INDEX_SCHEMA_VERSION,
            })
        ));
        let (rebuilt_index, rebuilt) = SearchIndex::open_or_rebuild(&db_path).unwrap();
        assert!(rebuilt);
        assert_eq!(
            rebuilt_index.schema_version().unwrap(),
            SEARCH_INDEX_SCHEMA_VERSION
        );
        drop(rebuilt_index);

        // 2. Corrupt non-SQLite file rebuilds cleanly.
        std::fs::write(&db_path, b"not a valid sqlite database header").unwrap();
        let (_, rebuilt_corrupt) = SearchIndex::open_or_rebuild(&db_path).unwrap();
        assert!(rebuilt_corrupt);

        // 3. Transient/locking/permission errors must NEVER be treated as rebuildable.
        for code in [
            rusqlite::ffi::SQLITE_BUSY,
            rusqlite::ffi::SQLITE_LOCKED,
            rusqlite::ffi::SQLITE_CANTOPEN,
            rusqlite::ffi::SQLITE_IOERR,
            rusqlite::ffi::SQLITE_PERM,
        ] {
            let err = SearchError::Sqlite(rusqlite::Error::SqliteFailure(
                rusqlite::ffi::Error::new(code),
                None,
            ));
            assert!(!is_rebuildable_search_error(&err));
        }
        for code in [rusqlite::ffi::SQLITE_CORRUPT, rusqlite::ffi::SQLITE_NOTADB] {
            let err = SearchError::Sqlite(rusqlite::Error::SqliteFailure(
                rusqlite::ffi::Error::new(code),
                None,
            ));
            assert!(is_rebuildable_search_error(&err));
        }
        assert!(is_rebuildable_search_error(
            &SearchError::UnsupportedNewerSchema {
                found: 2,
                max_supported: 1,
            }
        ));
    }

    #[test]
    fn workspace_indexed_tracking_persists_and_resets_on_clear_or_rebuild() {
        let tempdir = tempfile::tempdir().unwrap();
        let db_path = tempdir.path().join("search.db");
        let workspace_a = WorkspaceId::new();
        let workspace_b = WorkspaceId::new();
        let channel_id = ChannelId::new();

        let index = SearchIndex::open(&db_path).unwrap();
        let busy_timeout: i64 = index
            .connection
            .pragma_query_value(None, "busy_timeout", |row| row.get(0))
            .unwrap();
        assert_eq!(busy_timeout, 10_000);
        assert!(!index.is_workspace_indexed(&workspace_a).unwrap());
        assert!(!index.is_workspace_indexed(&workspace_b).unwrap());

        index
            .replace_workspace_messages(
                &workspace_a,
                &[SearchIndexEntry {
                    channel_id,
                    message_id: MessageId("msg_a".to_owned()),
                    event_id: EventId("evt_a".to_owned()),
                    physical_ms: 1_000,
                    markdown: "alpha indexed message".to_owned(),
                }],
            )
            .unwrap();
        assert!(index.is_workspace_indexed(&workspace_a).unwrap());
        assert!(!index.is_workspace_indexed(&workspace_b).unwrap());
        index.mark_workspace_indexed(&workspace_b).unwrap();
        assert!(index.is_workspace_indexed(&workspace_b).unwrap());
        index.clear_workspace(&workspace_b).unwrap();
        assert!(!index.is_workspace_indexed(&workspace_b).unwrap());
        drop(index);

        let reopened = SearchIndex::open(&db_path).unwrap();
        assert!(reopened.is_workspace_indexed(&workspace_a).unwrap());
        assert!(!reopened.is_workspace_indexed(&workspace_b).unwrap());
        assert_eq!(reopened.search(&workspace_a, "alpha").unwrap().len(), 1);
        drop(reopened);

        // Rebuild clears search_indexed_workspaces so every workspace reindexes lazily.
        std::fs::write(&db_path, b"corrupt search db").unwrap();
        let (rebuilt, was_rebuilt) = SearchIndex::open_or_rebuild(&db_path).unwrap();
        assert!(was_rebuilt);
        assert!(!rebuilt.is_workspace_indexed(&workspace_a).unwrap());
    }

    #[test]
    fn query_quoting_neutralizes_fts5_operators_and_short_prefix_dos() {
        let index = SearchIndex::open_in_memory().unwrap();
        let workspace_id = WorkspaceId::new();
        let channel_id = ChannelId::new();

        index
            .index_message(
                &workspace_id,
                &channel_id,
                &MessageId("msg_ops".to_owned()),
                &EventId("evt_ops".to_owned()),
                1_000,
                "NEAR NOT AND OR event_id:fake go",
            )
            .unwrap();
        index
            .index_message(
                &workspace_id,
                &channel_id,
                &MessageId("msg_gopher".to_owned()),
                &EventId("evt_gopher".to_owned()),
                2_000,
                "gopher protocol",
            )
            .unwrap();

        // FTS5 keywords and column/operator punctuation must not trigger syntax errors.
        for adversarial in [
            "NEAR",
            "NOT",
            "AND",
            "OR",
            "NEAR(alpha, beta) OR NOT * - \"unclosed",
            "event_id:evt_ops",
            "markdown:NEAR",
            "^*()-\"",
        ] {
            let _ = index.search(&workspace_id, adversarial).unwrap();
        }
        assert_eq!(
            index
                .search(&workspace_id, "NEAR NOT AND OR")
                .unwrap()
                .len(),
            1
        );

        // Short (< 3 char) tokens match exact tokens without prefix wildcard expansion.
        let go_hits = index.search(&workspace_id, "go").unwrap();
        assert_eq!(go_hits.len(), 1);
        assert_eq!(go_hits[0].message_id, MessageId("msg_ops".to_owned()));
        assert_eq!(
            normalize_query("a b c def").as_deref(),
            Some("\"a\" \"b\" \"c\" \"def\"*")
        );
    }

    #[test]
    fn watermark_persistence_and_edit_delete_reconciliation_eliminate_stale_hits() {
        let tempdir = tempfile::tempdir().unwrap();
        let db_path = tempdir.path().join("search-watermark.db");
        let workspace_id = WorkspaceId::new();
        let channel_id = ChannelId::new();
        let msg_edit = MessageId("msg_edit".to_owned());
        let msg_del = MessageId("msg_del".to_owned());

        let index = SearchIndex::open(&db_path).unwrap();
        index
            .replace_workspace_messages_with_watermark(
                &workspace_id,
                &[
                    SearchIndexEntry {
                        channel_id: channel_id.clone(),
                        message_id: msg_edit.clone(),
                        event_id: EventId("evt_edit_v1".to_owned()),
                        physical_ms: 100,
                        markdown: "original secret phrase".to_owned(),
                    },
                    SearchIndexEntry {
                        channel_id: channel_id.clone(),
                        message_id: msg_del.clone(),
                        event_id: EventId("evt_del_v1".to_owned()),
                        physical_ms: 200,
                        markdown: "doomed secret phrase".to_owned(),
                    },
                ],
                2,
                "fp_v1",
            )
            .unwrap();

        assert!(
            index
                .is_workspace_current(&workspace_id, 2, "fp_v1")
                .unwrap()
        );
        assert!(
            !index
                .is_workspace_current(&workspace_id, 3, "fp_v2")
                .unwrap()
        );

        // Editing replaces prior indexed text for the same message_id even with a new event_id,
        // and Remove removes deleted message hits atomically with the new watermark.
        index
            .reconcile_workspace_mutations(
                &workspace_id,
                &[
                    SearchIndexMutation::Upsert(SearchIndexEntry {
                        channel_id,
                        message_id: msg_edit.clone(),
                        event_id: EventId("evt_edit_v2".to_owned()),
                        physical_ms: 300,
                        markdown: "updated public phrase".to_owned(),
                    }),
                    SearchIndexMutation::Remove {
                        message_id: msg_del,
                    },
                ],
                4,
                "fp_v2",
            )
            .unwrap();

        assert!(index.search(&workspace_id, "original").unwrap().is_empty());
        assert!(index.search(&workspace_id, "doomed").unwrap().is_empty());
        let updated_hits = index.search(&workspace_id, "updated").unwrap();
        assert_eq!(updated_hits.len(), 1);
        assert_eq!(updated_hits[0].message_id, msg_edit);
        drop(index);

        let reopened = SearchIndex::open(&db_path).unwrap();
        let wm = reopened
            .workspace_watermark(&workspace_id)
            .unwrap()
            .unwrap();
        assert_eq!(wm.event_count, 4);
        assert_eq!(wm.fingerprint, "fp_v2");
        assert!(
            reopened
                .search(&workspace_id, "original")
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn fts5_integrity_check_detects_shadow_table_corruption_and_rebuilds() {
        let tempdir = tempfile::tempdir().unwrap();
        let db_path = tempdir.path().join("search-fts-corrupt.db");
        let workspace_id = WorkspaceId::new();
        let channel_id = ChannelId::new();

        {
            let index = SearchIndex::open(&db_path).unwrap();
            index
                .index_message(
                    &workspace_id,
                    &channel_id,
                    &MessageId("msg_1".to_owned()),
                    &EventId("evt_1".to_owned()),
                    1_000,
                    "searchable integrity content",
                )
                .unwrap();
        }

        // Corrupt FTS5 shadow table (`messages_fts_docsize`) while keeping valid SQLite B-trees
        // so PRAGMA quick_check(1) alone passes, then verify FTS5 integrity-check catches it.
        {
            let conn = Connection::open(&db_path).unwrap();
            conn.execute("DELETE FROM messages_fts_docsize", [])
                .unwrap();
        }
        assert!(SearchIndex::open(&db_path).is_err());

        let (rebuilt_index, was_rebuilt) = SearchIndex::open_or_rebuild(&db_path).unwrap();
        assert!(was_rebuilt);
        assert!(!rebuilt_index.is_workspace_indexed(&workspace_id).unwrap());
    }
}
