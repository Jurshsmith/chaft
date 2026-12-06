use std::{
    fs::OpenOptions,
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use chaft_identity::{
    DeviceIdentity, verify_coordination_claim, verify_coordination_registration,
    verify_coordination_revocation,
};
use chaft_types::{
    COORDINATION_DENIAL_KIND, CoordinationClaim, CoordinationClaimFields, CoordinationDenial,
    CoordinationDenialFields, CoordinationDenialReason, CoordinationPermit,
    CoordinationPermitFields, CoordinationRegistration, CoordinationRevocation,
};
use rusqlite::{Connection, OpenFlags, OptionalExtension, TransactionBehavior, params};

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS coordinator_identity (
    singleton INTEGER PRIMARY KEY CHECK (singleton = 1),
    public_key TEXT NOT NULL
) STRICT;
CREATE TABLE IF NOT EXISTS deployment_identity (
    singleton INTEGER PRIMARY KEY CHECK (singleton = 1),
    ledger_id TEXT NOT NULL
) STRICT;
CREATE TABLE IF NOT EXISTS registrations (
    workspace_id TEXT NOT NULL,
    invite_id TEXT NOT NULL,
    registration_json TEXT NOT NULL,
    revoked INTEGER NOT NULL DEFAULT 0 CHECK (revoked IN (0, 1)),
    PRIMARY KEY (workspace_id, invite_id)
) STRICT;
CREATE TABLE IF NOT EXISTS redemptions (
    workspace_id TEXT NOT NULL,
    invite_id TEXT NOT NULL,
    request_id TEXT NOT NULL,
    claimant_device_id TEXT NOT NULL,
    slot INTEGER NOT NULL,
    permit_json TEXT NOT NULL,
    PRIMARY KEY (workspace_id, invite_id, request_id),
    UNIQUE (workspace_id, invite_id, claimant_device_id),
    UNIQUE (workspace_id, invite_id, slot),
    FOREIGN KEY (workspace_id, invite_id) REFERENCES registrations (workspace_id, invite_id)
) STRICT;";

#[derive(Debug, thiserror::Error)]
pub(crate) enum LedgerError {
    #[error("invalid request")]
    InvalidRequest,
    #[error("invalid proof")]
    InvalidProof,
    #[error("invitation is unknown")]
    NotFound,
    #[error("invitation has expired")]
    RegistrationExpired,
    #[error("invite redemption was denied")]
    Denied(Box<CoordinationDenial>),
    #[error("invitation data conflicts with a previous request")]
    Conflict,
    #[error("database belongs to a different coordinator key")]
    CoordinatorKeyMismatch,
    #[error("database does not match the pinned deployment ledger ID")]
    DeploymentLedgerMismatch,
    #[error("coordinator clock is unavailable")]
    Clock,
    #[error("could not access the coordinator database file")]
    Io(#[from] std::io::Error),
    #[error("coordinator database operation failed")]
    Database(#[from] rusqlite::Error),
    #[error("coordinator serialization failed")]
    Serialization(#[from] serde_json::Error),
}

pub(crate) struct Ledger {
    path: PathBuf,
    identity: DeviceIdentity,
    public_key: String,
    deployment_ledger_id: Option<String>,
}

impl Ledger {
    pub(crate) fn open(path: &Path, identity: DeviceIdentity) -> Result<Self, LedgerError> {
        let (ledger, mut connection) = Self::prepare_storage(path, identity, false)?;
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        ledger.install_schema(&transaction)?;
        transaction.commit()?;
        Ok(ledger)
    }

    pub(crate) fn initialize(path: &Path, identity: DeviceIdentity) -> Result<String, LedgerError> {
        let (ledger, mut connection) = Self::prepare_storage(path, identity, true)?;
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        ledger.install_schema(&transaction)?;
        transaction.execute(
            "INSERT INTO deployment_identity (singleton, ledger_id)
             VALUES (1, lower(hex(randomblob(16))))",
            [],
        )?;
        let ledger_id = Self::stored_deployment_ledger_id(&transaction)?;
        transaction.commit()?;
        Ok(ledger_id)
    }

    pub(crate) fn open_pinned(
        path: &Path,
        identity: DeviceIdentity,
        expected_ledger_id: String,
    ) -> Result<Self, LedgerError> {
        if expected_ledger_id.len() != 32
            || !expected_ledger_id
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
        {
            return Err(LedgerError::DeploymentLedgerMismatch);
        }
        let mut ledger = Self::new(path, identity);
        ledger.deployment_ledger_id = Some(expected_ledger_id);
        ledger.check_ready()?;
        Ok(ledger)
    }

    pub(crate) fn check_ready(&self) -> Result<(), LedgerError> {
        let connection = self.connect()?;
        connection.prepare(
            "SELECT registration_json, permit_json FROM registrations, redemptions LIMIT 0",
        )?;
        Ok(())
    }

    fn new(path: &Path, identity: DeviceIdentity) -> Self {
        Self {
            path: path.to_owned(),
            public_key: encode_hex(&identity.verifying_key_bytes()),
            identity,
            deployment_ledger_id: None,
        }
    }

    fn prepare_storage(
        path: &Path,
        identity: DeviceIdentity,
        create_new: bool,
    ) -> Result<(Self, Connection), LedgerError> {
        let mut options = OpenOptions::new();
        options
            .write(true)
            .create(true)
            .create_new(create_new)
            .truncate(false);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        options.open(path)?;
        let ledger = Self::new(path, identity);
        let connection = ledger.configured_connection()?;
        connection.pragma_update(None, "journal_mode", "WAL")?;
        Ok((ledger, connection))
    }

    fn install_schema(&self, connection: &Connection) -> Result<(), LedgerError> {
        connection.execute_batch(SCHEMA)?;
        connection.execute(
            "INSERT OR IGNORE INTO coordinator_identity (singleton, public_key) VALUES (1, ?1)",
            [&self.public_key],
        )?;
        self.verify_coordinator_key(connection)
    }

    fn verify_coordinator_key(&self, connection: &Connection) -> Result<(), LedgerError> {
        let stored_key: String = connection.query_row(
            "SELECT public_key FROM coordinator_identity WHERE singleton = 1",
            [],
            |row| row.get(0),
        )?;
        if stored_key == self.public_key {
            Ok(())
        } else {
            Err(LedgerError::CoordinatorKeyMismatch)
        }
    }

    fn stored_deployment_ledger_id(connection: &Connection) -> Result<String, LedgerError> {
        Ok(connection.query_row(
            "SELECT ledger_id FROM deployment_identity WHERE singleton = 1",
            [],
            |row| row.get(0),
        )?)
    }

    fn configured_connection(&self) -> Result<Connection, LedgerError> {
        let connection =
            Connection::open_with_flags(&self.path, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
        connection.busy_timeout(Duration::from_secs(3))?;
        connection.pragma_update(None, "foreign_keys", "ON")?;
        connection.pragma_update(None, "synchronous", "FULL")?;
        Ok(connection)
    }

    fn connect(&self) -> Result<Connection, LedgerError> {
        let connection = self.configured_connection()?;
        self.verify_coordinator_key(&connection)?;
        if let Some(expected) = &self.deployment_ledger_id
            && Self::stored_deployment_ledger_id(&connection)? != *expected
        {
            return Err(LedgerError::DeploymentLedgerMismatch);
        }
        Ok(connection)
    }

    pub(crate) fn register(
        &self,
        registration: &CoordinationRegistration,
    ) -> Result<(), LedgerError> {
        if !verify_coordination_registration(registration) {
            return Err(LedgerError::InvalidProof);
        }
        let fields = &registration.fields;
        if fields.coordinator_public_key != self.public_key {
            return Err(LedgerError::InvalidRequest);
        }
        let mut connection = self.connect()?;
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        if let Some((existing, _)) =
            get_registration(&transaction, &fields.workspace_id, &fields.invite_id)?
        {
            // Registration retries leave the existing expiry, claim count and revocation intact.
            return if existing.fields == *fields {
                Ok(())
            } else {
                Err(LedgerError::Conflict)
            };
        }
        if fields.expires_at_ms <= now_ms()? {
            return Err(LedgerError::RegistrationExpired);
        }
        transaction.execute(
            "INSERT INTO registrations (workspace_id, invite_id, registration_json) VALUES (?1, ?2, ?3)",
            params![fields.workspace_id, fields.invite_id, serde_json::to_string(registration)?],
        )?;
        transaction.commit()?;
        Ok(())
    }

    pub(crate) fn redeem(
        &self,
        claim: &CoordinationClaim,
    ) -> Result<CoordinationPermit, LedgerError> {
        self.redeem_with_clock(claim, now_ms)
    }

    fn redeem_with_clock(
        &self,
        claim: &CoordinationClaim,
        clock: impl FnOnce() -> Result<u64, LedgerError>,
    ) -> Result<CoordinationPermit, LedgerError> {
        let fields = &claim.fields;
        let mut connection = self.connect()?;
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (registration, revoked) =
            get_registration(&transaction, &fields.workspace_id, &fields.invite_id)?
                .ok_or(LedgerError::NotFound)?;
        if !verify_coordination_claim(&registration, claim) {
            return Err(LedgerError::InvalidProof);
        }
        if !valid_response_key(&fields.response_public_key) {
            return Err(LedgerError::InvalidRequest);
        }

        let previous: Option<String> = transaction
            .query_row(
                "SELECT permit_json FROM redemptions
             WHERE workspace_id = ?1 AND invite_id = ?2
               AND (request_id = ?3 OR claimant_device_id = ?4)",
                params![
                    fields.workspace_id,
                    fields.invite_id,
                    fields.request_id,
                    fields.claimant_device_id
                ],
                |row| row.get(0),
            )
            .optional()?;
        if let Some(permit_json) = previous {
            let permit: CoordinationPermit = serde_json::from_str(&permit_json)?;
            // An already-issued permit represents an earlier decision. An exact retry
            // cannot create a new redemption after expiry or a later revocation.
            return if permit.fields.claim == *fields {
                Ok(permit)
            } else {
                Err(LedgerError::Conflict)
            };
        }
        let decided_at_ms = clock()?;
        let denial_reason = if revoked {
            Some(CoordinationDenialReason::Revoked)
        } else if decided_at_ms >= registration.fields.expires_at_ms {
            Some(CoordinationDenialReason::Expired)
        } else {
            None
        };
        if let Some(reason) = denial_reason {
            return Err(self.signed_denial(fields, reason, decided_at_ms)?);
        }
        let used: u32 = transaction.query_row(
            "SELECT COUNT(*) FROM redemptions WHERE workspace_id = ?1 AND invite_id = ?2",
            params![fields.workspace_id, fields.invite_id],
            |row| row.get(0),
        )?;
        if used >= registration.fields.max_claims {
            return Err(self.signed_denial(
                fields,
                CoordinationDenialReason::Exhausted,
                decided_at_ms,
            )?);
        }

        let permit_fields = CoordinationPermitFields {
            claim: fields.clone(),
            slot: used + 1,
            redeemed_at_ms: decided_at_ms,
        };
        let permit = CoordinationPermit {
            coordinator_signature: encode_hex(
                &self.identity.sign_bytes(&permit_fields.signing_bytes()?),
            ),
            fields: permit_fields,
        };
        transaction.execute(
            "INSERT INTO redemptions (
                workspace_id, invite_id, request_id, claimant_device_id, slot, permit_json
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                fields.workspace_id,
                fields.invite_id,
                fields.request_id,
                fields.claimant_device_id,
                permit.fields.slot,
                serde_json::to_string(&permit)?,
            ],
        )?;
        transaction.commit()?;
        Ok(permit)
    }

    fn signed_denial(
        &self,
        claim: &CoordinationClaimFields,
        reason: CoordinationDenialReason,
        denied_at_ms: u64,
    ) -> Result<LedgerError, serde_json::Error> {
        let fields = CoordinationDenialFields {
            claim: claim.clone(),
            reason,
            denied_at_ms,
        };
        let coordinator_signature = encode_hex(&self.identity.sign_bytes(&fields.signing_bytes()?));
        Ok(LedgerError::Denied(Box::new(CoordinationDenial {
            kind: COORDINATION_DENIAL_KIND.to_owned(),
            schema_version: 1,
            fields,
            coordinator_signature,
        })))
    }

    pub(crate) fn revoke(&self, revocation: &CoordinationRevocation) -> Result<(), LedgerError> {
        let fields = &revocation.fields;
        let mut connection = self.connect()?;
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (registration, _) =
            get_registration(&transaction, &fields.workspace_id, &fields.invite_id)?
                .ok_or(LedgerError::NotFound)?;
        if !verify_coordination_revocation(&registration, revocation) {
            return Err(LedgerError::InvalidProof);
        }
        transaction.execute(
            "UPDATE registrations SET revoked = 1 WHERE workspace_id = ?1 AND invite_id = ?2",
            params![fields.workspace_id, fields.invite_id],
        )?;
        transaction.commit()?;
        Ok(())
    }
}

fn get_registration(
    connection: &Connection,
    workspace_id: &str,
    invite_id: &str,
) -> Result<Option<(CoordinationRegistration, bool)>, LedgerError> {
    let row: Option<(String, bool)> = connection.query_row(
        "SELECT registration_json, revoked FROM registrations WHERE workspace_id = ?1 AND invite_id = ?2",
        params![workspace_id, invite_id],
        |row| Ok((row.get(0)?, row.get(1)?)),
    ).optional()?;
    row.map(|(json, revoked)| Ok((serde_json::from_str(&json)?, revoked)))
        .transpose()
}

fn valid_response_key(encoded: &str) -> bool {
    // DH must be contributory before this claim can permanently consume a slot.
    // The fixed scalar is only a public validation probe, not a private key.
    let mut key = [0; 32];
    if encoded.len() != 64 {
        return false;
    }
    for (i, byte) in key.iter_mut().enumerate() {
        let Some(pair) = encoded.get(i * 2..i * 2 + 2) else {
            return false;
        };
        let Ok(decoded) = u8::from_str_radix(pair, 16) else {
            return false;
        };
        *byte = decoded;
    }
    x25519_dalek::x25519([42; 32], key) != [0; 32]
}

fn now_ms() -> Result<u64, LedgerError> {
    let elapsed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| LedgerError::Clock)?;
    elapsed
        .as_millis()
        .try_into()
        .map_err(|_| LedgerError::Clock)
}

pub(crate) fn encode_hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut encoded = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        encoded.push(char::from(DIGITS[usize::from(byte >> 4)]));
        encoded.push(char::from(DIGITS[usize::from(byte & 0x0f)]));
    }
    encoded
}

#[cfg(test)]
mod tests;
