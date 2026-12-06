use chaft_crypto::encode_length_prefixed_aad;
use chaft_types::{
    DeviceId, EVENT_AUTHOR_PUBLIC_KEY_MAX_BYTES, EVENT_SIGNATURE_MAX_BYTES, EventBody,
    MAX_SUPPORTED_SIGNABLE_EVENT_SCHEMA_VERSION, SIGNABLE_EVENT_SCHEMA_VERSION_V2, SignableEvent,
    SignedEvent, SignedTrustSnapshot, TrustSnapshot,
};
use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use getrandom::SysRng;
use rand_core::{Rng, UnwrapErr};
use zeroize::Zeroizing;

use crate::IdentityError;

const SIG_DOMAIN_TRUST_SNAPSHOT_V2: &[u8] = b"chaft:v2:trust_snapshot_sig";
const SIG_DOMAIN_DETACHED_V2: &[u8] = b"chaft:v2:detached_sig";

pub fn event_signing_bytes_v2(event: &SignableEvent) -> Vec<u8> {
    if event.schema_version == SIGNABLE_EVENT_SCHEMA_VERSION_V2 {
        event.signing_bytes()
    } else {
        event
            .clone()
            .with_schema_version(SIGNABLE_EVENT_SCHEMA_VERSION_V2)
            .signing_bytes()
    }
}

pub fn trust_snapshot_signing_bytes_v2(snapshot: &TrustSnapshot) -> Vec<u8> {
    let payload = snapshot.signing_bytes();
    encode_length_prefixed_aad(SIG_DOMAIN_TRUST_SNAPSHOT_V2, &[&payload])
}

pub fn detached_signing_bytes_v2(domain: &str, bytes: &[u8]) -> Vec<u8> {
    encode_length_prefixed_aad(SIG_DOMAIN_DETACHED_V2, &[domain.as_bytes(), bytes])
}

pub fn verify_event(
    event: &SignedEvent,
    verifying_key_bytes: &[u8; 32],
) -> Result<(), IdentityError> {
    if event.event.schema_version == 0
        || event.event.schema_version > MAX_SUPPORTED_SIGNABLE_EVENT_SCHEMA_VERSION
    {
        return Err(IdentityError::InvalidSignature);
    }
    verify_raw_signature(
        verifying_key_bytes,
        &event.event.signing_bytes(),
        &event.signature,
    )
}

pub fn verify_event_v2(
    event: &SignedEvent,
    verifying_key_bytes: &[u8; 32],
) -> Result<(), IdentityError> {
    if event.event.schema_version != SIGNABLE_EVENT_SCHEMA_VERSION_V2 {
        return Err(IdentityError::InvalidSignature);
    }
    verify_raw_signature(
        verifying_key_bytes,
        &event.event.signing_bytes(),
        &event.signature,
    )
}

pub fn verify_event_v1_or_v2(
    event: &SignedEvent,
    verifying_key_bytes: &[u8; 32],
) -> Result<(), IdentityError> {
    verify_event_v2(event, verifying_key_bytes)
        .or_else(|_| verify_event(event, verifying_key_bytes))
}

pub fn verify_detached_signature(
    verifying_key_bytes: &[u8; 32],
    bytes: &[u8],
    signature_bytes: &[u8],
) -> Result<(), IdentityError> {
    if signature_bytes.len() != 64 {
        return Err(IdentityError::InvalidSignature);
    }
    verify_raw_signature(verifying_key_bytes, bytes, signature_bytes)
}

pub fn verify_detached_signature_v2(
    verifying_key_bytes: &[u8; 32],
    domain: &str,
    bytes: &[u8],
    signature_bytes: &[u8],
) -> Result<(), IdentityError> {
    if signature_bytes.len() != 64 {
        return Err(IdentityError::InvalidSignature);
    }
    let message = detached_signing_bytes_v2(domain, bytes);
    verify_raw_signature(verifying_key_bytes, &message, signature_bytes)
}

pub fn verify_device_detached_signature(
    device_id: &DeviceId,
    verifying_key_bytes: &[u8; 32],
    bytes: &[u8],
    signature_bytes: &[u8],
) -> Result<(), IdentityError> {
    if DeviceId::from_public_key_bytes(verifying_key_bytes) != *device_id {
        return Err(IdentityError::DeviceIdMismatch);
    }
    verify_detached_signature(verifying_key_bytes, bytes, signature_bytes)
}

pub fn verify_device_detached_signature_v2(
    device_id: &DeviceId,
    verifying_key_bytes: &[u8; 32],
    domain: &str,
    bytes: &[u8],
    signature_bytes: &[u8],
) -> Result<(), IdentityError> {
    if DeviceId::from_public_key_bytes(verifying_key_bytes) != *device_id {
        return Err(IdentityError::DeviceIdMismatch);
    }
    verify_detached_signature_v2(verifying_key_bytes, domain, bytes, signature_bytes)
}

pub fn verify_self_contained_event(event: &SignedEvent) -> Result<(), IdentityError> {
    let verifying_key_bytes = extract_and_check_self_contained_event_headers(event)?;
    verify_event(event, &verifying_key_bytes)
}

pub fn verify_self_contained_event_v2(event: &SignedEvent) -> Result<(), IdentityError> {
    let verifying_key_bytes = extract_and_check_self_contained_event_headers(event)?;
    verify_event_v2(event, &verifying_key_bytes)
}

pub fn verify_self_contained_trust_snapshot(
    snapshot: &SignedTrustSnapshot,
) -> Result<(), IdentityError> {
    let verifying_key_bytes = extract_and_check_trust_snapshot_headers(snapshot, false)?;
    verify_raw_signature(
        &verifying_key_bytes,
        &snapshot.snapshot.signing_bytes(),
        &snapshot.signature,
    )
}

pub fn verify_self_contained_trust_snapshot_v2(
    snapshot: &SignedTrustSnapshot,
) -> Result<(), IdentityError> {
    let verifying_key_bytes = extract_and_check_trust_snapshot_headers(snapshot, true)?;
    verify_raw_signature(
        &verifying_key_bytes,
        &trust_snapshot_signing_bytes_v2(&snapshot.snapshot),
        &snapshot.signature,
    )
}

fn verify_raw_signature(
    verifying_key_bytes: &[u8; 32],
    message: &[u8],
    signature_bytes: &[u8],
) -> Result<(), IdentityError> {
    validate_signature_len(signature_bytes)?;
    let verifying_key = VerifyingKey::from_bytes(verifying_key_bytes)
        .map_err(|_| IdentityError::InvalidVerifyingKey)?;
    let signature =
        Signature::from_slice(signature_bytes).map_err(|_| IdentityError::InvalidSignature)?;

    verifying_key
        .verify_strict(message, &signature)
        .map_err(|_| IdentityError::InvalidSignature)
}

fn extract_and_check_self_contained_event_headers(
    event: &SignedEvent,
) -> Result<[u8; 32], IdentityError> {
    validate_author_public_key_len(&event.author_public_key)?;
    validate_signature_len(&event.signature)?;
    let verifying_key_bytes: [u8; 32] = event
        .author_public_key
        .as_slice()
        .try_into()
        .map_err(|_| IdentityError::InvalidVerifyingKey)?;
    let derived_device_id = DeviceId::from_public_key_bytes(&verifying_key_bytes);
    if derived_device_id != event.event.author_device_id {
        return Err(IdentityError::DeviceIdMismatch);
    }
    let canonical_event_id = SignedEvent::from_author_signature(
        event.event.clone(),
        event.author_public_key.clone(),
        event.signature.clone(),
    )
    .event_id;
    if canonical_event_id != event.event_id {
        return Err(IdentityError::EventIdMismatch);
    }
    Ok(verifying_key_bytes)
}

fn extract_and_check_trust_snapshot_headers(
    snapshot: &SignedTrustSnapshot,
    allow_v2_root: bool,
) -> Result<[u8; 32], IdentityError> {
    validate_trust_snapshot_root_inner(&snapshot.snapshot, &snapshot.root_event, allow_v2_root)?;
    validate_author_public_key_len(&snapshot.author_public_key)?;
    validate_signature_len(&snapshot.signature)?;
    let verifying_key_bytes: [u8; 32] = snapshot
        .author_public_key
        .as_slice()
        .try_into()
        .map_err(|_| IdentityError::InvalidVerifyingKey)?;
    let derived_device_id = DeviceId::from_public_key_bytes(&verifying_key_bytes);
    if derived_device_id != snapshot.snapshot.root_author_device_id {
        return Err(IdentityError::TrustSnapshotSignerMismatch);
    }
    if snapshot.root_event.author_public_key != snapshot.author_public_key {
        return Err(IdentityError::TrustSnapshotSignerMismatch);
    }
    Ok(verifying_key_bytes)
}

fn validate_author_public_key_len(bytes: &[u8]) -> Result<(), IdentityError> {
    if bytes.len() > EVENT_AUTHOR_PUBLIC_KEY_MAX_BYTES {
        return Err(IdentityError::InvalidVerifyingKey);
    }
    Ok(())
}

fn validate_signature_len(bytes: &[u8]) -> Result<(), IdentityError> {
    if bytes.len() > EVENT_SIGNATURE_MAX_BYTES {
        return Err(IdentityError::InvalidSignature);
    }
    Ok(())
}

pub(crate) fn validate_trust_snapshot_root(
    snapshot: &TrustSnapshot,
    root_event: &SignedEvent,
) -> Result<(), IdentityError> {
    validate_trust_snapshot_root_inner(snapshot, root_event, false)
}

pub(crate) fn validate_trust_snapshot_root_v2(
    snapshot: &TrustSnapshot,
    root_event: &SignedEvent,
) -> Result<(), IdentityError> {
    validate_trust_snapshot_root_inner(snapshot, root_event, true)
}

fn validate_trust_snapshot_root_inner(
    snapshot: &TrustSnapshot,
    root_event: &SignedEvent,
    allow_v2_root: bool,
) -> Result<(), IdentityError> {
    if allow_v2_root {
        verify_self_contained_event_v2(root_event)
            .or_else(|_| verify_self_contained_event(root_event))?;
    } else {
        verify_self_contained_event(root_event)?;
    }
    if snapshot.schema_version != 1
        || root_event.event_id != snapshot.root_event_id
        || root_event.event.workspace_id != snapshot.workspace_id
        || root_event.event.author_device_id != snapshot.root_author_device_id
        || !matches!(root_event.event.body, EventBody::WorkspaceCreated { .. })
    {
        return Err(IdentityError::InvalidTrustSnapshotRoot);
    }
    Ok(())
}

pub fn generate_ed25519_keypair() -> (Zeroizing<[u8; 32]>, [u8; 32]) {
    let mut seed = Zeroizing::new([0u8; 32]);
    UnwrapErr(SysRng).fill_bytes(&mut *seed);
    let public_key = ed25519_verifying_key_from_seed(&seed);
    (seed, public_key)
}

pub fn ed25519_verifying_key_from_seed(seed: &[u8; 32]) -> [u8; 32] {
    SigningKey::from_bytes(seed).verifying_key().to_bytes()
}

pub fn sign_raw_ed25519(seed: &[u8; 32], message: &[u8]) -> [u8; 64] {
    SigningKey::from_bytes(seed).sign(message).to_bytes()
}

pub fn verify_raw_ed25519_strict(
    verifying_key_bytes: &[u8; 32],
    message: &[u8],
    signature_bytes: &[u8; 64],
) -> Result<(), IdentityError> {
    let key = VerifyingKey::from_bytes(verifying_key_bytes)
        .map_err(|_| IdentityError::InvalidVerifyingKey)?;
    let signature = Signature::from_bytes(signature_bytes);
    key.verify_strict(message, &signature)
        .map_err(|_| IdentityError::InvalidSignature)
}
