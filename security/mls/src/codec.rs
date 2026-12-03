use openmls::prelude::{Ciphersuite, tls_codec::Deserialize};

use crate::MlsError;

pub const OPENMLS_KEY_PACKAGE_PROTOCOL: &str = "openmls/key-package/rfc9420";
pub const OPENMLS_WORKSPACE_GROUP_PROTOCOL: &str = "openmls/workspace-group/rfc9420";
pub const OPENMLS_CHANNEL_GROUP_PROTOCOL: &str = "openmls/channel-group/rfc9420";
pub const DEFAULT_OPENMLS_CIPHERSUITE: &str = "MLS_128_DHKEMX25519_AES128GCM_SHA256_Ed25519";
pub const OPENMLS_WORKSPACE_CONTENT_KEY_PROTOCOL: &str = "openmls/workspace-content-key/rfc9420";
pub const OPENMLS_CHANNEL_CONTENT_KEY_PROTOCOL: &str = "openmls/channel-content-key/rfc9420";

const WORKSPACE_GROUP_ID_V2_PREFIX: &[u8] = b"chaft:mls:v2:workspace:";
const CHANNEL_GROUP_ID_V2_PREFIX: &[u8] = b"chaft:mls:v2:channel:";
const LEGACY_WORKSPACE_GROUP_ID_PREFIX: &[u8] = b"chaft/workspace/";
const LEGACY_CHANNEL_MARKER: &[u8] = b"/channel/";

pub(crate) fn encode_workspace_group_id_bytes(workspace_id: &str) -> Result<Vec<u8>, MlsError> {
    let ws_bytes = workspace_id.as_bytes();
    let ws_len = u32::try_from(ws_bytes.len())
        .map_err(|_| MlsError::Group("workspace_id exceeds u32 length".to_owned()))?;
    let mut out = Vec::with_capacity(WORKSPACE_GROUP_ID_V2_PREFIX.len() + 4 + ws_bytes.len());
    out.extend_from_slice(WORKSPACE_GROUP_ID_V2_PREFIX);
    out.extend_from_slice(&ws_len.to_be_bytes());
    out.extend_from_slice(ws_bytes);
    Ok(out)
}

pub(crate) fn encode_channel_group_id_bytes(
    workspace_id: &str,
    channel_id: &str,
) -> Result<Vec<u8>, MlsError> {
    let ws_bytes = workspace_id.as_bytes();
    let ch_bytes = channel_id.as_bytes();
    let ws_len = u32::try_from(ws_bytes.len())
        .map_err(|_| MlsError::Group("workspace_id exceeds u32 length".to_owned()))?;
    let ch_len = u32::try_from(ch_bytes.len())
        .map_err(|_| MlsError::Group("channel_id exceeds u32 length".to_owned()))?;
    let mut out = Vec::with_capacity(
        CHANNEL_GROUP_ID_V2_PREFIX.len() + 4 + ws_bytes.len() + 4 + ch_bytes.len(),
    );
    out.extend_from_slice(CHANNEL_GROUP_ID_V2_PREFIX);
    out.extend_from_slice(&ws_len.to_be_bytes());
    out.extend_from_slice(ws_bytes);
    out.extend_from_slice(&ch_len.to_be_bytes());
    out.extend_from_slice(ch_bytes);
    Ok(out)
}

fn consume_length_prefixed(input: &[u8]) -> Option<&[u8]> {
    let len_bytes: [u8; 4] = input.get(..4)?.try_into().ok()?;
    let len = usize::try_from(u32::from_be_bytes(len_bytes)).ok()?;
    let rest = input.get(4..)?;
    if rest.len() < len {
        return None;
    }
    Some(&rest[len..])
}

pub(crate) fn group_id_matches_protocol(group_id_bytes: &[u8], protocol: &str) -> bool {
    if let Some(rest) = group_id_bytes.strip_prefix(WORKSPACE_GROUP_ID_V2_PREFIX) {
        return protocol == OPENMLS_WORKSPACE_GROUP_PROTOCOL
            && consume_length_prefixed(rest).is_some_and(|rem| rem.is_empty());
    }
    if let Some(rest) = group_id_bytes.strip_prefix(CHANNEL_GROUP_ID_V2_PREFIX) {
        return protocol == OPENMLS_CHANNEL_GROUP_PROTOCOL
            && consume_length_prefixed(rest)
                .and_then(consume_length_prefixed)
                .is_some_and(|rem| rem.is_empty());
    }
    if let Some(rest) = group_id_bytes.strip_prefix(LEGACY_WORKSPACE_GROUP_ID_PREFIX) {
        let has_channel_marker = rest
            .windows(LEGACY_CHANNEL_MARKER.len())
            .any(|window| window == LEGACY_CHANNEL_MARKER);
        return match protocol {
            OPENMLS_WORKSPACE_GROUP_PROTOCOL => !has_channel_marker,
            OPENMLS_CHANNEL_GROUP_PROTOCOL => has_channel_marker,
            _ => false,
        };
    }
    false
}

pub(crate) fn tls_deserialize_exact<T: Deserialize>(
    mut bytes: &[u8],
    label: &'static str,
) -> Result<T, MlsError> {
    let decoded =
        T::tls_deserialize(&mut bytes).map_err(|error| MlsError::TlsCodec(error.to_string()))?;
    if !bytes.is_empty() {
        return Err(MlsError::TrailingTlsBytes {
            label,
            trailing_bytes: bytes.len(),
        });
    }
    Ok(decoded)
}

pub(crate) fn validate_payload_size(
    label: &'static str,
    bytes: &[u8],
    max_bytes: usize,
) -> Result<(), MlsError> {
    if bytes.len() > max_bytes {
        return Err(MlsError::PayloadTooLarge {
            label,
            actual_bytes: bytes.len(),
            max_bytes,
        });
    }
    Ok(())
}

pub(crate) fn default_ciphersuite() -> Ciphersuite {
    Ciphersuite::MLS_128_DHKEMX25519_AES128GCM_SHA256_Ed25519
}

pub(crate) fn ciphersuite_label(ciphersuite: Ciphersuite) -> &'static str {
    match ciphersuite {
        Ciphersuite::MLS_128_DHKEMX25519_AES128GCM_SHA256_Ed25519 => DEFAULT_OPENMLS_CIPHERSUITE,
        _ => "unsupported",
    }
}

pub(crate) fn group_protocol_supported(protocol: &str) -> bool {
    matches!(
        protocol,
        OPENMLS_WORKSPACE_GROUP_PROTOCOL | OPENMLS_CHANNEL_GROUP_PROTOCOL
    )
}

pub(crate) fn hex_lower(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(HEX[(byte >> 4) as usize] as char);
        out.push(HEX[(byte & 0x0f) as usize] as char);
    }
    out
}

pub(crate) fn hex_decode(value: &str) -> Result<Vec<u8>, MlsError> {
    if !value.len().is_multiple_of(2) {
        return Err(MlsError::InvalidHex);
    }

    value
        .as_bytes()
        .chunks_exact(2)
        .map(|pair| {
            let high = hex_value(pair[0])?;
            let low = hex_value(pair[1])?;
            Ok((high << 4) | low)
        })
        .collect()
}

fn hex_value(value: u8) -> Result<u8, MlsError> {
    match value {
        b'0'..=b'9' => Ok(value - b'0'),
        b'a'..=b'f' => Ok(value - b'a' + 10),
        b'A'..=b'F' => Ok(value - b'A' + 10),
        _ => Err(MlsError::InvalidHex),
    }
}

pub(crate) fn base64_encode(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    let mut index = 0;
    while index + 3 <= bytes.len() {
        let block = ((bytes[index] as u32) << 16)
            | ((bytes[index + 1] as u32) << 8)
            | (bytes[index + 2] as u32);
        out.push(TABLE[((block >> 18) & 0x3f) as usize] as char);
        out.push(TABLE[((block >> 12) & 0x3f) as usize] as char);
        out.push(TABLE[((block >> 6) & 0x3f) as usize] as char);
        out.push(TABLE[(block & 0x3f) as usize] as char);
        index += 3;
    }
    let rem = bytes.len() - index;
    if rem == 1 {
        let block = (bytes[index] as u32) << 16;
        out.push(TABLE[((block >> 18) & 0x3f) as usize] as char);
        out.push(TABLE[((block >> 12) & 0x3f) as usize] as char);
        out.push('=');
        out.push('=');
    } else if rem == 2 {
        let block = ((bytes[index] as u32) << 16) | ((bytes[index + 1] as u32) << 8);
        out.push(TABLE[((block >> 18) & 0x3f) as usize] as char);
        out.push(TABLE[((block >> 12) & 0x3f) as usize] as char);
        out.push(TABLE[((block >> 6) & 0x3f) as usize] as char);
        out.push('=');
    }
    out
}

pub(crate) fn base64_decode(input: &str) -> Result<Vec<u8>, MlsError> {
    let bytes = input.as_bytes();
    if bytes.is_empty() {
        return Ok(Vec::new());
    }
    if !bytes.len().is_multiple_of(4) {
        return Err(MlsError::InvalidBase64);
    }
    let mut out = Vec::with_capacity((bytes.len() / 4) * 3);
    let total_chunks = bytes.len() / 4;
    for (chunk_idx, chunk) in bytes.chunks_exact(4).enumerate() {
        let is_last = chunk_idx + 1 == total_chunks;
        let a = b64_val(chunk[0])?;
        let b = b64_val(chunk[1])?;
        match (chunk[2], chunk[3]) {
            (b'=', b'=') if is_last => {
                let block = ((a as u32) << 18) | ((b as u32) << 12);
                out.push(((block >> 16) & 0xff) as u8);
            }
            (c_ch, b'=') if is_last && c_ch != b'=' => {
                let c = b64_val(c_ch)?;
                let block = ((a as u32) << 18) | ((b as u32) << 12) | ((c as u32) << 6);
                out.push(((block >> 16) & 0xff) as u8);
                out.push(((block >> 8) & 0xff) as u8);
            }
            (c_ch, d_ch) if c_ch != b'=' && d_ch != b'=' => {
                let c = b64_val(c_ch)?;
                let d = b64_val(d_ch)?;
                let block =
                    ((a as u32) << 18) | ((b as u32) << 12) | ((c as u32) << 6) | (d as u32);
                out.push(((block >> 16) & 0xff) as u8);
                out.push(((block >> 8) & 0xff) as u8);
                out.push((block & 0xff) as u8);
            }
            _ => return Err(MlsError::InvalidBase64),
        }
    }
    Ok(out)
}

fn b64_val(ch: u8) -> Result<u8, MlsError> {
    match ch {
        b'A'..=b'Z' => Ok(ch - b'A'),
        b'a'..=b'z' => Ok(ch - b'a' + 26),
        b'0'..=b'9' => Ok(ch - b'0' + 52),
        b'+' => Ok(62),
        b'/' => Ok(63),
        _ => Err(MlsError::InvalidBase64),
    }
}
