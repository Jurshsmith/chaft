use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
    time::{SystemTime, UNIX_EPOCH},
};

#[cfg(unix)]
use std::os::unix::fs::MetadataExt;

use chaft_types::SignedEvent;
use rusqlite::{
    Connection, OpenFlags, OptionalExtension, Transaction, TransactionBehavior, params,
};

use crate::{
    EVENT_JSON_MAX_BYTES_SQL, StoreError, bool_to_sqlite_integer, bounded_event_json_or_none,
    is_servable_event,
};

pub const EVENT_STORE_APPLICATION_ID: i32 = 0x4348_4654; // "CHFT"
pub const EVENT_STORE_SCHEMA_VERSION: u32 = 2;
const MAX_VERIFIED_DB_CACHE_ENTRIES: usize = 1024;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct VerifiedDbKey {
    canonical_path: PathBuf,
    #[cfg(unix)]
    dev: u64,
    #[cfg(unix)]
    ino: u64,
}

static VERIFIED_QUICK_CHECK_DBS: OnceLock<Mutex<HashSet<VerifiedDbKey>>> = OnceLock::new();

fn verified_db_cache() -> &'static Mutex<HashSet<VerifiedDbKey>> {
    VERIFIED_QUICK_CHECK_DBS.get_or_init(|| Mutex::new(HashSet::new()))
}

fn verified_db_key(path: &Path) -> Option<VerifiedDbKey> {
    let canonical_path = fs::canonicalize(path).ok()?;
    #[cfg(unix)]
    {
        let metadata = fs::metadata(&canonical_path).ok()?;
        Some(VerifiedDbKey {
            canonical_path,
            dev: metadata.dev(),
            ino: metadata.ino(),
        })
    }
    #[cfg(not(unix))]
    {
        Some(VerifiedDbKey { canonical_path })
    }
}

fn remember_verified_db(key: VerifiedDbKey) {
    let mut cache = verified_db_cache()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if cache.len() >= MAX_VERIFIED_DB_CACHE_ENTRIES {
        cache.clear();
    }
    cache.insert(key);
}

fn now_unix_ms() -> i64 {
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    millis.min(i64::MAX as u128) as i64
}

pub(crate) fn verify_quick_check(connection: &Connection) -> Result<(), StoreError> {
    let result: String = connection.query_row("PRAGMA quick_check(1)", [], |row| row.get(0))?;
    if result.eq_ignore_ascii_case("ok") {
        Ok(())
    } else {
        Err(StoreError::CorruptDatabase(result))
    }
}

pub(crate) fn read_user_version(connection: &Connection) -> Result<u32, StoreError> {
    let version: i64 = connection.pragma_query_value(None, "user_version", |row| row.get(0))?;
    u32::try_from(version).map_err(|_| StoreError::UnsupportedNewerSchema {
        found: u32::MAX,
        max_supported: EVENT_STORE_SCHEMA_VERSION,
    })
}

pub(crate) fn run_migrations(
    connection: &Connection,
    db_path: Option<&Path>,
) -> Result<(), StoreError> {
    let initial = read_user_version(connection)?;
    if initial > EVENT_STORE_SCHEMA_VERSION {
        return Err(StoreError::UnsupportedNewerSchema {
            found: initial,
            max_supported: EVENT_STORE_SCHEMA_VERSION,
        });
    }

    let needs_migration = initial < EVENT_STORE_SCHEMA_VERSION;
    let cache_key = db_path.and_then(verified_db_key);
    let already_verified = !needs_migration
        && cache_key.as_ref().is_some_and(|key| {
            verified_db_cache()
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .contains(key)
        });
    if !already_verified {
        verify_quick_check(connection)?;
    }
    if !needs_migration {
        if let Some(key) = cache_key {
            remember_verified_db(key);
        }
        return Ok(());
    }

    let tx = Transaction::new_unchecked(connection, TransactionBehavior::Immediate)?;
    let current = read_user_version(&tx)?;
    if current > EVENT_STORE_SCHEMA_VERSION {
        return Err(StoreError::UnsupportedNewerSchema {
            found: current,
            max_supported: EVENT_STORE_SCHEMA_VERSION,
        });
    }
    if current == EVENT_STORE_SCHEMA_VERSION {
        drop(tx);
        if let Some(key) = db_path.and_then(verified_db_key) {
            remember_verified_db(key);
        }
        return Ok(());
    }
    if current < 1 {
        migrate_to_v1(&tx)?;
    }
    if current < 2 {
        migrate_to_v2(&tx)?;
    }
    tx.commit()?;
    if let Some(key) = db_path.and_then(verified_db_key) {
        remember_verified_db(key);
    }
    Ok(())
}

fn ensure_schema_migrations_table(tx: &Transaction<'_>) -> Result<(), StoreError> {
    tx.execute_batch(
        "
        CREATE TABLE IF NOT EXISTS schema_migrations (
            version INTEGER PRIMARY KEY NOT NULL,
            name TEXT NOT NULL,
            applied_at_ms INTEGER NOT NULL,
            app_version TEXT NOT NULL
        );
        ",
    )?;
    Ok(())
}

fn record_migration(tx: &Transaction<'_>, version: u32, name: &str) -> Result<(), StoreError> {
    tx.execute(
        "
        INSERT OR REPLACE INTO schema_migrations (version, name, applied_at_ms, app_version)
        VALUES (?1, ?2, ?3, ?4)
        ",
        params![
            i64::from(version),
            name,
            now_unix_ms(),
            env!("CARGO_PKG_VERSION"),
        ],
    )?;
    tx.pragma_update(None, "application_id", EVENT_STORE_APPLICATION_ID)?;
    tx.pragma_update(None, "user_version", i64::from(version))?;
    Ok(())
}

fn table_has_column(
    tx: &Transaction<'_>,
    table: &str,
    expected_column: &str,
) -> Result<bool, StoreError> {
    let mut statement = tx.prepare(&format!("PRAGMA table_info({table})"))?;
    let columns = statement.query_map([], |row| row.get::<_, String>(1))?;
    for column in columns {
        if column? == expected_column {
            return Ok(true);
        }
    }
    Ok(false)
}

fn migrate_to_v1(tx: &Transaction<'_>) -> Result<(), StoreError> {
    tx.execute_batch(
        "
        CREATE TABLE IF NOT EXISTS events (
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
    )?;

    if !table_has_column(tx, "events", "self_contained_signature_valid")? {
        tx.execute_batch(
            "
            ALTER TABLE events
            ADD COLUMN self_contained_signature_valid INTEGER;
            ",
        )?;
    }

    backfill_self_contained_signature_valid(tx)?;

    tx.execute_batch(
        "
        CREATE INDEX IF NOT EXISTS idx_events_workspace_time
        ON events(workspace_id, physical_ms, logical);

        CREATE INDEX IF NOT EXISTS idx_events_channel_time
        ON events(channel_id, physical_ms, logical);

        CREATE INDEX IF NOT EXISTS idx_events_workspace_servable
        ON events(workspace_id, self_contained_signature_valid);
        ",
    )?;

    ensure_schema_migrations_table(tx)?;
    record_migration(tx, 1, "baseline_events_and_signature_metadata")?;
    Ok(())
}

fn migrate_to_v2(tx: &Transaction<'_>) -> Result<(), StoreError> {
    if !table_has_column(tx, "events", "raw_signable_bytes")? {
        tx.execute_batch(
            "
            ALTER TABLE events
            ADD COLUMN raw_signable_bytes BLOB;
            ",
        )?;
    }

    tx.execute_batch(
        "
        CREATE TABLE IF NOT EXISTS local_state_entries (
            namespace TEXT NOT NULL,
            entry_key TEXT NOT NULL,
            schema_version INTEGER NOT NULL,
            payload BLOB NOT NULL,
            updated_at_ms INTEGER NOT NULL,
            PRIMARY KEY (namespace, entry_key)
        );
        ",
    )?;

    ensure_schema_migrations_table(tx)?;
    record_migration(tx, 2, "raw_signable_bytes_and_local_state_entries")?;
    Ok(())
}

#[cfg(test)]
pub(crate) fn backfill_self_contained_signature_valid_connection(
    connection: &Connection,
) -> Result<(), StoreError> {
    let tx = Transaction::new_unchecked(connection, TransactionBehavior::Immediate)?;
    backfill_self_contained_signature_valid(&tx)?;
    tx.commit()?;
    Ok(())
}

fn backfill_self_contained_signature_valid(tx: &Transaction<'_>) -> Result<(), StoreError> {
    let mut statement = tx.prepare(
        "
        SELECT
            event_id,
            length(event_json),
            CASE
                WHEN length(event_json) <= ?1 THEN event_json
                ELSE NULL
            END
        FROM events
        WHERE self_contained_signature_valid IS NULL
        ",
    )?;
    let rows = statement.query_map(params![EVENT_JSON_MAX_BYTES_SQL], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, i64>(1)?,
            row.get::<_, Option<Vec<u8>>>(2)?,
        ))
    })?;
    let mut pending = Vec::new();
    for row in rows {
        pending.push(row?);
    }
    drop(statement);

    for (event_id, actual_bytes, bytes) in pending {
        let is_servable = bounded_event_json_or_none(actual_bytes, bytes)
            .and_then(|bytes| serde_json::from_slice::<SignedEvent>(&bytes).ok())
            .is_some_and(|event| is_servable_event(&event));
        tx.execute(
            "
            UPDATE events
            SET self_contained_signature_valid = ?2
            WHERE event_id = ?1
            ",
            params![event_id, bool_to_sqlite_integer(is_servable)],
        )?;
    }
    Ok(())
}

pub(crate) fn snapshot_connection_vacuum_into(
    connection: &Connection,
    destination: &Path,
) -> Result<(), StoreError> {
    let dest_str = destination.to_str().ok_or(StoreError::StorePathRequired)?;
    connection.execute("VACUUM INTO ?1", params![dest_str])?;
    Ok(())
}

fn is_readonly_recovery_error(error: &rusqlite::Error) -> bool {
    matches!(
        error,
        rusqlite::Error::SqliteFailure(ffi_err, _)
            if ffi_err.extended_code == rusqlite::ffi::SQLITE_READONLY_RECOVERY
    )
}

pub(crate) fn snapshot_sqlite_file_read_only(
    source: &Path,
    destination: &Path,
) -> Result<(), StoreError> {
    let read_only_attempt = (|| -> Result<(), StoreError> {
        let connection = Connection::open_with_flags(
            source,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        connection.pragma_update(None, "busy_timeout", 10_000)?;
        snapshot_connection_vacuum_into(&connection, destination)
    })();

    match read_only_attempt {
        Ok(()) => Ok(()),
        Err(StoreError::Sqlite(error)) if is_readonly_recovery_error(&error) => {
            let _ = fs::remove_file(destination);
            let connection = Connection::open_with_flags(
                source,
                OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX,
            )?;
            connection.pragma_update(None, "busy_timeout", 10_000)?;
            let version = read_user_version(&connection)?;
            if version > EVENT_STORE_SCHEMA_VERSION {
                return Err(StoreError::UnsupportedNewerSchema {
                    found: version,
                    max_supported: EVENT_STORE_SCHEMA_VERSION,
                });
            }
            snapshot_connection_vacuum_into(&connection, destination)
        }
        Err(error) => Err(error),
    }
}

pub(crate) fn read_sqlite_file_schema_version_read_only(source: &Path) -> Result<u32, StoreError> {
    let connection = Connection::open_with_flags(
        source,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    connection.pragma_update(None, "busy_timeout", 10_000)?;
    read_user_version(&connection)
}

pub(crate) fn checkpoint_wal_truncate(connection: &Connection) -> Result<bool, StoreError> {
    let (busy, log, checkpointed): (i64, i64, i64) =
        connection.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?))
        })?;
    Ok(busy == 0 && log == checkpointed)
}

pub(crate) fn put_local_state_entry(
    connection: &Connection,
    namespace: &str,
    entry_key: &str,
    schema_version: u32,
    payload: &[u8],
) -> Result<(), StoreError> {
    connection.execute(
        "
        INSERT INTO local_state_entries (namespace, entry_key, schema_version, payload, updated_at_ms)
        VALUES (?1, ?2, ?3, ?4, ?5)
        ON CONFLICT(namespace, entry_key) DO UPDATE SET
            schema_version = excluded.schema_version,
            payload = excluded.payload,
            updated_at_ms = excluded.updated_at_ms
        ",
        params![
            namespace,
            entry_key,
            i64::from(schema_version),
            payload,
            now_unix_ms(),
        ],
    )?;
    Ok(())
}

pub(crate) fn get_local_state_entry(
    connection: &Connection,
    namespace: &str,
    entry_key: &str,
) -> Result<Option<(u32, Vec<u8>)>, StoreError> {
    let row: Option<(i64, Vec<u8>)> = connection
        .query_row(
            "
            SELECT schema_version, payload
            FROM local_state_entries
            WHERE namespace = ?1 AND entry_key = ?2
            ",
            params![namespace, entry_key],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    Ok(row.map(|(version, payload)| (version.max(0) as u32, payload)))
}

pub(crate) fn delete_local_state_entry(
    connection: &Connection,
    namespace: &str,
    entry_key: &str,
) -> Result<(), StoreError> {
    connection.execute(
        "DELETE FROM local_state_entries WHERE namespace = ?1 AND entry_key = ?2",
        params![namespace, entry_key],
    )?;
    Ok(())
}
