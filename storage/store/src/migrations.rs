use std::{
    collections::HashSet,
    fs::{self, DirBuilder, OpenOptions},
    io,
    path::{Path, PathBuf},
    sync::{
        Mutex, OnceLock,
        atomic::{AtomicU64, Ordering},
    },
    time::{SystemTime, UNIX_EPOCH},
};

#[cfg(unix)]
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt};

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
static TEMP_RECOVERY_DIR_SEQ: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct FileFingerprint {
    exists: bool,
    len: u64,
    modified: Option<SystemTime>,
    #[cfg(unix)]
    ctime: i64,
    #[cfg(unix)]
    ctime_nsec: i64,
    #[cfg(unix)]
    dev: u64,
    #[cfg(unix)]
    ino: u64,
}

impl FileFingerprint {
    fn absent() -> Self {
        Self {
            exists: false,
            len: 0,
            modified: None,
            #[cfg(unix)]
            ctime: 0,
            #[cfg(unix)]
            ctime_nsec: 0,
            #[cfg(unix)]
            dev: 0,
            #[cfg(unix)]
            ino: 0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct VerifiedDbKey {
    canonical_path: PathBuf,
    db: FileFingerprint,
    wal: FileFingerprint,
    shm: FileFingerprint,
}

static VERIFIED_QUICK_CHECK_DBS: OnceLock<Mutex<HashSet<VerifiedDbKey>>> = OnceLock::new();

fn verified_db_cache() -> &'static Mutex<HashSet<VerifiedDbKey>> {
    VERIFIED_QUICK_CHECK_DBS.get_or_init(|| Mutex::new(HashSet::new()))
}

fn fingerprint_file(path: &Path, require_exists: bool) -> Option<FileFingerprint> {
    match fs::symlink_metadata(path) {
        Ok(metadata) => Some(FileFingerprint {
            exists: true,
            len: metadata.len(),
            modified: metadata.modified().ok(),
            #[cfg(unix)]
            ctime: metadata.ctime(),
            #[cfg(unix)]
            ctime_nsec: metadata.ctime_nsec(),
            #[cfg(unix)]
            dev: metadata.dev(),
            #[cfg(unix)]
            ino: metadata.ino(),
        }),
        Err(error) if error.kind() == io::ErrorKind::NotFound && !require_exists => {
            Some(FileFingerprint::absent())
        }
        Err(_) => None,
    }
}

pub(crate) fn verified_db_key(path: &Path) -> Option<VerifiedDbKey> {
    let canonical_path = fs::canonicalize(path).ok()?;
    let db = fingerprint_file(&canonical_path, true)?;
    let wal = fingerprint_file(&sqlite_sidecar_path(&canonical_path, "-wal"), false)?;
    let shm = fingerprint_file(&sqlite_sidecar_path(&canonical_path, "-shm"), false)?;
    Some(VerifiedDbKey {
        canonical_path,
        db,
        wal,
        shm,
    })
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

pub(crate) fn read_application_id(connection: &Connection) -> Result<i32, StoreError> {
    let app_id: i64 = connection.pragma_query_value(None, "application_id", |row| row.get(0))?;
    i32::try_from(app_id)
        .map_err(|_| StoreError::CorruptDatabase(format!("invalid SQLite application_id {app_id}")))
}

fn has_any_user_tables(connection: &Connection) -> Result<bool, StoreError> {
    let exists: i64 = connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%')",
        [],
        |row| row.get(0),
    )?;
    Ok(exists != 0)
}

fn has_table(connection: &Connection, table_name: &str) -> Result<bool, StoreError> {
    let exists: i64 = connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?1)",
        params![table_name],
        |row| row.get(0),
    )?;
    Ok(exists != 0)
}

pub(crate) fn verify_application_id(
    connection: &Connection,
    user_version: u32,
) -> Result<(), StoreError> {
    let app_id = read_application_id(connection)?;
    if app_id == EVENT_STORE_APPLICATION_ID {
        return Ok(());
    }
    if app_id != 0 {
        return Err(StoreError::UnexpectedApplicationId {
            found: app_id,
            expected: EVENT_STORE_APPLICATION_ID,
        });
    }
    // `application_id == 0` is permitted only for a fresh empty database or a legacy canary v0
    // database (`user_version == 0` with an existing `events` table).
    if user_version == 0 && (!has_any_user_tables(connection)? || has_table(connection, "events")?)
    {
        return Ok(());
    }
    Err(StoreError::UnexpectedApplicationId {
        found: app_id,
        expected: EVENT_STORE_APPLICATION_ID,
    })
}

pub(crate) fn run_migrations(
    connection: &Connection,
    db_path: Option<&Path>,
    pre_configure_cache_key: Option<VerifiedDbKey>,
) -> Result<(), StoreError> {
    let initial = read_user_version(connection)?;
    if initial > EVENT_STORE_SCHEMA_VERSION {
        return Err(StoreError::UnsupportedNewerSchema {
            found: initial,
            max_supported: EVENT_STORE_SCHEMA_VERSION,
        });
    }
    verify_application_id(connection, initial)?;

    let needs_migration = initial < EVENT_STORE_SCHEMA_VERSION;
    let cache_key = pre_configure_cache_key.or_else(|| db_path.and_then(verified_db_key));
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
        if !already_verified && let Some(key) = cache_key {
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
    verify_application_id(&tx, current)?;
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
            if matches!(
                ffi_err.extended_code,
                rusqlite::ffi::SQLITE_READONLY_RECOVERY
                    | rusqlite::ffi::SQLITE_READONLY_CANTINIT
                    | rusqlite::ffi::SQLITE_CANTOPEN
            ) || matches!(
                ffi_err.code,
                rusqlite::ErrorCode::CannotOpen | rusqlite::ErrorCode::ReadOnly
            )
    )
}

fn io_error_to_store_error(error: io::Error) -> StoreError {
    StoreError::Sqlite(rusqlite::Error::SqliteFailure(
        rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_IOERR),
        Some(error.to_string()),
    ))
}

fn sqlite_sidecar_path(base: &Path, suffix: &str) -> PathBuf {
    let mut os = base.as_os_str().to_os_string();
    os.push(suffix);
    PathBuf::from(os)
}

fn has_unrecovered_crash_wal(source: &Path) -> bool {
    let wal = sqlite_sidecar_path(source, "-wal");
    let shm = sqlite_sidecar_path(source, "-shm");
    wal.is_file() && !shm.exists()
}

struct TempRecoveryDir {
    path: PathBuf,
}

impl TempRecoveryDir {
    fn create() -> Result<Self, StoreError> {
        let root = std::env::temp_dir();
        let pid = std::process::id();
        let timestamp = now_unix_ms();
        for _ in 0..64 {
            let seq = TEMP_RECOVERY_DIR_SEQ.fetch_add(1, Ordering::Relaxed);
            let candidate = root.join(format!("chaft-store-wal-inspect-{pid}-{timestamp}-{seq}"));
            let mut builder = DirBuilder::new();
            builder.recursive(false);
            #[cfg(unix)]
            builder.mode(0o700);
            match builder.create(&candidate) {
                Ok(()) => {
                    #[cfg(unix)]
                    fs::set_permissions(&candidate, fs::Permissions::from_mode(0o700))
                        .map_err(io_error_to_store_error)?;
                    return Ok(Self { path: candidate });
                }
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(io_error_to_store_error(error)),
            }
        }
        Err(io_error_to_store_error(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "could not create unique temporary SQLite WAL recovery directory",
        )))
    }
}

impl Drop for TempRecoveryDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn copy_reader_to_private_file(reader: &mut fs::File, dst: &Path) -> Result<(), StoreError> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    options.mode(0o600);
    let mut writer = options.open(dst).map_err(io_error_to_store_error)?;
    io::copy(reader, &mut writer).map_err(io_error_to_store_error)?;
    drop(writer);
    #[cfg(unix)]
    fs::set_permissions(dst, fs::Permissions::from_mode(0o600)).map_err(io_error_to_store_error)?;
    Ok(())
}

fn with_recovered_temp_sqlite_copy<T, F>(source: &Path, action: F) -> Result<T, StoreError>
where
    F: FnOnce(&Connection) -> Result<T, StoreError>,
{
    let temp_dir = TempRecoveryDir::create()?;
    let copy_db = temp_dir.path.join("recovery.db");
    let mut source_file = fs::File::open(source).map_err(io_error_to_store_error)?;
    copy_reader_to_private_file(&mut source_file, &copy_db)?;
    drop(source_file);

    for suffix in ["-wal", "-shm"] {
        let sidecar = sqlite_sidecar_path(source, suffix);
        match fs::File::open(&sidecar) {
            Ok(mut reader) => {
                let dest = sqlite_sidecar_path(&copy_db, suffix);
                copy_reader_to_private_file(&mut reader, &dest)?;
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(io_error_to_store_error(error)),
        }
    }

    let copy_conn = Connection::open_with_flags(
        &copy_db,
        OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    copy_conn.pragma_update(None, "busy_timeout", 10_000)?;
    let result = action(&copy_conn);
    drop(copy_conn);
    result
}

pub(crate) fn snapshot_sqlite_file_read_only(
    source: &Path,
    destination: &Path,
) -> Result<(), StoreError> {
    let recover_and_snapshot = || {
        let _ = fs::remove_file(destination);
        with_recovered_temp_sqlite_copy(source, |connection| {
            let version = read_user_version(connection)?;
            if version > EVENT_STORE_SCHEMA_VERSION {
                return Err(StoreError::UnsupportedNewerSchema {
                    found: version,
                    max_supported: EVENT_STORE_SCHEMA_VERSION,
                });
            }
            snapshot_connection_vacuum_into(connection, destination)
        })
    };
    if has_unrecovered_crash_wal(source) {
        return recover_and_snapshot();
    }

    let read_only_attempt = (|| -> Result<(), StoreError> {
        let connection = Connection::open_with_flags(
            source,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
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
    })();

    match read_only_attempt {
        Ok(()) => Ok(()),
        Err(StoreError::Sqlite(error)) if is_readonly_recovery_error(&error) => {
            recover_and_snapshot()
        }
        Err(error) => Err(error),
    }
}

pub(crate) fn read_sqlite_file_schema_version_read_only(source: &Path) -> Result<u32, StoreError> {
    if has_unrecovered_crash_wal(source) {
        return with_recovered_temp_sqlite_copy(source, read_user_version);
    }

    let read_only_attempt = (|| -> Result<u32, StoreError> {
        let connection = Connection::open_with_flags(
            source,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        connection.pragma_update(None, "busy_timeout", 10_000)?;
        read_user_version(&connection)
    })();

    match read_only_attempt {
        Ok(version) => Ok(version),
        Err(StoreError::Sqlite(error)) if is_readonly_recovery_error(&error) => {
            with_recovered_temp_sqlite_copy(source, read_user_version)
        }
        Err(error) => Err(error),
    }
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

#[cfg(test)]
mod tests {
    use std::io::{Seek, SeekFrom, Write};

    use super::*;
    use crate::EventStore;

    #[test]
    fn quick_check_cache_invalidates_when_db_is_modified_in_place() {
        let tempdir = tempfile::tempdir().unwrap();
        let db_path = tempdir.path().join("events.db");
        {
            let store = EventStore::open(&db_path).unwrap();
            assert!(store.checkpoint_truncate().unwrap());
        }
        // Re-open the clean, checkpointed database so its stable (len, modified) key is cached.
        {
            let _reopened = EventStore::open(&db_path).unwrap();
        }
        let key_before = verified_db_key(&db_path).unwrap();
        assert!(
            verified_db_cache()
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .contains(&key_before)
        );

        // Corrupt an interior SQLite page and grow the file in-place (preserving inode on Unix)
        // so PRAGMA user_version still reads cleanly from page 1 while quick_check must catch it.
        {
            let mut file = OpenOptions::new()
                .read(true)
                .write(true)
                .open(&db_path)
                .unwrap();
            let orig_len = file.metadata().unwrap().len();
            assert!(orig_len >= 8192);
            file.seek(SeekFrom::Start(4096)).unwrap();
            file.write_all(&[0xFF; 4096]).unwrap();
            file.seek(SeekFrom::End(0)).unwrap();
            file.write_all(&[0xEE; 4096]).unwrap();
            file.sync_all().unwrap();
        }
        let key_after = verified_db_key(&db_path).unwrap();
        #[cfg(unix)]
        assert_eq!(
            (key_before.db.dev, key_before.db.ino),
            (key_after.db.dev, key_after.db.ino)
        );
        assert_ne!(key_before.db.len, key_after.db.len);
        assert_ne!(key_before, key_after);

        assert!(EventStore::open(&db_path).is_err());
    }

    #[test]
    fn quick_check_cache_invalidates_when_wal_sidecar_is_tampered() {
        let tempdir = tempfile::tempdir().unwrap();
        let db_path = tempdir.path().join("events-wal.db");
        {
            let store = EventStore::open(&db_path).unwrap();
            assert!(store.checkpoint_truncate().unwrap());
        }
        {
            let _reopened = EventStore::open(&db_path).unwrap();
        }
        let key_before = verified_db_key(&db_path).unwrap();
        assert!(
            verified_db_cache()
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .contains(&key_before)
        );

        let wal_path = sqlite_sidecar_path(&db_path, "-wal");
        fs::write(&wal_path, vec![0xA5; 4096]).unwrap();
        let key_after = verified_db_key(&db_path).unwrap();
        assert_ne!(key_before.wal, key_after.wal);
        assert_ne!(key_before, key_after);
    }

    #[cfg(unix)]
    #[test]
    fn read_schema_version_falls_back_to_temp_copy_on_readonly_recovery_error() {
        let tmp = tempfile::tempdir().unwrap();
        let live = tmp.path().join("live.db");
        let ro_dir = tmp.path().join("readonly");
        fs::create_dir(&ro_dir).unwrap();
        let crashed = ro_dir.join("crashed.db");
        let crashed_wal = ro_dir.join("crashed.db-wal");
        let crashed_shm = ro_dir.join("crashed.db-shm");

        let store = EventStore::open(&live).unwrap();
        store
            .connection
            .pragma_update(None, "wal_autocheckpoint", 0)
            .unwrap();
        store
            .connection
            .pragma_update(None, "user_version", 99)
            .unwrap();
        fs::copy(&live, &crashed).unwrap();
        fs::copy(tmp.path().join("live.db-wal"), &crashed_wal).unwrap();
        drop(store);

        // Put the unrecovered WAL inside a read-only directory without -shm so direct
        // SQLITE_OPEN_READ_ONLY hits SQLITE_READONLY_RECOVERY, then verify our helper recovers
        // on a temporary copy without mutating the read-only source directory.
        fs::set_permissions(&crashed, fs::Permissions::from_mode(0o444)).unwrap();
        fs::set_permissions(&crashed_wal, fs::Permissions::from_mode(0o444)).unwrap();
        fs::set_permissions(&ro_dir, fs::Permissions::from_mode(0o555)).unwrap();

        let direct_err = (|| -> Result<u32, StoreError> {
            let conn = Connection::open_with_flags(
                &crashed,
                OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
            )?;
            read_user_version(&conn)
        })()
        .unwrap_err();
        let db_before = fs::read(&crashed).unwrap();
        let wal_before = fs::read(&crashed_wal).unwrap();
        let recovered = read_sqlite_file_schema_version_read_only(&crashed);

        // Restore writable permissions before assertions so tempdir cleanup always succeeds.
        fs::set_permissions(&ro_dir, fs::Permissions::from_mode(0o700)).unwrap();
        fs::set_permissions(&crashed, fs::Permissions::from_mode(0o600)).unwrap();
        fs::set_permissions(&crashed_wal, fs::Permissions::from_mode(0o600)).unwrap();

        assert!(
            matches!(
                direct_err,
                StoreError::Sqlite(rusqlite::Error::SqliteFailure(ref ffi_err, _))
                    if ffi_err.extended_code == rusqlite::ffi::SQLITE_READONLY_RECOVERY
                        || ffi_err.code == rusqlite::ErrorCode::CannotOpen
            ),
            "unexpected direct_err: {direct_err:?}"
        );
        assert_eq!(recovered.unwrap(), 99);
        assert_eq!(fs::read(&crashed).unwrap(), db_before);
        assert_eq!(fs::read(&crashed_wal).unwrap(), wal_before);
        assert!(!crashed_shm.exists());
    }
}
