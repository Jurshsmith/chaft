use serde::{Deserialize, Serialize};

pub const PEER_INVITE_CLAIM_MAX_BYTES: usize = 4096;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PeerInviteClaimFields {
    pub workspace_id: String,
    pub invite_id: String,
    pub request_id: String,
    pub claimant_device_id: String,
    pub claimant_public_key: String,
    pub response_public_key: String,
    pub request_digest: String,
}

impl PeerInviteClaimFields {
    pub fn signing_bytes(&self) -> Result<Vec<u8>, serde_json::Error> {
        serde_json::to_vec(&("Chaft peer invite claim v1", self))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PeerInviteClaim {
    pub fields: PeerInviteClaimFields,
    pub device_signature: String,
    pub capability_signature: String,
}
