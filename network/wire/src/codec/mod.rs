mod enums;
mod envelope;
mod event_body;
mod sync;
mod trust_snapshot;

pub use envelope::{
    decode_event, decode_event_envelope, decode_wire_envelope, encode_event, encode_event_envelope,
    encode_event_envelope_with_raw_signable_bytes,
};
pub use sync::{
    decode_sync_request, decode_sync_response, encode_sync_request, encode_sync_response,
};
pub use trust_snapshot::{
    decode_trust_snapshot, decode_trust_snapshot_envelope, encode_trust_snapshot,
    encode_trust_snapshot_envelope,
};

use crate::{SYNC_FRAME_MAX_BYTES, WireError};

pub(crate) fn validate_sync_frame_len(len: usize) -> Result<(), WireError> {
    if len <= SYNC_FRAME_MAX_BYTES {
        return Ok(());
    }

    Err(WireError::SyncFrameTooLarge {
        len,
        max: SYNC_FRAME_MAX_BYTES,
    })
}
