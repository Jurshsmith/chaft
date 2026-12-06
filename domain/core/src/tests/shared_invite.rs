use chaft_identity::{DeviceIdentity, InvitationCapability};
use chaft_types::{
    CoordinationAdmission, CoordinationClaim, CoordinationClaimFields, CoordinationPermit,
    CoordinationPermitFields, CoordinationRegistration, CoordinationRegistrationFields,
};

use super::*;

const INVITE_ID: &str = "inv_shared";
const EXPIRY: &str = "2030-01-01T00:00:00Z";
const EXPIRY_MS: u64 = 1_893_456_000_000;

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

struct SharedInviteFixture {
    workspace_id: WorkspaceId,
    issuer: DeviceIdentity,
    coordinator: DeviceIdentity,
    capability: InvitationCapability,
    member: DeviceIdentity,
}

impl SharedInviteFixture {
    fn new() -> Self {
        Self {
            workspace_id: WorkspaceId::new(),
            issuer: DeviceIdentity::generate(),
            coordinator: DeviceIdentity::generate(),
            capability: InvitationCapability::generate(),
            member: DeviceIdentity::generate(),
        }
    }

    fn context(&self) -> WorkspaceState {
        let mut state = WorkspaceState::new(self.workspace_id.clone());
        state
            .apply_ready_event(&workspace_root(&self.workspace_id, self.issuer.device_id()))
            .unwrap();
        for body in [
            EventBody::MemberInvited {
                invitee_device_id: self.member.device_id().clone(),
                role: WorkspaceRole::Member,
            },
            EventBody::WorkspaceInviteCapabilityCreated {
                invite_id: INVITE_ID.to_owned(),
                display_name: "Shared invite".to_owned(),
                role: WorkspaceRole::Member,
                expires_at: EXPIRY.to_owned(),
                capability_public_key: hex(&self.capability.verifying_key_bytes()),
                sync_expectation: hex(&self.coordinator.verifying_key_bytes()),
                max_claims: Some(2),
            },
        ] {
            state
                .apply_ready_event(&signed(SignableEvent::new(
                    self.workspace_id.clone(),
                    None,
                    self.issuer.device_id().clone(),
                    body,
                )))
                .unwrap();
        }
        state
    }

    fn redemption(
        &self,
        author: &DeviceIdentity,
        claimant: &DeviceIdentity,
        coordinator: &DeviceIdentity,
        request_id: &str,
        slot: u32,
    ) -> SignedEvent {
        let registration_fields = CoordinationRegistrationFields {
            workspace_id: self.workspace_id.0.clone(),
            invite_id: INVITE_ID.to_owned(),
            issuer_device_id: self.issuer.device_id().0.clone(),
            issuer_public_key: hex(&self.issuer.verifying_key_bytes()),
            capability_public_key: hex(&self.capability.verifying_key_bytes()),
            max_claims: 2,
            expires_at_ms: EXPIRY_MS,
            coordinator_public_key: hex(&coordinator.verifying_key_bytes()),
            coordinator_url: "https://coordination.example.invalid/".to_owned(),
        };
        let registration = CoordinationRegistration {
            issuer_signature: hex(&self
                .issuer
                .sign_bytes(&registration_fields.signing_bytes().unwrap())),
            fields: registration_fields,
        };
        let claim_fields = CoordinationClaimFields {
            workspace_id: self.workspace_id.0.clone(),
            invite_id: INVITE_ID.to_owned(),
            request_id: request_id.to_owned(),
            claimant_device_id: claimant.device_id().0.clone(),
            claimant_public_key: hex(&claimant.verifying_key_bytes()),
            response_public_key: hex(&[2; 32]),
            request_digest: hex(&[3; 32]),
        };
        let claim_message = claim_fields.signing_bytes().unwrap();
        let permit_fields = CoordinationPermitFields {
            claim: claim_fields.clone(),
            slot,
            redeemed_at_ms: EXPIRY_MS - 1,
        };
        let proof = CoordinationAdmission {
            registration,
            claim: CoordinationClaim {
                device_signature: hex(&claimant.sign_bytes(&claim_message)),
                capability_signature: hex(&self.capability.sign(&claim_message)),
                fields: claim_fields,
            },
            permit: CoordinationPermit {
                coordinator_signature: hex(
                    &coordinator.sign_bytes(&permit_fields.signing_bytes().unwrap())
                ),
                fields: permit_fields,
            },
        };
        signed(SignableEvent::new(
            self.workspace_id.clone(),
            None,
            author.device_id().clone(),
            EventBody::WorkspaceInviteRedeemed {
                invite_id: INVITE_ID.to_owned(),
                request_id: request_id.to_owned(),
                invitee_device_id: claimant.device_id().clone(),
                proof_json: serde_json::to_string(&proof).unwrap(),
            },
        ))
    }
}

#[test]
fn coordinated_invite_accepts_one_member_per_slot_without_legacy_bypass() {
    let fixture = SharedInviteFixture::new();
    let mut state = fixture.context();
    let claimant = DeviceIdentity::generate();
    let second_claimant = DeviceIdentity::generate();
    let outsider = DeviceIdentity::generate();
    let redemption = fixture.redemption(
        &fixture.member,
        &claimant,
        &fixture.coordinator,
        "req_first",
        1,
    );
    let wrong_coordinator =
        fixture.redemption(&fixture.member, &claimant, &outsider, "req_first", 1);
    let unauthorized_author =
        fixture.redemption(&outsider, &claimant, &fixture.coordinator, "req_first", 1);
    let legacy_claim = capability_invite_claim(
        &fixture.workspace_id,
        fixture.issuer.device_id(),
        INVITE_ID,
        &claimant.device_id().0,
        "req_first",
    );

    assert!(state.apply_ready_event(&unauthorized_author).is_err());
    assert_eq!(
        state.apply_ready_event(&wrong_coordinator),
        Err(CoreError::Authorization(
            AuthorizationError::InvalidInviteRedemption,
        )),
    );
    assert_eq!(
        state.apply_ready_event(&legacy_claim),
        Err(CoreError::Authorization(
            AuthorizationError::InvalidInviteRedemption,
        )),
    );
    let snapshot = state.access_index().to_trust_snapshot().unwrap();
    for event in [&redemption, &legacy_claim] {
        assert_eq!(
            authorize_event_with_trust_snapshot(&snapshot, event),
            Err(AuthorizationError::InvalidInviteRedemption),
        );
    }
    assert_eq!(state.invites[INVITE_ID].claim_count, 0);

    state.apply_ready_event(&redemption).unwrap();
    assert_eq!(
        state.members[claimant.device_id()].role,
        WorkspaceRole::Member,
    );
    assert_eq!(
        state.members[claimant.device_id()].membership_event_id,
        redemption.event_id,
    );

    let reused_slot = fixture.redemption(
        &fixture.member,
        &second_claimant,
        &fixture.coordinator,
        "req_second",
        1,
    );
    assert!(matches!(
        state.apply_ready_event(&reused_slot),
        Err(CoreError::Authorization(
            AuthorizationError::InviteAlreadyClaimed { .. }
        )),
    ));
    assert!(!state.members.contains_key(second_claimant.device_id()));
    assert_eq!(state.invites[INVITE_ID].claim_count, 1);

    let next_slot = fixture.redemption(
        &fixture.member,
        &second_claimant,
        &fixture.coordinator,
        "req_second",
        2,
    );
    state.apply_ready_event(&next_slot).unwrap();
    assert_eq!(
        state.members[second_claimant.device_id()].role,
        WorkspaceRole::Member,
    );
    assert_eq!(state.invites[INVITE_ID].claim_count, 2);
    assert_eq!(
        state.invites[INVITE_ID].status,
        WorkspaceInviteStatus::Accepted
    );
}
