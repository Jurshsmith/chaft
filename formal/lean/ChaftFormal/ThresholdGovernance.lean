/-
  ThresholdGovernance.lean
  ------------------------
  Formal algebraic verification of Chaft's Asynchronous FROST Ed25519 (t-of-n)
  Threshold Governance protocol (Contract E):
    - `security/crypto/src/threshold.rs`
    - `domain/core/src/threshold_governance.rs`
    - `domain/core/src/bec.rs`

  Proves (zero `sorry`, zero `admit`, zero new `axiom`s):
    1. `less_than_threshold_cannot_finalize`
    2. `duplicate_guardian_share_rejected`
    3. `stale_epoch_share_rejected`
    4. `post_finalization_epoch_strictly_increases`
    5. `share_submission_order_invariant`
-/

import ChaftFormal.CryptoAxioms

namespace ChaftFormal.ThresholdGovernance

open ChaftFormal.CryptoAxioms

abbrev GuardianId := String
abbrev ProposalId := String

inductive GovernanceAction where
  | TransferRootOwnership (newOwner : GuardianId)
  | EmergencyGuardianRecovery (target : GuardianId) (recoveryKey : Bytes32)
  deriving DecidableEq, Repr

structure GovernancePolicy where
  policyId : String
  threshold : Nat
  guardians : List GuardianId
  groupVerifyingKey : Bytes32
  governanceEpoch : Nat
  deriving DecidableEq, Repr

structure GovernanceProposal where
  proposalId : ProposalId
  action : GovernanceAction
  governanceEpoch : Nat
  expiresAtMs : Int
  submittedShares : List GuardianId
  finalized : Bool
  deriving DecidableEq, Repr

structure GovernanceState where
  activeEpoch : Nat
  policy : Option GovernancePolicy
  proposals : ProposalId → Option GovernanceProposal
  rootOwner : GuardianId
  recoveryKeys : List (GuardianId × Bytes32)

def createProposal
    (s : GovernanceState)
    (pid : ProposalId)
    (act : GovernanceAction)
    (epoch : Nat)
    (expiresAtMs : Int) : Option GovernanceState := do
  let _ ← s.policy
  if epoch != s.activeEpoch || expiresAtMs <= 0 then none
  if (s.proposals pid).isSome then none
  let prop : GovernanceProposal := {
    proposalId := pid
    action := act
    governanceEpoch := epoch
    expiresAtMs := expiresAtMs
    submittedShares := []
    finalized := false
  }
  some { s with proposals := fun id => if id == pid then some prop else s.proposals id }

theorem stale_epoch_proposal_rejected
    (s : GovernanceState)
    (pid : ProposalId)
    (act : GovernanceAction)
    (epoch : Nat)
    (expiresAtMs : Int)
    (hne : epoch ≠ s.activeEpoch) :
    createProposal s pid act epoch expiresAtMs = none := by
  unfold createProposal
  cases hpol : s.policy with
  | none => rfl
  | some _ =>
      simp only [Bind.bind, Option.bind]
      have hne_bool : (epoch != s.activeEpoch) = true := bne_iff_ne.mpr hne
      simp [hne_bool]

theorem duplicate_proposal_rejected
    (s : GovernanceState)
    (pid : ProposalId)
    (act : GovernanceAction)
    (epoch : Nat)
    (expiresAtMs : Int)
    (existing : GovernanceProposal)
    (hex : s.proposals pid = some existing) :
    createProposal s pid act epoch expiresAtMs = none := by
  unfold createProposal
  cases hpol : s.policy with
  | none => rfl
  | some _ =>
      simp only [Bind.bind, Option.bind]
      split
      · rfl
      · simp [hex]

def submitShare
    (s : GovernanceState)
    (pid : ProposalId)
    (guardian : GuardianId)
    (shareEpoch : Nat)
    (nowMs : Int) : Option GovernanceState := do
  let pol ← s.policy
  if shareEpoch != s.activeEpoch then none
  if !pol.guardians.contains guardian then none
  let prop ← s.proposals pid
  if prop.finalized then none
  if prop.governanceEpoch != shareEpoch then none
  if nowMs > prop.expiresAtMs then none
  if prop.submittedShares.contains guardian then none
  let prop' : GovernanceProposal :=
    { prop with submittedShares := guardian :: prop.submittedShares }
  some { s with proposals := fun id => if id == pid then some prop' else s.proposals id }

def finalizeProposal
    (s : GovernanceState)
    (pid : ProposalId)
    (act : GovernanceAction)
    (finEpoch : Nat)
    (nowMs : Int)
    (sig : Signature64)
    (msgBytes : Bytes)
    (verifySig : Bytes32 → Bytes → Signature64 → Bool) : Option GovernanceState := do
  let pol ← s.policy
  if finEpoch != s.activeEpoch then none
  let prop ← s.proposals pid
  if prop.finalized then none
  if prop.governanceEpoch != finEpoch then none
  if prop.action != act then none
  if nowMs > prop.expiresAtMs then none
  if prop.submittedShares.length < pol.threshold then none
  if !verifySig pol.groupVerifyingKey msgBytes sig then none
  let prop' : GovernanceProposal := { prop with finalized := true }
  let updatedProposals : ProposalId → Option GovernanceProposal :=
    fun id => if id == pid then some prop' else s.proposals id
  match act with
  | .TransferRootOwnership newOwner =>
      some
        { s with
          activeEpoch := s.activeEpoch + 1
          proposals := updatedProposals
          rootOwner := newOwner }
  | .EmergencyGuardianRecovery target recKey =>
      some
        { s with
          activeEpoch := s.activeEpoch + 1
          proposals := updatedProposals
          recoveryKeys := (target, recKey) :: s.recoveryKeys }

theorem less_than_threshold_cannot_finalize
    (s : GovernanceState)
    (pol : GovernancePolicy)
    (prop : GovernanceProposal)
    (pid : ProposalId)
    (act : GovernanceAction)
    (finEpoch : Nat)
    (nowMs : Int)
    (sig : Signature64)
    (msgBytes : Bytes)
    (verifySig : Bytes32 → Bytes → Signature64 → Bool)
    (hpol : s.policy = some pol)
    (hprop : s.proposals pid = some prop)
    (hlt : prop.submittedShares.length < pol.threshold) :
    finalizeProposal s pid act finEpoch nowMs sig msgBytes verifySig = none := by
  unfold finalizeProposal
  rw [hpol]
  simp only [Bind.bind, Option.bind]
  split
  · rfl
  · rw [hprop]
    simp only
    split
    · rfl
    · split
      · rfl
      · split
        · rfl
        · split
          · rfl
          · have hlt_true : decide (prop.submittedShares.length < pol.threshold) = true :=
              decide_eq_true hlt
            simp [hlt_true]

theorem duplicate_guardian_share_rejected
    (s : GovernanceState)
    (prop : GovernanceProposal)
    (pid : ProposalId)
    (guardian : GuardianId)
    (shareEpoch : Nat)
    (nowMs : Int)
    (hprop : s.proposals pid = some prop)
    (hdup : guardian ∈ prop.submittedShares) :
    submitShare s pid guardian shareEpoch nowMs = none := by
  unfold submitShare
  cases hpol : s.policy with
  | none => rfl
  | some pol =>
      simp only [Bind.bind, Option.bind]
      split
      · rfl
      · split
        · rfl
        · rw [hprop]
          simp only
          split
          · rfl
          · split
            · rfl
            · split
              · rfl
              · have hmem : prop.submittedShares.contains guardian = true :=
                  List.contains_iff_mem.mpr hdup
                rw [hmem]
                rfl

theorem stale_epoch_share_rejected
    (s : GovernanceState)
    (pid : ProposalId)
    (guardian : GuardianId)
    (shareEpoch : Nat)
    (nowMs : Int)
    (hne : shareEpoch ≠ s.activeEpoch) :
    submitShare s pid guardian shareEpoch nowMs = none := by
  unfold submitShare
  cases hpol : s.policy with
  | none => rfl
  | some pol =>
      simp only [Bind.bind, Option.bind]
      have hne_bool : (shareEpoch != s.activeEpoch) = true := bne_iff_ne.mpr hne
      simp [hne_bool]

theorem post_finalization_epoch_strictly_increases
    (s s' : GovernanceState)
    (pid : ProposalId)
    (act : GovernanceAction)
    (finEpoch : Nat)
    (nowMs : Int)
    (sig : Signature64)
    (msgBytes : Bytes)
    (verifySig : Bytes32 → Bytes → Signature64 → Bool)
    (hfin : finalizeProposal s pid act finEpoch nowMs sig msgBytes verifySig = some s') :
    s'.activeEpoch = s.activeEpoch + 1 ∧
      s.activeEpoch < s'.activeEpoch ∧
      ∀ pid2 g now2, submitShare s' pid2 g finEpoch now2 = none := by
  unfold finalizeProposal at hfin
  cases hpol : s.policy with
  | none =>
      rw [hpol] at hfin
      simp at hfin
  | some pol =>
      rw [hpol] at hfin
      simp only [Bind.bind, Option.bind] at hfin
      split at hfin
      · simp at hfin
      · next heq =>
          have hfinEpoch : finEpoch = s.activeEpoch := by
            simpa using heq
          subst hfinEpoch
          cases hprop : s.proposals pid with
          | none =>
              rw [hprop] at hfin
              simp at hfin
          | some prop =>
              rw [hprop] at hfin
              simp only at hfin
              split at hfin
              · simp at hfin
              · split at hfin
                · simp at hfin
                · split at hfin
                  · simp at hfin
                  · split at hfin
                    · simp at hfin
                    · split at hfin
                      · simp at hfin
                      · split at hfin
                        · simp at hfin
                        · cases act with
                          | TransferRootOwnership newOwner =>
                              simp only [Option.some.injEq] at hfin
                              subst hfin
                              refine ⟨rfl, Nat.lt_succ_self _, ?_⟩
                              intro pid2 g now2
                              apply stale_epoch_share_rejected
                              exact Nat.ne_of_lt (Nat.lt_succ_self s.activeEpoch)
                          | EmergencyGuardianRecovery target recKey =>
                              simp only [Option.some.injEq] at hfin
                              subst hfin
                              refine ⟨rfl, Nat.lt_succ_self _, ?_⟩
                              intro pid2 g now2
                              apply stale_epoch_share_rejected
                              exact Nat.ne_of_lt (Nat.lt_succ_self s.activeEpoch)

private theorem submitShare_preserves_metadata
    {s s' : GovernanceState}
    {pid : ProposalId}
    {g : GuardianId}
    {epoch : Nat}
    {nowMs : Int}
    (h : submitShare s pid g epoch nowMs = some s') :
    ∃ pol prop,
      s.policy = some pol ∧
      s.proposals pid = some prop ∧
      epoch = s.activeEpoch ∧
      pol.guardians.contains g = true ∧
      prop.finalized = false ∧
      prop.governanceEpoch = epoch ∧
      nowMs ≤ prop.expiresAtMs ∧
      prop.submittedShares.contains g = false ∧
      s' =
        { s with
          proposals := fun id =>
            if id == pid then some { prop with submittedShares := g :: prop.submittedShares }
            else s.proposals id } := by
  unfold submitShare at h
  cases hpol : s.policy with
  | none =>
      rw [hpol] at h
      simp at h
  | some pol =>
      rw [hpol] at h
      simp only [Bind.bind, Option.bind] at h
      split at h
      · simp at h
      · next heq =>
          have hepoch : epoch = s.activeEpoch := by simpa using heq
          split at h
          · simp at h
          · next hguard =>
              have hguard' : pol.guardians.contains g = true := by simpa using hguard
              cases hprop : s.proposals pid with
              | none =>
                  rw [hprop] at h
                  simp at h
              | some prop =>
                  rw [hprop] at h
                  simp only at h
                  split at h
                  · simp at h
                  · next hnotfin =>
                      have hfin' : prop.finalized = false := by simpa using hnotfin
                      split at h
                      · simp at h
                      · next hpropeq =>
                          have hpropeq' : prop.governanceEpoch = epoch := by simpa using hpropeq
                          split at h
                          · simp at h
                          · next hnotexp =>
                              have hnotexp' : nowMs ≤ prop.expiresAtMs := by
                                exact Int.not_lt.mp (by simpa using hnotexp)
                              split at h
                              · simp at h
                              · next hnotdup =>
                                  have hnotdup' : prop.submittedShares.contains g = false := by
                                    simpa using hnotdup
                                  simp only [Option.some.injEq] at h
                                  exact ⟨pol, prop, rfl, rfl, hepoch, hguard', hfin', hpropeq',
                                    hnotexp', hnotdup', h.symm⟩

private theorem finalizeProposal_proj_eq
    (sA sB : GovernanceState)
    (pid : ProposalId)
    (pA pB : GovernanceProposal)
    (hepoch : sA.activeEpoch = sB.activeEpoch)
    (hpol : sA.policy = sB.policy)
    (hroot : sA.rootOwner = sB.rootOwner)
    (hrec : sA.recoveryKeys = sB.recoveryKeys)
    (hpA : sA.proposals pid = some pA)
    (hpB : sB.proposals pid = some pB)
    (hfin : pA.finalized = pB.finalized)
    (hpepoch : pA.governanceEpoch = pB.governanceEpoch)
    (hact : pA.action = pB.action)
    (hexp : pA.expiresAtMs = pB.expiresAtMs)
    (hlen : pA.submittedShares.length = pB.submittedShares.length)
    (act : GovernanceAction) (finEpoch : Nat) (nowFin : Int)
    (sig : Signature64) (msgBytes : Bytes) (verifySig : Bytes32 → Bytes → Signature64 → Bool) :
    (finalizeProposal sA pid act finEpoch nowFin sig msgBytes verifySig).map
      (fun st => (st.activeEpoch, st.rootOwner, st.recoveryKeys, st.policy)) =
    (finalizeProposal sB pid act finEpoch nowFin sig msgBytes verifySig).map
      (fun st => (st.activeEpoch, st.rootOwner, st.recoveryKeys, st.policy)) := by
  unfold finalizeProposal
  rw [← hpol]
  cases sA.policy with
  | none => rfl
  | some pol =>
      simp only [Bind.bind, Option.bind, ← hepoch]
      split
      · rfl
      · rw [hpA, hpB]
        simp only [← hfin, ← hpepoch, ← hact, ← hexp, ← hlen]
        cases act <;> simp [apply_ite (Option.map _), hroot, hrec]

theorem share_submission_order_invariant
    (s s1 s2 s12 s21 : GovernanceState)
    (pid : ProposalId)
    (g1 g2 : GuardianId)
    (epoch : Nat)
    (now1 now2 : Int)
    (h1 : submitShare s pid g1 epoch now1 = some s1)
    (h12 : submitShare s1 pid g2 epoch now2 = some s12)
    (h2 : submitShare s pid g2 epoch now2 = some s2)
    (h21 : submitShare s2 pid g1 epoch now1 = some s21) :
    s12.activeEpoch = s21.activeEpoch ∧
      s12.policy = s21.policy ∧
      s12.rootOwner = s21.rootOwner ∧
      s12.recoveryKeys = s21.recoveryKeys ∧
      (∀ otherPid, otherPid ≠ pid → s12.proposals otherPid = s21.proposals otherPid) ∧
      (∃ p12 p21,
        s12.proposals pid = some p12 ∧
        s21.proposals pid = some p21 ∧
        p12.submittedShares.length = p21.submittedShares.length ∧
        (∀ g, g ∈ p12.submittedShares ↔ g ∈ p21.submittedShares) ∧
        { p12 with submittedShares := [] } = { p21 with submittedShares := [] }) ∧
      (∀ act finEpoch nowFin sig msgBytes verifySig,
        (finalizeProposal s12 pid act finEpoch nowFin sig msgBytes verifySig).map
          (fun st => (st.activeEpoch, st.rootOwner, st.recoveryKeys, st.policy)) =
        (finalizeProposal s21 pid act finEpoch nowFin sig msgBytes verifySig).map
          (fun st => (st.activeEpoch, st.rootOwner, st.recoveryKeys, st.policy))) := by
  rcases submitShare_preserves_metadata h1 with
    ⟨pol, prop, hpol, hprop, _, _, _, _, _, _, hs1⟩
  rcases submitShare_preserves_metadata h12 with
    ⟨pol1, prop1, hpol1, hprop1, _, _, _, _, _, _, hs12⟩
  rcases submitShare_preserves_metadata h2 with
    ⟨pol2, prop2, hpol2, hprop2, _, _, _, _, _, _, hs2⟩
  rcases submitShare_preserves_metadata h21 with
    ⟨pol21, prop21, hpol21, hprop21, _, _, _, _, _, _, hs21⟩
  subst hs1 hs12 hs2 hs21
  have hprop_eq2 : prop2 = prop := by
    rw [hprop] at hprop2
    exact Option.some.inj hprop2.symm
  have hprop1_val : prop1 = { prop with submittedShares := g1 :: prop.submittedShares } := by
    simp [BEq.beq] at hprop1
    exact hprop1.symm
  have hprop21_val : prop21 = { prop2 with submittedShares := g2 :: prop2.submittedShares } := by
    simp [BEq.beq] at hprop21
    exact hprop21.symm
  rw [hprop_eq2] at *
  rw [hprop1_val, hprop21_val]
  refine ⟨rfl, rfl, rfl, rfl, ?_, ?_, ?_⟩
  · intro otherPid hne
    have hbeq : (otherPid == pid) = false := beq_false_of_ne hne
    simp [hbeq]
  · refine ⟨{ prop with submittedShares := g2 :: g1 :: prop.submittedShares },
      { prop with submittedShares := g1 :: g2 :: prop.submittedShares }, ?_, ?_, ?_, ?_, rfl⟩
    · simp
    · simp
    · simp
    · intro g
      simp [List.mem_cons, or_left_comm, or_comm]
  · intro act finEpoch nowFin sig msgBytes verifySig
    apply finalizeProposal_proj_eq (pid := pid)
      (pA := { prop with submittedShares := g2 :: g1 :: prop.submittedShares })
      (pB := { prop with submittedShares := g1 :: g2 :: prop.submittedShares })
    all_goals simp

end ChaftFormal.ThresholdGovernance
