#![allow(unused_imports, dead_code, clippy::unwrap_used, clippy::panic)]

use super::persistence::*;
use std::{
    sync::{Arc, Barrier},
    thread,
    time::Duration as StdDuration,
};

use super::*;
use tempfile::tempdir;
use time::{OffsetDateTime, format_description::well_known::Rfc3339};

const FROZEN_PRE_LABEL_INVITE_ARTIFACT_JSON: &str = concat!(
    r#"{"kind":"chaft.workspace-invite.v2","schemaVersion":2,"workspaceId":"wrk_fixture_legacy","workspaceName":"Fixture workspace","inviteId":"inv_fixture_legacy","displayName":"Design team","role":"member","expiresAt":"","#,
    r#""capabilitySecret":"0909090909090909090909090909090909090909090909090909090909090909","capabilityPublicKey":"fd1724385aa0c75b64fb78cd602fa1d991fdebf76b13c58ed702eac835e9f618","#,
    r#""inviterDeviceId":"dev_0871f3aabc26e4582c508af5c03884e6a96f0989d1dd8cfb49cd17ed25792433","inviterDisplayName":"Fixture Admin","inviterPublicKey":"ea4a6c63e29c520abef5507b132ec5f9954776aebebe7b92421eea691446d22c","#,
    r#""inviterSignature":"1299a633b2be13f226584ee60bcddcfc155abdb3e60b8e3d9da453433bfd08cb91590488f91849fdef907232400b99e8d66e2139531a468144cc25574e4dde0e","peerEndpoint":"","syncExpectation":"history_after_claim","createdAt":"2025-01-02T03:04:05Z"}"#,
);

mod suite_01;
mod suite_02;
