use chaft_crypto::validate_ed25519_verifying_key;
use chaft_types::{DeviceId, PeerInviteClaim};

use crate::{verify_detached_signature, verify_device_detached_signature};

fn decode_lower_hex<const SIZE: usize>(input: &str) -> Option<[u8; SIZE]> {
    fn nibble(byte: u8) -> Option<u8> {
        match byte {
            b'0'..=b'9' => Some(byte - b'0'),
            b'a'..=b'f' => Some(byte - b'a' + 10),
            _ => None,
        }
    }

    if input.len() != 2 * SIZE {
        return None;
    }
    let mut decoded = [0; SIZE];
    for (out, pair) in decoded.iter_mut().zip(input.as_bytes().chunks_exact(2)) {
        *out = nibble(pair[0])? << 4 | nibble(pair[1])?;
    }
    Some(decoded)
}

pub fn validate_peer_invite_capability_key(capability_public_key: &str) -> bool {
    decode_lower_hex::<32>(capability_public_key)
        .is_some_and(|key| validate_ed25519_verifying_key(&key).is_ok())
}

pub fn verify_peer_invite_claim(capability_public_key: &str, claim: &PeerInviteClaim) -> bool {
    let fields = &claim.fields;
    let (
        Some(capability_key),
        Some(device_key),
        Some(response_key),
        Some(device_signature),
        Some(capability_signature),
        Ok(message),
    ) = (
        decode_lower_hex::<32>(capability_public_key),
        decode_lower_hex::<32>(&fields.claimant_public_key),
        decode_lower_hex::<32>(&fields.response_public_key),
        decode_lower_hex::<64>(&claim.device_signature),
        decode_lower_hex::<64>(&claim.capability_signature),
        fields.signing_bytes(),
    )
    else {
        return false;
    };
    response_key != [0; 32]
        && decode_lower_hex::<32>(&fields.request_digest).is_some()
        && verify_device_detached_signature(
            &DeviceId(fields.claimant_device_id.clone()),
            &device_key,
            &message,
            &device_signature,
        )
        .is_ok()
        && verify_detached_signature(&capability_key, &message, &capability_signature).is_ok()
}
