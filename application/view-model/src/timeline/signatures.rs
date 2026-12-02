use std::{borrow::Cow, collections::HashMap};

use chaft_identity::verify_self_contained_event;
use chaft_types::SignedEvent;

use crate::{
    dto::{InvalidSignatureSnapshot, MAX_INVALID_SIGNATURE_SNAPSHOT_ROWS},
    helpers::event_primary_channel_id,
};

pub(crate) fn verified_events_for_snapshot(
    events: &[SignedEvent],
) -> (Cow<'_, [SignedEvent]>, Vec<InvalidSignatureSnapshot>) {
    let mut verified_events = Vec::new();
    let mut invalid_signatures = Vec::new();
    let mut found_invalid = false;

    for (index, event) in events.iter().enumerate() {
        if let Some(invalid_signature) = invalid_signature_for_snapshot(event) {
            if !found_invalid {
                verified_events.extend_from_slice(&events[..index]);
                found_invalid = true;
            }
            invalid_signatures.push(invalid_signature);
        } else if found_invalid {
            verified_events.push(event.clone());
        }
    }

    if found_invalid {
        (Cow::Owned(verified_events), invalid_signatures)
    } else {
        (Cow::Borrowed(events), invalid_signatures)
    }
}

pub(crate) fn verified_events_by_id(events: &[SignedEvent]) -> HashMap<&str, &SignedEvent> {
    events
        .iter()
        .filter(|event| self_contained_signature_failure(event).is_none())
        .map(|event| (event.event_id.0.as_str(), event))
        .collect()
}

pub(crate) fn invalid_signatures_for_snapshot(
    events: &[SignedEvent],
) -> Vec<InvalidSignatureSnapshot> {
    events
        .iter()
        .filter_map(invalid_signature_for_snapshot)
        .collect()
}

pub(crate) fn invalid_signature_for_snapshot(
    event: &SignedEvent,
) -> Option<InvalidSignatureSnapshot> {
    self_contained_signature_failure(event).map(|reason| InvalidSignatureSnapshot {
        event_id: event.event_id.0.clone(),
        channel_id: event_primary_channel_id(event).map(|channel_id| channel_id.0.clone()),
        author_device_id: event.event.author_device_id.0.clone(),
        physical_ms: event.event.timestamp.physical_ms,
        reason,
    })
}

pub(crate) fn self_contained_signature_failure(event: &SignedEvent) -> Option<String> {
    verify_self_contained_event(event)
        .err()
        .map(|error| error.to_string())
}

pub(crate) fn bounded_invalid_signatures(
    invalid_signatures: &[InvalidSignatureSnapshot],
) -> Vec<InvalidSignatureSnapshot> {
    let mut invalid_signatures = invalid_signatures.to_vec();
    invalid_signatures.sort_by(|left, right| {
        right
            .physical_ms
            .cmp(&left.physical_ms)
            .then_with(|| left.event_id.cmp(&right.event_id))
    });
    invalid_signatures.truncate(MAX_INVALID_SIGNATURE_SNAPSHOT_ROWS);
    invalid_signatures
}
