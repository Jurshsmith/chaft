use std::fmt::Write as _;

use chaft_identity::{DeviceIdentity, InvitationCapability};
use chaft_types::{
    ChannelId, EventBody, HybridTimestamp, PeerInviteClaim, PeerInviteClaimFields, SignableEvent,
    SignedEvent, WorkspaceId, WorkspaceInviteResolution, WorkspaceRole,
};

use crate::{AuthorizationError, WorkspaceAccessIndex, WorkspaceInviteStatus, WorkspaceState};

const INVITE_ID: &str = "inv_peer";
const REQUEST_ID: &str = "req_peer";
const CREATED_MS: i64 = 1_800_000_000_000;
const EXPIRES_MS: i64 = 1_893_456_000_000;
const REDEEMED_MS: i64 = CREATED_MS + 100;

fn hex(bytes: &[u8]) -> String {
    let mut result = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        write!(&mut result, "{byte:02x}").unwrap();
    }
    result
}

fn signed(
    workspace_id: &WorkspaceId,
    author: &DeviceIdentity,
    body: EventBody,
    parents: &[&SignedEvent],
    physical_ms: i64,
) -> SignedEvent {
    let mut event =
        SignableEvent::new(workspace_id.clone(), None, author.device_id().clone(), body);
    event.parents = parents.iter().map(|event| event.event_id.clone()).collect();
    event.timestamp = HybridTimestamp {
        physical_ms,
        logical: 0,
    };
    author.sign_event(event)
}

struct Fixture {
    workspace_id: WorkspaceId,
    owner: DeviceIdentity,
    first_peer: DeviceIdentity,
    second_peer: DeviceIdentity,
    invitee: DeviceIdentity,
    capability: InvitationCapability,
    history: Vec<SignedEvent>,
}

impl Fixture {
    fn new() -> Self {
        let workspace_id = WorkspaceId::new();
        let owner = DeviceIdentity::generate();
        let first_peer = DeviceIdentity::generate();
        let second_peer = DeviceIdentity::generate();
        let invitee = DeviceIdentity::generate();
        let capability = InvitationCapability::generate();
        let root = signed(
            &workspace_id,
            &owner,
            EventBody::WorkspaceCreated {
                name: "Peer invite test".to_owned(),
            },
            &[],
            CREATED_MS - 1,
        );
        let member_event = |peer: &DeviceIdentity| {
            signed(
                &workspace_id,
                &owner,
                EventBody::MemberInvited {
                    invitee_device_id: peer.device_id().clone(),
                    role: WorkspaceRole::Member,
                },
                &[&root],
                CREATED_MS,
            )
        };
        let first = member_event(&first_peer);
        let second = member_event(&second_peer);
        let invite = signed(
            &workspace_id,
            &owner,
            EventBody::WorkspacePeerInviteCreated {
                invite_id: INVITE_ID.to_owned(),
                display_name: "Team".to_owned(),
                expires_at: "2030-01-01T00:00:00Z".to_owned(),
                capability_public_key: hex(&capability.verifying_key_bytes()),
            },
            &[&root],
            CREATED_MS,
        );
        Self {
            workspace_id,
            owner,
            first_peer,
            second_peer,
            invitee,
            capability,
            history: vec![root, first, second, invite],
        }
    }

    fn index(&self) -> WorkspaceAccessIndex {
        let mut index = WorkspaceAccessIndex::new(self.workspace_id.clone());
        for event in &self.history {
            index.authorize_and_apply(event).unwrap();
        }
        index
    }

    fn claim(&self, claimant: &DeviceIdentity, request_id: &str) -> PeerInviteClaim {
        let fields = PeerInviteClaimFields {
            workspace_id: self.workspace_id.0.clone(),
            invite_id: INVITE_ID.to_owned(),
            request_id: request_id.to_owned(),
            claimant_device_id: claimant.device_id().0.clone(),
            claimant_public_key: hex(&claimant.verifying_key_bytes()),
            response_public_key: "ab".repeat(32),
            request_digest: "cd".repeat(32),
        };
        let bytes = fields.signing_bytes().unwrap();
        PeerInviteClaim {
            fields,
            device_signature: hex(&claimant.sign_bytes(&bytes)),
            capability_signature: hex(&self.capability.sign(&bytes)),
        }
    }

    fn redemption(
        &self,
        author: &DeviceIdentity,
        proof: &PeerInviteClaim,
        redeemed_ms: i64,
        parent: &SignedEvent,
    ) -> SignedEvent {
        signed(
            &self.workspace_id,
            author,
            EventBody::WorkspacePeerInviteRedeemed {
                invite_id: INVITE_ID.to_owned(),
                request_id: proof.fields.request_id.clone(),
                invitee_device_id: chaft_types::DeviceId(proof.fields.claimant_device_id.clone()),
                redeemed_at_ms: redeemed_ms.try_into().unwrap(),
                proof_json: serde_json::to_string(proof).unwrap(),
            },
            &[parent],
            redeemed_ms,
        )
    }
}

#[test]
fn peer_invite_duplicate_witnesses_preserve_one_membership_and_valid_descendants() {
    let fixture = Fixture::new();
    let issue = &fixture.history[3];
    let proof = fixture.claim(&fixture.invitee, REQUEST_ID);
    let first = fixture.redemption(&fixture.first_peer, &proof, REDEEMED_MS, issue);
    let duplicate = fixture.redemption(&fixture.second_peer, &proof, REDEEMED_MS, issue);
    let another_device = DeviceIdentity::generate();
    let another_claim = fixture.claim(&another_device, "req_another_device");
    let another_member =
        fixture.redemption(&fixture.first_peer, &another_claim, REDEEMED_MS, issue);
    let authored_message_channel = signed(
        &fixture.workspace_id,
        &fixture.invitee,
        EventBody::ChannelCreated {
            channel_id: ChannelId::new(),
            name: "New room".to_owned(),
            is_private: false,
        },
        &[&duplicate],
        REDEEMED_MS + 1,
    );
    let mut all = fixture.history.clone();
    all.extend([first, duplicate, another_member, authored_message_channel]);
    let mut forward = WorkspaceState::new(fixture.workspace_id.clone());
    let forward_report = forward.apply_batch(&all).unwrap();
    assert_eq!(forward_report.applied_events.len(), all.len());
    all.reverse();
    let mut reverse = WorkspaceState::new(fixture.workspace_id);
    let reverse_report = reverse.apply_batch(&all).unwrap();
    assert_eq!(reverse_report.applied_events.len(), all.len());
    assert_eq!(forward.members, reverse.members);
    assert_eq!(
        forward.members[fixture.invitee.device_id()].role,
        WorkspaceRole::Member
    );
    assert_eq!(
        forward.members[another_device.device_id()].role,
        WorkspaceRole::Member
    );
    let invite = &forward.invites[INVITE_ID];
    assert!(invite.peer_delegated);
    assert_eq!(invite.claim_count, 2);
    assert_eq!(invite.status, WorkspaceInviteStatus::Invited);
}

#[test]
fn peer_invite_rejects_scope_changes_expiry_revocation_and_compaction() {
    let fixture = Fixture::new();
    let issue = &fixture.history[3];
    let proof = fixture.claim(&fixture.invitee, REQUEST_ID);
    let mut index = fixture.index();
    let assert_invalid = |event: &SignedEvent| {
        assert!(matches!(
            index.authorize(event),
            Err(AuthorizationError::InvalidPeerInvite { .. })
        ))
    };
    let mut tampered = proof.clone();
    tampered.fields.request_id = "req_tampered".to_owned();
    assert_invalid(&fixture.redemption(&fixture.first_peer, &tampered, REDEEMED_MS, issue));
    assert_invalid(&fixture.redemption(
        &fixture.first_peer,
        &proof,
        REDEEMED_MS,
        &fixture.history[0],
    ));
    let would_use_legacy_proof = signed(
        &fixture.workspace_id,
        &fixture.owner,
        EventBody::WorkspaceInviteClaimed {
            invite_id: INVITE_ID.to_owned(),
            request_id: REQUEST_ID.to_owned(),
            invitee_device_id: fixture.invitee.device_id().clone(),
        },
        &[issue],
        REDEEMED_MS,
    );
    assert_invalid(&would_use_legacy_proof);
    let expired = fixture.redemption(&fixture.first_peer, &proof, EXPIRES_MS, issue);
    assert!(matches!(
        index.authorize(&expired),
        Err(AuthorizationError::PeerInviteExpired { .. })
    ));
    let fresh = fixture.redemption(&fixture.first_peer, &proof, REDEEMED_MS, issue);
    let compact =
        WorkspaceAccessIndex::from_trust_snapshot(&index.to_trust_snapshot().unwrap()).unwrap();
    assert!(matches!(
        compact.authorize(&fresh),
        Err(AuthorizationError::PeerInviteHistoryRequired { .. })
    ));
    let revocation = signed(
        &fixture.workspace_id,
        &fixture.owner,
        EventBody::WorkspaceInviteResolved {
            invite_id: INVITE_ID.to_owned(),
            resolution: WorkspaceInviteResolution::Revoked,
        },
        &[issue],
        REDEEMED_MS - 1,
    );
    index.authorize_and_apply(&revocation).unwrap();
    let later_head = signed(
        &fixture.workspace_id,
        &fixture.owner,
        EventBody::WorkspaceDetailsUpdated {
            name: "Renamed".to_owned(),
        },
        &[&revocation],
        REDEEMED_MS - 1,
    );
    index.authorize_and_apply(&later_head).unwrap();
    let mut informed = fresh.event;
    informed.parents.push(later_head.event_id);
    let informed = fixture.first_peer.sign_event(informed);
    assert!(matches!(
        index.authorize(&informed),
        Err(AuthorizationError::InviteRevoked { .. })
    ));
}

#[test]
fn concurrent_peer_invite_revocation_preserves_an_independent_admission() {
    let fixture = Fixture::new();
    let issue = &fixture.history[3];
    let proof = fixture.claim(&fixture.invitee, REQUEST_ID);
    let independent_admission = fixture.redemption(&fixture.first_peer, &proof, REDEEMED_MS, issue);
    let revocation = signed(
        &fixture.workspace_id,
        &fixture.owner,
        EventBody::WorkspaceInviteResolved {
            invite_id: INVITE_ID.to_owned(),
            resolution: WorkspaceInviteResolution::Revoked,
        },
        &[issue],
        REDEEMED_MS - 1,
    );
    let repeat_revocation = signed(
        &fixture.workspace_id,
        &fixture.owner,
        EventBody::WorkspaceInviteResolved {
            invite_id: INVITE_ID.to_owned(),
            resolution: WorkspaceInviteResolution::Revoked,
        },
        &[issue],
        REDEEMED_MS - 2,
    );
    let mut index = fixture.index();
    index.authorize_and_apply(&revocation).unwrap();
    index.authorize_and_apply(&repeat_revocation).unwrap();
    index.authorize_and_apply(&independent_admission).unwrap();
    assert_eq!(
        index.role_for(fixture.invitee.device_id()),
        Some(WorkspaceRole::Member)
    );

    let known_revocation = &repeat_revocation.event_id;
    let informed_claim = fixture.claim(&DeviceIdentity::generate(), "req_aware_of_revocation");
    let mut informed = fixture
        .redemption(&fixture.second_peer, &informed_claim, REDEEMED_MS, issue)
        .event;
    informed.parents.push(known_revocation.clone());
    assert!(matches!(
        index.authorize(&fixture.second_peer.sign_event(informed)),
        Err(AuthorizationError::InviteRevoked { .. })
    ));

    let mut history = fixture.history;
    history.extend([independent_admission.clone(), revocation, repeat_revocation]);
    let mut state = WorkspaceState::new(fixture.workspace_id);
    assert_eq!(
        state.apply_batch(&history).unwrap().applied_events.len(),
        history.len()
    );
    assert_eq!(
        state.members[fixture.invitee.device_id()].membership_event_id,
        independent_admission.event_id
    );
    assert_eq!(
        state.invites[INVITE_ID].status,
        WorkspaceInviteStatus::Revoked
    );
}

#[test]
fn peer_invite_cannot_restore_removed_devices_or_grant_from_guest() {
    let fixture = Fixture::new();
    let issue = &fixture.history[3];
    let proof = fixture.claim(&fixture.invitee, REQUEST_ID);
    let mut index = fixture.index();
    let guest = DeviceIdentity::generate();
    let guest_membership = signed(
        &fixture.workspace_id,
        &fixture.owner,
        EventBody::MemberInvited {
            invitee_device_id: guest.device_id().clone(),
            role: WorkspaceRole::Guest,
        },
        &[&fixture.history[0]],
        REDEEMED_MS - 1,
    );
    index.authorize_and_apply(&guest_membership).unwrap();
    let guest_attempt = fixture.redemption(&guest, &proof, REDEEMED_MS, issue);
    assert!(matches!(
        index.authorize(&guest_attempt),
        Err(AuthorizationError::InsufficientRole {
            role: WorkspaceRole::Guest,
            ..
        })
    ));
    let fresh = fixture.redemption(&fixture.first_peer, &proof, REDEEMED_MS, issue);
    index.authorize_and_apply(&fresh).unwrap();
    let removed = signed(
        &fixture.workspace_id,
        &fixture.owner,
        EventBody::MemberRemoved {
            removed_device_id: fixture.invitee.device_id().clone(),
        },
        &[&fresh],
        REDEEMED_MS + 1,
    );
    index.authorize_and_apply(&removed).unwrap();
    let replay = fixture.redemption(&fixture.second_peer, &proof, REDEEMED_MS + 2, issue);
    assert!(matches!(
        index.authorize(&replay),
        Err(AuthorizationError::InvalidPeerInvite { .. })
    ));
    assert!(index.is_removed_device(fixture.invitee.device_id()));
    assert_eq!(index.role_for(fixture.invitee.device_id()), None);
}
