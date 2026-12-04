use aes_gcm_siv::{
    Aes256GcmSiv, Nonce,
    aead::{Aead, KeyInit, Payload},
};
use chaft_types::{ChannelId, MessageId, WorkspaceId};
pub use chaft_types::{EncryptedBlobRef, PayloadEncryption, SealedPayload};
use getrandom::SysRng;
use rand_core::{Rng, UnwrapErr};
use std::string::FromUtf8Error;
use thiserror::Error;
use zeroize::{Zeroize, ZeroizeOnDrop, Zeroizing};

pub mod threshold;
pub use threshold::{
    FROST_ED25519_DOMAIN, FrostCommitmentAndShare, FrostKeyPackage, FrostNonceCommitment,
    FrostParticipantShare, FrostSignatureShare, FrostSigningNonces, THRESHOLD_GOVERNANCE_DOMAIN,
    frost_aggregate, frost_commit, frost_group_commitment, frost_keygen_dealer, frost_sign_share,
    frost_verify_share, frost_verify_vss_share, threshold_governance_proposal_digest,
    threshold_governance_proposal_signing_bytes, validate_ed25519_verifying_key,
    verify_threshold_aggregate_signature,
};

const AES_256_GCM_SIV_KEY_LEN: usize = 32;
const AES_256_GCM_SIV_NONCE_LEN: usize = 12;
const AES_256_GCM_SIV_TAG_LEN: usize = 16;

const AAD_DOMAIN_MESSAGE_MARKDOWN_V2: &[u8] = b"chaft:v2:message_markdown";
const AAD_DOMAIN_MESSAGE_MARKDOWN_V1_PREFIX: &[u8] = b"chaft:v1:message_markdown:";
const AAD_DOMAIN_ATTACHMENT_BLOB_V2: &[u8] = b"chaft:v2:attachment_blob";
const AAD_DOMAIN_ATTACHMENT_BLOB_V1_PREFIX: &[u8] = b"chaft:v1:attachment_blob:";

#[derive(Debug, Error)]
pub enum CryptoError {
    #[error("payload is not development plaintext")]
    NotDevelopmentPlaintext,
    #[error("payload is not AES-256-GCM-SIV")]
    NotAes256GcmSiv,
    #[error("AES-256-GCM-SIV nonce must be 12 bytes")]
    InvalidNonceLength,
    #[error("associated data does not match sealed payload context")]
    AssociatedDataMismatch,
    #[error("authenticated encryption failed")]
    SealFailed,
    #[error("authenticated decryption failed")]
    OpenFailed,
    #[error("decrypted payload is not valid UTF-8: {0}")]
    InvalidUtf8(#[from] FromUtf8Error),
    #[error("threshold parameters are invalid: {0}")]
    InvalidThresholdParameters(&'static str),
    #[error("invalid threshold participant index {0}")]
    InvalidThresholdParticipant(u16),
    #[error("invalid threshold public key or group commitment")]
    InvalidThresholdPoint,
    #[error("invalid threshold scalar or signature share")]
    InvalidThresholdScalar,
    #[error("insufficient threshold signature shares: got {actual}, need {required}")]
    InsufficientThresholdShares { actual: usize, required: usize },
    #[error("threshold signature share verification failed for participant {0}")]
    ThresholdShareVerificationFailed(u16),
    #[error("threshold aggregate signature verification failed")]
    ThresholdAggregateVerificationFailed,
    #[error("invalid encoded threshold commitment and share payload")]
    InvalidThresholdShareEncoding,
}

#[derive(Clone, PartialEq, Eq, Zeroize, ZeroizeOnDrop)]
pub struct ContentKey([u8; AES_256_GCM_SIV_KEY_LEN]);

impl ContentKey {
    pub fn generate() -> Self {
        let mut bytes = [0; AES_256_GCM_SIV_KEY_LEN];
        UnwrapErr(SysRng).fill_bytes(&mut bytes);
        Self(bytes)
    }

    pub fn from_bytes(bytes: [u8; AES_256_GCM_SIV_KEY_LEN]) -> Self {
        Self(bytes)
    }

    pub fn as_bytes(&self) -> &[u8; AES_256_GCM_SIV_KEY_LEN] {
        &self.0
    }
}

pub fn seal_development_plaintext(bytes: impl Into<Vec<u8>>) -> SealedPayload {
    SealedPayload {
        mode: PayloadEncryption::DevelopmentPlaintext,
        key_id: String::new(),
        nonce: Vec::new(),
        aad: Vec::new(),
        bytes: bytes.into(),
    }
}

pub fn open_development_plaintext(payload: &SealedPayload) -> Result<&[u8], CryptoError> {
    match payload.mode {
        PayloadEncryption::DevelopmentPlaintext => Ok(&payload.bytes),
        PayloadEncryption::Aes256GcmSiv | PayloadEncryption::OpenMlsPending => {
            Err(CryptoError::NotDevelopmentPlaintext)
        }
    }
}

pub fn seal_aes_256_gcm_siv(
    key_id: impl Into<String>,
    key: &ContentKey,
    plaintext: &[u8],
    aad: &[u8],
) -> Result<SealedPayload, CryptoError> {
    let cipher =
        Aes256GcmSiv::new_from_slice(key.as_bytes()).map_err(|_| CryptoError::SealFailed)?;
    let mut nonce = [0; AES_256_GCM_SIV_NONCE_LEN];
    UnwrapErr(SysRng).fill_bytes(&mut nonce);
    let bytes = cipher
        .encrypt(
            Nonce::from_slice(&nonce),
            Payload {
                msg: plaintext,
                aad,
            },
        )
        .map_err(|_| CryptoError::SealFailed)?;

    Ok(SealedPayload {
        mode: PayloadEncryption::Aes256GcmSiv,
        key_id: key_id.into(),
        nonce: nonce.to_vec(),
        aad: aad.to_vec(),
        bytes,
    })
}

pub fn open_aes_256_gcm_siv_with_aad_zeroizing(
    key: &ContentKey,
    payload: &SealedPayload,
    aad: &[u8],
) -> Result<Zeroizing<Vec<u8>>, CryptoError> {
    open_aes_256_gcm_siv_with_aad(key, payload, aad).map(Zeroizing::new)
}

pub fn open_aes_256_gcm_siv_with_aad(
    key: &ContentKey,
    payload: &SealedPayload,
    aad: &[u8],
) -> Result<Vec<u8>, CryptoError> {
    if payload.mode != PayloadEncryption::Aes256GcmSiv {
        return Err(CryptoError::NotAes256GcmSiv);
    }
    if payload.nonce.len() != AES_256_GCM_SIV_NONCE_LEN {
        return Err(CryptoError::InvalidNonceLength);
    }
    if payload.aad != aad {
        return Err(CryptoError::AssociatedDataMismatch);
    }

    let cipher =
        Aes256GcmSiv::new_from_slice(key.as_bytes()).map_err(|_| CryptoError::OpenFailed)?;
    cipher
        .decrypt(
            Nonce::from_slice(&payload.nonce),
            Payload {
                msg: payload.bytes.as_slice(),
                aad,
            },
        )
        .map_err(|_| CryptoError::OpenFailed)
}

/// Encodes canonical length-prefixed associated data (`domain || 0x00 || u32_le(fields.len) || (u32_le(f.len) || f)*`).
pub fn encode_length_prefixed_aad(domain: &[u8], fields: &[&[u8]]) -> Vec<u8> {
    let field_bytes: usize = fields
        .iter()
        .map(|field| 4usize.saturating_add(field.len()))
        .sum();
    let total_len = domain
        .len()
        .saturating_add(1)
        .saturating_add(4)
        .saturating_add(field_bytes);
    let mut out = Vec::with_capacity(total_len);
    out.extend_from_slice(domain);
    out.push(0x00);
    let count = u32::try_from(fields.len()).unwrap_or(u32::MAX);
    out.extend_from_slice(&count.to_le_bytes());
    for field in fields {
        let len = u32::try_from(field.len()).unwrap_or(u32::MAX);
        out.extend_from_slice(&len.to_le_bytes());
        out.extend_from_slice(field);
    }
    out
}

pub fn message_markdown_aad(
    workspace_id: &WorkspaceId,
    channel_id: &ChannelId,
    message_id: &MessageId,
) -> Vec<u8> {
    format!(
        "chaft:v1:message_markdown:{}:{}:{}",
        workspace_id.0, channel_id.0, message_id.0
    )
    .into_bytes()
}

pub fn message_markdown_aad_v2(
    workspace_id: &WorkspaceId,
    channel_id: &ChannelId,
    message_id: &MessageId,
    key_id: &str,
    plaintext_byte_len: u64,
) -> Vec<u8> {
    let pt_len = plaintext_byte_len.to_le_bytes();
    encode_length_prefixed_aad(
        AAD_DOMAIN_MESSAGE_MARKDOWN_V2,
        &[
            workspace_id.0.as_bytes(),
            channel_id.0.as_bytes(),
            message_id.0.as_bytes(),
            key_id.as_bytes(),
            &pt_len,
        ],
    )
}

pub fn seal_message_markdown(
    key_id: impl Into<String>,
    key: &ContentKey,
    workspace_id: &WorkspaceId,
    channel_id: &ChannelId,
    message_id: &MessageId,
    markdown: &str,
) -> Result<SealedPayload, CryptoError> {
    seal_message_markdown_v2(key_id, key, workspace_id, channel_id, message_id, markdown)
}

pub fn seal_message_markdown_v2(
    key_id: impl Into<String>,
    key: &ContentKey,
    workspace_id: &WorkspaceId,
    channel_id: &ChannelId,
    message_id: &MessageId,
    markdown: &str,
) -> Result<SealedPayload, CryptoError> {
    let key_id = key_id.into();
    let aad = message_markdown_aad_v2(
        workspace_id,
        channel_id,
        message_id,
        &key_id,
        markdown.len() as u64,
    );
    seal_aes_256_gcm_siv(key_id, key, markdown.as_bytes(), &aad)
}

pub fn open_message_markdown(
    key: &ContentKey,
    payload: &SealedPayload,
    workspace_id: &WorkspaceId,
    channel_id: &ChannelId,
    message_id: &MessageId,
) -> Result<String, CryptoError> {
    let expected_aad = if payload
        .aad
        .starts_with(AAD_DOMAIN_MESSAGE_MARKDOWN_V1_PREFIX)
    {
        message_markdown_aad(workspace_id, channel_id, message_id)
    } else {
        let expected_pt_len = payload.bytes.len().saturating_sub(AES_256_GCM_SIV_TAG_LEN) as u64;
        message_markdown_aad_v2(
            workspace_id,
            channel_id,
            message_id,
            &payload.key_id,
            expected_pt_len,
        )
    };
    let bytes = open_aes_256_gcm_siv_with_aad(key, payload, &expected_aad)?;
    Ok(String::from_utf8(bytes)?)
}

pub fn attachment_blob_aad(
    workspace_id: &WorkspaceId,
    channel_id: &ChannelId,
    message_id: &MessageId,
    attachment_index: u32,
) -> Vec<u8> {
    format!(
        "chaft:v1:attachment_blob:{}:{}:{}:{}",
        workspace_id.0, channel_id.0, message_id.0, attachment_index
    )
    .into_bytes()
}

pub fn attachment_blob_aad_v2(
    workspace_id: &WorkspaceId,
    channel_id: &ChannelId,
    attachment_id: &str,
    attachment_index: usize,
    key_id: &str,
    plaintext_byte_len: u64,
) -> Vec<u8> {
    let idx_bytes = (attachment_index as u64).to_le_bytes();
    let pt_len = plaintext_byte_len.to_le_bytes();
    encode_length_prefixed_aad(
        AAD_DOMAIN_ATTACHMENT_BLOB_V2,
        &[
            workspace_id.0.as_bytes(),
            channel_id.0.as_bytes(),
            attachment_id.as_bytes(),
            &idx_bytes,
            key_id.as_bytes(),
            &pt_len,
        ],
    )
}

pub fn seal_attachment_blob(
    key_id: impl Into<String>,
    key: &ContentKey,
    workspace_id: &WorkspaceId,
    channel_id: &ChannelId,
    message_id: &MessageId,
    attachment_index: u32,
    bytes: &[u8],
) -> Result<SealedPayload, CryptoError> {
    seal_attachment_blob_v2(
        key_id,
        key,
        workspace_id,
        channel_id,
        &message_id.0,
        attachment_index as usize,
        bytes,
    )
}

pub fn seal_attachment_blob_v2(
    key_id: impl Into<String>,
    key: &ContentKey,
    workspace_id: &WorkspaceId,
    channel_id: &ChannelId,
    attachment_id: &str,
    attachment_index: usize,
    bytes: &[u8],
) -> Result<SealedPayload, CryptoError> {
    let key_id = key_id.into();
    let aad = attachment_blob_aad_v2(
        workspace_id,
        channel_id,
        attachment_id,
        attachment_index,
        &key_id,
        bytes.len() as u64,
    );
    seal_aes_256_gcm_siv(key_id, key, bytes, &aad)
}

pub fn open_attachment_blob(
    key: &ContentKey,
    payload: &SealedPayload,
    workspace_id: &WorkspaceId,
    channel_id: &ChannelId,
    message_id: &MessageId,
    attachment_index: u32,
) -> Result<Vec<u8>, CryptoError> {
    if payload
        .aad
        .starts_with(AAD_DOMAIN_ATTACHMENT_BLOB_V1_PREFIX)
    {
        return open_aes_256_gcm_siv_with_aad(
            key,
            payload,
            &attachment_blob_aad(workspace_id, channel_id, message_id, attachment_index),
        );
    }
    open_attachment_blob_v2(
        key,
        payload,
        workspace_id,
        channel_id,
        &message_id.0,
        attachment_index as usize,
    )
}

pub fn open_attachment_blob_v2(
    key: &ContentKey,
    payload: &SealedPayload,
    workspace_id: &WorkspaceId,
    channel_id: &ChannelId,
    attachment_id: &str,
    attachment_index: usize,
) -> Result<Vec<u8>, CryptoError> {
    let expected_pt_len = payload.bytes.len().saturating_sub(AES_256_GCM_SIV_TAG_LEN) as u64;
    let expected_aad = attachment_blob_aad_v2(
        workspace_id,
        channel_id,
        attachment_id,
        attachment_index,
        &payload.key_id,
        expected_pt_len,
    );
    open_aes_256_gcm_siv_with_aad(key, payload, &expected_aad)
}

pub fn encrypted_blob_ref_from_payload(
    payload: &SealedPayload,
    plaintext_byte_len: u64,
) -> Result<EncryptedBlobRef, CryptoError> {
    if payload.mode != PayloadEncryption::Aes256GcmSiv {
        return Err(CryptoError::NotAes256GcmSiv);
    }
    if payload.nonce.len() != AES_256_GCM_SIV_NONCE_LEN {
        return Err(CryptoError::InvalidNonceLength);
    }
    Ok(EncryptedBlobRef {
        mode: payload.mode.clone(),
        key_id: payload.key_id.clone(),
        nonce: payload.nonce.clone(),
        aad: payload.aad.clone(),
        plaintext_byte_len,
    })
}

pub fn sealed_payload_from_encrypted_blob_ref(
    encrypted: &EncryptedBlobRef,
    ciphertext: Vec<u8>,
) -> SealedPayload {
    SealedPayload {
        mode: encrypted.mode.clone(),
        key_id: encrypted.key_id.clone(),
        nonce: encrypted.nonce.clone(),
        aad: encrypted.aad.clone(),
        bytes: ciphertext,
    }
}

#[cfg(test)]
mod tests {
    use chaft_types::{EventBody, PayloadEncryption};

    use super::*;

    #[test]
    fn development_plaintext_round_trips_for_bootstrap_only() {
        let sealed = seal_development_plaintext("hello");

        assert_eq!(open_development_plaintext(&sealed).unwrap(), b"hello");
    }

    #[test]
    fn aes_256_gcm_siv_round_trips_and_hides_plaintext() {
        let key = ContentKey::from_bytes([9; AES_256_GCM_SIV_KEY_LEN]);
        let plaintext = b"replicas must not see this markdown";
        let sealed = seal_aes_256_gcm_siv("workspace-key-1", &key, plaintext, b"msg:123").unwrap();

        assert_eq!(sealed.mode, PayloadEncryption::Aes256GcmSiv);
        assert_eq!(sealed.key_id, "workspace-key-1");
        assert_ne!(sealed.bytes, plaintext);
        assert!(!String::from_utf8_lossy(&sealed.bytes).contains("markdown"));

        let opened = open_aes_256_gcm_siv_with_aad(&key, &sealed, b"msg:123").unwrap();
        let opened_zeroizing =
            open_aes_256_gcm_siv_with_aad_zeroizing(&key, &sealed, b"msg:123").unwrap();

        assert_eq!(opened, plaintext);
        assert_eq!(&*opened_zeroizing, plaintext);
    }

    #[test]
    fn aes_256_gcm_siv_rejects_wrong_associated_data() {
        let key = ContentKey::from_bytes([7; AES_256_GCM_SIV_KEY_LEN]);
        let sealed = seal_aes_256_gcm_siv("workspace-key-1", &key, b"hello", b"msg:123").unwrap();

        assert!(matches!(
            open_aes_256_gcm_siv_with_aad(&key, &sealed, b"msg:124"),
            Err(CryptoError::AssociatedDataMismatch)
        ));
        assert!(matches!(
            open_aes_256_gcm_siv_with_aad_zeroizing(&key, &sealed, b"msg:124"),
            Err(CryptoError::AssociatedDataMismatch)
        ));
    }

    #[test]
    fn aes_256_gcm_siv_rejects_wrong_key_and_tamper() {
        let key = ContentKey::from_bytes([1; AES_256_GCM_SIV_KEY_LEN]);
        let wrong_key = ContentKey::from_bytes([2; AES_256_GCM_SIV_KEY_LEN]);
        let sealed = seal_aes_256_gcm_siv("workspace-key-1", &key, b"hello", b"msg:123").unwrap();

        assert!(matches!(
            open_aes_256_gcm_siv_with_aad(&wrong_key, &sealed, b"msg:123"),
            Err(CryptoError::OpenFailed)
        ));

        let mut tampered = sealed.clone();
        tampered.bytes[0] ^= 0x80;

        assert!(matches!(
            open_aes_256_gcm_siv_with_aad(&key, &tampered, b"msg:123"),
            Err(CryptoError::OpenFailed)
        ));
    }

    #[test]
    fn encrypted_message_event_body_does_not_expose_plaintext() {
        let key = ContentKey::from_bytes([3; AES_256_GCM_SIV_KEY_LEN]);
        let workspace_id = WorkspaceId::new();
        let channel_id = ChannelId::new();
        let message_id = MessageId::new();
        let sealed = seal_message_markdown(
            "workspace-key-1",
            &key,
            &workspace_id,
            &channel_id,
            &message_id,
            "private launch plan",
        )
        .unwrap();
        let body = EventBody::MessageCreatedEncrypted {
            message_id: message_id.clone(),
            sealed_markdown: sealed.clone(),
            attachments: Vec::new(),
        };

        let visible_json = serde_json::to_string(&body).unwrap();

        assert!(!visible_json.contains("private launch plan"));
        assert!(visible_json.contains("aes256_gcm_siv"));
        assert_eq!(
            open_message_markdown(&key, &sealed, &workspace_id, &channel_id, &message_id).unwrap(),
            "private launch plan"
        );
    }

    #[test]
    fn encrypted_message_payload_is_bound_to_message_context() {
        let key = ContentKey::from_bytes([4; AES_256_GCM_SIV_KEY_LEN]);
        let workspace_id = WorkspaceId::new();
        let channel_id = ChannelId::new();
        let message_id = MessageId::new();
        let sealed = seal_message_markdown(
            "workspace-key-1",
            &key,
            &workspace_id,
            &channel_id,
            &message_id,
            "hello",
        )
        .unwrap();
        let wrong_message_id = MessageId::new();

        assert!(matches!(
            open_message_markdown(&key, &sealed, &workspace_id, &channel_id, &wrong_message_id),
            Err(CryptoError::AssociatedDataMismatch)
        ));
    }

    #[test]
    fn encrypted_attachment_blob_round_trips_from_blob_ref_metadata() {
        let key = ContentKey::from_bytes([5; AES_256_GCM_SIV_KEY_LEN]);
        let workspace_id = WorkspaceId::new();
        let channel_id = ChannelId::new();
        let message_id = MessageId::new();
        let plaintext = b"private attachment bytes";
        let sealed = seal_attachment_blob(
            "workspace-key-1",
            &key,
            &workspace_id,
            &channel_id,
            &message_id,
            0,
            plaintext,
        )
        .unwrap();
        let encrypted = encrypted_blob_ref_from_payload(&sealed, plaintext.len() as u64).unwrap();

        assert_ne!(sealed.bytes, plaintext);
        assert!(!String::from_utf8_lossy(&sealed.bytes).contains("attachment"));
        assert_eq!(encrypted.plaintext_byte_len, plaintext.len() as u64);

        let reconstructed = sealed_payload_from_encrypted_blob_ref(&encrypted, sealed.bytes);
        let opened = open_attachment_blob(
            &key,
            &reconstructed,
            &workspace_id,
            &channel_id,
            &message_id,
            0,
        )
        .unwrap();

        assert_eq!(opened, plaintext);
    }

    #[test]
    fn encrypted_attachment_blob_is_bound_to_attachment_slot() {
        let key = ContentKey::from_bytes([6; AES_256_GCM_SIV_KEY_LEN]);
        let workspace_id = WorkspaceId::new();
        let channel_id = ChannelId::new();
        let message_id = MessageId::new();
        let sealed = seal_attachment_blob(
            "workspace-key-1",
            &key,
            &workspace_id,
            &channel_id,
            &message_id,
            0,
            b"hello",
        )
        .unwrap();

        assert!(matches!(
            open_attachment_blob(&key, &sealed, &workspace_id, &channel_id, &message_id, 1),
            Err(CryptoError::AssociatedDataMismatch)
        ));
    }

    #[test]
    fn encode_length_prefixed_aad_prevents_delimiter_collisions() {
        let aad_a = message_markdown_aad_v2(
            &WorkspaceId("a:b".to_owned()),
            &ChannelId("c".to_owned()),
            &MessageId("d".to_owned()),
            "k1",
            5,
        );
        let aad_b = message_markdown_aad_v2(
            &WorkspaceId("a".to_owned()),
            &ChannelId("b:c".to_owned()),
            &MessageId("d".to_owned()),
            "k1",
            5,
        );
        assert_ne!(aad_a, aad_b);

        let att_a = attachment_blob_aad_v2(
            &WorkspaceId("a:b".to_owned()),
            &ChannelId("c".to_owned()),
            "att",
            0,
            "k1",
            5,
        );
        let att_b = attachment_blob_aad_v2(
            &WorkspaceId("a".to_owned()),
            &ChannelId("b:c".to_owned()),
            "att",
            0,
            "k1",
            5,
        );
        assert_ne!(att_a, att_b);
        assert_ne!(aad_a, att_a);
    }

    #[test]
    fn v2_message_and_attachment_bind_key_id_and_reject_cross_domain() {
        let key = ContentKey::from_bytes([8; AES_256_GCM_SIV_KEY_LEN]);
        let ws = WorkspaceId("ws".to_owned());
        let ch = ChannelId("ch".to_owned());
        let msg = MessageId("msg".to_owned());

        let mut sealed_msg =
            seal_message_markdown_v2("key-1", &key, &ws, &ch, &msg, "secret").unwrap();
        sealed_msg.key_id = "key-2".to_owned();
        assert!(matches!(
            open_message_markdown(&key, &sealed_msg, &ws, &ch, &msg),
            Err(CryptoError::AssociatedDataMismatch)
        ));

        let sealed_att =
            seal_attachment_blob_v2("key-1", &key, &ws, &ch, "att_1", 0, b"secret").unwrap();
        assert!(matches!(
            open_message_markdown(&key, &sealed_att, &ws, &ch, &msg),
            Err(CryptoError::AssociatedDataMismatch)
        ));
        assert_eq!(
            open_attachment_blob_v2(&key, &sealed_att, &ws, &ch, "att_1", 0).unwrap(),
            b"secret"
        );
        assert!(matches!(
            open_attachment_blob_v2(&key, &sealed_att, &ws, &ch, "att_2", 0),
            Err(CryptoError::AssociatedDataMismatch)
        ));
    }

    #[test]
    fn open_message_and_attachment_preserve_legacy_v1_read_compatibility() {
        let key = ContentKey::from_bytes([9; AES_256_GCM_SIV_KEY_LEN]);
        let ws = WorkspaceId("ws-v1".to_owned());
        let ch = ChannelId("ch-v1".to_owned());
        let msg = MessageId("msg-v1".to_owned());

        let v1_msg = seal_aes_256_gcm_siv(
            "key-v1",
            &key,
            b"legacy v1 markdown",
            &message_markdown_aad(&ws, &ch, &msg),
        )
        .unwrap();
        assert_eq!(
            open_message_markdown(&key, &v1_msg, &ws, &ch, &msg).unwrap(),
            "legacy v1 markdown"
        );

        let v1_att = seal_aes_256_gcm_siv(
            "key-v1",
            &key,
            b"legacy v1 bytes",
            &attachment_blob_aad(&ws, &ch, &msg, 2),
        )
        .unwrap();
        assert_eq!(
            open_attachment_blob(&key, &v1_att, &ws, &ch, &msg, 2).unwrap(),
            b"legacy v1 bytes"
        );
    }
}
