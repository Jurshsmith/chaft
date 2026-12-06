use chaft_types::{
    ChannelId, DeviceId, EVENT_PARENTS_MAX_COUNT, EVENT_V2_SIGNING_DOMAIN, EventBody, EventId,
    HybridTimestamp, MAX_SUPPORTED_SIGNABLE_EVENT_SCHEMA_VERSION,
    SIGNABLE_EVENT_SCHEMA_VERSION_V2, SignableEvent, SignedEvent, WorkspaceId,
};
use prost::Message;

use super::{
    event_body::{decode_event_body, encode_event_body},
    validate_sync_frame_len,
};
use crate::{WireError, messages::*};

pub fn encode_event_envelope(event: &SignedEvent) -> WireEventEnvelope {
    encode_event_envelope_with_raw_signable_bytes(event, None)
}

pub fn encode_event_envelope_with_raw_signable_bytes(
    event: &SignedEvent,
    raw_signable_bytes: Option<Vec<u8>>,
) -> WireEventEnvelope {
    WireEventEnvelope {
        event_id: event.event_id.0.clone(),
        workspace_id: event.event.workspace_id.0.clone(),
        channel_id: event.event.channel_id.as_ref().map(|id| id.0.clone()),
        author_device_id: event.event.author_device_id.0.clone(),
        physical_ms: event.event.timestamp.physical_ms,
        logical: event.event.timestamp.logical,
        parent_ids: event
            .event
            .parents
            .iter()
            .map(|id| id.0.as_bytes().to_vec())
            .collect(),
        body_json: Vec::new(),
        signature: event.signature.clone(),
        author_public_key: event.author_public_key.clone(),
        body: Some(encode_event_body(&event.event.body)),
        schema_version: (event.event.schema_version != 1).then_some(event.event.schema_version),
        raw_signable_bytes,
        author_seq: event.event.author_seq,
        author_prev_event_id: event
            .event
            .author_prev_event_id
            .as_ref()
            .map(|id| id.0.clone()),
    }
}

pub fn encode_event(event: &SignedEvent) -> Vec<u8> {
    encode_event_envelope(event).encode_to_vec()
}

pub fn decode_wire_envelope(bytes: &[u8]) -> Result<WireEventEnvelope, WireError> {
    validate_sync_frame_len(bytes.len())?;
    Ok(WireEventEnvelope::decode(bytes)?)
}

pub fn decode_event_envelope(wire: WireEventEnvelope) -> Result<SignedEvent, WireError> {
    if wire.body.is_some() && !wire.body_json.is_empty() {
        return Err(WireError::ConflictingEventBody);
    }

    let schema_version = match wire.schema_version {
        Some(version) if version == 0 || version > MAX_SUPPORTED_SIGNABLE_EVENT_SCHEMA_VERSION => {
            return Err(WireError::InvalidSchemaVersion(version));
        }
        Some(version) => version,
        None => 1,
    };

    let body = match wire.body {
        Some(body) => decode_event_body(body)?,
        None => serde_json::from_slice::<EventBody>(&wire.body_json)?,
    };

    if wire.parent_ids.len() > EVENT_PARENTS_MAX_COUNT {
        return Err(WireError::TooManyParents {
            actual: wire.parent_ids.len(),
            max: EVENT_PARENTS_MAX_COUNT,
        });
    }

    let parents = wire
        .parent_ids
        .into_iter()
        .map(|id| {
            String::from_utf8(id)
                .map(EventId)
                .map_err(|err| WireError::InvalidParentIdUtf8(err.utf8_error()))
        })
        .collect::<Result<Vec<_>, _>>()?;

    let event = SignableEvent {
        schema_version,
        workspace_id: WorkspaceId(wire.workspace_id),
        channel_id: wire.channel_id.map(ChannelId),
        author_device_id: DeviceId(wire.author_device_id),
        timestamp: HybridTimestamp {
            physical_ms: wire.physical_ms,
            logical: wire.logical,
        },
        parents,
        author_seq: wire.author_seq,
        author_prev_event_id: wire.author_prev_event_id.map(EventId),
        body,
    };

    if let Some(raw_signable_bytes) = wire.raw_signable_bytes.as_deref() {
        validate_raw_signable_bytes(&event, schema_version, raw_signable_bytes)?;
    }

    let recomputed =
        SignedEvent::from_author_signature(event, wire.author_public_key, wire.signature);
    if recomputed.event_id.0 != wire.event_id {
        return Err(WireError::EventIdMismatch {
            expected: wire.event_id,
            actual: recomputed.event_id.0,
        });
    }

    Ok(recomputed)
}

pub fn decode_event(bytes: &[u8]) -> Result<SignedEvent, WireError> {
    decode_event_envelope(decode_wire_envelope(bytes)?)
}

pub(crate) fn verify_signed_event_id(signed: &SignedEvent) -> Result<(), WireError> {
    let recomputed = SignedEvent::from_author_signature(
        signed.event.clone(),
        signed.author_public_key.clone(),
        signed.signature.clone(),
    );
    if recomputed.event_id != signed.event_id {
        return Err(WireError::EventIdMismatch {
            expected: signed.event_id.0.clone(),
            actual: recomputed.event_id.0,
        });
    }
    Ok(())
}

fn validate_raw_signable_bytes(
    event: &SignableEvent,
    schema_version: u32,
    raw_signable_bytes: &[u8],
) -> Result<(), WireError> {
    if raw_signable_bytes.is_empty() {
        return Err(WireError::InvalidRawSignableBytes(
            "raw_signable_bytes must not be empty".to_owned(),
        ));
    }

    if schema_version == SIGNABLE_EVENT_SCHEMA_VERSION_V2 {
        let Some(json_slice) = raw_signable_bytes.strip_prefix(EVENT_V2_SIGNING_DOMAIN) else {
            return Err(WireError::InvalidRawSignableBytes(
                "v2 raw_signable_bytes missing mandatory EVENT_V2_SIGNING_DOMAIN prefix".to_owned(),
            ));
        };
        let parsed: SignableEvent = serde_json::from_slice(json_slice)
            .map_err(|err| WireError::InvalidRawSignableBytes(err.to_string()))?;
        if &parsed != event {
            return Err(WireError::InvalidRawSignableBytes(
                "raw_signable_bytes does not match decoded event envelope".to_owned(),
            ));
        }
        if raw_signable_bytes != event.signing_bytes().as_slice() {
            return Err(WireError::InvalidRawSignableBytes(
                "v2 raw_signable_bytes is not canonical".to_owned(),
            ));
        }
        return Ok(());
    }

    let parsed: SignableEvent = serde_json::from_slice(raw_signable_bytes)
        .map_err(|err| WireError::InvalidRawSignableBytes(err.to_string()))?;
    if &parsed != event {
        return Err(WireError::InvalidRawSignableBytes(
            "raw_signable_bytes does not match decoded event envelope".to_owned(),
        ));
    }

    Ok(())
}
