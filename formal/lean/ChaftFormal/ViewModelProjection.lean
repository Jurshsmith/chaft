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

-- Reserved for Wave 2 (Fixed ViewModel projection + Window Homomorphism + Non-Interference)
namespace GreenModel
end GreenModel

end ChaftFormal.ViewModelProjection
