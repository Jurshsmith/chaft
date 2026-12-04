/-
  ViewModelProjection.lean
  ------------------------
  Executable Lean 4 specification of `application/view-model` (`projection.rs`
  and `timeline.rs`).

  `CurrentModel` faithfully captures the current Rust projection and timeline
  behavior, including the VM-01, VM-02, and VM-03 flaws falsified in
  `RedCounterexamplesDomainVM.lean`.

  `GreenModel` is reserved for Wave 2 (fixed view-model projection + window
  homomorphism and non-interference proofs).
-/

import ChaftFormal.DomainCoreAuth

namespace ChaftFormal.ViewModelProjection

open ChaftFormal.DomainCoreAuth

def maxChannelAccessHistoryRows : Nat := 8
def maxMissingHistorySnapshotRows : Nat := 64
def maxInvalidSignatureSnapshotRows : Nat := 64
def maxGroupedTimelineRowGapMs : Int := 300000
def msPerUtcDay : Int := 86400000

structure InvalidSignatureSnapshot where
  eventId : EventId
  channelId : Option ChannelId
  authorDeviceId : DeviceId
  physicalMs : Int
  reason : String
  deriving Repr, BEq, DecidableEq, Inhabited

structure MissingHistorySnapshot where
  eventId : EventId
  missingParentIds : List EventId
  deriving Repr, BEq, DecidableEq, Inhabited

structure ChannelAccessHistorySnapshot where
  eventId : EventId
  kind : String
  actorDeviceId : DeviceId
  targetDeviceId : Option DeviceId
  physicalMs : Int
  title : String
  detail : String
  deriving Repr, BEq, DecidableEq, Inhabited

structure ChannelSnapshot where
  channelId : ChannelId
  name : String
  isPrivate : Bool
  memberDeviceIds : List DeviceId
  accessHistory : List ChannelAccessHistorySnapshot
  deriving Repr, BEq, DecidableEq, Inhabited

inductive TimelineItemKind where
  | Message
  | EncryptedMessage
  | MissingHistoryGap
  | InvalidSignature
  deriving Repr, BEq, DecidableEq, Inhabited

structure TimelineItem where
  kind : TimelineItemKind
  eventId : EventId
  messageId : Option MessageId
  channelId : Option ChannelId
  authorDeviceId : Option DeviceId
  physicalMs : Option Int
  body : String
  deleted : Bool
  missingParentIds : List EventId
  groupedWithPrevious : Bool
  dayBoundary : Bool
  deriving Repr, BEq, DecidableEq, Inhabited

structure TimelineWindowSnapshot where
  startIndex : Nat
  itemCount : Nat
  totalCount : Nat
  hasMoreBefore : Bool
  hasMoreAfter : Bool
  deriving Repr, BEq, DecidableEq, Inhabited

structure WorkspaceSnapshotOptions where
  timelineChannelId : Option ChannelId
  timelineStart : Option Nat
  timelineLimit : Option Nat
  deriving Repr, BEq, DecidableEq, Inhabited

def WorkspaceSnapshotOptions.full : WorkspaceSnapshotOptions :=
  { timelineChannelId := none, timelineStart := none, timelineLimit := none }

structure WorkspaceSnapshot where
  workspaceId : WorkspaceId
  channels : List ChannelSnapshot
  timelineChannelId : Option ChannelId
  timelineWindow : TimelineWindowSnapshot
  timeline : List TimelineItem
  gapCount : Nat
  gaps : List MissingHistorySnapshot
  invalidSignatureCount : Nat
  invalidSignatures : List InvalidSignatureSnapshot
  deriving Repr, BEq, DecidableEq, Inhabited

inductive TimelineRowRef where
  | Applied (eventId : EventId)
  | Gap (gap : MissingHistoryGap)
  | Invalid (invalid : InvalidSignatureSnapshot)
  deriving Repr, BEq, DecidableEq, Inhabited

structure TimelineRowsWindow where
  window : TimelineWindowSnapshot
  rows : List TimelineRowRef
  rowBeforeWindow : Option TimelineRowRef
  deriving Repr, BEq, DecidableEq, Inhabited

-- Simple deterministic merge-sort / insertion-sort helper
def sortBy [Inhabited α] (lt : α → α → Bool) : List α → List α
  | [] => []
  | x :: xs =>
      let rec insert (y : α) : List α → List α
        | [] => [y]
        | z :: zs => if lt y z then y :: z :: zs else z :: insert y zs
      insert x (sortBy lt xs)

-- ============================================================================
-- CurrentModel: Faithful formalization of current Rust `application/view-model`
-- ============================================================================
namespace CurrentModel

def buildEventsById (events : List SignedEvent) : List (EventId × SignedEvent) :=
  events.foldl (fun acc ev => assocInsert ev.eventId ev acc) []

/-- Faithful model of `channel_access_history_row_parts` (`projection.rs:797-933`). -/
def channelAccessHistoryRowParts (ev : SignedEvent) : Option (ChannelId × String × Option DeviceId × String × String) :=
  match ev.body with
  | .ChannelCreated cid _ isPrivate =>
      if !isPrivate then none
      else some (cid, "created", some ev.authorDeviceId, "Private room created", "Initial access started with the creator.")
  | .DirectMessageChannelCreated cid _ _ =>
      some (cid, "created", some ev.authorDeviceId, "Direct message created", "Initial access started with the participants.")
  | .ChannelMemberAdded cid memberDev =>
      some (cid, "added", some memberDev, "Room membership added", "Allowed to join.")
  | .ChannelMemberRemoved cid memberDev =>
      some (cid, "removed", some memberDev, "Access removed", "Removed from room.")
  | .OpenMlsChannelGroupMemberAdded cid inviteeDev =>
      some (cid, "secure_group_added", some inviteeDev, "Room key prepared", "Key prepared.")
  | .OpenMlsChannelGroupMemberRemoved cid removedDev =>
      some (cid, "secure_group_removed", some removedDev, "Private-room access removed", "Removed from secure group.")
  | .OpenMlsChannelGroupSelfUpdated cid =>
      some (cid, "secure_group_refreshed", none, "Private-room access refreshed", "Refreshed.")
  | .ContentKeyEpochPublished (.Channel cid) _ =>
      some (cid, "key_refreshed", none, "Message protection refreshed", "Protected.")
  | _ => none

/-- Faithful model of `channel_access_history_by_channel` (`projection.rs:740-795`).
    BUG (VM-01): Iterates all values in `events_by_id` instead of `report.applied_events`,
    so unapplied gap events and forged/invalid-signature events leak into `access_history`. -/
def channelAccessHistoryByChannel
    (eventsById : List (EventId × SignedEvent))
    : List (ChannelId × List ChannelAccessHistorySnapshot) :=
  let rawEvents := eventsById.map (·.2)
  let sortedAsc := sortBy (fun l r =>
    if l.timestamp.physicalMs != r.timestamp.physicalMs then
      l.timestamp.physicalMs < r.timestamp.physicalMs
    else if l.timestamp.logical != r.timestamp.logical then
      l.timestamp.logical < r.timestamp.logical
    else
      l.eventId < r.eventId) rawEvents
  let grouped := sortedAsc.foldl (fun acc ev =>
    match channelAccessHistoryRowParts ev with
    | none => acc
    | some (cid, kind, targetDev, title, detail) =>
        let row : ChannelAccessHistorySnapshot :=
          { eventId := ev.eventId
            kind := kind
            actorDeviceId := ev.authorDeviceId
            targetDeviceId := targetDev
            physicalMs := ev.timestamp.physicalMs
            title := title
            detail := detail }
        let existing := (assocGet cid acc).getD []
        assocInsert cid (existing ++ [row]) acc) []
  grouped.map (fun (cid, rows) =>
    let sortedDesc := sortBy (fun l r =>
      if l.physicalMs != r.physicalMs then l.physicalMs > r.physicalMs
      else l.eventId > r.eventId) rows
    (cid, sortedDesc.take maxChannelAccessHistoryRows))

def appliedEventHasTimelineItem
    (eventId : EventId)
    (eventsById : List (EventId × SignedEvent))
    (st : WorkspaceState)
    (readerDeviceId : Option DeviceId)
    (timelineChannelId : Option ChannelId) : Bool :=
  match assocGet eventId eventsById with
  | none => false
  | some ev =>
      let msgIdOpt : Option MessageId := match ev.body with
        | .MessageCreated mid _
        | .MessageReplyCreated mid _ _ => some mid
        | _ => none
      match msgIdOpt with
      | none => false
      | some mid =>
          match assocGet mid st.messages with
          | none => false
          | some msg =>
              let channelOk := match timelineChannelId with
                | some tcid => msg.channelId == tcid
                | none => true
              let readerOk := match readerDeviceId with
                | some rdev => DomainCoreAuth.CurrentModel.stateChannelAccessibleTo st msg.channelId rdev
                | none => true
              channelOk && readerOk

/-- Faithful model of `gap_matches_timeline_channel` (`timeline.rs:330-342`).
    BUG (VM-03): When `timelineChannelId == none`, returns `true` without checking `readerDeviceId`. -/
def gapMatchesTimelineChannel
    (gap : MissingHistoryGap)
    (eventsById : List (EventId × SignedEvent))
    (timelineChannelId : Option ChannelId) : Bool :=
  match timelineChannelId with
  | none => true
  | some tcid =>
      match assocGet gap.eventId eventsById with
      | none => true
      | some ev =>
          match ev.channelId with
          | none => true
          | some cid => cid == tcid

/-- Faithful model of `invalid_signature_matches_timeline_channel` (`timeline.rs:344-355`).
    BUG (VM-03): When `timelineChannelId == none`, returns `true` without checking `readerDeviceId`. -/
def invalidSignatureMatchesTimelineChannel
    (invalid : InvalidSignatureSnapshot)
    (timelineChannelId : Option ChannelId) : Bool :=
  match timelineChannelId with
  | none => true
  | some tcid =>
      match invalid.channelId with
      | none => true
      | some cid => cid == tcid

def allTimelineRowRefs
    (report : MaterializationReport)
    (eventsById : List (EventId × SignedEvent))
    (st : WorkspaceState)
    (readerDeviceId : Option DeviceId)
    (invalidSignatures : List InvalidSignatureSnapshot)
    (timelineChannelId : Option ChannelId) : List TimelineRowRef :=
  let appliedRows := report.appliedEvents.filterMap (fun eid =>
    if appliedEventHasTimelineItem eid eventsById st readerDeviceId timelineChannelId then
      some (.Applied eid)
    else none)
  let gapRows := report.gaps.filterMap (fun g =>
    if gapMatchesTimelineChannel g eventsById timelineChannelId then
      some (.Gap g)
    else none)
  let invRows := invalidSignatures.filterMap (fun inv =>
    if invalidSignatureMatchesTimelineChannel inv timelineChannelId then
      some (.Invalid inv)
    else none)
  appliedRows ++ gapRows ++ invRows

def timelineWindowForCount (totalCount : Nat) (options : WorkspaceSnapshotOptions) : TimelineWindowSnapshot :=
  match options.timelineLimit with
  | none =>
      { startIndex := 0, itemCount := totalCount, totalCount := totalCount, hasMoreBefore := false, hasMoreAfter := false }
  | some limit =>
      match options.timelineStart with
      | some start =>
          let s := min start totalCount
          let e := min (s + limit) totalCount
          { startIndex := s, itemCount := e - s, totalCount := totalCount, hasMoreBefore := s > 0, hasMoreAfter := e < totalCount }
      | none =>
          if limit >= totalCount then
            { startIndex := 0, itemCount := totalCount, totalCount := totalCount, hasMoreBefore := false, hasMoreAfter := false }
          else
            let s := totalCount - limit
            { startIndex := s, itemCount := limit, totalCount := totalCount, hasMoreBefore := s > 0, hasMoreAfter := false }

/-- Faithful model of `timeline_rows_for_window` (`timeline.rs:176-267`). -/
def timelineRowsForWindow
    (report : MaterializationReport)
    (eventsById : List (EventId × SignedEvent))
    (st : WorkspaceState)
    (readerDeviceId : Option DeviceId)
    (invalidSignatures : List InvalidSignatureSnapshot)
    (options : WorkspaceSnapshotOptions) : TimelineRowsWindow :=
  let allRows := allTimelineRowRefs report eventsById st readerDeviceId invalidSignatures options.timelineChannelId
  let totalCount := allRows.length
  let window := timelineWindowForCount totalCount options
  match options.timelineLimit with
  | none =>
      { window := window, rows := allRows, rowBeforeWindow := none }
  | some _ =>
      let rowBefore := if window.startIndex > 0 then allRows[window.startIndex - 1]? else none
      let sliced := (allRows.drop window.startIndex).take window.itemCount
      { window := window, rows := sliced, rowBeforeWindow := rowBefore }

def timelineRowGroupKey (item : TimelineItem) : Option (DeviceId × Int) :=
  let isMsg := item.kind == .Message || item.kind == .EncryptedMessage
  if !isMsg || item.deleted then none
  else
    match item.authorDeviceId, item.physicalMs with
    | some dev, some ms => some (dev, ms)
    | _, _ => none

def timelineRowUtcDay (item : TimelineItem) : Option Int :=
  item.physicalMs.map (fun ms => Int.ediv ms msPerUtcDay)

/-- Faithful model of `annotate_timeline_row_grouping` (`timeline.rs:441-471`).
    BUG (VM-02): Uses only `row_before_window`'s `physical_ms`, so a window immediately
    after a `MissingHistoryGap` (`physical_ms = None`) loses `previous_utc_day` and assigns
    a spurious `day_boundary = true`; also marks a leading gap `day_boundary = true`. -/
def annotateTimelineRowGrouping
    (timeline : List TimelineItem)
    (rowBeforeWindow : Option TimelineItem) : List TimelineItem :=
  let initGroupKey := rowBeforeWindow.bind timelineRowGroupKey
  let initUtcDay := rowBeforeWindow.bind timelineRowUtcDay
  let initFirst := rowBeforeWindow.isNone
  let rec go
      (prevGroupKey : Option (DeviceId × Int))
      (prevUtcDay : Option Int)
      (firstVisible : Bool)
      : List TimelineItem → List TimelineItem
    | [] => []
    | item :: rest =>
        let gKey := timelineRowGroupKey item
        let uDay := timelineRowUtcDay item
        let grouped := match prevGroupKey, gKey with
          | some (pAuthor, pMs), some (author, ms) =>
              let elapsed := ms - pMs
              author == pAuthor &&
              elapsed >= 0 && elapsed <= maxGroupedTimelineRowGapMs &&
              Int.ediv ms msPerUtcDay == Int.ediv pMs msPerUtcDay
          | _, _ => false
        let dayBoundary := firstVisible || (uDay.isSome && uDay != prevUtcDay)
        let item' := { item with groupedWithPrevious := grouped, dayBoundary := dayBoundary }
        let prevUtcDay' := if uDay.isSome then uDay else prevUtcDay
        item' :: go gKey prevUtcDay' false rest
  go initGroupKey initUtcDay initFirst timeline

def renderTimelineRowRef
    (eventsById : List (EventId × SignedEvent))
    (st : WorkspaceState)
    (row : TimelineRowRef) : Option TimelineItem :=
  match row with
  | .Applied eid => do
      let ev ← assocGet eid eventsById
      let mid ← match ev.body with
        | .MessageCreated mid _ | .MessageReplyCreated mid _ _ => some mid
        | _ => none
      let msg ← assocGet mid st.messages
      some {
        kind := .Message
        eventId := ev.eventId
        messageId := some msg.messageId
        channelId := some msg.channelId
        authorDeviceId := some ev.authorDeviceId
        physicalMs := some ev.timestamp.physicalMs
        body := if msg.deleted then "Message deleted" else msg.markdown
        deleted := msg.deleted
        missingParentIds := []
        groupedWithPrevious := false
        dayBoundary := false
      }
  | .Gap gap =>
      some {
        kind := .MissingHistoryGap
        eventId := gap.eventId
        messageId := none
        channelId := none
        authorDeviceId := none
        physicalMs := none
        body := "Missing history gap"
        deleted := false
        missingParentIds := gap.missingParentIds
        groupedWithPrevious := false
        dayBoundary := false
      }
  | .Invalid inv =>
      some {
        kind := .InvalidSignature
        eventId := inv.eventId
        messageId := none
        channelId := inv.channelId
        authorDeviceId := some inv.authorDeviceId
        physicalMs := some inv.physicalMs
        body := "Invalid signature"
        deleted := false
        missingParentIds := []
        groupedWithPrevious := false
        dayBoundary := false
      }

def renderTimeline
    (report : MaterializationReport)
    (eventsById : List (EventId × SignedEvent))
    (st : WorkspaceState)
    (readerDeviceId : Option DeviceId)
    (invalidSignatures : List InvalidSignatureSnapshot)
    (options : WorkspaceSnapshotOptions) : (TimelineWindowSnapshot × List TimelineItem) :=
  let win := timelineRowsForWindow report eventsById st readerDeviceId invalidSignatures options
  let rowBeforeItem := win.rowBeforeWindow.bind (renderTimelineRowRef eventsById st)
  let items := win.rows.filterMap (renderTimelineRowRef eventsById st)
  (win.window, annotateTimelineRowGrouping items rowBeforeItem)

def gapPhysicalMs (gap : MissingHistoryGap) (eventsById : List (EventId × SignedEvent)) : Int :=
  match assocGet gap.eventId eventsById with
  | some ev => ev.timestamp.physicalMs
  | none => -9223372036854775808

def boundedGapSnapshots
    (report : MaterializationReport)
    (eventsById : List (EventId × SignedEvent)) : List MissingHistorySnapshot :=
  let sorted := sortBy (fun l r =>
    let lMs := gapPhysicalMs l eventsById
    let rMs := gapPhysicalMs r eventsById
    if lMs != rMs then lMs > rMs else l.eventId < r.eventId) report.gaps
  (sorted.take maxMissingHistorySnapshotRows).map (fun g =>
    { eventId := g.eventId, missingParentIds := g.missingParentIds })

def boundedInvalidSignatures
    (invalidSignatures : List InvalidSignatureSnapshot) : List InvalidSignatureSnapshot :=
  let sorted := sortBy (fun l r =>
    if l.physicalMs != r.physicalMs then l.physicalMs > r.physicalMs
    else l.eventId < r.eventId) invalidSignatures
  sorted.take maxInvalidSignatureSnapshotRows

/-- Faithful model of `WorkspaceSnapshot::from_state_report_reader_body_overrides_and_options`
    (`projection.rs:191-428`). -/
def workspaceSnapshotFromStateReport
    (workspaceId : WorkspaceId)
    (st : WorkspaceState)
    (report : MaterializationReport)
    (events : List SignedEvent)
    (readerDeviceId : Option DeviceId)
    (invalidSignatures : List InvalidSignatureSnapshot)
    (options : WorkspaceSnapshotOptions) : WorkspaceSnapshot :=
  let eventsById := buildEventsById events
  let accessHistoryMap := channelAccessHistoryByChannel eventsById
  let visibleChannels := st.channels.filterMap (fun (_, ch) =>
    let allowed := match readerDeviceId with
      | some rdev => DomainCoreAuth.CurrentModel.stateChannelAccessibleTo st ch.channelId rdev
      | none => true
    if allowed then
      some {
        channelId := ch.channelId
        name := ch.name
        isPrivate := ch.isPrivate
        memberDeviceIds := ch.memberDeviceIds
        accessHistory := (assocGet ch.channelId accessHistoryMap).getD []
      }
    else none)
  let (tlWindow, tlItems) := renderTimeline report eventsById st readerDeviceId invalidSignatures options
  { workspaceId := workspaceId
    channels := visibleChannels
    timelineChannelId := options.timelineChannelId
    timelineWindow := tlWindow
    timeline := tlItems
    gapCount := report.gaps.length
    gaps := boundedGapSnapshots report eventsById
    invalidSignatureCount := invalidSignatures.length
    invalidSignatures := boundedInvalidSignatures invalidSignatures }

end CurrentModel

-- ============================================================================
-- GreenModel: Fixed ViewModel projection + Window Homomorphism + Non-Interference
-- ============================================================================
namespace GreenModel

-- ----------------------------------------------------------------------------
-- Canonical strict total order on `(physicalMs, logical, eventId)`
-- ----------------------------------------------------------------------------

abbrev CanonicalEventKey := Int × Nat × String

def canonicalEventKey (ev : SignedEvent) : CanonicalEventKey :=
  (ev.timestamp.physicalMs, ev.timestamp.logical, ev.eventId)

def canonicalKeyLt (l r : CanonicalEventKey) : Prop :=
  l.1 < r.1 ∨ (l.1 = r.1 ∧ (l.2.1 < r.2.1 ∨ (l.2.1 = r.2.1 ∧ l.2.2 < r.2.2)))

def canonicalKeyLtBool (l r : CanonicalEventKey) : Bool :=
  if l.1 != r.1 then decide (l.1 < r.1)
  else if l.2.1 != r.2.1 then decide (l.2.1 < r.2.1)
  else decide (l.2.2 < r.2.2)

def canonicalEventDescLtBool (l r : SignedEvent) : Bool :=
  canonicalKeyLtBool (canonicalEventKey r) (canonicalEventKey l)

private theorem char_lt_trichotomy (a b : Char) : a < b ∨ a = b ∨ b < a := by
  have h := Nat.lt_trichotomy a.toNat b.toNat
  rcases h with h | h | h
  · exact Or.inl (Char.lt_def.mpr h)
  · right; left
    rw [← Char.ofNat_toNat a, ← Char.ofNat_toNat b, h]
  · exact Or.inr (Or.inr (Char.lt_def.mpr h))

private theorem list_lex_char_trichotomy :
    ∀ (xs ys : List Char), List.Lex (· < ·) xs ys ∨ xs = ys ∨ List.Lex (· < ·) ys xs
  | [], [] => Or.inr (Or.inl rfl)
  | [], _ :: _ => Or.inl List.Lex.nil
  | _ :: _, [] => Or.inr (Or.inr List.Lex.nil)
  | x :: xs, y :: ys => by
      rcases char_lt_trichotomy x y with h | rfl | h
      · exact Or.inl (List.Lex.rel h)
      · rcases list_lex_char_trichotomy xs ys with h | rfl | h
        · exact Or.inl (List.Lex.cons h)
        · exact Or.inr (Or.inl rfl)
        · exact Or.inr (Or.inr (List.Lex.cons h))
      · exact Or.inr (Or.inr (List.Lex.rel h))

private theorem string_lt_trichotomy (a b : String) : a < b ∨ a = b ∨ b < a := by
  rcases list_lex_char_trichotomy a.data b.data with h | h | h
  · exact Or.inl h
  · exact Or.inr (Or.inl (String.ext h))
  · exact Or.inr (Or.inr h)

theorem canonicalKeyLt_irrefl (k : CanonicalEventKey) : ¬ canonicalKeyLt k k := by
  intro h
  rcases h with h1 | ⟨_, h2 | ⟨_, h3⟩⟩
  · exact Int.lt_irrefl k.1 h1
  · exact Nat.lt_irrefl k.2.1 h2
  · exact String.lt_irrefl k.2.2 h3

theorem canonicalKeyLt_trans {a b c : CanonicalEventKey}
    (hab : canonicalKeyLt a b) (hbc : canonicalKeyLt b c) : canonicalKeyLt a c := by
  rcases a with ⟨a1, a2, a3⟩
  rcases b with ⟨b1, b2, b3⟩
  rcases c with ⟨c1, c2, c3⟩
  unfold canonicalKeyLt at hab hbc ⊢
  dsimp only at hab hbc ⊢
  rcases hab with ha1 | ⟨rfl, ha2 | ⟨rfl, ha3⟩⟩
  · rcases hbc with hb1 | ⟨rfl, _⟩
    · exact Or.inl (Int.lt_trans ha1 hb1)
    · exact Or.inl ha1
  · rcases hbc with hb1 | ⟨rfl, hb2 | ⟨rfl, _⟩⟩
    · exact Or.inl hb1
    · exact Or.inr ⟨rfl, Or.inl (Nat.lt_trans ha2 hb2)⟩
    · exact Or.inr ⟨rfl, Or.inl ha2⟩
  · rcases hbc with hb1 | ⟨rfl, hb2 | ⟨rfl, hb3⟩⟩
    · exact Or.inl hb1
    · exact Or.inr ⟨rfl, Or.inl hb2⟩
    · exact Or.inr ⟨rfl, Or.inr ⟨rfl, String.lt_trans ha3 hb3⟩⟩

theorem canonicalKeyLt_asymm {a b : CanonicalEventKey}
    (hab : canonicalKeyLt a b) : ¬ canonicalKeyLt b a := by
  intro hba
  exact canonicalKeyLt_irrefl a (canonicalKeyLt_trans hab hba)

theorem canonicalKeyLt_trichotomy (a b : CanonicalEventKey) :
    canonicalKeyLt a b ∨ a = b ∨ canonicalKeyLt b a := by
  rcases a with ⟨a1, a2, a3⟩
  rcases b with ⟨b1, b2, b3⟩
  rcases Int.lt_trichotomy a1 b1 with h1 | rfl | h1
  · exact Or.inl (Or.inl h1)
  · rcases Nat.lt_trichotomy a2 b2 with h2 | rfl | h2
    · exact Or.inl (Or.inr ⟨rfl, Or.inl h2⟩)
    · rcases string_lt_trichotomy a3 b3 with h3 | rfl | h3
      · exact Or.inl (Or.inr ⟨rfl, Or.inr ⟨rfl, h3⟩⟩)
      · exact Or.inr (Or.inl rfl)
      · exact Or.inr (Or.inr (Or.inr ⟨rfl, Or.inr ⟨rfl, h3⟩⟩))
    · exact Or.inr (Or.inr (Or.inr ⟨rfl, Or.inl h2⟩))
  · exact Or.inr (Or.inr (Or.inl h1))

theorem canonicalKeyLtBool_iff (l r : CanonicalEventKey) :
    canonicalKeyLtBool l r = true ↔ canonicalKeyLt l r := by
  unfold canonicalKeyLtBool canonicalKeyLt
  by_cases h1 : l.1 = r.1
  · simp only [h1, bne_self_eq_false, Bool.false_eq_true, ↓reduceIte, Int.lt_irrefl, false_or, true_and]
    by_cases h2 : l.2.1 = r.2.1
    · simp only [h2, bne_self_eq_false, Bool.false_eq_true, ↓reduceIte, Nat.lt_irrefl, false_or, true_and]
      exact decide_eq_true_iff
    · have hne2 : (l.2.1 != r.2.1) = true := bne_iff_ne.mpr h2
      simp only [hne2, ↓reduceIte, decide_eq_true_iff]
      constructor
      · intro h; exact Or.inl h
      · intro h; rcases h with h | ⟨heq, _⟩; exact h; exact absurd heq h2
  · have hne1 : (l.1 != r.1) = true := bne_iff_ne.mpr h1
    simp only [hne1, ↓reduceIte, decide_eq_true_iff]
    constructor
    · intro h; exact Or.inl h
    · intro h; rcases h with h | ⟨heq, _⟩; exact h; exact absurd heq h1

theorem green_canonical_total_ordering :
    (∀ k, ¬ canonicalKeyLt k k) ∧
    (∀ a b, canonicalKeyLt a b → ¬ canonicalKeyLt b a) ∧
    (∀ a b c, canonicalKeyLt a b → canonicalKeyLt b c → canonicalKeyLt a c) ∧
    (∀ a b, canonicalKeyLt a b ∨ a = b ∨ canonicalKeyLt b a) :=
  ⟨canonicalKeyLt_irrefl, @canonicalKeyLt_asymm, @canonicalKeyLt_trans, canonicalKeyLt_trichotomy⟩

-- ----------------------------------------------------------------------------
-- Sort / list membership helpers
-- ----------------------------------------------------------------------------

private theorem mem_sortBy_insert {α : Type} (lt : α → α → Bool) (y : α) :
    ∀ (xs : List α) {z : α}, z ∈ sortBy.insert lt y xs → z = y ∨ z ∈ xs
  | [], z, hz => by
      simp only [sortBy.insert, List.mem_singleton] at hz
      exact Or.inl hz
  | x :: xs, z, hz => by
      simp only [sortBy.insert] at hz
      split at hz
      · simp only [List.mem_cons] at hz
        rcases hz with rfl | rfl | hmem
        · exact Or.inl rfl
        · exact Or.inr (List.mem_cons_self _ _)
        · exact Or.inr (List.mem_cons_of_mem _ hmem)
      · simp only [List.mem_cons] at hz
        rcases hz with rfl | hmem
        · exact Or.inr (List.mem_cons_self _ _)
        · rcases mem_sortBy_insert lt y xs hmem with rfl | hxs
          · exact Or.inl rfl
          · exact Or.inr (List.mem_cons_of_mem _ hxs)

private theorem mem_sortBy {α : Type} [Inhabited α] (lt : α → α → Bool) :
    ∀ (xs : List α) {z : α}, z ∈ sortBy lt xs → z ∈ xs
  | [], _, hz => by simp [sortBy] at hz
  | x :: xs, z, hz => by
      simp only [sortBy] at hz
      rcases mem_sortBy_insert lt x (sortBy lt xs) hz with rfl | hmem
      · exact List.mem_cons_self _ _
      · exact List.mem_cons_of_mem _ (mem_sortBy lt xs hmem)

private theorem mem_take_of_mem {α : Type} :
    ∀ (n : Nat) (xs : List α) {x : α}, x ∈ xs.take n → x ∈ xs
  | 0, _, _, hx => by simp at hx
  | _ + 1, [], _, hx => by simp at hx
  | n + 1, y :: ys, x, hx => by
      simp only [List.take_succ_cons, List.mem_cons] at hx
      rcases hx with rfl | hmem
      · exact List.mem_cons_self _ _
      · exact List.mem_cons_of_mem _ (mem_take_of_mem n ys hmem)

-- ----------------------------------------------------------------------------
-- VM-01: Access history strictly from `report.appliedEvents` + signature check
-- ----------------------------------------------------------------------------

def accessHistoryAllowed
    (st : WorkspaceState)
    (readerDeviceId : Option DeviceId)
    (cid : ChannelId) : Bool :=
  match assocGet cid st.channels with
  | none => false
  | some ch =>
      (ch.isPrivate || ch.directMessage) &&
      match readerDeviceId with
      | none => true
      | some rdev => DomainCoreAuth.CurrentModel.stateChannelAccessibleTo st cid rdev

def channelAccessHistoryEntry
    (st : WorkspaceState)
    (eventsById : List (EventId × SignedEvent))
    (readerDeviceId : Option DeviceId)
    (sigValid : SignedEvent → Bool)
    (eid : EventId) : Option (ChannelId × SignedEvent × ChannelAccessHistorySnapshot) :=
  match assocGet eid eventsById with
  | none => none
  | some ev =>
      if !(sigValid ev && ev.eventId == eid) then none
      else
        match CurrentModel.channelAccessHistoryRowParts ev with
        | none => none
        | some (cid, kind, targetDev, title, detail) =>
            if !accessHistoryAllowed st readerDeviceId cid then none
            else
              let row : ChannelAccessHistorySnapshot :=
                { eventId := ev.eventId
                  kind := kind
                  actorDeviceId := ev.authorDeviceId
                  targetDeviceId := targetDev
                  physicalMs := ev.timestamp.physicalMs
                  title := title
                  detail := detail }
              some (cid, ev, row)

def channelAccessHistoryByChannel
    (st : WorkspaceState)
    (report : MaterializationReport)
    (eventsById : List (EventId × SignedEvent))
    (readerDeviceId : Option DeviceId)
    (sigValid : SignedEvent → Bool)
    : List (ChannelId × List ChannelAccessHistorySnapshot) :=
  let entries := report.appliedEvents.filterMap
    (channelAccessHistoryEntry st eventsById readerDeviceId sigValid)
  st.channels.filterMap (fun (cid, _) =>
    if !accessHistoryAllowed st readerDeviceId cid then none
    else
      let matched := entries.filterMap (fun (cid', ev, row) =>
        if cid' == cid then some (ev, row) else none)
      if matched.isEmpty then none
      else
        let sortedDesc := sortBy (fun (l, _) (r, _) => canonicalEventDescLtBool l r) matched
        let rows := (sortedDesc.take maxChannelAccessHistoryRows).map (·.2)
        some (cid, rows))

theorem green_access_history_applied_only
    (st : WorkspaceState)
    (report : MaterializationReport)
    (eventsById : List (EventId × SignedEvent))
    (readerDeviceId : Option DeviceId)
    (sigValid : SignedEvent → Bool)
    (cid : ChannelId)
    (rows : List ChannelAccessHistorySnapshot)
    (row : ChannelAccessHistorySnapshot)
    (hMem : (cid, rows) ∈ channelAccessHistoryByChannel st report eventsById readerDeviceId sigValid)
    (hRow : row ∈ rows) :
    row.eventId ∈ report.appliedEvents ∧
    ∃ ev, assocGet row.eventId eventsById = some ev ∧ sigValid ev = true := by
  unfold channelAccessHistoryByChannel at hMem
  rw [List.mem_filterMap] at hMem
  rcases hMem with ⟨⟨cid0, ch0⟩, _, hMap⟩
  dsimp only at hMap
  split at hMap
  · contradiction
  · split at hMap
    · contradiction
    · simp only [Option.some.injEq, Prod.mk.injEq] at hMap
      rcases hMap with ⟨rfl, rfl⟩
      rw [List.mem_map] at hRow
      rcases hRow with ⟨⟨ev, row'⟩, hTake, rfl⟩
      have hSorted := mem_take_of_mem maxChannelAccessHistoryRows _ hTake
      have hMatched := mem_sortBy _ _ hSorted
      rw [List.mem_filterMap] at hMatched
      rcases hMatched with ⟨⟨cid', ev', row''⟩, hEntry, hEq⟩
      split at hEq
      · simp only [Option.some.injEq, Prod.mk.injEq] at hEq
        rcases hEq with ⟨rfl, rfl⟩
        rw [List.mem_filterMap] at hEntry
        rcases hEntry with ⟨eid, hApplied, hSome⟩
        unfold channelAccessHistoryEntry at hSome
        cases hGet : assocGet eid eventsById with
        | none => simp [hGet] at hSome
        | some ev0 =>
            simp only [hGet] at hSome
            split at hSome
            · contradiction
            · rename_i hSigCheck
              have hSigAndId : sigValid ev0 = true ∧ ev0.eventId = eid := by
                have hNotFalse : (sigValid ev0 && (ev0.eventId == eid)) = true := by
                  cases hb : (sigValid ev0 && (ev0.eventId == eid)) <;> simp_all
                rw [Bool.and_eq_true, beq_iff_eq] at hNotFalse
                exact hNotFalse
              cases hParts : CurrentModel.channelAccessHistoryRowParts ev0 with
              | none => simp [hParts] at hSome
              | some parts =>
                  rcases parts with ⟨cidP, kindP, targetP, titleP, detailP⟩
                  simp only [hParts] at hSome
                  split at hSome
                  · contradiction
                  · simp only [Option.some.injEq, Prod.mk.injEq] at hSome
                    rcases hSome with ⟨_, rfl, rfl⟩
                    have hevId : ev0.eventId = eid := hSigAndId.2
                    refine ⟨?_, ev0, ?_, hSigAndId.1⟩
                    · simpa [hevId] using hApplied
                    · simpa [hevId] using hGet
      · contradiction

-- ----------------------------------------------------------------------------
-- VM-02: Timeline day_boundary + pagination window invariance
-- ----------------------------------------------------------------------------

def annotateTimelineItem
    (prevGroupKey : Option (DeviceId × Int))
    (prevUtcDay : Option Int)
    (item : TimelineItem) : TimelineItem :=
  let gKey := CurrentModel.timelineRowGroupKey item
  let uDay := CurrentModel.timelineRowUtcDay item
  let grouped := match prevGroupKey, gKey with
    | some (pAuthor, pMs), some (author, ms) =>
        let elapsed := ms - pMs
        author == pAuthor &&
        elapsed >= 0 && elapsed <= maxGroupedTimelineRowGapMs &&
        Int.ediv ms msPerUtcDay == Int.ediv pMs msPerUtcDay
    | _, _ => false
  let dayBoundary := uDay.isSome && uDay != prevUtcDay
  { item with groupedWithPrevious := grouped, dayBoundary := dayBoundary }

def nextGroupKey (_prev : Option (DeviceId × Int)) (item : TimelineItem) : Option (DeviceId × Int) :=
  CurrentModel.timelineRowGroupKey item

def nextUtcDay (prev : Option Int) (item : TimelineItem) : Option Int :=
  match CurrentModel.timelineRowUtcDay item with
  | some d => some d
  | none => prev

def annotateFromState
    (prevGroupKey : Option (DeviceId × Int))
    (prevUtcDay : Option Int)
    : List TimelineItem → List TimelineItem
  | [] => []
  | item :: rest =>
      let item' := annotateTimelineItem prevGroupKey prevUtcDay item
      item' :: annotateFromState (nextGroupKey prevGroupKey item) (nextUtcDay prevUtcDay item) rest

def stateAfterPrefix
    (prevGroupKey : Option (DeviceId × Int))
    (prevUtcDay : Option Int)
    : List TimelineItem → Option (DeviceId × Int) × Option Int
  | [] => (prevGroupKey, prevUtcDay)
  | item :: rest =>
      stateAfterPrefix (nextGroupKey prevGroupKey item) (nextUtcDay prevUtcDay item) rest

def lastGroupKeyOf (rows : List TimelineItem) : Option (DeviceId × Int) :=
  (stateAfterPrefix none none rows).1

def lastUtcDayOf (rows : List TimelineItem) : Option Int :=
  (stateAfterPrefix none none rows).2

def renderFull (rows : List TimelineItem) : List TimelineItem :=
  annotateFromState none none rows

def renderWindow (rows : List TimelineItem) (start limit : Nat) : List TimelineItem :=
  let prefixRows := rows.take start
  let windowRows := (rows.drop start).take limit
  annotateFromState (lastGroupKeyOf prefixRows) (lastUtcDayOf prefixRows) windowRows

private theorem annotateFromState_take
    (gk : Option (DeviceId × Int)) (ud : Option Int) :
    ∀ (xs : List TimelineItem) (n : Nat),
      (annotateFromState gk ud xs).take n = annotateFromState gk ud (xs.take n)
  | [], _ => by simp [annotateFromState]
  | _, 0 => by simp [annotateFromState]
  | x :: xs, n + 1 => by
      simp only [annotateFromState, List.take_succ_cons, annotateFromState_take _ _ xs n]

private theorem annotateFromState_drop :
    ∀ (xs : List TimelineItem) (gk : Option (DeviceId × Int)) (ud : Option Int) (n : Nat),
      (annotateFromState gk ud xs).drop n =
        annotateFromState (stateAfterPrefix gk ud (xs.take n)).1 (stateAfterPrefix gk ud (xs.take n)).2 (xs.drop n)
  | [], gk, ud, _ => by simp [annotateFromState, stateAfterPrefix]
  | x :: xs, gk, ud, 0 => by simp [annotateFromState, stateAfterPrefix]
  | x :: xs, gk, ud, n + 1 => by
      simp only [annotateFromState, List.drop_succ_cons, List.take_succ_cons, stateAfterPrefix]
      exact annotateFromState_drop xs (nextGroupKey gk x) (nextUtcDay ud x) n

theorem green_window_slicing_invariant (rows : List TimelineItem) (start limit : Nat) :
    renderWindow rows start limit = ((renderFull rows).drop start).take limit := by
  unfold renderWindow renderFull lastGroupKeyOf lastUtcDayOf
  rw [annotateFromState_drop, annotateFromState_take]

private theorem mem_annotateFromState_no_ts :
    ∀ (gk : Option (DeviceId × Int)) (ud : Option Int) (xs : List TimelineItem) (item : TimelineItem),
      item ∈ annotateFromState gk ud xs →
      item.physicalMs = none →
      item.dayBoundary = false
  | _, _, [], _, hMem, _ => by simp [annotateFromState] at hMem
  | gk, ud, x :: xs, item, hMem, hNoTs => by
      simp only [annotateFromState, List.mem_cons] at hMem
      rcases hMem with rfl | hRest
      · unfold annotateTimelineItem CurrentModel.timelineRowUtcDay at hNoTs ⊢
        simp only at hNoTs
        simp [hNoTs]
      · exact mem_annotateFromState_no_ts (nextGroupKey gk x) (nextUtcDay ud x) xs item hRest hNoTs

theorem green_gap_never_has_day_boundary
    (rows : List TimelineItem) (start limit : Nat) (item : TimelineItem)
    (hMem : item ∈ renderWindow rows start limit)
    (hNoTs : item.physicalMs = none) :
    item.dayBoundary = false := by
  unfold renderWindow at hMem
  exact mem_annotateFromState_no_ts _ _ _ item hMem hNoTs

-- ----------------------------------------------------------------------------
-- VM-03: Private-channel metadata & timeline non-interference
-- ----------------------------------------------------------------------------

def eventBodyChannelId (body : EventBody) : Option ChannelId :=
  match body with
  | .ChannelCreated cid _ _
  | .DirectMessageChannelCreated cid _ _
  | .ChannelMemberAdded cid _
  | .ChannelMemberRemoved cid _
  | .OpenMlsChannelGroupMemberAdded cid _
  | .OpenMlsChannelGroupMemberRemoved cid _
  | .OpenMlsChannelGroupSelfUpdated cid
  | .ReadMarkerUpdated cid _ => some cid
  | .ContentKeyEpochPublished (.Channel cid) _ => some cid
  | _ => none

def eventMessageChannelId (st : WorkspaceState) (body : EventBody) : Option ChannelId :=
  match body with
  | .MessageCreated mid _
  | .MessageEdited mid _
  | .MessageDeleted mid
  | .ReactionAdded mid _
  | .ReactionRemoved mid _ => (assocGet mid st.messages).map (·.channelId)
  | .MessageReplyCreated mid replyTo _ =>
      match assocGet mid st.messages with
      | some m => some m.channelId
      | none => (assocGet replyTo st.messages).map (·.channelId)
  | _ => none

def eventAllChannelIds (st : WorkspaceState) (ev : SignedEvent) : List ChannelId :=
  (match ev.channelId with | some cid => [cid] | none => []) ++
  (match eventBodyChannelId ev.body with | some cid => [cid] | none => []) ++
  (match eventMessageChannelId st ev.body with | some cid => [cid] | none => [])

def isUnmaterializedPublicChannelCreate
    (st : WorkspaceState)
    (ev : SignedEvent)
    (cid : ChannelId) : Bool :=
  match assocGet cid st.channels with
  | some _ => false
  | none =>
      match ev.body with
      | .ChannelCreated bcid _ false => bcid == cid
      | _ => false

def diagnosticChannelAccessibleTo
    (st : WorkspaceState)
    (ev : SignedEvent)
    (cid : ChannelId)
    (rdev : DeviceId) : Bool :=
  match assocGet cid st.channels with
  | some _ => DomainCoreAuth.CurrentModel.stateChannelAccessibleTo st cid rdev
  | none => isUnmaterializedPublicChannelCreate st ev cid

private theorem diagnosticChannelAccessibleTo_false_of_inacc
    {st : WorkspaceState} {ev : SignedEvent} {ch : ChannelId} {reader : DeviceId}
    (hInacc : DomainCoreAuth.CurrentModel.stateChannelAccessibleTo st ch reader = false)
    (hNotPub : isUnmaterializedPublicChannelCreate st ev ch = false) :
    diagnosticChannelAccessibleTo st ev ch reader = false := by
  unfold diagnosticChannelAccessibleTo
  cases hCh : assocGet ch st.channels with
  | some _ => exact hInacc
  | none => exact hNotPub

private theorem diagnosticChannelAccessibleTo_false_of_known
    {st : WorkspaceState} {ev : SignedEvent} {ch : ChannelId} {reader : DeviceId}
    {chv : ChannelView}
    (hKnown : assocGet ch st.channels = some chv)
    (hInacc : DomainCoreAuth.CurrentModel.stateChannelAccessibleTo st ch reader = false) :
    diagnosticChannelAccessibleTo st ev ch reader = false := by
  unfold diagnosticChannelAccessibleTo
  simp only [hKnown]
  exact hInacc

def gapAccessibleToReader
    (gap : MissingHistoryGap)
    (eventsById : List (EventId × SignedEvent))
    (st : WorkspaceState)
    (readerDeviceId : Option DeviceId) : Bool :=
  match readerDeviceId with
  | none => true
  | some rdev =>
      match assocGet gap.eventId eventsById with
      | none => false
      | some ev =>
          (eventAllChannelIds st ev).all (fun cid =>
            diagnosticChannelAccessibleTo st ev cid rdev)

def invalidSignatureAccessibleToReader
    (inv : InvalidSignatureSnapshot)
    (eventsById : List (EventId × SignedEvent))
    (st : WorkspaceState)
    (readerDeviceId : Option DeviceId) : Bool :=
  match readerDeviceId with
  | none => true
  | some rdev =>
      let evOpt := assocGet inv.eventId eventsById
      let outerOk := match inv.channelId with
        | none => true
        | some cid =>
            match evOpt with
            | some ev => diagnosticChannelAccessibleTo st ev cid rdev
            | none => DomainCoreAuth.CurrentModel.stateChannelAccessibleTo st cid rdev
      let bodyOk := match evOpt with
        | none => true
        | some ev =>
            (eventAllChannelIds st ev).all (fun cid =>
              diagnosticChannelAccessibleTo st ev cid rdev)
      outerOk && bodyOk

def appliedEventHasTimelineItem
    (eventId : EventId)
    (eventsById : List (EventId × SignedEvent))
    (st : WorkspaceState)
    (readerDeviceId : Option DeviceId)
    (timelineChannelId : Option ChannelId)
    (sigValid : SignedEvent → Bool) : Bool :=
  match assocGet eventId eventsById with
  | none => false
  | some ev =>
      if !(sigValid ev && ev.eventId == eventId) then false
      else
        let msgIdOpt : Option MessageId := match ev.body with
          | .MessageCreated mid _
          | .MessageReplyCreated mid _ _ => some mid
          | _ => none
        match msgIdOpt with
        | none => false
        | some mid =>
            match assocGet mid st.messages with
            | none => false
            | some msg =>
                let channelOk := match timelineChannelId with
                  | some tcid => msg.channelId == tcid
                  | none => true
                let readerOk := match readerDeviceId with
                  | some rdev => DomainCoreAuth.CurrentModel.stateChannelAccessibleTo st msg.channelId rdev
                  | none => true
                channelOk && readerOk

def gapMatchesTimelineChannel
    (gap : MissingHistoryGap)
    (eventsById : List (EventId × SignedEvent))
    (st : WorkspaceState)
    (readerDeviceId : Option DeviceId)
    (timelineChannelId : Option ChannelId) : Bool :=
  if !gapAccessibleToReader gap eventsById st readerDeviceId then false
  else
    match timelineChannelId with
    | none => true
    | some tcid =>
        match assocGet gap.eventId eventsById with
        | none => false
        | some ev =>
            let cids := eventAllChannelIds st ev
            !cids.isEmpty && cids.all (· == tcid)

def invalidSignatureMatchesTimelineChannel
    (inv : InvalidSignatureSnapshot)
    (eventsById : List (EventId × SignedEvent))
    (st : WorkspaceState)
    (readerDeviceId : Option DeviceId)
    (timelineChannelId : Option ChannelId) : Bool :=
  if !invalidSignatureAccessibleToReader inv eventsById st readerDeviceId then false
  else
    match timelineChannelId with
    | none => true
    | some tcid =>
        match assocGet inv.eventId eventsById with
        | none => inv.channelId == some tcid
        | some ev =>
            let cids := eventAllChannelIds st ev
            if cids.isEmpty then inv.channelId == some tcid
            else
              (match inv.channelId with | none => true | some cid => cid == tcid) &&
              cids.all (· == tcid)

def allTimelineRowRefs
    (report : MaterializationReport)
    (eventsById : List (EventId × SignedEvent))
    (st : WorkspaceState)
    (readerDeviceId : Option DeviceId)
    (invalidSignatures : List InvalidSignatureSnapshot)
    (timelineChannelId : Option ChannelId)
    (sigValid : SignedEvent → Bool) : List TimelineRowRef :=
  let appliedRows := report.appliedEvents.filterMap (fun eid =>
    if appliedEventHasTimelineItem eid eventsById st readerDeviceId timelineChannelId sigValid then
      some (.Applied eid)
    else none)
  let gapRows := report.gaps.filterMap (fun g =>
    if gapMatchesTimelineChannel g eventsById st readerDeviceId timelineChannelId then
      some (.Gap g)
    else none)
  let invRows := invalidSignatures.filterMap (fun inv =>
    if invalidSignatureMatchesTimelineChannel inv eventsById st readerDeviceId timelineChannelId then
      some (.Invalid inv)
    else none)
  appliedRows ++ gapRows ++ invRows

def renderTimeline
    (report : MaterializationReport)
    (eventsById : List (EventId × SignedEvent))
    (st : WorkspaceState)
    (readerDeviceId : Option DeviceId)
    (invalidSignatures : List InvalidSignatureSnapshot)
    (options : WorkspaceSnapshotOptions)
    (sigValid : SignedEvent → Bool) : (TimelineWindowSnapshot × List TimelineItem) :=
  let allRows := allTimelineRowRefs report eventsById st readerDeviceId invalidSignatures options.timelineChannelId sigValid
  let totalCount := allRows.length
  let window := CurrentModel.timelineWindowForCount totalCount options
  let allItems := allRows.filterMap (CurrentModel.renderTimelineRowRef eventsById st)
  let rendered := match options.timelineLimit with
    | none => renderFull allItems
    | some _ => renderWindow allItems window.startIndex window.itemCount
  (window, rendered)

def boundedGapSnapshots
    (gaps : List MissingHistoryGap)
    (eventsById : List (EventId × SignedEvent)) : List MissingHistorySnapshot :=
  let sorted := sortBy (fun l r =>
    let lMs := CurrentModel.gapPhysicalMs l eventsById
    let rMs := CurrentModel.gapPhysicalMs r eventsById
    if lMs != rMs then lMs > rMs else l.eventId < r.eventId) gaps
  (sorted.take maxMissingHistorySnapshotRows).map (fun g =>
    { eventId := g.eventId, missingParentIds := g.missingParentIds })

def workspaceSnapshotFromStateReport
    (workspaceId : WorkspaceId)
    (st : WorkspaceState)
    (report : MaterializationReport)
    (events : List SignedEvent)
    (readerDeviceId : Option DeviceId)
    (invalidSignatures : List InvalidSignatureSnapshot)
    (options : WorkspaceSnapshotOptions) : WorkspaceSnapshot :=
  let eventsById := CurrentModel.buildEventsById events
  let sigValid : SignedEvent → Bool := fun ev =>
    !(invalidSignatures.any (·.eventId == ev.eventId))
  let accessHistoryMap := channelAccessHistoryByChannel st report eventsById readerDeviceId sigValid
  let visibleChannels := st.channels.filterMap (fun (_, ch) =>
    let allowed := match readerDeviceId with
      | some rdev => DomainCoreAuth.CurrentModel.stateChannelAccessibleTo st ch.channelId rdev
      | none => true
    if allowed then
      some {
        channelId := ch.channelId
        name := ch.name
        isPrivate := ch.isPrivate
        memberDeviceIds := ch.memberDeviceIds
        accessHistory := (assocGet ch.channelId accessHistoryMap).getD []
      }
    else none)
  let visibleGaps := report.gaps.filter (fun g =>
    gapAccessibleToReader g eventsById st readerDeviceId)
  let visibleInvalidSignatures := invalidSignatures.filter (fun inv =>
    invalidSignatureAccessibleToReader inv eventsById st readerDeviceId)
  let (tlWindow, tlItems) :=
    renderTimeline report eventsById st readerDeviceId invalidSignatures options sigValid
  { workspaceId := workspaceId
    channels := visibleChannels
    timelineChannelId := options.timelineChannelId
    timelineWindow := tlWindow
    timeline := tlItems
    gapCount := visibleGaps.length
    gaps := boundedGapSnapshots visibleGaps eventsById
    invalidSignatureCount := visibleInvalidSignatures.length
    invalidSignatures := CurrentModel.boundedInvalidSignatures visibleInvalidSignatures }

-- ----------------------------------------------------------------------------
-- Reader non-interference theorem (`green_reader_non_interference`)
-- ----------------------------------------------------------------------------

private theorem mem_filterMap_renderTimelineRowRef_message
    {eventsById : List (EventId × SignedEvent)}
    {st : WorkspaceState}
    {reader : DeviceId}
    {tCid : Option ChannelId}
    {sigValid : SignedEvent → Bool}
    {report : MaterializationReport}
    {invalidSignatures : List InvalidSignatureSnapshot}
    {ch : ChannelId}
    (hInacc : DomainCoreAuth.CurrentModel.stateChannelAccessibleTo st ch reader = false)
    {row : TimelineRowRef}
    (hRow : row ∈ allTimelineRowRefs report eventsById st (some reader) invalidSignatures tCid sigValid)
    {item : TimelineItem}
    (hRender : CurrentModel.renderTimelineRowRef eventsById st row = some item) :
    ((item.kind = .Message ∨ item.kind = .EncryptedMessage) → item.channelId ≠ some ch) ∧
    (item.kind = .MissingHistoryGap →
      ∀ ev, assocGet item.eventId eventsById = some ev →
        isUnmaterializedPublicChannelCreate st ev ch = false →
        ch ∉ eventAllChannelIds st ev) ∧
    (item.kind = .InvalidSignature →
      (assocGet item.eventId eventsById = none → item.channelId ≠ some ch) ∧
      (∀ ev, assocGet item.eventId eventsById = some ev →
        isUnmaterializedPublicChannelCreate st ev ch = false →
        item.channelId ≠ some ch ∧ ch ∉ eventAllChannelIds st ev)) := by
  unfold allTimelineRowRefs at hRow
  simp only [List.mem_append, List.mem_filterMap] at hRow
  rcases hRow with (⟨eid, _, hApp⟩ | ⟨g, _, hGap⟩) | ⟨inv, _, hInv⟩
  · split at hApp
    · rename_i hCond
      cases hEq : row with
      | Gap _ | Invalid _ => simp [hEq] at hApp
      | Applied eid' =>
          subst hEq
          simp only [Option.some.injEq, TimelineRowRef.Applied.injEq] at hApp
          subst hApp
          unfold appliedEventHasTimelineItem at hCond
          unfold CurrentModel.renderTimelineRowRef at hRender
          cases hEv : assocGet eid eventsById with
          | none => simp [hEv] at hCond
          | some ev =>
              simp only [hEv] at hCond hRender
              try simp only [Bind.bind, Option.bind, Option.bind_some] at hRender
              split at hCond
              · contradiction
              · cases hBody : ev.body <;> simp only [hBody] at hCond hRender
                all_goals
                  try simp only [Bind.bind, Option.bind, Option.bind_some] at hRender
                  try contradiction
                · rename_i mid markdown
                  cases hMsg : assocGet mid st.messages with
                  | none => simp [hMsg] at hCond hRender
                  | some msg =>
                      simp only [hMsg, Bind.bind, Option.bind, Option.bind_some, Option.some.injEq] at hCond hRender
                      subst hRender
                      rw [Bool.and_eq_true] at hCond
                      have hAcc : DomainCoreAuth.CurrentModel.stateChannelAccessibleTo st msg.channelId reader = true := hCond.2
                      refine ⟨?_, ⟨(fun hK => by cases hK), (fun hK => by cases hK)⟩⟩
                      intro _ hEqCh
                      simp only [Option.some.injEq] at hEqCh
                      rw [hEqCh, hInacc] at hAcc
                      contradiction
                · rename_i mid replyTo markdown
                  cases hMsg : assocGet mid st.messages with
                  | none => simp [hMsg] at hCond hRender
                  | some msg =>
                      simp only [hMsg, Bind.bind, Option.bind, Option.bind_some, Option.some.injEq] at hCond hRender
                      subst hRender
                      rw [Bool.and_eq_true] at hCond
                      have hAcc : DomainCoreAuth.CurrentModel.stateChannelAccessibleTo st msg.channelId reader = true := hCond.2
                      refine ⟨?_, ⟨(fun hK => by cases hK), (fun hK => by cases hK)⟩⟩
                      intro _ hEqCh
                      simp only [Option.some.injEq] at hEqCh
                      rw [hEqCh, hInacc] at hAcc
                      contradiction
    · contradiction
  · split at hGap
    · rename_i hCond
      cases hEq : row with
      | Applied _ | Invalid _ => simp [hEq] at hGap
      | Gap g' =>
          subst hEq
          simp only [Option.some.injEq, TimelineRowRef.Gap.injEq] at hGap
          subst hGap
          unfold CurrentModel.renderTimelineRowRef at hRender
          simp only [Option.some.injEq] at hRender
          subst hRender
          unfold gapMatchesTimelineChannel gapAccessibleToReader at hCond
          split at hCond
          · contradiction
          · rename_i hAccNotFalse
            have hAcc : (match assocGet g.eventId eventsById with
              | none => false
              | some ev => (eventAllChannelIds st ev).all
                  (fun cid => diagnosticChannelAccessibleTo st ev cid reader)) = true := by
              cases hb : (match assocGet g.eventId eventsById with
                | none => false
                | some ev => (eventAllChannelIds st ev).all
                    (fun cid => diagnosticChannelAccessibleTo st ev cid reader)) <;>
                simp_all
            refine ⟨(fun hK => by rcases hK with hK | hK <;> cases hK), ?_, (fun hK => by cases hK)⟩
            intro _ ev hEv hNotPub hMemCh
            simp only [hEv, List.all_eq_true] at hAcc
            have hTrue := hAcc ch hMemCh
            have hFalse := diagnosticChannelAccessibleTo_false_of_inacc hInacc hNotPub
            rw [hFalse] at hTrue
            contradiction
    · contradiction
  · split at hInv
    · rename_i hCond
      cases hEq : row with
      | Applied _ | Gap _ => simp [hEq] at hInv
      | Invalid inv' =>
          subst hEq
          simp only [Option.some.injEq, TimelineRowRef.Invalid.injEq] at hInv
          subst hInv
          unfold CurrentModel.renderTimelineRowRef at hRender
          simp only [Option.some.injEq] at hRender
          subst hRender
          unfold invalidSignatureMatchesTimelineChannel invalidSignatureAccessibleToReader at hCond
          split at hCond
          · contradiction
          · rename_i hAccNotFalse
            have hAcc :
                ((match inv.channelId with
                  | none => true
                  | some cid =>
                      match assocGet inv.eventId eventsById with
                      | some ev => diagnosticChannelAccessibleTo st ev cid reader
                      | none => DomainCoreAuth.CurrentModel.stateChannelAccessibleTo st cid reader) &&
                 (match assocGet inv.eventId eventsById with
                  | none => true
                  | some ev => (eventAllChannelIds st ev).all
                      (fun cid => diagnosticChannelAccessibleTo st ev cid reader))) = true := by
              cases hb :
                  ((match inv.channelId with
                    | none => true
                    | some cid =>
                        match assocGet inv.eventId eventsById with
                        | some ev => diagnosticChannelAccessibleTo st ev cid reader
                        | none => DomainCoreAuth.CurrentModel.stateChannelAccessibleTo st cid reader) &&
                   (match assocGet inv.eventId eventsById with
                    | none => true
                    | some ev => (eventAllChannelIds st ev).all
                        (fun cid => diagnosticChannelAccessibleTo st ev cid reader))) <;>
                simp_all
            rw [Bool.and_eq_true] at hAcc
            refine ⟨(fun hK => by rcases hK with hK | hK <;> cases hK), (fun hK => by cases hK), ?_⟩
            intro _
            constructor
            · intro hNone hEqCh
              simp only at hEqCh
              have hOuter := hAcc.1
              rw [hEqCh, hNone] at hOuter
              simp only [hInacc] at hOuter
              contradiction
            · intro ev hEv hNotPub
              have hFalse := diagnosticChannelAccessibleTo_false_of_inacc hInacc hNotPub
              constructor
              · intro hEqCh
                simp only at hEqCh
                have hOuter := hAcc.1
                rw [hEqCh, hEv] at hOuter
                simp only [hFalse] at hOuter
                contradiction
              · intro hMemCh
                have hBody := hAcc.2
                simp only [hEv, List.all_eq_true] at hBody
                have hTrue := hBody ch hMemCh
                rw [hFalse] at hTrue
                contradiction
    · contradiction

private theorem annotateItem_preserves_fields
    (gk : Option (DeviceId × Int)) (ud : Option Int) (item : TimelineItem) :
    (annotateTimelineItem gk ud item).kind = item.kind ∧
    (annotateTimelineItem gk ud item).channelId = item.channelId ∧
    (annotateTimelineItem gk ud item).eventId = item.eventId := by
  unfold annotateTimelineItem
  exact ⟨rfl, rfl, rfl⟩

private theorem mem_drop_of_mem {α : Type} :
    ∀ (n : Nat) (xs : List α) {x : α}, x ∈ xs.drop n → x ∈ xs
  | 0, _, _, hx => by simpa using hx
  | _ + 1, [], _, hx => by simp at hx
  | n + 1, _ :: ys, x, hx => by
      simp only [List.drop_succ_cons] at hx
      exact List.mem_cons_of_mem _ (mem_drop_of_mem n ys hx)

private theorem mem_annotateFromState_origin :
    ∀ (gk : Option (DeviceId × Int)) (ud : Option Int) (xs : List TimelineItem) (item : TimelineItem),
      item ∈ annotateFromState gk ud xs →
      ∃ orig ∈ xs, orig.kind = item.kind ∧ orig.channelId = item.channelId ∧ orig.eventId = item.eventId
  | _, _, [], _, hMem => by simp [annotateFromState] at hMem
  | gk, ud, x :: xs, item, hMem => by
      simp only [annotateFromState, List.mem_cons] at hMem
      rcases hMem with rfl | hRest
      · exact ⟨x, List.mem_cons_self _ _, rfl, rfl, rfl⟩
      · rcases mem_annotateFromState_origin (nextGroupKey gk x) (nextUtcDay ud x) xs item hRest with
          ⟨orig, hIn, hk, hc, he⟩
        exact ⟨orig, List.mem_cons_of_mem _ hIn, hk, hc, he⟩

theorem green_reader_non_interference
    (wsId : WorkspaceId)
    (st : WorkspaceState)
    (report : MaterializationReport)
    (events : List SignedEvent)
    (reader : DeviceId)
    (invalidSignatures : List InvalidSignatureSnapshot)
    (options : WorkspaceSnapshotOptions)
    (ch : ChannelId)
    (hInacc : DomainCoreAuth.CurrentModel.stateChannelAccessibleTo st ch reader = false) :
    let snap := workspaceSnapshotFromStateReport wsId st report events (some reader) invalidSignatures options
    let eventsById := CurrentModel.buildEventsById events
    (∀ chSnap ∈ snap.channels, chSnap.channelId ≠ ch) ∧
    (∀ g ∈ snap.gaps, ∀ ev, assocGet g.eventId eventsById = some ev →
      isUnmaterializedPublicChannelCreate st ev ch = false →
      ch ∉ eventAllChannelIds st ev) ∧
    (∀ inv ∈ snap.invalidSignatures,
      (assocGet inv.eventId eventsById = none → inv.channelId ≠ some ch) ∧
      (∀ ev, assocGet inv.eventId eventsById = some ev →
        isUnmaterializedPublicChannelCreate st ev ch = false →
        inv.channelId ≠ some ch ∧ ch ∉ eventAllChannelIds st ev)) ∧
    (∀ item ∈ snap.timeline,
      ((item.kind = .Message ∨ item.kind = .EncryptedMessage) → item.channelId ≠ some ch) ∧
      (item.kind = .MissingHistoryGap →
        ∀ ev, assocGet item.eventId eventsById = some ev →
          isUnmaterializedPublicChannelCreate st ev ch = false →
          ch ∉ eventAllChannelIds st ev) ∧
      (item.kind = .InvalidSignature →
        (assocGet item.eventId eventsById = none → item.channelId ≠ some ch) ∧
        (∀ ev, assocGet item.eventId eventsById = some ev →
          isUnmaterializedPublicChannelCreate st ev ch = false →
          item.channelId ≠ some ch ∧ ch ∉ eventAllChannelIds st ev))) := by
  intro snap eventsById
  refine ⟨?_, ?_, ?_, ?_⟩
  · -- 1. Channels
    intro chSnap hCh
    unfold snap workspaceSnapshotFromStateReport at hCh
    simp only [List.mem_filterMap] at hCh
    rcases hCh with ⟨⟨cid, chv⟩, _, hMap⟩
    split at hMap
    · rename_i hAllowed
      simp only [Option.some.injEq] at hMap
      subst hMap
      intro hEq
      simp only at hEq
      rw [hEq, hInacc] at hAllowed
      contradiction
    · contradiction
  · -- 2. Gaps
    intro g hg ev hEv hNotPub hMemCh
    unfold snap workspaceSnapshotFromStateReport boundedGapSnapshots at hg
    simp only [List.mem_map] at hg
    rcases hg with ⟨gap, hTake, rfl⟩
    have hSort := mem_take_of_mem maxMissingHistorySnapshotRows _ hTake
    have hVis := mem_sortBy _ _ hSort
    rw [List.mem_filter] at hVis
    have hAcc := hVis.2
    unfold gapAccessibleToReader at hAcc
    dsimp only [eventsById] at hEv
    simp only [hEv, List.all_eq_true] at hAcc
    have hTrue := hAcc ch hMemCh
    have hFalse := diagnosticChannelAccessibleTo_false_of_inacc hInacc hNotPub
    rw [hFalse] at hTrue
    contradiction
  · -- 3. Invalid signatures
    intro inv hInv
    unfold snap workspaceSnapshotFromStateReport CurrentModel.boundedInvalidSignatures at hInv
    have hVis := mem_sortBy _ _ (mem_take_of_mem maxInvalidSignatureSnapshotRows _ hInv)
    rw [List.mem_filter] at hVis
    have hAcc := hVis.2
    unfold invalidSignatureAccessibleToReader at hAcc
    simp only [Bool.and_eq_true] at hAcc
    constructor
    · intro hNone hEqCh
      have hOuter := hAcc.1
      dsimp only [eventsById] at hNone
      rw [hEqCh, hNone] at hOuter
      simp only [hInacc] at hOuter
      contradiction
    · intro ev hEv hNotPub
      dsimp only [eventsById] at hEv
      have hFalse := diagnosticChannelAccessibleTo_false_of_inacc hInacc hNotPub
      constructor
      · intro hEqCh
        have hOuter := hAcc.1
        rw [hEqCh, hEv] at hOuter
        simp only [hFalse] at hOuter
        contradiction
      · intro hMemCh
        have hBody := hAcc.2
        simp only [hEv, List.all_eq_true] at hBody
        have hTrue := hBody ch hMemCh
        rw [hFalse] at hTrue
        contradiction
  · -- 4. Timeline items
    intro item hItem
    unfold snap workspaceSnapshotFromStateReport renderTimeline at hItem
    simp only at hItem
    have hOrig : ∃ orig ∈ (allTimelineRowRefs report eventsById st (some reader) invalidSignatures options.timelineChannelId
        (fun ev => !(invalidSignatures.any (·.eventId == ev.eventId)))).filterMap
        (CurrentModel.renderTimelineRowRef eventsById st),
        orig.kind = item.kind ∧ orig.channelId = item.channelId ∧ orig.eventId = item.eventId := by
      split at hItem
      · unfold renderFull at hItem
        exact mem_annotateFromState_origin _ _ _ item hItem
      · unfold renderWindow at hItem
        dsimp only at hItem
        rcases mem_annotateFromState_origin _ _ _ item hItem with ⟨orig, hWin, hk, hc, he⟩
        exact ⟨orig, mem_drop_of_mem _ _ (mem_take_of_mem _ _ hWin), hk, hc, he⟩
    rcases hOrig with ⟨orig, hOrigMem, hKind, hChId, hEvId⟩
    rw [List.mem_filterMap] at hOrigMem
    rcases hOrigMem with ⟨row, hRowMem, hRowRender⟩
    have hProps := mem_filterMap_renderTimelineRowRef_message hInacc hRowMem hRowRender
    rw [← hKind, ← hChId, ← hEvId]
    exact hProps

end GreenModel

end ChaftFormal.ViewModelProjection
