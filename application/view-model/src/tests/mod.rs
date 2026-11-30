#![allow(unused_imports, dead_code, clippy::unwrap_used, clippy::panic)]

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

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

fn signed(event: SignableEvent) -> SignedEvent {
    SignedEvent::from_signed_bytes(event, vec![9, 9, 9])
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
