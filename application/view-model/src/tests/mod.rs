#![allow(unused_imports, dead_code, clippy::unwrap_used, clippy::panic)]

use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    sync::{Mutex, OnceLock},
};

use crate::dto::*;
use crate::projection::*;
use crate::timeline::*;
use chaft_core::*;
use chaft_types::*;

use chaft_identity::DeviceIdentity;
use chaft_types::{
    AttachmentRef, ChannelId, DeviceId, DeviceKeyPackageId, EncryptedBlobRef, EventBody, EventId,
    HybridTimestamp, MessageId, PayloadEncryption, SealedPayload, SignableEvent, WorkspaceRole,
};

use super::*;

static TEST_IDENTITIES: OnceLock<Mutex<HashMap<String, DeviceIdentity>>> = OnceLock::new();

fn register_identity(identity: &DeviceIdentity) -> DeviceId {
    let mut registry = TEST_IDENTITIES
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .unwrap();
    let device_id = identity.device_id().clone();
    registry.insert(device_id.0.clone(), identity.clone());
    device_id
}

fn test_device(label: &str) -> DeviceId {
    let mut seed = [0u8; 32];
    let bytes = label.as_bytes();
    for (idx, byte) in bytes.iter().enumerate() {
        seed[idx % 32] ^= byte.rotate_left((idx % 8) as u32);
    }
    seed[31] ^= u8::try_from(bytes.len()).unwrap_or(0xff);
    let identity = DeviceIdentity::from_signing_key_bytes(seed);
    register_identity(&identity)
}

fn signed(event: SignableEvent) -> SignedEvent {
    let identity = {
        let registry = TEST_IDENTITIES
            .get_or_init(|| Mutex::new(HashMap::new()))
            .lock()
            .unwrap();
        registry.get(&event.author_device_id.0).cloned()
    }
    .unwrap_or_else(|| {
        panic!(
            "test device {} must be created via test_device(...) or register_identity(...) before signing",
            event.author_device_id.0
        )
    });
    identity.sign_event(event)
}

fn sealed_payload() -> SealedPayload {
    SealedPayload {
        mode: PayloadEncryption::Aes256GcmSiv,
        key_id: "workspace-key-1".to_owned(),
        nonce: vec![1; 12],
        aad: b"message aad".to_vec(),
        bytes: b"ciphertext".to_vec(),
    }
}

fn workspace_with_channel(
    workspace_id: &WorkspaceId,
    channel_id: &ChannelId,
    owner_device_id: &DeviceId,
) -> Vec<SignedEvent> {
    vec![
        signed(SignableEvent::new(
            workspace_id.clone(),
            None,
            owner_device_id.clone(),
            EventBody::WorkspaceCreated {
                name: "Grouped Rows".to_owned(),
            },
        )),
        signed(SignableEvent::new(
            workspace_id.clone(),
            None,
            owner_device_id.clone(),
            EventBody::ChannelCreated {
                channel_id: channel_id.clone(),
                name: "general".to_owned(),
                is_private: false,
            },
        )),
    ]
}

fn timestamped_message(
    workspace_id: &WorkspaceId,
    channel_id: &ChannelId,
    author_device_id: &DeviceId,
    markdown: &str,
    physical_ms: i64,
) -> SignedEvent {
    let mut message = SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id.clone()),
        author_device_id.clone(),
        EventBody::MessageCreated {
            message_id: MessageId::new(),
            markdown: markdown.to_owned(),
            attachments: Vec::new(),
        },
    );
    message.timestamp = HybridTimestamp {
        physical_ms,
        logical: 0,
    };
    signed(message)
}

fn timestamped_event(mut event: SignableEvent, physical_ms: i64) -> SignedEvent {
    event.timestamp = HybridTimestamp {
        physical_ms,
        logical: 0,
    };
    signed(event)
}

mod suite_01;
mod suite_02;
mod suite_03;
mod suite_04;
mod suite_05;
