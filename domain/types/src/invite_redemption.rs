// The coordinator sees these public fields and signatures. Workspace keys,
// access envelopes, names, and message history are exchanged between peers.
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CoordinationRegistrationFields {
    pub workspace_id: String,
    pub invite_id: String,
    pub issuer_device_id: String,
    pub issuer_public_key: String,
    pub capability_public_key: String,
    pub max_claims: u32,
    pub expires_at_ms: u64,
    pub coordinator_public_key: String,
    pub coordinator_url: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CoordinationRegistration {
    #[serde(flatten)]
    pub fields: CoordinationRegistrationFields,
    pub issuer_signature: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CoordinationClaimFields {
    pub workspace_id: String,
    pub invite_id: String,
    pub request_id: String,
    pub claimant_device_id: String,
    pub claimant_public_key: String,
    pub response_public_key: String,
    pub request_digest: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CoordinationClaim {
    #[serde(flatten)]
    pub fields: CoordinationClaimFields,
    pub device_signature: String,
    pub capability_signature: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CoordinationPermitFields {
    pub claim: CoordinationClaimFields,
    pub slot: u32,
    pub redeemed_at_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CoordinationPermit {
    #[serde(flatten)]
    pub fields: CoordinationPermitFields,
    pub coordinator_signature: String,
}

pub const COORDINATION_DENIAL_KIND: &str = "chaft.workspace-invite-denial.v1";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CoordinationDenialReason {
    Expired,
    Revoked,
    Exhausted,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CoordinationDenialFields {
    pub claim: CoordinationClaimFields,
    pub reason: CoordinationDenialReason,
    pub denied_at_ms: u64,
}

impl CoordinationDenialFields {
    pub fn signing_bytes(&self) -> Result<Vec<u8>, serde_json::Error> {
        serde_json::to_vec(&("Chaft invite coordination denial v1", self))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CoordinationDenial {
    pub kind: String,
    pub schema_version: u32,
    #[serde(flatten)]
    pub fields: CoordinationDenialFields,
    pub coordinator_signature: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CoordinationRevocationFields {
    pub workspace_id: String,
    pub invite_id: String,
    pub issuer_device_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CoordinationRevocation {
    #[serde(flatten)]
    pub fields: CoordinationRevocationFields,
    pub issuer_signature: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CoordinationAdmission {
    pub registration: CoordinationRegistration,
    pub claim: CoordinationClaim,
    pub permit: CoordinationPermit,
}

impl CoordinationRegistrationFields {
    pub fn signing_bytes(&self) -> Result<Vec<u8>, serde_json::Error> {
        serde_json::to_vec(&("Chaft invite coordination registration v1", self))
    }
}

impl CoordinationClaimFields {
    pub fn signing_bytes(&self) -> Result<Vec<u8>, serde_json::Error> {
        serde_json::to_vec(&("Chaft invite coordination claim v1", self))
    }
}

impl CoordinationPermitFields {
    pub fn signing_bytes(&self) -> Result<Vec<u8>, serde_json::Error> {
        serde_json::to_vec(&("Chaft invite coordination permit v1", self))
    }
}

impl CoordinationRevocationFields {
    pub fn signing_bytes(&self) -> Result<Vec<u8>, serde_json::Error> {
        serde_json::to_vec(&("Chaft invite coordination revocation v1", self))
    }
}
