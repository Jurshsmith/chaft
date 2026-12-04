/-
  RedCounterexamplesDomainVM.lean
  -------------------------------
  Machine-checked Red falsification theorems (ZERO `sorry`, ZERO `admit`, ZERO `axiom`)
  demonstrating bugs DOM-01 through DOM-04 and VM-01 through VM-03 against the
  `CurrentModel` specifications in `DomainCoreAuth.lean` and `ViewModelProjection.lean`.
-/

import ChaftFormal.DomainCoreAuth
import ChaftFormal.ViewModelProjection

namespace ChaftFormal.RedCounterexamplesDomainVM

open ChaftFormal.DomainCoreAuth
open ChaftFormal.ViewModelProjection

private def mkEvent
    (eventId : EventId)
    (author : DeviceId)
    (parents : List EventId)
    (physicalMs : Int)
    (body : EventBody)
    (channelId : Option ChannelId := none) : SignedEvent :=
  { eventId := eventId
    workspaceId := "ws1"
    channelId := channelId
    authorDeviceId := author
    parents := parents
    timestamp := { physicalMs := physicalMs, logical := 0 }
    body := body }

-- ============================================================================
-- DOM-01 Part A: `trust_snapshot_from_events` raw slice order resurrection
-- ============================================================================

def dom01Root : SignedEvent :=
  mkEvent "evt_root" "alice" [] 100 (.WorkspaceCreated "Chaft")

def dom01ChPub : SignedEvent :=
  mkEvent "evt_ch_pub" "alice" ["evt_root"] 110 (.ChannelCreated "ch_pub" "general" false)

def dom01InviteBob : SignedEvent :=
  mkEvent "evt_invite_bob" "alice" ["evt_root"] 120 (.MemberInvited "bob" .Member)

def dom01RemoveBob : SignedEvent :=
  mkEvent "evt_remove_bob" "alice" ["evt_invite_bob"] 130 (.MemberRemoved "bob")

/-- Input slice places `MemberRemoved` BEFORE `MemberInvited`, even though
    causal order (`parents`) applies `MemberInvited` first and `MemberRemoved` second. -/
def dom01PartAEvents : List SignedEvent :=
  [dom01Root, dom01ChPub, dom01RemoveBob, dom01InviteBob]

def dom01BobPost : SignedEvent :=
  mkEvent "evt_bob_post" "bob" ["evt_ch_pub"] 140 (.MessageCreated "msg_bob" "hello") (some "ch_pub")

theorem dom01_partA_state_removes_bob :
    ∃ st report,
      DomainCoreAuth.CurrentModel.applyBatch (DomainCoreAuth.CurrentModel.emptyState "ws1") dom01PartAEvents = .ok (st, report) ∧
      assocContains "bob" st.members = false ∧
      report.appliedEvents = ["evt_root", "evt_ch_pub", "evt_invite_bob", "evt_remove_bob"] := by
  refine ⟨_, _, rfl, rfl, rfl⟩

theorem dom01_partA_history_rejects_removed_bob :
    DomainCoreAuth.CurrentModel.authorizeEventWithHistory dom01PartAEvents dom01BobPost =
      .error (.NotAMember "bob") := by
  decide

theorem dom01_partA_trust_snapshot_resurrects_bob :
    ∃ snap rootEv,
      DomainCoreAuth.CurrentModel.trustSnapshotFromEvents "ws1" dom01PartAEvents = .ok (snap, rootEv) ∧
      snap.roles = [{ deviceId := "bob", role := .Member }] ∧
      DomainCoreAuth.CurrentModel.authorizeEventWithTrustSnapshot snap dom01BobPost = .ok () := by
  refine ⟨_, _, rfl, rfl, rfl⟩

-- ============================================================================
-- DOM-01 Part B: `MemberInvited` overwrites existing Owner/root to Guest
-- ============================================================================

def dom01InviteCarolAdmin : SignedEvent :=
  mkEvent "evt_invite_carol" "alice" ["evt_root"] 120 (.MemberInvited "carol" .Admin)

def dom01CarolDemotesAlice : SignedEvent :=
  mkEvent "evt_carol_demote" "carol" ["evt_invite_carol"] 130 (.MemberInvited "alice" .Guest)

def dom01PartBEvents : List SignedEvent :=
  [dom01Root, dom01InviteCarolAdmin, dom01CarolDemotesAlice]

def dom01AliceCreateChan : SignedEvent :=
  mkEvent "evt_alice_chan" "alice" ["evt_carol_demote"] 140 (.ChannelCreated "ch1" "general" false)

theorem dom01_partB_admin_demotes_root_owner_to_guest :
    ∃ st report,
      DomainCoreAuth.CurrentModel.applyBatch (DomainCoreAuth.CurrentModel.emptyState "ws1") dom01PartBEvents = .ok (st, report) ∧
      report.gaps = [] ∧
      assocGet "alice" st.accessIndex.roles = some .Guest ∧
      (assocGet "alice" st.members).map (·.role) = some .Guest := by
  refine ⟨_, _, rfl, rfl, rfl, rfl⟩

theorem dom01_partB_demoted_owner_loses_channel_creation :
    DomainCoreAuth.CurrentModel.authorizeEventWithHistory dom01PartBEvents dom01AliceCreateChan =
      .error (.InsufficientRole .Guest "create_channel") := by
  decide

-- ============================================================================
-- DOM-02: `trust_snapshot_for_events` omits `ChannelCreated` and peer link
-- ============================================================================

def dom02Ch1 : SignedEvent :=
  mkEvent "evt_ch1" "alice" ["evt_root"] 110 (.ChannelCreated "ch1" "secret" true)

def dom02DupCh1 : SignedEvent :=
  mkEvent "evt_dup_ch1" "alice" ["evt_ch1"] 120 (.ChannelCreated "ch1" "public" false)

def dom02ChHistory : List SignedEvent :=
  [dom01Root, dom02Ch1]

theorem dom02_partA_duplicate_channel_bypasses_pruned_snapshot :
    ∃ snap rootEv,
      DomainCoreAuth.CurrentModel.authorizeEventWithHistory dom02ChHistory dom02DupCh1 =
        .error (.ChannelAlreadyCreated "ch1") ∧
      DomainCoreAuth.CurrentModel.trustSnapshotFromEvents "ws1" dom02ChHistory = .ok (snap, rootEv) ∧
      let pruned := DomainCoreAuth.CurrentModel.trustSnapshotForEvents snap [dom02DupCh1]
      pruned.channels = [] ∧
      DomainCoreAuth.CurrentModel.authorizeEventWithTrustSnapshot pruned dom02DupCh1 = .ok () := by
  refine ⟨_, _, rfl, rfl, rfl, rfl⟩

def dom02InviteBob : SignedEvent :=
  mkEvent "evt_invite_bob" "alice" ["evt_root"] 110 (.MemberInvited "bob" .Member)

def dom02InviteCarol : SignedEvent :=
  mkEvent "evt_invite_carol" "alice" ["evt_root"] 115 (.MemberInvited "carol" .Member)

def dom02LinkCarol : SignedEvent :=
  mkEvent "evt_link_carol" "carol" ["evt_invite_carol"] 120 (.PersonDeviceLinked "person1" "carol")

def dom02LinkBobSamePerson : SignedEvent :=
  mkEvent "evt_link_bob" "bob" ["evt_invite_bob", "evt_link_carol"] 130 (.PersonDeviceLinked "person1" "bob")

def dom02LinkHistory : List SignedEvent :=
  [dom01Root, dom02InviteBob, dom02InviteCarol, dom02LinkCarol]

theorem dom02_partB_person_already_linked_bypasses_pruned_snapshot :
    ∃ snap rootEv,
      DomainCoreAuth.CurrentModel.authorizeEventWithHistory dom02LinkHistory dom02LinkBobSamePerson =
        .error (.PersonAlreadyLinked "person1" "carol" "bob") ∧
      DomainCoreAuth.CurrentModel.trustSnapshotFromEvents "ws1" dom02LinkHistory = .ok (snap, rootEv) ∧
      let pruned := DomainCoreAuth.CurrentModel.trustSnapshotForEvents snap [dom02LinkBobSamePerson]
      pruned.personDeviceLinks = [] ∧
      DomainCoreAuth.CurrentModel.authorizeEventWithTrustSnapshot pruned dom02LinkBobSamePerson = .ok () := by
  refine ⟨_, _, rfl, rfl, rfl, rfl⟩

-- ============================================================================
-- DOM-03: Missing uniqueness check on `message_id` and `invite_id`
-- ============================================================================

def dom03AliceMsg : SignedEvent :=
  mkEvent "evt_alice_msg" "alice" ["evt_ch_pub"] 130 (.MessageCreated "msg1" "alice original") (some "ch_pub")

def dom03BobHijackMsg : SignedEvent :=
  mkEvent "evt_bob_hijack" "bob" ["evt_alice_msg"] 140 (.MessageCreated "msg1" "bob hijacked") (some "ch_pub")

def dom03BobDeleteMsg : SignedEvent :=
  mkEvent "evt_bob_delete" "bob" ["evt_bob_hijack"] 150 (.MessageDeleted "msg1") (some "ch_pub")

def dom03AliceEditMsg : SignedEvent :=
  mkEvent "evt_alice_edit" "alice" ["evt_bob_hijack"] 160 (.MessageEdited "msg1" "alice edit") (some "ch_pub")

def dom03MsgEvents : List SignedEvent :=
  [dom01Root, dom01ChPub, dom01InviteBob, dom03AliceMsg, dom03BobHijackMsg, dom03BobDeleteMsg]

theorem dom03_partA_message_id_hijack_and_delete :
    ∃ st report,
      DomainCoreAuth.CurrentModel.applyBatch (DomainCoreAuth.CurrentModel.emptyState "ws1") dom03MsgEvents = .ok (st, report) ∧
      report.gaps = [] ∧
      (assocGet "msg1" st.messages).map (·.authorEventId) = some "evt_bob_hijack" ∧
      (assocGet "msg1" st.messages).map (·.deleted) = some true ∧
      (assocGet "msg1" st.accessIndex.messages).bind (·.authorDeviceId) = some "bob" ∧
      DomainCoreAuth.CurrentModel.authorizeEventWithHistory
        [dom01Root, dom01ChPub, dom01InviteBob, dom03AliceMsg, dom03BobHijackMsg]
        dom03AliceEditMsg = .error (.MessageMutationDenied "msg1" "alice" "bob") := by
  refine ⟨_, _, rfl, rfl, rfl, rfl, rfl, rfl⟩

def dom03CreateInv : SignedEvent :=
  mkEvent "evt_inv_create" "alice" ["evt_root"] 110 (.WorkspaceInviteCapabilityCreated "inv1" .Member 1)

def dom03ClaimInv1 : SignedEvent :=
  mkEvent "evt_inv_claim1" "alice" ["evt_inv_create"] 120 (.WorkspaceInviteClaimed "inv1" "bob" "req1")

def dom03RevokeInv : SignedEvent :=
  mkEvent "evt_inv_revoke" "alice" ["evt_inv_claim1"] 130 (.WorkspaceInviteResolved "inv1" .Revoked)

def dom03RecreateInv : SignedEvent :=
  mkEvent "evt_inv_recreate" "alice" ["evt_inv_revoke"] 140 (.WorkspaceInviteCapabilityCreated "inv1" .Member 1)

def dom03ClaimInv2 : SignedEvent :=
  mkEvent "evt_inv_claim2" "alice" ["evt_inv_recreate"] 150 (.WorkspaceInviteClaimed "inv1" "carol" "req2")

def dom03InviteEvents : List SignedEvent :=
  [dom01Root, dom03CreateInv, dom03ClaimInv1, dom03RevokeInv, dom03RecreateInv]

theorem dom03_partB_invite_id_reemit_resets_revoked_and_claim_count :
    ∃ st report,
      DomainCoreAuth.CurrentModel.applyBatch (DomainCoreAuth.CurrentModel.emptyState "ws1") dom03InviteEvents = .ok (st, report) ∧
      report.gaps = [] ∧
      assocGet "inv1" st.accessIndex.invites = some {
        maxClaims := 1
        claimCount := 0
        revoked := false
        inviteeDeviceId := none
      } ∧
      DomainCoreAuth.CurrentModel.authorizeEventWithHistory dom03InviteEvents dom03ClaimInv2 = .ok () := by
  refine ⟨_, _, rfl, rfl, rfl, rfl⟩

-- ============================================================================
-- DOM-04: `apply_batch` is non-confluent across event permutations
-- ============================================================================

def dom04BobConcurrentMsg : SignedEvent :=
  mkEvent "evt_bob_msg" "bob" ["evt_invite_bob", "evt_ch_pub"] 135 (.MessageCreated "msg_conc" "concurrent") (some "ch_pub")

def dom04PermE1 : List SignedEvent :=
  [dom01Root, dom01ChPub, dom01InviteBob, dom01RemoveBob, dom04BobConcurrentMsg]

def dom04PermE2 : List SignedEvent :=
  [dom01Root, dom01ChPub, dom01InviteBob, dom04BobConcurrentMsg, dom01RemoveBob]

theorem dom04_permutations_perm : List.Perm dom04PermE1 dom04PermE2 :=
  List.Perm.cons _ (List.Perm.cons _ (List.Perm.cons _ (List.Perm.swap _ _ _)))

theorem dom04_apply_batch_non_confluent :
    DomainCoreAuth.CurrentModel.applyBatch (DomainCoreAuth.CurrentModel.emptyState "ws1") dom04PermE1 ≠
    DomainCoreAuth.CurrentModel.applyBatch (DomainCoreAuth.CurrentModel.emptyState "ws1") dom04PermE2 := by
  decide

theorem dom04_apply_batch_witness_difference :
    ∃ st1 rep1 st2 rep2,
      DomainCoreAuth.CurrentModel.applyBatch (DomainCoreAuth.CurrentModel.emptyState "ws1") dom04PermE1 = .ok (st1, rep1) ∧
      DomainCoreAuth.CurrentModel.applyBatch (DomainCoreAuth.CurrentModel.emptyState "ws1") dom04PermE2 = .ok (st2, rep2) ∧
      assocContains "msg_conc" st1.messages = false ∧
      rep1.gaps.length = 1 ∧
      assocContains "msg_conc" st2.messages = true ∧
      rep2.gaps = [] := by
  refine ⟨_, _, _, _, rfl, rfl, rfl, rfl, rfl, rfl⟩

-- ============================================================================
-- VM-01: `channel_access_history_by_channel` leaks unapplied / invalid events
-- ============================================================================

def vm01PrivCh : SignedEvent :=
  mkEvent "evt_priv_ch" "alice" ["evt_root"] 110 (.ChannelCreated "ch_priv" "secret" true)

def vm01GapGrant : SignedEvent :=
  mkEvent "evt_gap_grant" "alice" ["evt_missing_parent"] 120 (.ChannelMemberAdded "ch_priv" "mallory") (some "ch_priv")

def vm01ForgedGrant : SignedEvent :=
  mkEvent "evt_forged_grant" "mallory" ["evt_priv_ch"] 130 (.ChannelMemberAdded "ch_priv" "evil") (some "ch_priv")

def vm01AppliedOnly : List SignedEvent :=
  [dom01Root, vm01PrivCh]

def vm01AllEvents : List SignedEvent :=
  [dom01Root, vm01PrivCh, vm01GapGrant, vm01ForgedGrant]

theorem vm01_access_history_leaks_unapplied_and_forged_events :
    ∃ st report,
      DomainCoreAuth.CurrentModel.applyBatch (DomainCoreAuth.CurrentModel.emptyState "ws1") vm01AppliedOnly = .ok (st, report) ∧
      !(report.appliedEvents.contains "evt_gap_grant") ∧
      !(report.appliedEvents.contains "evt_forged_grant") ∧
      let snap := ViewModelProjection.CurrentModel.workspaceSnapshotFromStateReport
        "ws1" st report vm01AllEvents (some "alice") [] WorkspaceSnapshotOptions.full
      ∃ chSnap ∈ snap.channels,
        chSnap.channelId = "ch_priv" ∧
        (chSnap.accessHistory.any (·.eventId == "evt_gap_grant")) = true ∧
        (chSnap.accessHistory.any (·.eventId == "evt_forged_grant")) = true := by
  refine ⟨_, _, rfl, rfl, rfl, ?_⟩
  decide

-- ============================================================================
-- VM-02: Timeline pagination across `MissingHistoryGap` + leading gap boundary
-- ============================================================================

def vm02Msg1 : SignedEvent :=
  mkEvent "evt_m1" "alice" ["evt_ch_pub"] 1000 (.MessageCreated "m1" "first") (some "ch_pub")

def vm02Msg2 : SignedEvent :=
  mkEvent "evt_m2" "alice" ["evt_m1"] 2000 (.MessageCreated "m2" "second") (some "ch_pub")

def vm02GapEv : SignedEvent :=
  mkEvent "evt_gap" "alice" ["evt_missing"] 1500 (.MessageCreated "m_gap" "gap") (some "ch_pub")

def vm02InvalidAfterGap : InvalidSignatureSnapshot :=
  { eventId := "evt_inv_after_gap"
    channelId := some "ch_pub"
    authorDeviceId := "alice"
    physicalMs := 3000
    reason := "invalid signature" }

def vm02Events : List SignedEvent :=
  [dom01Root, dom01ChPub, vm02Msg1, vm02Msg2, vm02GapEv]

theorem vm02_partA_window_across_gap_breaks_day_boundary :
    ∃ st report,
      DomainCoreAuth.CurrentModel.applyBatch (DomainCoreAuth.CurrentModel.emptyState "ws1") vm02Events = .ok (st, report) ∧
      let eventsById := ViewModelProjection.CurrentModel.buildEventsById vm02Events
      let full := (ViewModelProjection.CurrentModel.renderTimeline report eventsById st (some "alice") [vm02InvalidAfterGap] WorkspaceSnapshotOptions.full).2
      let win := (ViewModelProjection.CurrentModel.renderTimeline report eventsById st (some "alice") [vm02InvalidAfterGap]
        { timelineChannelId := none, timelineStart := some 3, timelineLimit := some 1 }).2
      full.length = 4 ∧
      win.length = 1 ∧
      (full[3]?.map (·.dayBoundary)) = some false ∧
      (win[0]?.map (·.dayBoundary)) = some true ∧
      win ≠ (full.drop 3).take 1 := by
  refine ⟨_, _, rfl, rfl, rfl, rfl, rfl, ?_⟩
  decide

def vm02LeadingGapOnly : List SignedEvent :=
  [dom01Root, dom01ChPub, vm02GapEv]

theorem vm02_partB_leading_gap_gets_day_boundary_with_none_timestamp :
    ∃ st report,
      DomainCoreAuth.CurrentModel.applyBatch (DomainCoreAuth.CurrentModel.emptyState "ws1") vm02LeadingGapOnly = .ok (st, report) ∧
      let eventsById := ViewModelProjection.CurrentModel.buildEventsById vm02LeadingGapOnly
      let full := (ViewModelProjection.CurrentModel.renderTimeline report eventsById st (some "alice") [] WorkspaceSnapshotOptions.full).2
      full.length = 1 ∧
      (full[0]?.map (·.kind)) = some .MissingHistoryGap ∧
      (full[0]?.bind (·.physicalMs)) = none ∧
      (full[0]?.map (·.dayBoundary)) = some true := by
  refine ⟨_, _, rfl, rfl, rfl, rfl, rfl⟩

-- ============================================================================
-- VM-03: `WorkspaceSnapshot` leaks private-channel gaps & invalid signatures
-- ============================================================================

def vm03PrivGapEv : SignedEvent :=
  mkEvent "evt_priv_gap" "alice" ["evt_missing_priv"] 5000 (.MessageCreated "m_priv_gap" "secret gap") (some "ch_priv")

def vm03PrivInvalid : InvalidSignatureSnapshot :=
  { eventId := "evt_priv_invalid"
    channelId := some "ch_priv"
    authorDeviceId := "alice"
    physicalMs := 6000
    reason := "invalid signature" }

def vm03Events : List SignedEvent :=
  [dom01Root, dom01InviteBob, vm01PrivCh, vm03PrivGapEv]

theorem vm03_snapshot_leaks_private_channel_gaps_and_invalid_sigs_to_non_member :
    ∃ st report,
      DomainCoreAuth.CurrentModel.applyBatch (DomainCoreAuth.CurrentModel.emptyState "ws1") vm03Events = .ok (st, report) ∧
      DomainCoreAuth.CurrentModel.stateChannelAccessibleTo st "ch_priv" "bob" = false ∧
      let snap := ViewModelProjection.CurrentModel.workspaceSnapshotFromStateReport
        "ws1" st report vm03Events (some "bob") [vm03PrivInvalid] WorkspaceSnapshotOptions.full
      snap.channels = [] ∧
      snap.gapCount = 1 ∧
      snap.gaps = [{ eventId := "evt_priv_gap", missingParentIds := ["evt_missing_priv"] }] ∧
      snap.invalidSignatureCount = 1 ∧
      snap.invalidSignatures = [vm03PrivInvalid] := by
  refine ⟨_, _, rfl, rfl, rfl, rfl, rfl, rfl, rfl⟩

end ChaftFormal.RedCounterexamplesDomainVM
