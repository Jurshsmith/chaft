use std::{
    path::PathBuf,
    sync::{Arc, Barrier},
    thread,
};

use anyhow::Context;
use chaft_identity::{
    InvitationCapability, verify_coordination_denial, verify_coordination_permit,
};
use chaft_types::{
    CoordinationClaimFields, CoordinationRegistrationFields, CoordinationRevocationFields,
};
use tempfile::TempDir;

use super::*;

struct Fixture {
    _directory: TempDir,
    path: PathBuf,
    coordinator: DeviceIdentity,
    issuer: DeviceIdentity,
    capability: InvitationCapability,
}

impl Fixture {
    fn new() -> anyhow::Result<Self> {
        let directory = tempfile::tempdir()?;
        Ok(Self {
            path: directory.path().join("redemptions.sqlite"),
            _directory: directory,
            coordinator: DeviceIdentity::generate(),
            issuer: DeviceIdentity::generate(),
            capability: InvitationCapability::generate(),
        })
    }

    fn open(&self) -> Result<Ledger, LedgerError> {
        Ledger::open(&self.path, self.coordinator.clone())
    }

    fn registration(
        &self,
        max_claims: u32,
        expires_at_ms: u64,
    ) -> anyhow::Result<CoordinationRegistration> {
        let fields = CoordinationRegistrationFields {
            workspace_id: "workspace-coordination".into(),
            invite_id: "inv_example".into(),
            issuer_device_id: self.issuer.device_id().0.clone(),
            issuer_public_key: encode_hex(&self.issuer.verifying_key_bytes()),
            capability_public_key: encode_hex(&self.capability.verifying_key_bytes()),
            coordinator_public_key: encode_hex(&self.coordinator.verifying_key_bytes()),
            coordinator_url: "http://127.0.0.1:8787".into(),
            max_claims,
            expires_at_ms,
        };
        Ok(CoordinationRegistration {
            issuer_signature: encode_hex(&self.issuer.sign_bytes(&fields.signing_bytes()?)),
            fields,
        })
    }

    fn future_registration(&self, max_claims: u32) -> anyhow::Result<CoordinationRegistration> {
        self.registration(max_claims, now_ms()? + 60_000)
    }

    fn claim(
        &self,
        claimant: &DeviceIdentity,
        request_id: &str,
    ) -> anyhow::Result<CoordinationClaim> {
        self.sign_claim(
            claimant,
            CoordinationClaimFields {
                workspace_id: "workspace-coordination".into(),
                invite_id: "inv_example".into(),
                request_id: request_id.into(),
                claimant_device_id: claimant.device_id().0.clone(),
                claimant_public_key: encode_hex(&claimant.verifying_key_bytes()),
                response_public_key: encode_hex(&x25519_dalek::x25519(
                    [43; 32],
                    x25519_dalek::X25519_BASEPOINT_BYTES,
                )),
                request_digest: "a4".repeat(32),
            },
        )
    }

    fn sign_claim(
        &self,
        signer: &DeviceIdentity,
        fields: CoordinationClaimFields,
    ) -> anyhow::Result<CoordinationClaim> {
        let message = fields.signing_bytes()?;
        Ok(CoordinationClaim {
            device_signature: encode_hex(&signer.sign_bytes(&message)),
            capability_signature: encode_hex(&self.capability.sign(&message)),
            fields,
        })
    }

    fn revocation(&self, issuer: &DeviceIdentity) -> anyhow::Result<CoordinationRevocation> {
        let fields = CoordinationRevocationFields {
            workspace_id: "workspace-coordination".into(),
            invite_id: "inv_example".into(),
            issuer_device_id: issuer.device_id().0.clone(),
        };
        Ok(CoordinationRevocation {
            issuer_signature: encode_hex(&issuer.sign_bytes(&fields.signing_bytes()?)),
            fields,
        })
    }
}

#[test]
fn concurrent_distinct_claimants_get_one_use_and_exact_retry_survives_reopen() -> anyhow::Result<()>
{
    let fixture = Fixture::new()?;
    let registration = fixture.future_registration(1)?;
    let ledger_1 = fixture.open()?;
    let ledger_2 = fixture.open()?;
    ledger_1.register(&registration)?;
    let first_claim = fixture.claim(&DeviceIdentity::generate(), "req_first")?;
    let second_claim = fixture.claim(&DeviceIdentity::generate(), "req_second")?;
    let ready = Arc::new(Barrier::new(3));
    let threads = [(ledger_1, first_claim), (ledger_2, second_claim)].map(|(ledger, claim)| {
        let ready = ready.clone();
        thread::spawn(move || {
            ready.wait();
            let permit = ledger.redeem(&claim);
            (claim, permit)
        })
    });
    ready.wait();

    let mut winner = None;
    let mut rejected = 0;
    for thread in threads {
        let (claim, permit) = thread
            .join()
            .map_err(|_| anyhow::anyhow!("redemption thread stopped"))?;
        match permit {
            Ok(permit) => {
                assert!(winner.is_none());
                winner = Some((claim, permit));
            }
            Err(LedgerError::Denied(denial)) => {
                assert_eq!(denial.fields.reason, CoordinationDenialReason::Exhausted);
                assert!(verify_coordination_denial(&registration, &claim, &denial));
                rejected += 1;
            }
            Err(error) => return Err(error.into()),
        }
    }
    assert_eq!(rejected, 1);
    let (claim, permit) = winner.context("one claim must be accepted")?;
    assert_eq!(permit.fields.slot, 1);
    assert!(verify_coordination_permit(&registration, &claim, &permit));
    assert_eq!(fixture.open()?.redeem(&claim)?, permit);
    assert!(matches!(
        Ledger::open(&fixture.path, DeviceIdentity::generate()),
        Err(LedgerError::CoordinatorKeyMismatch)
    ));
    Ok(())
}

#[test]
fn a_request_or_claimant_cannot_consume_a_second_slot() -> anyhow::Result<()> {
    let fixture = Fixture::new()?;
    let ledger = fixture.open()?;
    let registration = fixture.future_registration(2)?;
    ledger.register(&registration)?;
    let first_claimant = DeviceIdentity::generate();
    let second_claimant = DeviceIdentity::generate();
    let first = fixture.claim(&first_claimant, "req_first")?;
    let permit = ledger.redeem(&first)?;
    assert_eq!(ledger.redeem(&first)?, permit);

    let mut changed = first.fields;
    changed.request_digest = "a5".repeat(32);
    assert!(matches!(
        ledger.redeem(&fixture.sign_claim(&first_claimant, changed)?),
        Err(LedgerError::Conflict)
    ));
    for claim in [
        fixture.claim(&first_claimant, "req_second")?,
        fixture.claim(&second_claimant, "req_first")?,
    ] {
        assert!(matches!(ledger.redeem(&claim), Err(LedgerError::Conflict)));
    }
    let second = fixture.claim(&second_claimant, "req_second")?;
    assert_eq!(ledger.redeem(&second)?.fields.slot, 2);
    Ok(())
}

#[test]
fn only_the_registered_issuer_can_revoke_and_register_retries_cannot_clear_revocation()
-> anyhow::Result<()> {
    let fixture = Fixture::new()?;
    let ledger = fixture.open()?;
    let registration = fixture.future_registration(2)?;
    ledger.register(&registration)?;
    let claim = fixture.claim(&DeviceIdentity::generate(), "req_first")?;
    let permit = ledger.redeem(&claim)?;

    assert!(matches!(
        ledger.revoke(&fixture.revocation(&DeviceIdentity::generate())?),
        Err(LedgerError::InvalidProof)
    ));
    let revoke = fixture.revocation(&fixture.issuer)?;
    ledger.revoke(&revoke)?;
    drop(ledger);

    let ledger = fixture.open()?;
    ledger.revoke(&revoke)?;
    ledger.register(&registration)?;
    assert_eq!(ledger.redeem(&claim)?, permit);
    let conflicting = fixture.registration(3, registration.fields.expires_at_ms)?;
    assert!(matches!(
        ledger.register(&conflicting),
        Err(LedgerError::Conflict)
    ));
    let late = fixture.claim(&DeviceIdentity::generate(), "req_late")?;
    let Err(LedgerError::Denied(denial)) = ledger.redeem(&late) else {
        anyhow::bail!("revoked claim expected a signed denial");
    };
    assert_eq!(denial.fields.reason, CoordinationDenialReason::Revoked);
    assert!(verify_coordination_denial(&registration, &late, &denial));
    assert!(!verify_coordination_denial(&registration, &claim, &denial));
    Ok(())
}

#[test]
fn exact_expiry_boundary_and_invalid_claims_leave_slots_untouched() -> anyhow::Result<()> {
    let fixture = Fixture::new()?;
    let ledger = fixture.open()?;
    let expires = now_ms()? + 60_000;
    let expired = fixture.registration(1, expires - 120_000)?;
    assert!(matches!(
        ledger.register(&expired),
        Err(LedgerError::RegistrationExpired)
    ));
    let registration = fixture.registration(1, expires)?;
    ledger.register(&registration)?;
    let claimant = DeviceIdentity::generate();
    let valid = fixture.claim(&claimant, "req_first")?;
    let Err(LedgerError::Denied(denial)) = ledger.redeem_with_clock(&valid, || Ok(expires)) else {
        anyhow::bail!("expired claim expected a signed denial");
    };
    assert_eq!(denial.fields.reason, CoordinationDenialReason::Expired);
    assert_eq!(denial.fields.denied_at_ms, expires);
    assert!(verify_coordination_denial(&registration, &valid, &denial));

    let mut tampered = denial.as_ref().clone();
    tampered.fields.reason = CoordinationDenialReason::Revoked;
    assert!(!verify_coordination_denial(
        &registration,
        &valid,
        &tampered
    ));

    let mut wrong_signature = valid.clone();
    wrong_signature.capability_signature = "11".repeat(64);
    assert!(matches!(
        ledger.redeem_with_clock(&wrong_signature, || Ok(expires)),
        Err(LedgerError::InvalidProof)
    ));

    let mut degenerate = valid.fields.clone();
    degenerate.response_public_key = "00".repeat(32);
    let degenerate = fixture.sign_claim(&claimant, degenerate)?;
    assert!(matches!(
        ledger.redeem(&degenerate),
        Err(LedgerError::InvalidRequest)
    ));

    let permit = ledger.redeem_with_clock(&valid, || Ok(expires - 1))?;
    assert_eq!(permit.fields.slot, 1);
    assert_eq!(ledger.redeem_with_clock(&valid, || Ok(expires))?, permit);
    Ok(())
}

#[test]
fn rejects_authenticated_registration_for_a_different_coordinator() -> anyhow::Result<()> {
    let fixture = Fixture::new()?;
    let ledger = fixture.open()?;
    let mut registration = fixture.future_registration(1)?;
    registration.fields.coordinator_public_key =
        encode_hex(&DeviceIdentity::generate().verifying_key_bytes());
    registration.issuer_signature = encode_hex(
        &fixture
            .issuer
            .sign_bytes(&registration.fields.signing_bytes()?),
    );
    assert!(matches!(
        ledger.register(&registration),
        Err(LedgerError::InvalidRequest)
    ));
    Ok(())
}

#[test]
fn production_requires_the_initialized_volume_and_its_original_signing_key() -> anyhow::Result<()> {
    let fixture = Fixture::new()?;
    let invented_id = "ab".repeat(16);
    assert!(
        Ledger::open_pinned(
            &fixture.path,
            fixture.coordinator.clone(),
            invented_id.clone()
        )
        .is_err()
    );
    assert!(!fixture.path.exists());

    let empty = fixture.path.with_file_name("empty.sqlite");
    std::fs::File::create_new(&empty)?;
    assert!(Ledger::open_pinned(&empty, fixture.coordinator.clone(), invented_id).is_err());
    assert!(Ledger::initialize(&empty, fixture.coordinator.clone()).is_err());
    assert_eq!(std::fs::metadata(&empty)?.len(), 0);

    let ledger_id = Ledger::initialize(&fixture.path, fixture.coordinator.clone())?;
    assert!(Ledger::initialize(&fixture.path, fixture.coordinator.clone()).is_err());
    assert!(matches!(
        Ledger::open_pinned(&fixture.path, DeviceIdentity::generate(), ledger_id.clone()),
        Err(LedgerError::CoordinatorKeyMismatch)
    ));
    let ledger = Ledger::open_pinned(
        &fixture.path,
        fixture.coordinator.clone(),
        ledger_id.clone(),
    )?;
    ledger.check_ready()?;

    let registration = fixture.future_registration(1)?;
    ledger.register(&registration)?;
    let claim = fixture.claim(&DeviceIdentity::generate(), "req_first")?;
    let permit = ledger.redeem(&claim)?;

    let different_path = fixture.path.with_file_name("other.sqlite");
    let different_id = Ledger::initialize(&different_path, fixture.coordinator.clone())?;
    assert_ne!(different_id, ledger_id);
    assert!(matches!(
        Ledger::open_pinned(
            &different_path,
            fixture.coordinator.clone(),
            ledger_id.clone()
        ),
        Err(LedgerError::DeploymentLedgerMismatch)
    ));
    assert_eq!(
        Ledger::open_pinned(&fixture.path, fixture.coordinator.clone(), ledger_id)?
            .redeem(&claim)?,
        permit,
    );
    Ok(())
}

#[tokio::test]
async fn serves_the_signed_protocol_and_limits_request_bodies() -> anyhow::Result<()> {
    use hyper::StatusCode;
    use serde::Serialize;
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::{TcpListener, TcpStream},
    };

    async fn post(
        address: std::net::SocketAddr,
        path: &str,
        bytes: &[u8],
    ) -> anyhow::Result<(StatusCode, serde_json::Value)> {
        let mut stream = TcpStream::connect(address).await?;
        let headers = format!(
            "POST {path} HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n",
            bytes.len()
        );
        stream.write_all(headers.as_bytes()).await?;
        stream.write_all(bytes).await?;
        let mut response = String::new();
        stream.read_to_string(&mut response).await?;
        let (headers, body) = response
            .split_once("\r\n\r\n")
            .context("HTTP response expected")?;
        let code = headers
            .split_whitespace()
            .nth(1)
            .context("response status expected")?;
        Ok((
            StatusCode::from_bytes(code.as_bytes())?,
            serde_json::from_str(body)?,
        ))
    }

    async fn post_json(
        address: std::net::SocketAddr,
        path: &str,
        value: &impl Serialize,
    ) -> anyhow::Result<(StatusCode, serde_json::Value)> {
        post(address, path, &serde_json::to_vec(value)?).await
    }

    let fixture = Fixture::new()?;
    let registration = fixture.future_registration(1)?;
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let address = listener.local_addr()?;
    let server = tokio::spawn(crate::http::serve(listener, Arc::new(fixture.open()?)));
    let mut health = TcpStream::connect(address).await?;
    health
        .write_all(b"GET /healthz HTTP/1.1\r\nHost: localhost\r\n\r\n")
        .await?;
    let mut health_response = String::new();
    health.read_to_string(&mut health_response).await?;
    let (headers, body) = health_response
        .split_once("\r\n\r\n")
        .context("health response expected")?;
    assert!(headers.starts_with("HTTP/1.1 200 OK"));
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(body)?,
        serde_json::json!({"ok": true})
    );

    let expired = fixture.registration(1, now_ms()?.saturating_sub(1))?;
    let (status, body) = post_json(address, "/v1/register", &expired).await?;
    assert_eq!(status, StatusCode::GONE);
    assert_eq!(body, serde_json::json!({"error": "invite_expired"}));

    let (status, body) = post_json(address, "/v1/register", &registration).await?;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, serde_json::json!({"ok": true}));

    let claim = fixture.claim(&DeviceIdentity::generate(), "req_first")?;
    let (status, body) = post_json(address, "/v1/redeem", &claim).await?;
    assert_eq!(status, StatusCode::OK);
    let permit: CoordinationPermit = serde_json::from_value(body)?;
    assert!(verify_coordination_permit(&registration, &claim, &permit));

    let fresh_claim = fixture.claim(&DeviceIdentity::generate(), "req_fresh")?;
    let (status, body) = post_json(address, "/v1/redeem", &fresh_claim).await?;
    assert_eq!(status, StatusCode::CONFLICT);
    let denial: CoordinationDenial = serde_json::from_value(body)?;
    assert_eq!(denial.fields.reason, CoordinationDenialReason::Exhausted);
    assert!(verify_coordination_denial(
        &registration,
        &fresh_claim,
        &denial
    ));

    let mut forged = fresh_claim.clone();
    forged.device_signature = "11".repeat(64);
    let (status, body) = post_json(address, "/v1/redeem", &forged).await?;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body, serde_json::json!({"error": "invalid_proof"}));

    let (status, body) =
        post_json(address, "/v1/revoke", &fixture.revocation(&fixture.issuer)?).await?;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, serde_json::json!({"ok": true}));
    let (status, body) = post_json(address, "/v1/redeem", &fresh_claim).await?;
    assert_eq!(status, StatusCode::GONE);
    let denial: CoordinationDenial = serde_json::from_value(body)?;
    assert_eq!(denial.fields.reason, CoordinationDenialReason::Revoked);
    assert!(verify_coordination_denial(
        &registration,
        &fresh_claim,
        &denial
    ));

    let (status, body) = post_json(address, "/v1/redeem", &forged).await?;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body, serde_json::json!({"error": "invalid_proof"}));

    let (status, body) = post_json(address, "/v1/redeem", &claim).await?;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(serde_json::from_value::<CoordinationPermit>(body)?, permit);

    let (status, body) = post(address, "/v1/redeem", b"[").await?;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["error"], "invalid_json");
    let (status, body) = post(address, "/v1/redeem", &vec![b'x'; 16 * 1024 + 1]).await?;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(body["error"], "body_too_large");
    server.abort();
    Ok(())
}
