use prost::Message;

use super::validate_sync_frame_len;
use crate::{WireError, messages::*};

pub fn encode_sync_request(request: &WireSyncRequest) -> Vec<u8> {
    request.encode_to_vec()
}

pub fn decode_sync_request(bytes: &[u8]) -> Result<WireSyncRequest, WireError> {
    validate_sync_frame_len(bytes.len())?;
    Ok(WireSyncRequest::decode(bytes)?)
}

pub fn encode_sync_response(response: &WireSyncResponse) -> Vec<u8> {
    response.encode_to_vec()
}

pub fn decode_sync_response(bytes: &[u8]) -> Result<WireSyncResponse, WireError> {
    validate_sync_frame_len(bytes.len())?;
    Ok(WireSyncResponse::decode(bytes)?)
}
