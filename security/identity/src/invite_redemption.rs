use chaft_types::{
    COORDINATION_DENIAL_KIND, CoordinationAdmission, CoordinationClaim, CoordinationDenial,
    CoordinationDenialReason, CoordinationPermit, CoordinationRegistration, CoordinationRevocation,
    DeviceId, WORKSPACE_INVITE_MAX_CLAIMS, validate_device_id_str, validate_workspace_id_str,
};

use crate::{verify_detached_signature, verify_device_detached_signature};

fn decode_hex<const N: usize>(value: &str) -> Option<[u8; N]> {
    if value.len() != 2 * N {
        return None;
    }
    let nibble = |byte: u8| match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        _ => None,
    };
    let mut decoded = [0; N];
    for (destination, pair) in decoded.iter_mut().zip(value.as_bytes().chunks_exact(2)) {
        *destination = (nibble(pair[0])? << 4) | nibble(pair[1])?;
    }
    Some(decoded)
}

fn valid_invite_field(value: &str, prefix: &str) -> bool {
    value.starts_with(prefix)
        && value.len() > prefix.len()
        && value.len() <= 128
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
}

pub fn verify_coordination_registration(registration: &CoordinationRegistration) -> bool {
    let fields = &registration.fields;
    let (Some(issuer_key), Some(signature), Ok(message)) = (
        decode_hex::<32>(&fields.issuer_public_key),
        decode_hex::<64>(&registration.issuer_signature),
        fields.signing_bytes(),
    ) else {
        return false;
    };
    validate_workspace_id_str(&fields.workspace_id).is_ok()
        && validate_device_id_str(&fields.issuer_device_id).is_ok()
        && valid_invite_field(&fields.invite_id, "inv_")
        && (1..=WORKSPACE_INVITE_MAX_CLAIMS).contains(&fields.max_claims)
        && fields.expires_at_ms > 0
        && decode_hex::<32>(&fields.capability_public_key).is_some()
        && decode_hex::<32>(&fields.coordinator_public_key).is_some()
        && verify_device_detached_signature(
            &DeviceId(fields.issuer_device_id.clone()),
            &issuer_key,
            &message,
            &signature,
        )
        .is_ok()
}

pub fn verify_coordination_claim(
    registration: &CoordinationRegistration,
    claim: &CoordinationClaim,
) -> bool {
    let fields = &claim.fields;
    let (
        Some(claimant_key),
        Some(device_signature),
        Some(capability_key),
        Some(capability_signature),
        Ok(message),
    ) = (
        decode_hex::<32>(&fields.claimant_public_key),
        decode_hex::<64>(&claim.device_signature),
        decode_hex::<32>(&registration.fields.capability_public_key),
        decode_hex::<64>(&claim.capability_signature),
        fields.signing_bytes(),
    )
    else {
        return false;
    };
    fields.workspace_id == registration.fields.workspace_id
        && fields.invite_id == registration.fields.invite_id
        && validate_device_id_str(&fields.claimant_device_id).is_ok()
        && valid_invite_field(&fields.request_id, "req_")
        && decode_hex::<32>(&fields.response_public_key).is_some()
        && decode_hex::<32>(&fields.request_digest).is_some()
        && verify_device_detached_signature(
            &DeviceId(fields.claimant_device_id.clone()),
            &claimant_key,
            &message,
            &device_signature,
        )
        .is_ok()
        && verify_detached_signature(&capability_key, &message, &capability_signature).is_ok()
}

pub fn verify_coordination_permit(
    registration: &CoordinationRegistration,
    claim: &CoordinationClaim,
    permit: &CoordinationPermit,
) -> bool {
    let fields = &permit.fields;
    let (Some(coordinator_key), Some(signature), Ok(message)) = (
        decode_hex::<32>(&registration.fields.coordinator_public_key),
        decode_hex::<64>(&permit.coordinator_signature),
        fields.signing_bytes(),
    ) else {
        return false;
    };
    fields.claim == claim.fields
        && (1..=registration.fields.max_claims).contains(&fields.slot)
        && fields.redeemed_at_ms > 0
        && fields.redeemed_at_ms < registration.fields.expires_at_ms
        && verify_detached_signature(&coordinator_key, &message, &signature).is_ok()
}

pub fn verify_coordination_admission(admission: &CoordinationAdmission) -> bool {
    verify_coordination_registration(&admission.registration)
        && verify_coordination_claim(&admission.registration, &admission.claim)
        && verify_coordination_permit(&admission.registration, &admission.claim, &admission.permit)
}

pub fn verify_coordination_revocation(
    registration: &CoordinationRegistration,
    revocation: &CoordinationRevocation,
) -> bool {
    let fields = &revocation.fields;
    let (Some(issuer_key), Some(signature), Ok(message)) = (
        decode_hex::<32>(&registration.fields.issuer_public_key),
        decode_hex::<64>(&revocation.issuer_signature),
        fields.signing_bytes(),
    ) else {
        return false;
    };
    fields.workspace_id == registration.fields.workspace_id
        && fields.invite_id == registration.fields.invite_id
        && fields.issuer_device_id == registration.fields.issuer_device_id
        && verify_device_detached_signature(
            &DeviceId(fields.issuer_device_id.clone()),
            &issuer_key,
            &message,
            &signature,
        )
        .is_ok()
}

pub fn verify_coordination_denial(
    registration: &CoordinationRegistration,
    claim: &CoordinationClaim,
    denial: &CoordinationDenial,
) -> bool {
    let fields = &denial.fields;
    let (Some(coordinator_key), Some(signature), Ok(message)) = (
        decode_hex::<32>(&registration.fields.coordinator_public_key),
        decode_hex::<64>(&denial.coordinator_signature),
        fields.signing_bytes(),
    ) else {
        return false;
    };
    denial.kind == COORDINATION_DENIAL_KIND
        && denial.schema_version == 1
        && fields.claim == claim.fields
        && fields.claim.workspace_id == registration.fields.workspace_id
        && fields.claim.invite_id == registration.fields.invite_id
        && fields.denied_at_ms > 0
        && (fields.reason != CoordinationDenialReason::Expired
            || fields.denied_at_ms >= registration.fields.expires_at_ms)
        && verify_detached_signature(&coordinator_key, &message, &signature).is_ok()
}
