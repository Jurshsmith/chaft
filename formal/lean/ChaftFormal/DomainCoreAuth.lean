/-
  DomainCoreAuth.lean
  -------------------
  Executable Lean 4 specification of `domain/core` authorization, state
  materialization, and trust snapshot construction (`authorize.rs`, `state.rs`,
  `access_index.rs`).

  `CurrentModel` faithfully captures the current Rust behavior, including the
  ordering, authorization, uniqueness, and trust-snapshot bugs falsified in
  `RedCounterexamplesDomainVM.lean` (DOM-01 through DOM-04).

  `BecModel` is reserved for Wave 2 (Byzantine Eventual Consistency & Auth-CRDT
  green implementation + soundness/confluence theorems).
-/

namespace ChaftFormal.DomainCoreAuth

abbrev WorkspaceId := String
abbrev ChannelId := String
abbrev DeviceId := String
abbrev PersonId := String
abbrev EventId := String
abbrev MessageId := String
abbrev InviteId := String
abbrev RequestId := String

inductive WorkspaceRole where
  | Owner
  | Admin
  | Member
  | Guest
  deriving Repr, BEq, DecidableEq, Inhabited

inductive Action where
  | ManagePrivilegedRoles
  | InviteMember
  | ManageWorkspaceSettings
  | ManageJoinRequests
  | UpdateMemberRole
  | RemoveMember
  | CreateChannel
  | RotateContentKey
  | ManageOpenMlsGroup
  deriving Repr, BEq, DecidableEq, Inhabited

def Action.label : Action → String
  | .ManagePrivilegedRoles => "manage_privileged_roles"
  | .InviteMember => "invite_member"
  | .ManageWorkspaceSettings => "manage_workspace_settings"
  | .ManageJoinRequests => "manage_join_requests"
  | .UpdateMemberRole => "update_member_role"
  | .RemoveMember => "remove_member"
  | .CreateChannel => "create_channel"
  | .RotateContentKey => "rotate_content_key"
  | .ManageOpenMlsGroup => "manage_openmls_group"

inductive ContentKeyScope where
  | Workspace
  | Channel (channelId : ChannelId)
  deriving Repr, BEq, DecidableEq, Inhabited

inductive WorkspaceInviteResolution where
  | Revoked
  deriving Repr, BEq, DecidableEq, Inhabited

inductive EventBody where
  | WorkspaceCreated (name : String)
  | MemberInvited (inviteeDeviceId : DeviceId) (role : WorkspaceRole)
  | MemberRoleUpdated (memberDeviceId : DeviceId) (role : WorkspaceRole)
  | MemberRemoved (removedDeviceId : DeviceId)
  | WorkspaceInviteRecorded (inviteId : InviteId) (inviteeDeviceId : DeviceId) (role : WorkspaceRole)
  | WorkspaceInviteCapabilityCreated (inviteId : InviteId) (role : WorkspaceRole) (maxClaims : Nat)
  | WorkspaceInviteClaimed (inviteId : InviteId) (inviteeDeviceId : DeviceId) (requestId : RequestId)
  | WorkspaceInviteResolved (inviteId : InviteId) (resolution : WorkspaceInviteResolution)
  | ChannelCreated (channelId : ChannelId) (name : String) (isPrivate : Bool)
  | DirectMessageChannelCreated (channelId : ChannelId) (name : String) (participantDeviceIds : List DeviceId)
  | ChannelMemberAdded (channelId : ChannelId) (memberDeviceId : DeviceId)
  | ChannelMemberRemoved (channelId : ChannelId) (memberDeviceId : DeviceId)
  | PersonDeviceLinked (personId : PersonId) (deviceId : DeviceId)
  | PersonProfileUpdated (personId : PersonId) (displayName : String)
  | OpenMlsChannelGroupMemberAdded (channelId : ChannelId) (inviteeDeviceId : DeviceId)
  | OpenMlsChannelGroupMemberRemoved (channelId : ChannelId) (removedDeviceId : DeviceId)
  | OpenMlsChannelGroupSelfUpdated (channelId : ChannelId)
  | ContentKeyEpochPublished (scope : ContentKeyScope) (hasPreviousKey : Bool)
  | MessageCreated (messageId : MessageId) (markdown : String)
  | MessageReplyCreated (messageId : MessageId) (replyToMessageId : MessageId) (markdown : String)
  | MessageEdited (messageId : MessageId) (markdown : String)
  | MessageDeleted (messageId : MessageId)
  | ReactionAdded (messageId : MessageId) (reaction : String)
  | ReactionRemoved (messageId : MessageId) (reaction : String)
  | ReadMarkerUpdated (channelId : ChannelId) (targetEventId : EventId)
  deriving Repr, BEq, DecidableEq, Inhabited

structure HybridTimestamp where
  physicalMs : Int
  logical : Nat
  deriving Repr, BEq, DecidableEq, Inhabited

structure SignedEvent where
  eventId : EventId
  workspaceId : WorkspaceId
  channelId : Option ChannelId
  authorDeviceId : DeviceId
  parents : List EventId
  timestamp : HybridTimestamp
  body : EventBody
  deriving Repr, BEq, DecidableEq, Inhabited

inductive AuthorizationError where
  | WrongWorkspace
  | MissingWorkspaceRoot
  | WorkspaceAlreadyCreated
  | MissingChannelContext
  | ChannelNotFound (channelId : ChannelId)
  | ChannelAlreadyCreated (channelId : ChannelId)
  | PrivateChannelAccessDenied (channelId : ChannelId) (deviceId : DeviceId)
  | ChannelMemberGrantDenied (channelId : ChannelId) (deviceId : DeviceId)
  | MessageNotFound (messageId : MessageId)
  | MessageMutationDenied (messageId : MessageId) (deviceId : DeviceId) (authorDeviceId : DeviceId)
  | MessageAuthorUnknown (messageId : MessageId)
  | ChannelMismatch (expected : ChannelId) (actual : ChannelId)
  | ReadMarkerTargetNotFound (eventId : EventId)
  | InviteNotFound (inviteId : InviteId)
  | InviteRevoked (inviteId : InviteId)
  | InviteExhausted (inviteId : InviteId)
  | NotAMember (deviceId : DeviceId)
  | WorkspaceRootCannotBeRemoved (deviceId : DeviceId)
  | WorkspaceRootRoleCannotBeChanged (deviceId : DeviceId)
  | PersonProfileUpdateDenied (personId : PersonId) (deviceId : DeviceId)
  | PersonDeviceAlreadyLinked (deviceId : DeviceId) (existingPersonId : PersonId) (requestedPersonId : PersonId)
  | PersonAlreadyLinked (personId : PersonId) (existingDeviceId : DeviceId) (requestedDeviceId : DeviceId)
  | PersonDeviceLinkDenied (deviceId : DeviceId) (linkedDeviceId : DeviceId)
  | InsufficientRole (role : WorkspaceRole) (action : String)
  | EventItemCountTooLarge (label : String)
  | EventPayloadRequired (label : String)
  | InvalidTrustSnapshot
  deriving Repr, BEq, DecidableEq, Inhabited

inductive CoreError where
  | WrongWorkspace
  | MissingChannel
  | Authorization (err : AuthorizationError)
  | MissingParents (eventId : EventId) (missingParentIds : List EventId)
  deriving Repr, BEq, DecidableEq, Inhabited

-- Simple deterministic association-list helpers so all state structures
-- automatically derive `DecidableEq` and evaluate inside the Lean kernel.

def assocGet [BEq K] (k : K) : List (K × V) → Option V
  | [] => none
  | (k', v) :: rest => if k == k' then some v else assocGet k rest

def assocContains [BEq K] (k : K) (m : List (K × V)) : Bool :=
  (assocGet k m).isSome

def assocInsert [BEq K] (k : K) (v : V) : List (K × V) → List (K × V)
  | [] => [(k, v)]
  | (k', v') :: rest =>
      if k == k' then (k, v) :: rest
      else (k', v') :: assocInsert k v rest

def assocRemove [BEq K] (k : K) : List (K × V) → List (K × V)
  | [] => []
  | (k', v') :: rest =>
      if k == k' then assocRemove k rest
      else (k', v') :: assocRemove k rest

def assocModifyAll (f : V → V) : List (K × V) → List (K × V)
  | [] => []
  | (k, v) :: rest => (k, f v) :: assocModifyAll f rest

def listInsertUnique [BEq A] (x : A) (xs : List A) : List A :=
  if xs.contains x then xs else xs ++ [x]

def listEraseAll [BEq A] (x : A) (xs : List A) : List A :=
  xs.filter (fun y => !(y == x))

def effectiveMaxClaims (maxClaims : Nat) : Nat :=
  if maxClaims == 0 then 1 else min maxClaims 100

def optOrElse (a b : Option α) : Option α :=
  match a with
  | some v => some v
  | none => b

instance [DecidableEq ε] [DecidableEq α] : DecidableEq (Except ε α)
  | .ok a, .ok b =>
      if h : a = b then isTrue (by subst h; rfl)
      else isFalse (by intro h'; cases h'; exact h rfl)
  | .error a, .error b =>
      if h : a = b then isTrue (by subst h; rfl)
      else isFalse (by intro h'; cases h'; exact h rfl)
  | .ok _, .error _ => isFalse (by intro h; cases h)
  | .error _, .ok _ => isFalse (by intro h; cases h)

-- TrustSnapshot structures (`domain/types`)

structure TrustSnapshotRole where
  deviceId : DeviceId
  role : WorkspaceRole
  deriving Repr, BEq, DecidableEq, Inhabited

structure TrustSnapshotChannel where
  channelId : ChannelId
  isPrivate : Bool
  creatorDeviceId : DeviceId
  memberDeviceIds : List DeviceId
  deriving Repr, BEq, DecidableEq, Inhabited

structure TrustSnapshotMessage where
  messageId : MessageId
  channelId : ChannelId
  authorDeviceId : Option DeviceId
  deriving Repr, BEq, DecidableEq, Inhabited

structure TrustSnapshotEventChannel where
  eventId : EventId
  channelId : ChannelId
  deriving Repr, BEq, DecidableEq, Inhabited

structure TrustSnapshotPersonDeviceLink where
  personId : PersonId
  deviceId : DeviceId
  deriving Repr, BEq, DecidableEq, Inhabited

structure TrustSnapshot where
  schemaVersion : Nat
  workspaceId : WorkspaceId
  rootEventId : EventId
  rootAuthorDeviceId : DeviceId
  roles : List TrustSnapshotRole
  channels : List TrustSnapshotChannel
  messages : List TrustSnapshotMessage
  eventChannels : List TrustSnapshotEventChannel
  personDeviceLinks : List TrustSnapshotPersonDeviceLink
  deriving Repr, BEq, DecidableEq, Inhabited

-- WorkspaceAccessIndex & WorkspaceState structures

structure ChannelAccess where
  isPrivate : Bool
  creatorDeviceId : DeviceId
  members : List DeviceId
  deriving Repr, BEq, DecidableEq, Inhabited

structure MessageAccess where
  channelId : ChannelId
  authorDeviceId : Option DeviceId
  deriving Repr, BEq, DecidableEq, Inhabited

structure WorkspaceInviteAccess where
  maxClaims : Nat
  claimCount : Nat
  revoked : Bool
  inviteeDeviceId : Option DeviceId
  deriving Repr, BEq, DecidableEq, Inhabited

structure WorkspaceAccessIndex where
  workspaceId : WorkspaceId
  roles : List (DeviceId × WorkspaceRole)
  channels : List (ChannelId × ChannelAccess)
  messages : List (MessageId × MessageAccess)
  eventChannels : List (EventId × ChannelId)
  invites : List (InviteId × WorkspaceInviteAccess)
  personLinks : List (DeviceId × PersonId)
  rootDeviceId : Option DeviceId
  rootSeen : Bool
  deriving Repr, BEq, DecidableEq, Inhabited

structure ChannelView where
  channelId : ChannelId
  name : String
  isPrivate : Bool
  memberDeviceIds : List DeviceId
  directMessage : Bool
  deriving Repr, BEq, DecidableEq, Inhabited

structure MessageView where
  messageId : MessageId
  channelId : ChannelId
  authorEventId : EventId
  replyToMessageId : Option MessageId
  markdown : String
  deleted : Bool
  deriving Repr, BEq, DecidableEq, Inhabited

structure WorkspaceMemberView where
  deviceId : DeviceId
  role : WorkspaceRole
  membershipEventId : EventId
  deriving Repr, BEq, DecidableEq, Inhabited

inductive WorkspaceInviteStatus where
  | Invited
  | Accepted
  | Revoked
  deriving Repr, BEq, DecidableEq, Inhabited

structure WorkspaceInviteView where
  inviteId : InviteId
  inviteeDeviceId : Option DeviceId
  role : WorkspaceRole
  maxClaims : Nat
  claimCount : Nat
  createdEventId : EventId
  status : WorkspaceInviteStatus
  deriving Repr, BEq, DecidableEq, Inhabited

structure MissingHistoryGap where
  eventId : EventId
  missingParentIds : List EventId
  deriving Repr, BEq, DecidableEq, Inhabited

structure MaterializationReport where
  appliedEvents : List EventId
  gaps : List MissingHistoryGap
  deriving Repr, BEq, DecidableEq, Inhabited

structure WorkspaceState where
  workspaceId : WorkspaceId
  name : Option String
  channels : List (ChannelId × ChannelView)
  messages : List (MessageId × MessageView)
  members : List (DeviceId × WorkspaceMemberView)
  personDeviceLinks : List (DeviceId × PersonId)
  invites : List (InviteId × WorkspaceInviteView)
  readMarkers : List ((DeviceId × ChannelId) × EventId)
  appliedEvents : List EventId
  accessIndex : WorkspaceAccessIndex
  deriving Repr, BEq, DecidableEq, Inhabited

-- ============================================================================
-- CurrentModel: Faithful formalization of current Rust `domain/core` behavior
-- ============================================================================
namespace CurrentModel

def emptyAccessIndex (workspaceId : WorkspaceId) : WorkspaceAccessIndex :=
  { workspaceId := workspaceId
    roles := []
    channels := []
    messages := []
    eventChannels := []
    invites := []
    personLinks := []
    rootDeviceId := none
    rootSeen := false }

def emptyState (workspaceId : WorkspaceId) : WorkspaceState :=
  { workspaceId := workspaceId
    name := none
    channels := []
    messages := []
    members := []
    personDeviceLinks := []
    invites := []
    readMarkers := []
    appliedEvents := []
    accessIndex := emptyAccessIndex workspaceId }

def requireRole (role : WorkspaceRole) (action : Action) : Except AuthorizationError Unit :=
  let allowed : Bool := match action with
    | .ManagePrivilegedRoles => role == .Owner
    | .InviteMember
    | .ManageWorkspaceSettings
    | .ManageJoinRequests
    | .UpdateMemberRole
    | .RemoveMember
    | .RotateContentKey
    | .ManageOpenMlsGroup => role == .Owner || role == .Admin
    | .CreateChannel => role == .Owner || role == .Admin || role == .Member
  if allowed then .ok () else .error (.InsufficientRole role action.label)

def eventDeclaredChannelId (event : SignedEvent) : Option ChannelId :=
  let bodyChannelId : Option ChannelId := match event.body with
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
  optOrElse bodyChannelId event.channelId

def requireEventChannel (event : SignedEvent) : Except AuthorizationError ChannelId :=
  match event.channelId with
  | some cid => .ok cid
  | none => .error .MissingChannelContext

def roleFor (idx : WorkspaceAccessIndex) (deviceId : DeviceId) : Option WorkspaceRole :=
  assocGet deviceId idx.roles

def indexChannelAccessibleTo (idx : WorkspaceAccessIndex) (channelId : ChannelId) (deviceId : DeviceId) : Bool :=
  if !idx.rootSeen || !(assocContains deviceId idx.roles) then
    false
  else
    match assocGet channelId idx.channels with
    | some ch => !ch.isPrivate || ch.members.contains deviceId
    | none => false

def stateChannelAccessibleTo (st : WorkspaceState) (channelId : ChannelId) (deviceId : DeviceId) : Bool :=
  indexChannelAccessibleTo st.accessIndex channelId deviceId

def requireRootedMember (idx : WorkspaceAccessIndex) (deviceId : DeviceId) : Except AuthorizationError WorkspaceRole :=
  if !idx.rootSeen then
    .error .MissingWorkspaceRoot
  else
    match roleFor idx deviceId with
    | some r => .ok r
    | none => .error (.NotAMember deviceId)

def requireChannelAccess (idx : WorkspaceAccessIndex) (channelId : ChannelId) (deviceId : DeviceId) : Except AuthorizationError Unit :=
  match assocGet channelId idx.channels with
  | none => .error (.ChannelNotFound channelId)
  | some ch =>
      if !ch.isPrivate || ch.members.contains deviceId then .ok ()
      else .error (.PrivateChannelAccessDenied channelId deviceId)

def requireChannelMemberGrant (idx : WorkspaceAccessIndex) (channelId : ChannelId) (deviceId : DeviceId) (role : WorkspaceRole) : Except AuthorizationError Unit :=
  match assocGet channelId idx.channels with
  | none => .error (.ChannelNotFound channelId)
  | some ch =>
      if !ch.isPrivate || ch.creatorDeviceId == deviceId || role == .Owner || role == .Admin then .ok ()
      else .error (.ChannelMemberGrantDenied channelId deviceId)

def requireMessage (idx : WorkspaceAccessIndex) (messageId : MessageId) : Except AuthorizationError MessageAccess :=
  match assocGet messageId idx.messages with
  | some m => .ok m
  | none => .error (.MessageNotFound messageId)

def requireNewChannelId (idx : WorkspaceAccessIndex) (channelId : ChannelId) : Except AuthorizationError Unit :=
  if assocContains channelId idx.channels then
    .error (.ChannelAlreadyCreated channelId)
  else
    .ok ()

def findLinkedDeviceForPerson (personId : PersonId) : List (DeviceId × PersonId) → Option DeviceId
  | [] => none
  | (dev, p) :: rest => if p == personId then some dev else findLinkedDeviceForPerson personId rest

def requirePersonDeviceLink
    (idx : WorkspaceAccessIndex)
    (personId : PersonId)
    (deviceId : DeviceId)
    (authorDeviceId : DeviceId) : Except AuthorizationError Unit :=
  if deviceId != authorDeviceId then
    .error (.PersonDeviceLinkDenied authorDeviceId deviceId)
  else
    match assocGet deviceId idx.personLinks with
    | some existingPerson =>
        if existingPerson == personId then .ok ()
        else .error (.PersonDeviceAlreadyLinked deviceId existingPerson personId)
    | none =>
        match findLinkedDeviceForPerson personId idx.personLinks with
        | some existingDev => .error (.PersonAlreadyLinked personId existingDev deviceId)
        | none => .ok ()

/-- Faithful model of `WorkspaceAccessIndex::authorize` (`access_index.rs:165-573`). -/
def authorizeIndex (idx : WorkspaceAccessIndex) (event : SignedEvent) : Except AuthorizationError Unit :=
  if event.workspaceId != idx.workspaceId then
    .error .WrongWorkspace
  else
    match event.body with
    | .WorkspaceCreated _ =>
        if idx.rootSeen then .error .WorkspaceAlreadyCreated else .ok ()
    | .MemberInvited _ role => do
        let authorRole ← requireRootedMember idx event.authorDeviceId
        if role == .Owner || role == .Admin then
          requireRole authorRole .ManagePrivilegedRoles
        else
          requireRole authorRole .InviteMember
    | .MemberRoleUpdated memberDeviceId role => do
        let authorRole ← requireRootedMember idx event.authorDeviceId
        let existingRole ← requireRootedMember idx memberDeviceId
        if idx.rootDeviceId == some memberDeviceId then
          .error (.WorkspaceRootRoleCannotBeChanged memberDeviceId)
        else if role == .Owner || role == .Admin || existingRole == .Owner || existingRole == .Admin then
          requireRole authorRole .ManagePrivilegedRoles
        else
          requireRole authorRole .UpdateMemberRole
    | .MemberRemoved removedDeviceId => do
        let authorRole ← requireRootedMember idx event.authorDeviceId
        let removedRole ← requireRootedMember idx removedDeviceId
        if idx.rootDeviceId == some removedDeviceId then
          .error (.WorkspaceRootCannotBeRemoved removedDeviceId)
        else if removedRole == .Owner || removedRole == .Admin then
          requireRole authorRole .ManagePrivilegedRoles
        else
          requireRole authorRole .RemoveMember
    | .WorkspaceInviteRecorded _ _ role
    | .WorkspaceInviteCapabilityCreated _ role _ => do
        let authorRole ← requireRootedMember idx event.authorDeviceId
        if role == .Owner || role == .Admin then
          requireRole authorRole .ManagePrivilegedRoles
        else
          requireRole authorRole .InviteMember
    | .WorkspaceInviteClaimed inviteId _ _ => do
        let authorRole ← requireRootedMember idx event.authorDeviceId
        requireRole authorRole .InviteMember
        match assocGet inviteId idx.invites with
        | none => .error (.InviteNotFound inviteId)
        | some inv =>
            if inv.revoked then .error (.InviteRevoked inviteId)
            else if inv.claimCount >= inv.maxClaims then .error (.InviteExhausted inviteId)
            else .ok ()
    | .WorkspaceInviteResolved inviteId _ => do
        let authorRole ← requireRootedMember idx event.authorDeviceId
        requireRole authorRole .InviteMember
        if assocContains inviteId idx.invites then .ok () else .error (.InviteNotFound inviteId)
    | .ChannelCreated channelId _ _ => do
        let authorRole ← requireRootedMember idx event.authorDeviceId
        requireRole authorRole .CreateChannel
        requireNewChannelId idx channelId
    | .DirectMessageChannelCreated channelId _ participantDeviceIds => do
        let authorRole ← requireRootedMember idx event.authorDeviceId
        requireRole authorRole .CreateChannel
        if participantDeviceIds.length != 2 then
          .error (.EventItemCountTooLarge "direct message participants")
        else if !participantDeviceIds.contains event.authorDeviceId then
          .error (.EventPayloadRequired "direct message author participant")
        else
          participantDeviceIds.forM (fun p => do let _ ← requireRootedMember idx p; .ok ())
          requireNewChannelId idx channelId
    | .ChannelMemberAdded channelId memberDeviceId => do
        let authorRole ← requireRootedMember idx event.authorDeviceId
        let _ ← requireRootedMember idx memberDeviceId
        requireChannelMemberGrant idx channelId event.authorDeviceId authorRole
    | .ChannelMemberRemoved channelId memberDeviceId => do
        let authorRole ← requireRootedMember idx event.authorDeviceId
        let _ ← requireRootedMember idx memberDeviceId
        if event.authorDeviceId != memberDeviceId then
          requireChannelMemberGrant idx channelId event.authorDeviceId authorRole
        requireChannelAccess idx channelId memberDeviceId
    | .PersonDeviceLinked personId deviceId => do
        let _ ← requireRootedMember idx event.authorDeviceId
        requirePersonDeviceLink idx personId deviceId event.authorDeviceId
    | .PersonProfileUpdated personId _ => do
        let _ ← requireRootedMember idx event.authorDeviceId
        if assocGet event.authorDeviceId idx.personLinks == some personId then .ok ()
        else .error (.PersonProfileUpdateDenied personId event.authorDeviceId)
    | .OpenMlsChannelGroupMemberAdded channelId inviteeDeviceId => do
        let authorRole ← requireRootedMember idx event.authorDeviceId
        let _ ← requireRootedMember idx inviteeDeviceId
        let actualCid ← requireEventChannel event
        if actualCid != channelId then .error (.ChannelMismatch channelId actualCid)
        else
          requireChannelMemberGrant idx channelId event.authorDeviceId authorRole
          requireChannelAccess idx channelId inviteeDeviceId
    | .OpenMlsChannelGroupMemberRemoved channelId removedDeviceId => do
        let authorRole ← requireRootedMember idx event.authorDeviceId
        let _ ← requireRootedMember idx removedDeviceId
        let actualCid ← requireEventChannel event
        if actualCid != channelId then .error (.ChannelMismatch channelId actualCid)
        else
          requireChannelMemberGrant idx channelId event.authorDeviceId authorRole
          requireChannelAccess idx channelId removedDeviceId
    | .OpenMlsChannelGroupSelfUpdated channelId => do
        let _ ← requireRootedMember idx event.authorDeviceId
        let actualCid ← requireEventChannel event
        if actualCid != channelId then .error (.ChannelMismatch channelId actualCid)
        else requireChannelAccess idx channelId event.authorDeviceId
    | .ContentKeyEpochPublished scope _ => do
        let authorRole ← requireRootedMember idx event.authorDeviceId
        match scope with
        | .Workspace => requireRole authorRole .RotateContentKey
        | .Channel channelId =>
            let actualCid ← requireEventChannel event
            if actualCid != channelId then .error (.ChannelMismatch channelId actualCid)
            else requireChannelMemberGrant idx channelId event.authorDeviceId authorRole
    | .MessageCreated _ _ => do
        let _ ← requireRootedMember idx event.authorDeviceId
        let cid ← requireEventChannel event
        requireChannelAccess idx cid event.authorDeviceId
    | .MessageReplyCreated _ replyToMessageId _ => do
        let _ ← requireRootedMember idx event.authorDeviceId
        let cid ← requireEventChannel event
        requireChannelAccess idx cid event.authorDeviceId
        let reply ← requireMessage idx replyToMessageId
        if cid != reply.channelId then .error (.ChannelMismatch reply.channelId cid) else .ok ()
    | .MessageEdited messageId _
    | .MessageDeleted messageId => do
        let _ ← requireRootedMember idx event.authorDeviceId
        let msg ← requireMessage idx messageId
        let actualCid ← requireEventChannel event
        if actualCid != msg.channelId then
          .error (.ChannelMismatch msg.channelId actualCid)
        else
          requireChannelAccess idx msg.channelId event.authorDeviceId
          match msg.authorDeviceId with
          | some authorDev =>
              if event.authorDeviceId == authorDev then .ok ()
              else .error (.MessageMutationDenied messageId event.authorDeviceId authorDev)
          | none => .error (.MessageAuthorUnknown messageId)
    | .ReactionAdded messageId _
    | .ReactionRemoved messageId _ => do
        let _ ← requireRootedMember idx event.authorDeviceId
        let msg ← requireMessage idx messageId
        let actualCid ← requireEventChannel event
        if actualCid != msg.channelId then .error (.ChannelMismatch msg.channelId actualCid)
        else requireChannelAccess idx msg.channelId event.authorDeviceId
    | .ReadMarkerUpdated channelId targetEventId => do
        let _ ← requireRootedMember idx event.authorDeviceId
        let actualCid ← requireEventChannel event
        if actualCid != channelId then .error (.ChannelMismatch channelId actualCid)
        else
          requireChannelAccess idx channelId event.authorDeviceId
          match assocGet targetEventId idx.eventChannels with
          | none => .error (.ReadMarkerTargetNotFound targetEventId)
          | some targetCid =>
              if targetCid != channelId then .error (.ChannelMismatch channelId targetCid) else .ok ()

/-- Faithful model of `WorkspaceAccessIndex::apply_authorized` (`access_index.rs:575-789`). -/
def applyAuthorizedIndex (idx : WorkspaceAccessIndex) (event : SignedEvent) : WorkspaceAccessIndex :=
  let idx1 : WorkspaceAccessIndex := match event.body with
    | .WorkspaceCreated _ =>
        { idx with
          rootSeen := true
          rootDeviceId := some event.authorDeviceId
          roles := assocInsert event.authorDeviceId .Owner idx.roles }
    | .MemberInvited inviteeDeviceId role =>
        { idx with roles := assocInsert inviteeDeviceId role idx.roles }
    | .MemberRoleUpdated memberDeviceId role =>
        { idx with roles := assocInsert memberDeviceId role idx.roles }
    | .WorkspaceInviteRecorded inviteId inviteeDeviceId _ =>
        { idx with
          invites := assocInsert inviteId {
            maxClaims := 1
            claimCount := 0
            revoked := false
            inviteeDeviceId := some inviteeDeviceId
          } idx.invites }
    | .WorkspaceInviteCapabilityCreated inviteId _ maxClaims =>
        { idx with
          invites := assocInsert inviteId {
            maxClaims := effectiveMaxClaims maxClaims
            claimCount := 0
            revoked := false
            inviteeDeviceId := none
          } idx.invites }
    | .WorkspaceInviteClaimed inviteId _ _ =>
        let invites' := match assocGet inviteId idx.invites with
          | some inv => assocInsert inviteId { inv with claimCount := inv.claimCount + 1 } idx.invites
          | none => idx.invites
        { idx with invites := invites' }
    | .WorkspaceInviteResolved inviteId .Revoked =>
        let invites' := match assocGet inviteId idx.invites with
          | some inv => assocInsert inviteId { inv with revoked := true } idx.invites
          | none => idx.invites
        { idx with invites := invites' }
    | .MemberRemoved removedDeviceId =>
        { idx with
          roles := assocRemove removedDeviceId idx.roles
          personLinks := assocRemove removedDeviceId idx.personLinks
          channels := assocModifyAll (fun ch => { ch with members := listEraseAll removedDeviceId ch.members }) idx.channels }
    | .ChannelCreated channelId _ isPrivate =>
        let members := if isPrivate then [event.authorDeviceId] else []
        { idx with
          channels := assocInsert channelId { isPrivate, creatorDeviceId := event.authorDeviceId, members } idx.channels
          eventChannels := assocInsert event.eventId channelId idx.eventChannels }
    | .DirectMessageChannelCreated channelId _ participantDeviceIds =>
        let members := listInsertUnique event.authorDeviceId participantDeviceIds
        { idx with
          channels := assocInsert channelId { isPrivate := true, creatorDeviceId := event.authorDeviceId, members } idx.channels
          eventChannels := assocInsert event.eventId channelId idx.eventChannels }
    | .ChannelMemberAdded channelId memberDeviceId =>
        let channels' := match assocGet channelId idx.channels with
          | some ch => assocInsert channelId { ch with members := listInsertUnique memberDeviceId ch.members } idx.channels
          | none => idx.channels
        { idx with
          channels := channels'
          eventChannels := assocInsert event.eventId channelId idx.eventChannels }
    | .ChannelMemberRemoved channelId memberDeviceId =>
        let channels' := match assocGet channelId idx.channels with
          | some ch => assocInsert channelId { ch with members := listEraseAll memberDeviceId ch.members } idx.channels
          | none => idx.channels
        { idx with
          channels := channels'
          eventChannels := assocInsert event.eventId channelId idx.eventChannels }
    | .PersonDeviceLinked personId deviceId =>
        { idx with personLinks := assocInsert deviceId personId idx.personLinks }
    | .PersonProfileUpdated _ _ => idx
    | .OpenMlsChannelGroupMemberAdded channelId _
    | .OpenMlsChannelGroupMemberRemoved channelId _
    | .OpenMlsChannelGroupSelfUpdated channelId =>
        { idx with eventChannels := assocInsert event.eventId channelId idx.eventChannels }
    | .ContentKeyEpochPublished scope _ =>
        match scope with
        | .Channel channelId => { idx with eventChannels := assocInsert event.eventId channelId idx.eventChannels }
        | .Workspace => idx
    | .MessageCreated messageId _
    | .MessageReplyCreated messageId _ _ =>
        match event.channelId with
        | some cid =>
            { idx with
              messages := assocInsert messageId { channelId := cid, authorDeviceId := some event.authorDeviceId } idx.messages
              eventChannels := assocInsert event.eventId cid idx.eventChannels }
        | none => idx
    | .MessageEdited messageId _
    | .MessageDeleted messageId
    | .ReactionAdded messageId _
    | .ReactionRemoved messageId _ =>
        match assocGet messageId idx.messages with
        | some msg => { idx with eventChannels := assocInsert event.eventId msg.channelId idx.eventChannels }
        | none => idx
    | .ReadMarkerUpdated channelId _ =>
        { idx with eventChannels := assocInsert event.eventId channelId idx.eventChannels }
  let isInviteEvent : Bool := match event.body with
    | .WorkspaceInviteRecorded _ _ _
    | .WorkspaceInviteCapabilityCreated _ _ _
    | .WorkspaceInviteClaimed _ _ _
    | .WorkspaceInviteResolved _ _ => true
    | _ => false
  if isInviteEvent then
    idx1
  else
    { idx1 with
      invites := assocModifyAll (fun inv =>
        if inv.inviteeDeviceId == some event.authorDeviceId then
          { inv with claimCount := inv.maxClaims }
        else inv) idx1.invites }

def authorizeAndApplyIndex (idx : WorkspaceAccessIndex) (event : SignedEvent) : Except AuthorizationError WorkspaceAccessIndex := do
  authorizeIndex idx event
  .ok (applyAuthorizedIndex idx event)

def applyReadyEvent (st : WorkspaceState) (signed : SignedEvent) : Except CoreError WorkspaceState :=
  if signed.workspaceId != st.workspaceId then
    .error .WrongWorkspace
  else
    match authorizeAndApplyIndex st.accessIndex signed with
    | .error err => .error (.Authorization err)
    | .ok accessIndex' =>
        let st1 : WorkspaceState := { st with accessIndex := accessIndex' }
        let st2 : Except CoreError WorkspaceState := match signed.body with
          | .WorkspaceCreated name =>
              .ok { st1 with
                name := some name
                members := assocInsert signed.authorDeviceId {
                  deviceId := signed.authorDeviceId
                  role := .Owner
                  membershipEventId := signed.eventId
                } st1.members }
          | .MemberInvited inviteeDeviceId role =>
              .ok { st1 with
                members := assocInsert inviteeDeviceId {
                  deviceId := inviteeDeviceId
                  role := role
                  membershipEventId := signed.eventId
                } st1.members }
          | .MemberRoleUpdated memberDeviceId role =>
              let members' := match assocGet memberDeviceId st1.members with
                | some m => assocInsert memberDeviceId { m with role := role, membershipEventId := signed.eventId } st1.members
                | none => st1.members
              .ok { st1 with members := members' }
          | .MemberRemoved removedDeviceId =>
              .ok { st1 with
                members := assocRemove removedDeviceId st1.members
                personDeviceLinks := assocRemove removedDeviceId st1.personDeviceLinks
                channels := assocModifyAll (fun ch => { ch with memberDeviceIds := listEraseAll removedDeviceId ch.memberDeviceIds }) st1.channels }
          | .WorkspaceInviteRecorded inviteId inviteeDeviceId role =>
              .ok { st1 with
                invites := assocInsert inviteId {
                  inviteId := inviteId
                  inviteeDeviceId := some inviteeDeviceId
                  role := role
                  maxClaims := 1
                  claimCount := 0
                  createdEventId := signed.eventId
                  status := .Invited
                } st1.invites }
          | .WorkspaceInviteCapabilityCreated inviteId role maxClaims =>
              .ok { st1 with
                invites := assocInsert inviteId {
                  inviteId := inviteId
                  inviteeDeviceId := none
                  role := role
                  maxClaims := effectiveMaxClaims maxClaims
                  claimCount := 0
                  createdEventId := signed.eventId
                  status := .Invited
                } st1.invites }
          | .WorkspaceInviteClaimed inviteId inviteeDeviceId _ =>
              let invites' := match assocGet inviteId st1.invites with
                | some inv =>
                    let cc := inv.claimCount + 1
                    let status' := if cc >= inv.maxClaims then .Accepted else inv.status
                    assocInsert inviteId { inv with inviteeDeviceId := some inviteeDeviceId, claimCount := cc, status := status' } st1.invites
                | none => st1.invites
              .ok { st1 with invites := invites' }
          | .WorkspaceInviteResolved inviteId .Revoked =>
              let invites' := match assocGet inviteId st1.invites with
                | some inv => assocInsert inviteId { inv with status := .Revoked } st1.invites
                | none => st1.invites
              .ok { st1 with invites := invites' }
          | .ChannelCreated channelId name isPrivate =>
              let members := if isPrivate then [signed.authorDeviceId] else []
              .ok { st1 with
                channels := assocInsert channelId {
                  channelId := channelId
                  name := name
                  isPrivate := isPrivate
                  memberDeviceIds := members
                  directMessage := false
                } st1.channels }
          | .DirectMessageChannelCreated channelId name participantDeviceIds =>
              let members := listInsertUnique signed.authorDeviceId participantDeviceIds
              .ok { st1 with
                channels := assocInsert channelId {
                  channelId := channelId
                  name := name
                  isPrivate := true
                  memberDeviceIds := members
                  directMessage := true
                } st1.channels }
          | .ChannelMemberAdded channelId memberDeviceId =>
              let channels' := match assocGet channelId st1.channels with
                | some ch => assocInsert channelId { ch with memberDeviceIds := listInsertUnique memberDeviceId ch.memberDeviceIds } st1.channels
                | none => st1.channels
              .ok { st1 with channels := channels' }
          | .ChannelMemberRemoved channelId memberDeviceId =>
              let channels' := match assocGet channelId st1.channels with
                | some ch => assocInsert channelId { ch with memberDeviceIds := listEraseAll memberDeviceId ch.memberDeviceIds } st1.channels
                | none => st1.channels
              .ok { st1 with channels := channels' }
          | .PersonDeviceLinked personId deviceId =>
              .ok { st1 with personDeviceLinks := assocInsert deviceId personId st1.personDeviceLinks }
          | .PersonProfileUpdated _ _
          | .OpenMlsChannelGroupMemberAdded _ _
          | .OpenMlsChannelGroupMemberRemoved _ _
          | .OpenMlsChannelGroupSelfUpdated _
          | .ContentKeyEpochPublished _ _ => .ok st1
          | .MessageCreated messageId markdown =>
              match signed.channelId with
              | none => .error .MissingChannel
              | some cid =>
                  .ok { st1 with
                    messages := assocInsert messageId {
                      messageId := messageId
                      channelId := cid
                      authorEventId := signed.eventId
                      replyToMessageId := none
                      markdown := markdown
                      deleted := false
                    } st1.messages }
          | .MessageReplyCreated messageId replyToMessageId markdown =>
              match signed.channelId with
              | none => .error .MissingChannel
              | some cid =>
                  .ok { st1 with
                    messages := assocInsert messageId {
                      messageId := messageId
                      channelId := cid
                      authorEventId := signed.eventId
                      replyToMessageId := some replyToMessageId
                      markdown := markdown
                      deleted := false
                    } st1.messages }
          | .MessageEdited messageId markdown =>
              let msgs' := match assocGet messageId st1.messages with
                | some m => assocInsert messageId { m with markdown := markdown } st1.messages
                | none => st1.messages
              .ok { st1 with messages := msgs' }
          | .MessageDeleted messageId =>
              let msgs' := match assocGet messageId st1.messages with
                | some m => assocInsert messageId { m with deleted := true } st1.messages
                | none => st1.messages
              .ok { st1 with messages := msgs' }
          | .ReactionAdded _ _
          | .ReactionRemoved _ _ => .ok st1
          | .ReadMarkerUpdated channelId targetEventId =>
              .ok { st1 with readMarkers := assocInsert (signed.authorDeviceId, channelId) targetEventId st1.readMarkers }
        match st2 with
        | .error e => .error e
        | .ok st3 => .ok { st3 with appliedEvents := st3.appliedEvents ++ [signed.eventId] }

-- Channel conflict helper shared by `applyBatch` and `authorizeEventWithHistory`
def eventCreatedChannelId (event : SignedEvent) : Option ChannelId :=
  match event.body with
  | .ChannelCreated cid _ _
  | .DirectMessageChannelCreated cid _ _ => some cid
  | _ => none

def computeConflictingChannelIds (events : List SignedEvent) : List ChannelId :=
  let rec go (seen : List (ChannelId × EventId)) (conflicts : List ChannelId) : List SignedEvent → List ChannelId
    | [] => conflicts
    | ev :: rest =>
        match eventCreatedChannelId ev with
        | none => go seen conflicts rest
        | some cid =>
            match assocGet cid seen with
            | some existingEid =>
                let conflicts' := if existingEid != ev.eventId then listInsertUnique cid conflicts else conflicts
                go seen conflicts' rest
            | none => go (assocInsert cid ev.eventId seen) conflicts rest
  go [] [] events

def insertSortedNat (x : Nat) : List Nat → List Nat
  | [] => [x]
  | y :: ys =>
      if x < y then x :: y :: ys
      else if x == y then y :: ys
      else y :: insertSortedNat x ys

def mergeSortedNat (xs ys : List Nat) : List Nat :=
  xs.foldl (fun acc x => insertSortedNat x acc) ys

def isFatalBatchAuthError : AuthorizationError → Bool
  | .EventItemCountTooLarge _
  | .EventPayloadRequired _ => true
  | _ => false

def isFatalHistoryAuthError : AuthorizationError → Bool
  | .WorkspaceAlreadyCreated
  | .ChannelAlreadyCreated _
  | .PersonDeviceLinkDenied _ _ => true
  | _ => false

def unappliedParents (applied : List EventId) (ev : SignedEvent) : List EventId :=
  ev.parents.filter (fun p => !applied.contains p)

def isChannelConflict (conflictingCids : List ChannelId) (ev : SignedEvent) : Bool :=
  match eventCreatedChannelId ev with
  | some cid => conflictingCids.contains cid
  | none => false

private def applyBatchInnerRound
    (events : List SignedEvent)
    (indexed : List (Nat × SignedEvent))
    (conflictingCids : List ChannelId)
    : Nat → WorkspaceState → List Nat → List Nat → List Nat → List Nat → List EventId → Bool
    → Except CoreError (WorkspaceState × List Nat × List Nat × List EventId × Bool)
  | 0, st, pending, _, readyNext, deferred, appliedReport, progressed =>
      .ok (st, pending, mergeSortedNat deferred readyNext, appliedReport, progressed)
  | _, st, pending, [], readyNext, deferred, appliedReport, progressed =>
      .ok (st, pending, mergeSortedNat deferred readyNext, appliedReport, progressed)
  | fuel' + 1, st, pending, i :: restReady, readyNext, deferred, appliedReport, progressed =>
      if !pending.contains i then
        applyBatchInnerRound events indexed conflictingCids fuel' st pending restReady readyNext deferred appliedReport progressed
      else
        match events[i]? with
        | none =>
            applyBatchInnerRound events indexed conflictingCids fuel' st pending restReady readyNext deferred appliedReport progressed
        | some ev =>
            if st.appliedEvents.contains ev.eventId then
              applyBatchInnerRound events indexed conflictingCids fuel' st (listEraseAll i pending) restReady readyNext deferred appliedReport progressed
            else
              match applyReadyEvent st ev with
              | .ok st' =>
                  let pending' := listEraseAll i pending
                  let appliedReport' := appliedReport ++ [ev.eventId]
                  let newlyReady := indexed.filterMap (fun (j, evj) =>
                    if pending'.contains j &&
                       !(isChannelConflict conflictingCids evj) &&
                       evj.parents.contains ev.eventId &&
                       (unappliedParents st'.appliedEvents evj).isEmpty then
                      some j
                    else none)
                  let (nowAdds, nextAdds) := newlyReady.partition (fun j => i < j)
                  let readyNow' := mergeSortedNat nowAdds restReady
                  let readyNext' := mergeSortedNat nextAdds readyNext
                  applyBatchInnerRound events indexed conflictingCids fuel' st' pending' readyNow' readyNext' deferred appliedReport' true
              | .error (.Authorization authErr) =>
                  if isFatalBatchAuthError authErr then
                    .error (.Authorization authErr)
                  else
                    applyBatchInnerRound events indexed conflictingCids fuel' st pending restReady readyNext (insertSortedNat i deferred) appliedReport progressed
              | .error err => .error err

private def applyBatchOuterLoop
    (events : List SignedEvent)
    (indexed : List (Nat × SignedEvent))
    (conflictingCids : List ChannelId)
    : Nat → WorkspaceState → List Nat → List Nat → List EventId
    → Except CoreError (WorkspaceState × List Nat × List EventId)
  | 0, st, pending, _, appliedReport => .ok (st, pending, appliedReport)
  | rounds' + 1, st, pending, readyNow, appliedReport =>
      if readyNow.isEmpty then
        .ok (st, pending, appliedReport)
      else
        match applyBatchInnerRound events indexed conflictingCids (events.length * events.length + 1) st pending readyNow [] [] appliedReport false with
        | .error err => .error err
        | .ok (st', pending', nextReady, appliedReport', progressed) =>
            if !progressed || nextReady.isEmpty then
              .ok (st', pending', appliedReport')
            else
              applyBatchOuterLoop events indexed conflictingCids rounds' st' pending' nextReady appliedReport'

/-- Faithful model of `WorkspaceState::apply_batch` (`state.rs:323-522`),
    preserving exact input-slice-order scheduling and round transitions. -/
def applyBatch (st0 : WorkspaceState) (events : List SignedEvent) : Except CoreError (WorkspaceState × MaterializationReport) :=
  match events.find? (fun e => e.workspaceId != st0.workspaceId) with
  | some _ => .error .WrongWorkspace
  | none =>
      let conflictingCids := computeConflictingChannelIds events
      let indexed := events.enum
      let initialReady := indexed.filterMap (fun (i, ev) =>
        if (unappliedParents st0.appliedEvents ev).isEmpty && !(isChannelConflict conflictingCids ev) then some i else none)
      let initialPending := indexed.map (·.1)
      match applyBatchOuterLoop events indexed conflictingCids (events.length + 1) st0 initialPending initialReady [] with
      | .error err => .error err
      | .ok (stFinal, pendingFinal, appliedReport) =>
          let gaps := indexed.filterMap (fun (i, ev) =>
            if pendingFinal.contains i then
              some { eventId := ev.eventId, missingParentIds := unappliedParents stFinal.appliedEvents ev }
            else none)
          .ok (stFinal, { appliedEvents := appliedReport, gaps := gaps })

private def taintPass (wsHistory : List SignedEvent) (conflictingCids : List ChannelId)
    : Nat → List (EventId × ChannelId) → List (EventId × ChannelId)
  | 0, tainted => tainted
  | rounds' + 1, tainted =>
      let tainted' := wsHistory.foldl (fun acc ev =>
        let fromBody : Option ChannelId := match eventCreatedChannelId ev with
          | some cid => if conflictingCids.contains cid then some cid else none
          | none => none
        let fromParents : Option ChannelId := ev.parents.findSome? (fun p => assocGet p acc)
        match optOrElse fromBody fromParents with
        | some cid => if assocContains ev.eventId acc then acc else assocInsert ev.eventId cid acc
        | none => acc) tainted
      taintPass wsHistory conflictingCids rounds' tainted'

private def historyReplayScan
    (conflictOrigin : List (EventId × ChannelId))
    (historicalIds : List EventId)
    (idxAcc : WorkspaceAccessIndex)
    (appliedAcc : List EventId)
    (deferred : List SignedEvent)
    (progressed : Bool)
    : List SignedEvent → Except AuthorizationError (WorkspaceAccessIndex × List EventId × List SignedEvent × Bool)
  | [] => .ok (idxAcc, appliedAcc, deferred, progressed)
  | h :: rest =>
      if assocContains h.eventId conflictOrigin || appliedAcc.contains h.eventId then
        historyReplayScan conflictOrigin historicalIds idxAcc appliedAcc deferred progressed rest
      else if h.parents.any (fun p => historicalIds.contains p && !appliedAcc.contains p) then
        historyReplayScan conflictOrigin historicalIds idxAcc appliedAcc (deferred ++ [h]) progressed rest
      else
        match authorizeAndApplyIndex idxAcc h with
        | .ok idxNext =>
            historyReplayScan conflictOrigin historicalIds idxNext (appliedAcc ++ [h.eventId]) deferred true rest
        | .error err =>
            if isFatalHistoryAuthError err then
              .error err
            else
              historyReplayScan conflictOrigin historicalIds idxAcc appliedAcc (deferred ++ [h]) progressed rest

private def historyReplayPass
    (conflictOrigin : List (EventId × ChannelId))
    (historicalIds : List EventId)
    : Nat → WorkspaceAccessIndex → List EventId → List SignedEvent → Except AuthorizationError WorkspaceAccessIndex
  | 0, idx, _, _ => .ok idx
  | rounds' + 1, idx, applied, pending =>
      match historyReplayScan conflictOrigin historicalIds idx applied [] false pending with
      | .error err => .error err
      | .ok (idx', applied', deferred', progressed) =>
          if !progressed then .ok idx'
          else historyReplayPass conflictOrigin historicalIds rounds' idx' applied' deferred'

/-- Faithful model of `authorize_event_with_history` (`authorize.rs:11-199`). -/
def authorizeEventWithHistory (history : List SignedEvent) (event : SignedEvent) : Except AuthorizationError Unit :=
  let wsHistory := history.filter (fun h => h.workspaceId == event.workspaceId)
  let conflictingCids := computeConflictingChannelIds wsHistory
  let conflictOrigin := taintPass wsHistory conflictingCids (wsHistory.length + 1) []
  let declaredErr : Option AuthorizationError := match eventDeclaredChannelId event with
    | some cid => if conflictingCids.contains cid then some (.ChannelAlreadyCreated cid) else none
    | none => none
  let parentErr : Option AuthorizationError :=
    (event.parents.findSome? (fun p => assocGet p conflictOrigin)).map .ChannelAlreadyCreated
  match optOrElse declaredErr parentErr with
  | some err => .error err
  | none =>
      let historicalIds := wsHistory.map (·.eventId)
      match historyReplayPass conflictOrigin historicalIds (wsHistory.length + 1) (emptyAccessIndex event.workspaceId) [] wsHistory with
      | .error err => .error err
      | .ok idxFinal => authorizeIndex idxFinal event

/-- Faithful model of `WorkspaceAccessIndex::from_trust_snapshot` (`access_index.rs:61-143`). -/
def indexFromTrustSnapshot (snapshot : TrustSnapshot) : Except AuthorizationError WorkspaceAccessIndex := do
  if snapshot.schemaVersion != 1 then
    .error .InvalidTrustSnapshot
  else
    let idx0 : WorkspaceAccessIndex :=
      { emptyAccessIndex snapshot.workspaceId with
        rootSeen := true
        rootDeviceId := some snapshot.rootAuthorDeviceId
        roles := [(snapshot.rootAuthorDeviceId, .Owner)] }
    let idx1 ← snapshot.roles.foldlM (fun idx r =>
      if assocContains r.deviceId idx.roles then .error .InvalidTrustSnapshot
      else .ok { idx with roles := assocInsert r.deviceId r.role idx.roles }) idx0
    let idx2 ← snapshot.channels.foldlM (fun idx ch =>
      if assocContains ch.channelId idx.channels then .error .InvalidTrustSnapshot
      else
        if ch.memberDeviceIds.any (fun d => !assocContains d idx.roles) then .error .InvalidTrustSnapshot
        else
          let access : ChannelAccess := { isPrivate := ch.isPrivate, creatorDeviceId := ch.creatorDeviceId, members := ch.memberDeviceIds }
          .ok { idx with channels := assocInsert ch.channelId access idx.channels }) idx1
    let (idx3, _) ← snapshot.personDeviceLinks.foldlM (fun (idx, seenPersons) link =>
      if !assocContains link.deviceId idx.roles || assocContains link.deviceId idx.personLinks || seenPersons.contains link.personId then
        .error .InvalidTrustSnapshot
      else
        .ok ({ idx with personLinks := assocInsert link.deviceId link.personId idx.personLinks }, seenPersons ++ [link.personId])) (idx2, ([] : List PersonId))
    let idx4 ← snapshot.messages.foldlM (fun idx m =>
      if !assocContains m.channelId idx.channels || assocContains m.messageId idx.messages then .error .InvalidTrustSnapshot
      else .ok { idx with messages := assocInsert m.messageId { channelId := m.channelId, authorDeviceId := m.authorDeviceId } idx.messages }) idx3
    snapshot.eventChannels.foldlM (fun idx ec =>
      if !assocContains ec.channelId idx.channels || assocContains ec.eventId idx.eventChannels then .error .InvalidTrustSnapshot
      else .ok { idx with eventChannels := assocInsert ec.eventId ec.channelId idx.eventChannels }) idx4

def authorizeEventWithTrustSnapshot (snapshot : TrustSnapshot) (event : SignedEvent) : Except AuthorizationError Unit := do
  let idx ← indexFromTrustSnapshot snapshot
  authorizeIndex idx event

/-- Faithful model of `trust_snapshot_from_events` (`authorize.rs:229-465`).
    BUG (DOM-01 Part A): Filters `events` in raw input slice order instead of
    replaying `report.applied_events` (or reading `state.access_index`). -/
def trustSnapshotFromEvents (workspaceId : WorkspaceId) (events : List SignedEvent) : Except CoreError (TrustSnapshot × SignedEvent) := do
  let (_, report) ← applyBatch (emptyState workspaceId) events
  -- Raw input slice order replay bug:
  let appliedEvents := events.filter (fun ev => report.appliedEvents.contains ev.eventId)
  let rootEvent ← match appliedEvents.find? (fun ev => match ev.body with | .WorkspaceCreated _ => true | _ => false) with
    | some re => .ok re
    | none => .error (.Authorization .MissingWorkspaceRoot)
  let initAcc : (List (DeviceId × WorkspaceRole) × List (ChannelId × TrustSnapshotChannel) × List (MessageId × (ChannelId × DeviceId)) × List (EventId × ChannelId) × List (DeviceId × PersonId)) :=
    ([], [], [], [], [])
  let (rolesMap, channelsMap, messagesMap, eventChannelsMap, linksMap) := appliedEvents.foldl (fun (roles, channels, messages, eventChannels, links) ev =>
    match ev.body with
    | .MemberInvited inviteeDeviceId role =>
        (assocInsert inviteeDeviceId role roles, channels, messages, eventChannels, links)
    | .MemberRoleUpdated memberDeviceId role =>
        (assocInsert memberDeviceId role roles, channels, messages, eventChannels, links)
    | .MemberRemoved removedDeviceId =>
        let channels' := assocModifyAll (fun ch => { ch with memberDeviceIds := listEraseAll removedDeviceId ch.memberDeviceIds }) channels
        (assocRemove removedDeviceId roles, channels', messages, eventChannels, assocRemove removedDeviceId links)
    | .ChannelCreated cid _ isPrivate =>
        let memberIds := if isPrivate then [ev.authorDeviceId] else []
        let ch : TrustSnapshotChannel := { channelId := cid, isPrivate := isPrivate, creatorDeviceId := ev.authorDeviceId, memberDeviceIds := memberIds }
        (roles, assocInsert cid ch channels, messages, assocInsert ev.eventId cid eventChannels, links)
    | .DirectMessageChannelCreated cid _ participantIds =>
        let memberIds := listInsertUnique ev.authorDeviceId participantIds
        let ch : TrustSnapshotChannel := { channelId := cid, isPrivate := true, creatorDeviceId := ev.authorDeviceId, memberDeviceIds := memberIds }
        (roles, assocInsert cid ch channels, messages, assocInsert ev.eventId cid eventChannels, links)
    | .ChannelMemberAdded cid memberDeviceId =>
        let channels' := match assocGet cid channels with
          | some ch => assocInsert cid { ch with memberDeviceIds := listInsertUnique memberDeviceId ch.memberDeviceIds } channels
          | none => channels
        (roles, channels', messages, assocInsert ev.eventId cid eventChannels, links)
    | .ChannelMemberRemoved cid memberDeviceId =>
        let channels' := match assocGet cid channels with
          | some ch => assocInsert cid { ch with memberDeviceIds := listEraseAll memberDeviceId ch.memberDeviceIds } channels
          | none => channels
        (roles, channels', messages, assocInsert ev.eventId cid eventChannels, links)
    | .PersonDeviceLinked personId deviceId =>
        (roles, channels, messages, eventChannels, assocInsert deviceId personId links)
    | .MessageCreated mid _
    | .MessageReplyCreated mid _ _ =>
        match ev.channelId with
        | some cid => (roles, channels, assocInsert mid (cid, ev.authorDeviceId) messages, assocInsert ev.eventId cid eventChannels, links)
        | none => (roles, channels, messages, eventChannels, links)
    | .MessageEdited mid _
    | .MessageDeleted mid
    | .ReactionAdded mid _
    | .ReactionRemoved mid _ =>
        match assocGet mid messages with
        | some (cid, _) => (roles, channels, messages, assocInsert ev.eventId cid eventChannels, links)
        | none => (roles, channels, messages, eventChannels, links)
    | .ReadMarkerUpdated cid _ =>
        (roles, channels, messages, assocInsert ev.eventId cid eventChannels, links)
    | .OpenMlsChannelGroupMemberAdded cid _
    | .OpenMlsChannelGroupMemberRemoved cid _
    | .OpenMlsChannelGroupSelfUpdated cid =>
        (roles, channels, messages, assocInsert ev.eventId cid eventChannels, links)
    | .ContentKeyEpochPublished (.Channel cid) _ =>
        (roles, channels, messages, assocInsert ev.eventId cid eventChannels, links)
    | _ => (roles, channels, messages, eventChannels, links)) initAcc
  let rootAuthor := rootEvent.authorDeviceId
  let rolesFinal := (assocRemove rootAuthor rolesMap).map (fun (d, r) => { deviceId := d, role := r : TrustSnapshotRole })
  let channelsFinal := channelsMap.map (·.2)
  let messagesFinal := messagesMap.map (fun (mid, (cid, dev)) => { messageId := mid, channelId := cid, authorDeviceId := some dev : TrustSnapshotMessage })
  let eventChannelsFinal := eventChannelsMap.map (fun (eid, cid) => { eventId := eid, channelId := cid : TrustSnapshotEventChannel })
  let linksFinal := linksMap.map (fun (dev, pid) => { personId := pid, deviceId := dev : TrustSnapshotPersonDeviceLink })
  .ok ({
    schemaVersion := 1
    workspaceId := workspaceId
    rootEventId := rootEvent.eventId
    rootAuthorDeviceId := rootAuthor
    roles := rolesFinal
    channels := channelsFinal
    messages := messagesFinal
    eventChannels := eventChannelsFinal
    personDeviceLinks := linksFinal
  }, rootEvent)

/-- Faithful model of `collect_trust_snapshot_dependencies` (`authorize.rs:546-682`).
    BUG (DOM-02): Omits `ChannelCreated.channel_id` and existing `PersonDeviceLinked` peers. -/
def collectTrustSnapshotDependencies
    (event : SignedEvent)
    (neededDevices : List DeviceId)
    (neededChannels : List ChannelId)
    (neededMessages : List MessageId)
    (neededEventChannels : List EventId)
    : (List DeviceId × List ChannelId × List MessageId × List EventId) :=
  let devs0 := listInsertUnique event.authorDeviceId neededDevices
  let chans0 := match event.channelId with
    | some cid => listInsertUnique cid neededChannels
    | none => neededChannels
  match event.body with
  | .MemberRoleUpdated memberDev _
  | .MemberRemoved memberDev
  | .PersonDeviceLinked _ memberDev =>
      (listInsertUnique memberDev devs0, chans0, neededMessages, neededEventChannels)
  | .ChannelMemberAdded cid memberDev
  | .ChannelMemberRemoved cid memberDev =>
      (listInsertUnique memberDev devs0, listInsertUnique cid chans0, neededMessages, neededEventChannels)
  | .WorkspaceInviteRecorded _ inviteeDev _
  | .WorkspaceInviteClaimed _ inviteeDev _ =>
      (listInsertUnique inviteeDev devs0, chans0, neededMessages, neededEventChannels)
  | .DirectMessageChannelCreated cid _ participantIds =>
      let devs1 := participantIds.foldl (fun acc d => listInsertUnique d acc) devs0
      (devs1, listInsertUnique cid chans0, neededMessages, neededEventChannels)
  | .OpenMlsChannelGroupMemberAdded cid inviteeDev
  | .OpenMlsChannelGroupMemberRemoved cid inviteeDev =>
      (listInsertUnique inviteeDev devs0, listInsertUnique cid chans0, neededMessages, neededEventChannels)
  | .OpenMlsChannelGroupSelfUpdated cid =>
      (devs0, listInsertUnique cid chans0, neededMessages, neededEventChannels)
  | .ContentKeyEpochPublished (.Channel cid) _ =>
      (devs0, listInsertUnique cid chans0, neededMessages, neededEventChannels)
  | .MessageReplyCreated _ replyToMid _ =>
      (devs0, chans0, listInsertUnique replyToMid neededMessages, neededEventChannels)
  | .MessageEdited mid _
  | .MessageDeleted mid
  | .ReactionAdded mid _
  | .ReactionRemoved mid _ =>
      (devs0, chans0, listInsertUnique mid neededMessages, neededEventChannels)
  | .ReadMarkerUpdated cid eid =>
      (devs0, listInsertUnique cid chans0, neededMessages, listInsertUnique eid neededEventChannels)
  | _ => (devs0, chans0, neededMessages, neededEventChannels)

/-- Faithful model of `trust_snapshot_for_events` (`authorize.rs:487-544`). -/
def trustSnapshotForEvents (snapshot : TrustSnapshot) (targetEvents : List SignedEvent) : TrustSnapshot :=
  let (devs1, chans1, msgs1, evChans1) := targetEvents.foldl
    (fun (d, c, m, ec) ev => collectTrustSnapshotDependencies ev d c m ec)
    ([snapshot.rootAuthorDeviceId], [], [], [])
  let (devs2, chans2) := snapshot.messages.foldl (fun (d, c) msg =>
    if msgs1.contains msg.messageId then
      let c' := listInsertUnique msg.channelId c
      let d' := match msg.authorDeviceId with | some a => listInsertUnique a d | none => d
      (d', c')
    else (d, c)) (devs1, chans1)
  let chans3 := snapshot.eventChannels.foldl (fun c ec =>
    if evChans1.contains ec.eventId then listInsertUnique ec.channelId c else c) chans2
  { snapshot with
    roles := snapshot.roles.filter (fun r => devs2.contains r.deviceId)
    channels := (snapshot.channels.filter (fun ch => chans3.contains ch.channelId)).map (fun ch =>
      { ch with memberDeviceIds := ch.memberDeviceIds.filter (fun d => devs2.contains d) })
    messages := snapshot.messages.filter (fun m => msgs1.contains m.messageId)
    eventChannels := snapshot.eventChannels.filter (fun ec => evChans1.contains ec.eventId)
    personDeviceLinks := snapshot.personDeviceLinks.filter (fun l => devs2.contains l.deviceId) }

end CurrentModel

-- Wave 2 (BEC & Auth-CRDT Green Model + Confluence/Security Proofs)
namespace BecModel

inductive BecAuthError where
  | WrongWorkspace
  | MissingWorkspaceRoot
  | WorkspaceAlreadyCreated
  | MemberAlreadyExists (deviceId : DeviceId)
  | MissingChannelContext
  | ChannelNotFound (channelId : ChannelId)
  | ChannelAlreadyCreated (channelId : ChannelId)
  | PrivateChannelAccessDenied (channelId : ChannelId) (deviceId : DeviceId)
  | ChannelMemberGrantDenied (channelId : ChannelId) (deviceId : DeviceId)
  | MessageNotFound (messageId : MessageId)
  | MessageAlreadyCreated (messageId : MessageId)
  | SelfReplyNotAllowed (messageId : MessageId)
  | MessageMutationDenied (messageId : MessageId) (deviceId : DeviceId) (authorDeviceId : DeviceId)
  | MessageAuthorUnknown (messageId : MessageId)
  | ChannelMismatch (expected : ChannelId) (actual : ChannelId)
  | ReadMarkerTargetNotFound (eventId : EventId)
  | InviteNotFound (inviteId : InviteId)
  | InviteAlreadyCreated (inviteId : InviteId)
  | InviteRevoked (inviteId : InviteId)
  | InviteAlreadyAccepted (inviteId : InviteId)
  | InviteExhausted (inviteId : InviteId)
  | InviteTargetMismatch (inviteId : InviteId) (expectedDeviceId : DeviceId) (actualDeviceId : DeviceId)
  | InviteAlreadyClaimed (inviteId : InviteId) (inviteeDeviceId : DeviceId) (requestId : RequestId)
  | NotAMember (deviceId : DeviceId)
  | WorkspaceRootCannotBeRemoved (deviceId : DeviceId)
  | WorkspaceRootRoleCannotBeChanged (deviceId : DeviceId)
  | PersonProfileUpdateDenied (personId : PersonId) (deviceId : DeviceId)
  | PersonDeviceAlreadyLinked (deviceId : DeviceId) (existingPersonId : PersonId) (requestedPersonId : PersonId)
  | PersonAlreadyLinked (personId : PersonId) (existingDeviceId : DeviceId) (requestedDeviceId : DeviceId)
  | PersonDeviceLinkDenied (deviceId : DeviceId) (linkedDeviceId : DeviceId)
  | InsufficientRole (role : WorkspaceRole) (action : String)
  | EventItemCountTooLarge (label : String)
  | EventPayloadRequired (label : String)
  | InvalidTrustSnapshot
  deriving Repr, BEq, DecidableEq, Inhabited

inductive BecCoreError where
  | WrongWorkspace
  | MissingChannel
  | Authorization (err : BecAuthError)
  | MissingParents (eventId : EventId) (missingParentIds : List EventId)
  deriving Repr, BEq, DecidableEq, Inhabited

structure BecInviteAccess where
  maxClaims : Nat
  claimCount : Nat
  revoked : Bool
  inviteeDeviceId : Option DeviceId
  claimedDeviceIds : List DeviceId
  claimedRequestIds : List RequestId
  deriving Repr, BEq, DecidableEq, Inhabited

structure BecAccessIndex where
  workspaceId : WorkspaceId
  roles : List (DeviceId × WorkspaceRole)
  channels : List (ChannelId × ChannelAccess)
  messages : List (MessageId × MessageAccess)
  eventChannels : List (EventId × ChannelId)
  invites : List (InviteId × BecInviteAccess)
  personLinks : List (DeviceId × PersonId)
  removedDeviceIds : List DeviceId
  rootDeviceId : Option DeviceId
  rootEventId : Option EventId
  rootSeen : Bool
  deriving Repr, BEq, DecidableEq, Inhabited

structure BecWorkspaceState where
  workspaceId : WorkspaceId
  name : Option String
  channels : List (ChannelId × ChannelView)
  messages : List (MessageId × MessageView)
  members : List (DeviceId × WorkspaceMemberView)
  personDeviceLinks : List (DeviceId × PersonId)
  invites : List (InviteId × WorkspaceInviteView)
  readMarkers : List ((DeviceId × ChannelId) × EventId)
  appliedEvents : List EventId
  accessIndex : BecAccessIndex
  deriving Repr, BEq, DecidableEq, Inhabited

structure BecTrustSnapshotInvite where
  inviteId : InviteId
  maxClaims : Nat
  claimCount : Nat
  revoked : Bool
  inviteeDeviceId : Option DeviceId
  claimedDeviceIds : List DeviceId
  claimedRequestIds : List RequestId
  deriving Repr, BEq, DecidableEq, Inhabited

structure BecTrustSnapshot where
  schemaVersion : Nat
  workspaceId : WorkspaceId
  rootEventId : EventId
  rootAuthorDeviceId : DeviceId
  roles : List TrustSnapshotRole
  channels : List TrustSnapshotChannel
  messages : List TrustSnapshotMessage
  eventChannels : List TrustSnapshotEventChannel
  personDeviceLinks : List TrustSnapshotPersonDeviceLink
  invites : List BecTrustSnapshotInvite
  removedDeviceIds : List DeviceId
  deriving Repr, BEq, DecidableEq, Inhabited

def emptyAccessIndex (workspaceId : WorkspaceId) : BecAccessIndex :=
  { workspaceId := workspaceId
    roles := []
    channels := []
    messages := []
    eventChannels := []
    invites := []
    personLinks := []
    removedDeviceIds := []
    rootDeviceId := none
    rootEventId := none
    rootSeen := false }

def emptyState (workspaceId : WorkspaceId) : BecWorkspaceState :=
  { workspaceId := workspaceId
    name := none
    channels := []
    messages := []
    members := []
    personDeviceLinks := []
    invites := []
    readMarkers := []
    appliedEvents := []
    accessIndex := emptyAccessIndex workspaceId }

def requireRole (role : WorkspaceRole) (action : Action) : Except BecAuthError Unit :=
  let allowed : Bool := match action with
    | .ManagePrivilegedRoles => role == .Owner
    | .InviteMember
    | .ManageWorkspaceSettings
    | .ManageJoinRequests
    | .UpdateMemberRole
    | .RemoveMember
    | .RotateContentKey
    | .ManageOpenMlsGroup => role == .Owner || role == .Admin
    | .CreateChannel => role == .Owner || role == .Admin || role == .Member
  if allowed then .ok () else .error (.InsufficientRole role action.label)

def eventDeclaredChannelId (event : SignedEvent) : Option ChannelId :=
  let bodyChannelId : Option ChannelId := match event.body with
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
  optOrElse bodyChannelId event.channelId

def requireEventChannel (event : SignedEvent) : Except BecAuthError ChannelId :=
  match event.channelId with
  | some cid => .ok cid
  | none => .error .MissingChannelContext

def roleFor (idx : BecAccessIndex) (deviceId : DeviceId) : Option WorkspaceRole :=
  assocGet deviceId idx.roles

def indexChannelAccessibleTo (idx : BecAccessIndex) (channelId : ChannelId) (deviceId : DeviceId) : Bool :=
  if !idx.rootSeen || !(assocContains deviceId idx.roles) then
    false
  else
    match assocGet channelId idx.channels with
    | some ch => !ch.isPrivate || ch.members.contains deviceId
    | none => false

def stateChannelAccessibleTo (st : BecWorkspaceState) (channelId : ChannelId) (deviceId : DeviceId) : Bool :=
  indexChannelAccessibleTo st.accessIndex channelId deviceId

def requireRootedMember (idx : BecAccessIndex) (deviceId : DeviceId) : Except BecAuthError WorkspaceRole :=
  if !idx.rootSeen then
    .error .MissingWorkspaceRoot
  else
    match roleFor idx deviceId with
    | some r => .ok r
    | none => .error (.NotAMember deviceId)

def requireChannelAccess (idx : BecAccessIndex) (channelId : ChannelId) (deviceId : DeviceId) : Except BecAuthError Unit :=
  match assocGet channelId idx.channels with
  | none => .error (.ChannelNotFound channelId)
  | some ch =>
      if !ch.isPrivate || ch.members.contains deviceId then .ok ()
      else .error (.PrivateChannelAccessDenied channelId deviceId)

def requireChannelMemberGrant (idx : BecAccessIndex) (channelId : ChannelId) (deviceId : DeviceId) (role : WorkspaceRole) : Except BecAuthError Unit :=
  match assocGet channelId idx.channels with
  | none => .error (.ChannelNotFound channelId)
  | some ch =>
      if !ch.isPrivate then
        if role != .Guest then .ok ()
        else .error (.ChannelMemberGrantDenied channelId deviceId)
      else if ch.creatorDeviceId == deviceId || role == .Owner || role == .Admin then
        .ok ()
      else
        .error (.ChannelMemberGrantDenied channelId deviceId)

def requireMessage (idx : BecAccessIndex) (messageId : MessageId) : Except BecAuthError MessageAccess :=
  match assocGet messageId idx.messages with
  | some m => .ok m
  | none => .error (.MessageNotFound messageId)

def requireNewChannelId (idx : BecAccessIndex) (channelId : ChannelId) : Except BecAuthError Unit :=
  if assocContains channelId idx.channels then
    .error (.ChannelAlreadyCreated channelId)
  else
    .ok ()

def findLinkedDeviceForPerson (personId : PersonId) : List (DeviceId × PersonId) → Option DeviceId
  | [] => none
  | (dev, p) :: rest => if p == personId then some dev else findLinkedDeviceForPerson personId rest

def requirePersonDeviceLink
    (idx : BecAccessIndex)
    (personId : PersonId)
    (deviceId : DeviceId)
    (authorDeviceId : DeviceId) : Except BecAuthError Unit :=
  if deviceId != authorDeviceId then
    .error (.PersonDeviceLinkDenied authorDeviceId deviceId)
  else
    match assocGet deviceId idx.personLinks with
    | some existingPerson =>
        if existingPerson == personId then .ok ()
        else .error (.PersonDeviceAlreadyLinked deviceId existingPerson personId)
    | none =>
        match findLinkedDeviceForPerson personId idx.personLinks with
        | some existingDev => .error (.PersonAlreadyLinked personId existingDev deviceId)
        | none => .ok ()

def checkOuterChannelConsistency (expected : ChannelId) (outer : Option ChannelId) : Except BecAuthError Unit :=
  match outer with
  | some actual =>
      if actual == expected then .ok ()
      else .error (.ChannelMismatch expected actual)
  | none => .ok ()

def authorizeIndex (idx : BecAccessIndex) (event : SignedEvent) : Except BecAuthError Unit :=
  if event.workspaceId != idx.workspaceId then
    .error .WrongWorkspace
  else
    match event.body with
    | .WorkspaceCreated _ =>
        if idx.rootSeen then .error .WorkspaceAlreadyCreated else .ok ()
    | .MemberInvited inviteeDeviceId role => do
        let authorRole ← requireRootedMember idx event.authorDeviceId
        if assocContains inviteeDeviceId idx.roles then
          .error (.MemberAlreadyExists inviteeDeviceId)
        else if role == .Owner || role == .Admin then
          requireRole authorRole .ManagePrivilegedRoles
        else
          requireRole authorRole .InviteMember
    | .MemberRoleUpdated memberDeviceId role => do
        let authorRole ← requireRootedMember idx event.authorDeviceId
        let existingRole ← requireRootedMember idx memberDeviceId
        if idx.rootDeviceId == some memberDeviceId then
          .error (.WorkspaceRootRoleCannotBeChanged memberDeviceId)
        else if role == .Owner || role == .Admin || existingRole == .Owner || existingRole == .Admin then
          requireRole authorRole .ManagePrivilegedRoles
        else
          requireRole authorRole .UpdateMemberRole
    | .MemberRemoved removedDeviceId => do
        let authorRole ← requireRootedMember idx event.authorDeviceId
        let removedRole ← requireRootedMember idx removedDeviceId
        if idx.rootDeviceId == some removedDeviceId then
          .error (.WorkspaceRootCannotBeRemoved removedDeviceId)
        else if removedRole == .Owner || removedRole == .Admin then
          requireRole authorRole .ManagePrivilegedRoles
        else
          requireRole authorRole .RemoveMember
    | .WorkspaceInviteRecorded inviteId _ role
    | .WorkspaceInviteCapabilityCreated inviteId role _ => do
        let authorRole ← requireRootedMember idx event.authorDeviceId
        if assocContains inviteId idx.invites then
          .error (.InviteAlreadyCreated inviteId)
        else if role == .Owner || role == .Admin then
          requireRole authorRole .ManagePrivilegedRoles
        else
          requireRole authorRole .InviteMember
    | .WorkspaceInviteClaimed inviteId inviteeDeviceId requestId => do
        let authorRole ← requireRootedMember idx event.authorDeviceId
        requireRole authorRole .InviteMember
        match assocGet inviteId idx.invites with
        | none => .error (.InviteNotFound inviteId)
        | some inv =>
            if inv.revoked then .error (.InviteRevoked inviteId)
            else if inv.claimCount >= inv.maxClaims then .error (.InviteExhausted inviteId)
            else
              match inv.inviteeDeviceId with
              | some expectedDev =>
                  if expectedDev != inviteeDeviceId then
                    .error (.InviteTargetMismatch inviteId expectedDev inviteeDeviceId)
                  else if inv.claimedDeviceIds.contains inviteeDeviceId || inv.claimedRequestIds.contains requestId then
                    .error (.InviteAlreadyClaimed inviteId inviteeDeviceId requestId)
                  else .ok ()
              | none =>
                  if inv.claimedDeviceIds.contains inviteeDeviceId || inv.claimedRequestIds.contains requestId then
                    .error (.InviteAlreadyClaimed inviteId inviteeDeviceId requestId)
                  else .ok ()
    | .WorkspaceInviteResolved inviteId _ => do
        let authorRole ← requireRootedMember idx event.authorDeviceId
        requireRole authorRole .InviteMember
        match assocGet inviteId idx.invites with
        | none => .error (.InviteNotFound inviteId)
        | some inv =>
            if inv.revoked then .error (.InviteRevoked inviteId)
            else if inv.claimCount >= inv.maxClaims then .error (.InviteAlreadyAccepted inviteId)
            else .ok ()
    | .ChannelCreated channelId _ _ => do
        let authorRole ← requireRootedMember idx event.authorDeviceId
        requireRole authorRole .CreateChannel
        requireNewChannelId idx channelId
    | .DirectMessageChannelCreated channelId _ participantDeviceIds => do
        let authorRole ← requireRootedMember idx event.authorDeviceId
        requireRole authorRole .CreateChannel
        if participantDeviceIds.length != 2 then
          .error (.EventItemCountTooLarge "direct message participants")
        else if !participantDeviceIds.contains event.authorDeviceId then
          .error (.EventPayloadRequired "direct message author participant")
        else
          participantDeviceIds.forM (fun p => do let _ ← requireRootedMember idx p; .ok ())
          requireNewChannelId idx channelId
    | .ChannelMemberAdded channelId memberDeviceId => do
        let authorRole ← requireRootedMember idx event.authorDeviceId
        let _ ← requireRootedMember idx memberDeviceId
        checkOuterChannelConsistency channelId event.channelId
        requireChannelMemberGrant idx channelId event.authorDeviceId authorRole
    | .ChannelMemberRemoved channelId memberDeviceId => do
        let authorRole ← requireRootedMember idx event.authorDeviceId
        let _ ← requireRootedMember idx memberDeviceId
        checkOuterChannelConsistency channelId event.channelId
        if event.authorDeviceId != memberDeviceId then
          requireChannelMemberGrant idx channelId event.authorDeviceId authorRole
        requireChannelAccess idx channelId memberDeviceId
    | .PersonDeviceLinked personId deviceId => do
        let _ ← requireRootedMember idx event.authorDeviceId
        requirePersonDeviceLink idx personId deviceId event.authorDeviceId
    | .PersonProfileUpdated personId _ => do
        let _ ← requireRootedMember idx event.authorDeviceId
        if assocGet event.authorDeviceId idx.personLinks == some personId then .ok ()
        else .error (.PersonProfileUpdateDenied personId event.authorDeviceId)
    | .OpenMlsChannelGroupMemberAdded channelId inviteeDeviceId => do
        let authorRole ← requireRootedMember idx event.authorDeviceId
        let _ ← requireRootedMember idx inviteeDeviceId
        let actualCid ← requireEventChannel event
        if actualCid != channelId then .error (.ChannelMismatch channelId actualCid)
        else
          requireRole authorRole .ManageOpenMlsGroup
          requireChannelAccess idx channelId event.authorDeviceId
          requireChannelAccess idx channelId inviteeDeviceId
    | .OpenMlsChannelGroupMemberRemoved channelId removedDeviceId => do
        let authorRole ← requireRootedMember idx event.authorDeviceId
        let _ ← requireRootedMember idx removedDeviceId
        let actualCid ← requireEventChannel event
        if actualCid != channelId then .error (.ChannelMismatch channelId actualCid)
        else
          requireRole authorRole .ManageOpenMlsGroup
          requireChannelAccess idx channelId event.authorDeviceId
          requireChannelAccess idx channelId removedDeviceId
    | .OpenMlsChannelGroupSelfUpdated channelId => do
        let _ ← requireRootedMember idx event.authorDeviceId
        let actualCid ← requireEventChannel event
        if actualCid != channelId then .error (.ChannelMismatch channelId actualCid)
        else requireChannelAccess idx channelId event.authorDeviceId
    | .ContentKeyEpochPublished scope _ => do
        let authorRole ← requireRootedMember idx event.authorDeviceId
        match scope with
        | .Workspace => requireRole authorRole .RotateContentKey
        | .Channel channelId =>
            let actualCid ← requireEventChannel event
            if actualCid != channelId then .error (.ChannelMismatch channelId actualCid)
            else requireChannelMemberGrant idx channelId event.authorDeviceId authorRole
    | .MessageCreated messageId _ => do
        let _ ← requireRootedMember idx event.authorDeviceId
        let cid ← requireEventChannel event
        requireChannelAccess idx cid event.authorDeviceId
        if assocContains messageId idx.messages then
          .error (.MessageAlreadyCreated messageId)
        else .ok ()
    | .MessageReplyCreated messageId replyToMessageId _ => do
        if messageId == replyToMessageId then
          .error (.SelfReplyNotAllowed messageId)
        else
          let _ ← requireRootedMember idx event.authorDeviceId
          let cid ← requireEventChannel event
          requireChannelAccess idx cid event.authorDeviceId
          if assocContains messageId idx.messages then
            .error (.MessageAlreadyCreated messageId)
          else
            let reply ← requireMessage idx replyToMessageId
            if cid != reply.channelId then .error (.ChannelMismatch reply.channelId cid) else .ok ()
    | .MessageEdited messageId _
    | .MessageDeleted messageId => do
        let _ ← requireRootedMember idx event.authorDeviceId
        let msg ← requireMessage idx messageId
        let actualCid ← requireEventChannel event
        if actualCid != msg.channelId then
          .error (.ChannelMismatch msg.channelId actualCid)
        else
          requireChannelAccess idx msg.channelId event.authorDeviceId
          match msg.authorDeviceId with
          | some authorDev =>
              if event.authorDeviceId == authorDev then .ok ()
              else .error (.MessageMutationDenied messageId event.authorDeviceId authorDev)
          | none => .error (.MessageAuthorUnknown messageId)
    | .ReactionAdded messageId _
    | .ReactionRemoved messageId _ => do
        let _ ← requireRootedMember idx event.authorDeviceId
        let msg ← requireMessage idx messageId
        let actualCid ← requireEventChannel event
        if actualCid != msg.channelId then .error (.ChannelMismatch msg.channelId actualCid)
        else requireChannelAccess idx msg.channelId event.authorDeviceId
    | .ReadMarkerUpdated channelId targetEventId => do
        let _ ← requireRootedMember idx event.authorDeviceId
        let actualCid ← requireEventChannel event
        if actualCid != channelId then .error (.ChannelMismatch channelId actualCid)
        else
          requireChannelAccess idx channelId event.authorDeviceId
          match assocGet targetEventId idx.eventChannels with
          | none => .error (.ReadMarkerTargetNotFound targetEventId)
          | some targetCid =>
              if targetCid != channelId then .error (.ChannelMismatch channelId targetCid) else .ok ()

def applyAuthorizedIndex (idx : BecAccessIndex) (event : SignedEvent) : BecAccessIndex :=
  let idx1 : BecAccessIndex := match event.body with
    | .WorkspaceCreated _ =>
        { idx with
          rootSeen := true
          rootDeviceId := some event.authorDeviceId
          rootEventId := some event.eventId
          roles := assocInsert event.authorDeviceId .Owner idx.roles }
    | .MemberInvited inviteeDeviceId role =>
        { idx with
          removedDeviceIds := listEraseAll inviteeDeviceId idx.removedDeviceIds
          roles := assocInsert inviteeDeviceId role idx.roles }
    | .MemberRoleUpdated memberDeviceId role =>
        { idx with roles := assocInsert memberDeviceId role idx.roles }
    | .WorkspaceInviteRecorded inviteId inviteeDeviceId _ =>
        { idx with
          invites := assocInsert inviteId {
            maxClaims := 1
            claimCount := 0
            revoked := false
            inviteeDeviceId := some inviteeDeviceId
            claimedDeviceIds := []
            claimedRequestIds := []
          } idx.invites }
    | .WorkspaceInviteCapabilityCreated inviteId _ maxClaims =>
        { idx with
          invites := assocInsert inviteId {
            maxClaims := effectiveMaxClaims maxClaims
            claimCount := 0
            revoked := false
            inviteeDeviceId := none
            claimedDeviceIds := []
            claimedRequestIds := []
          } idx.invites }
    | .WorkspaceInviteClaimed inviteId inviteeDeviceId requestId =>
        let invites' := match assocGet inviteId idx.invites with
          | some inv => assocInsert inviteId {
              inv with
              claimCount := min (inv.claimCount + 1) inv.maxClaims
              claimedDeviceIds := listInsertUnique inviteeDeviceId inv.claimedDeviceIds
              claimedRequestIds := listInsertUnique requestId inv.claimedRequestIds
            } idx.invites
          | none => idx.invites
        { idx with invites := invites' }
    | .WorkspaceInviteResolved inviteId .Revoked =>
        let invites' := match assocGet inviteId idx.invites with
          | some inv =>
              if !inv.revoked && inv.claimCount < inv.maxClaims then
                assocInsert inviteId { inv with revoked := true } idx.invites
              else idx.invites
          | none => idx.invites
        { idx with invites := invites' }
    | .MemberRemoved removedDeviceId =>
        { idx with
          roles := assocRemove removedDeviceId idx.roles
          removedDeviceIds := listInsertUnique removedDeviceId idx.removedDeviceIds
          personLinks := assocRemove removedDeviceId idx.personLinks
          channels := assocModifyAll (fun ch => { ch with members := listEraseAll removedDeviceId ch.members }) idx.channels }
    | .ChannelCreated channelId _ isPrivate =>
        let members := if isPrivate then [event.authorDeviceId] else []
        { idx with
          channels := assocInsert channelId { isPrivate, creatorDeviceId := event.authorDeviceId, members } idx.channels
          eventChannels := assocInsert event.eventId channelId idx.eventChannels }
    | .DirectMessageChannelCreated channelId _ participantDeviceIds =>
        let members := listInsertUnique event.authorDeviceId participantDeviceIds
        { idx with
          channels := assocInsert channelId { isPrivate := true, creatorDeviceId := event.authorDeviceId, members } idx.channels
          eventChannels := assocInsert event.eventId channelId idx.eventChannels }
    | .ChannelMemberAdded channelId memberDeviceId =>
        let channels' := match assocGet channelId idx.channels with
          | some ch => assocInsert channelId { ch with members := listInsertUnique memberDeviceId ch.members } idx.channels
          | none => idx.channels
        { idx with
          channels := channels'
          eventChannels := assocInsert event.eventId channelId idx.eventChannels }
    | .ChannelMemberRemoved channelId memberDeviceId =>
        let channels' := match assocGet channelId idx.channels with
          | some ch => assocInsert channelId { ch with members := listEraseAll memberDeviceId ch.members } idx.channels
          | none => idx.channels
        { idx with
          channels := channels'
          eventChannels := assocInsert event.eventId channelId idx.eventChannels }
    | .PersonDeviceLinked personId deviceId =>
        { idx with personLinks := assocInsert deviceId personId idx.personLinks }
    | .PersonProfileUpdated _ _ => idx
    | .OpenMlsChannelGroupMemberAdded channelId _
    | .OpenMlsChannelGroupMemberRemoved channelId _
    | .OpenMlsChannelGroupSelfUpdated channelId =>
        { idx with eventChannels := assocInsert event.eventId channelId idx.eventChannels }
    | .ContentKeyEpochPublished scope _ =>
        match scope with
        | .Channel channelId => { idx with eventChannels := assocInsert event.eventId channelId idx.eventChannels }
        | .Workspace => idx
    | .MessageCreated messageId _
    | .MessageReplyCreated messageId _ _ =>
        match event.channelId with
        | some cid =>
            { idx with
              messages := assocInsert messageId { channelId := cid, authorDeviceId := some event.authorDeviceId } idx.messages
              eventChannels := assocInsert event.eventId cid idx.eventChannels }
        | none => idx
    | .MessageEdited messageId _
    | .MessageDeleted messageId
    | .ReactionAdded messageId _
    | .ReactionRemoved messageId _ =>
        match assocGet messageId idx.messages with
        | some msg => { idx with eventChannels := assocInsert event.eventId msg.channelId idx.eventChannels }
        | none => idx
    | .ReadMarkerUpdated channelId _ =>
        { idx with eventChannels := assocInsert event.eventId channelId idx.eventChannels }
  let isInviteEvent : Bool := match event.body with
    | .WorkspaceInviteRecorded _ _ _
    | .WorkspaceInviteCapabilityCreated _ _ _
    | .WorkspaceInviteClaimed _ _ _
    | .WorkspaceInviteResolved _ _ => true
    | _ => false
  if isInviteEvent then
    idx1
  else
    { idx1 with
      invites := assocModifyAll (fun inv =>
        if inv.inviteeDeviceId == some event.authorDeviceId then
          { inv with claimCount := inv.maxClaims }
        else inv) idx1.invites }

def authorizeAndApplyIndex (idx : BecAccessIndex) (event : SignedEvent) : Except BecAuthError BecAccessIndex := do
  authorizeIndex idx event
  .ok (applyAuthorizedIndex idx event)

def applyReadyEvent (st : BecWorkspaceState) (signed : SignedEvent) : Except BecCoreError BecWorkspaceState :=
  if signed.workspaceId != st.workspaceId then
    .error .WrongWorkspace
  else
    match authorizeAndApplyIndex st.accessIndex signed with
    | .error err => .error (.Authorization err)
    | .ok accessIndex' =>
        let st1 : BecWorkspaceState := { st with accessIndex := accessIndex' }
        let st2 : Except BecCoreError BecWorkspaceState := match signed.body with
          | .WorkspaceCreated name =>
              .ok { st1 with
                name := some name
                members := assocInsert signed.authorDeviceId {
                  deviceId := signed.authorDeviceId
                  role := .Owner
                  membershipEventId := signed.eventId
                } st1.members }
          | .MemberInvited inviteeDeviceId role =>
              .ok { st1 with
                members := assocInsert inviteeDeviceId {
                  deviceId := inviteeDeviceId
                  role := role
                  membershipEventId := signed.eventId
                } st1.members }
          | .MemberRoleUpdated memberDeviceId role =>
              let members' := match assocGet memberDeviceId st1.members with
                | some m => assocInsert memberDeviceId { m with role := role, membershipEventId := signed.eventId } st1.members
                | none => st1.members
              .ok { st1 with members := members' }
          | .MemberRemoved removedDeviceId =>
              .ok { st1 with
                members := assocRemove removedDeviceId st1.members
                personDeviceLinks := assocRemove removedDeviceId st1.personDeviceLinks
                channels := assocModifyAll (fun ch => { ch with memberDeviceIds := listEraseAll removedDeviceId ch.memberDeviceIds }) st1.channels }
          | .WorkspaceInviteRecorded inviteId inviteeDeviceId role =>
              .ok { st1 with
                invites := assocInsert inviteId {
                  inviteId := inviteId
                  inviteeDeviceId := some inviteeDeviceId
                  role := role
                  maxClaims := 1
                  claimCount := 0
                  createdEventId := signed.eventId
                  status := .Invited
                } st1.invites }
          | .WorkspaceInviteCapabilityCreated inviteId role maxClaims =>
              .ok { st1 with
                invites := assocInsert inviteId {
                  inviteId := inviteId
                  inviteeDeviceId := none
                  role := role
                  maxClaims := effectiveMaxClaims maxClaims
                  claimCount := 0
                  createdEventId := signed.eventId
                  status := .Invited
                } st1.invites }
          | .WorkspaceInviteClaimed inviteId inviteeDeviceId _ =>
              let invites' := match assocGet inviteId st1.invites with
                | some inv =>
                    let cc := inv.claimCount + 1
                    let status' := if cc >= inv.maxClaims then .Accepted else inv.status
                    assocInsert inviteId { inv with inviteeDeviceId := some inviteeDeviceId, claimCount := cc, status := status' } st1.invites
                | none => st1.invites
              .ok { st1 with invites := invites' }
          | .WorkspaceInviteResolved inviteId .Revoked =>
              let invites' := match assocGet inviteId st1.invites with
                | some inv =>
                    if inv.status == .Invited then
                      assocInsert inviteId { inv with status := .Revoked } st1.invites
                    else st1.invites
                | none => st1.invites
              .ok { st1 with invites := invites' }
          | .ChannelCreated channelId name isPrivate =>
              let members := if isPrivate then [signed.authorDeviceId] else []
              .ok { st1 with
                channels := assocInsert channelId {
                  channelId := channelId
                  name := name
                  isPrivate := isPrivate
                  memberDeviceIds := members
                  directMessage := false
                } st1.channels }
          | .DirectMessageChannelCreated channelId name participantDeviceIds =>
              let members := listInsertUnique signed.authorDeviceId participantDeviceIds
              .ok { st1 with
                channels := assocInsert channelId {
                  channelId := channelId
                  name := name
                  isPrivate := true
                  memberDeviceIds := members
                  directMessage := true
                } st1.channels }
          | .ChannelMemberAdded channelId memberDeviceId =>
              let channels' := match assocGet channelId st1.channels with
                | some ch => assocInsert channelId { ch with memberDeviceIds := listInsertUnique memberDeviceId ch.memberDeviceIds } st1.channels
                | none => st1.channels
              .ok { st1 with channels := channels' }
          | .ChannelMemberRemoved channelId memberDeviceId =>
              let channels' := match assocGet channelId st1.channels with
                | some ch => assocInsert channelId { ch with memberDeviceIds := listEraseAll memberDeviceId ch.memberDeviceIds } st1.channels
                | none => st1.channels
              .ok { st1 with channels := channels' }
          | .PersonDeviceLinked personId deviceId =>
              .ok { st1 with personDeviceLinks := assocInsert deviceId personId st1.personDeviceLinks }
          | .PersonProfileUpdated _ _
          | .OpenMlsChannelGroupMemberAdded _ _
          | .OpenMlsChannelGroupMemberRemoved _ _
          | .OpenMlsChannelGroupSelfUpdated _
          | .ContentKeyEpochPublished _ _ => .ok st1
          | .MessageCreated messageId markdown =>
              match signed.channelId with
              | none => .error .MissingChannel
              | some cid =>
                  .ok { st1 with
                    messages := assocInsert messageId {
                      messageId := messageId
                      channelId := cid
                      authorEventId := signed.eventId
                      replyToMessageId := none
                      markdown := markdown
                      deleted := false
                    } st1.messages }
          | .MessageReplyCreated messageId replyToMessageId markdown =>
              match signed.channelId with
              | none => .error .MissingChannel
              | some cid =>
                  .ok { st1 with
                    messages := assocInsert messageId {
                      messageId := messageId
                      channelId := cid
                      authorEventId := signed.eventId
                      replyToMessageId := some replyToMessageId
                      markdown := markdown
                      deleted := false
                    } st1.messages }
          | .MessageEdited messageId markdown =>
              let msgs' := match assocGet messageId st1.messages with
                | some m => assocInsert messageId { m with markdown := markdown } st1.messages
                | none => st1.messages
              .ok { st1 with messages := msgs' }
          | .MessageDeleted messageId =>
              let msgs' := match assocGet messageId st1.messages with
                | some m => assocInsert messageId { m with deleted := true } st1.messages
                | none => st1.messages
              .ok { st1 with messages := msgs' }
          | .ReactionAdded _ _
          | .ReactionRemoved _ _ => .ok st1
          | .ReadMarkerUpdated channelId targetEventId =>
              .ok { st1 with readMarkers := assocInsert (signed.authorDeviceId, channelId) targetEventId st1.readMarkers }
        match st2 with
        | .error e => .error e
        | .ok st3 => .ok { st3 with appliedEvents := st3.appliedEvents ++ [signed.eventId] }

-- BEC Scheduling Keys
def actionPriorityClass : EventBody → Nat
  | .WorkspaceCreated _ => 0
  | .MemberRemoved _ => 1
  | .MemberRoleUpdated _ _
  | .WorkspaceInviteResolved _ _
  | .ChannelMemberRemoved _ _ => 2
  | .MemberInvited _ _
  | .WorkspaceInviteRecorded _ _ _
  | .WorkspaceInviteCapabilityCreated _ _ _
  | .WorkspaceInviteClaimed _ _ _
  | .ChannelCreated _ _ _
  | .DirectMessageChannelCreated _ _ _
  | .ChannelMemberAdded _ _
  | .PersonDeviceLinked _ _
  | .OpenMlsChannelGroupMemberAdded _ _
  | .OpenMlsChannelGroupMemberRemoved _ _
  | .OpenMlsChannelGroupSelfUpdated _
  | .ContentKeyEpochPublished _ _ => 3
  | .MessageCreated _ _
  | .MessageReplyCreated _ _ _
  | .MessageEdited _ _
  | .MessageDeleted _
  | .ReactionAdded _ _
  | .ReactionRemoved _ _
  | .ReadMarkerUpdated _ _
  | .PersonProfileUpdated _ _ => 4

def actorPrivilegeRank : Option WorkspaceRole → Nat
  | some .Owner => 0
  | some .Admin => 1
  | some .Member => 2
  | some .Guest => 3
  | none => 4

structure BecKey where
  actionPriorityClass : Nat
  actorPrivilegeRank : Nat
  physicalMs : Int
  logical : Nat
  eventId : EventId
  deriving Repr, BEq, DecidableEq, Inhabited

def becKey (idx : BecAccessIndex) (ev : SignedEvent) : BecKey :=
  { actionPriorityClass := actionPriorityClass ev.body
    actorPrivilegeRank := actorPrivilegeRank (roleFor idx ev.authorDeviceId)
    physicalMs := ev.timestamp.physicalMs
    logical := ev.timestamp.logical
    eventId := ev.eventId }

def becKeyLt (k1 k2 : BecKey) : Bool :=
  if k1.actionPriorityClass != k2.actionPriorityClass then k1.actionPriorityClass < k2.actionPriorityClass
  else if k1.actorPrivilegeRank != k2.actorPrivilegeRank then k1.actorPrivilegeRank < k2.actorPrivilegeRank
  else if k1.physicalMs != k2.physicalMs then k1.physicalMs < k2.physicalMs
  else if k1.logical != k2.logical then k1.logical < k2.logical
  else k1.eventId < k2.eventId

-- Total injective canonical encoding of `SignedEvent` for permutation-invariant sorting
inductive CanonAtom where
  | tag (n : Nat)
  | int (i : Int)
  | bool (b : Bool)
  deriving Repr, BEq, DecidableEq

def encodeNatList : List Nat → List CanonAtom
  | [] => [.tag 0]
  | n :: ns => [.tag 1, .tag n] ++ encodeNatList ns

def encodeStr (s : String) : List CanonAtom :=
  encodeNatList (s.toList.map Char.toNat)

def encodeOptStr : Option String → List CanonAtom
  | none => [.tag 0]
  | some s => [.tag 1] ++ encodeStr s

def encodeRole : WorkspaceRole → CanonAtom
  | .Owner => .tag 0
  | .Admin => .tag 1
  | .Member => .tag 2
  | .Guest => .tag 3

def encodeScope : ContentKeyScope → List CanonAtom
  | .Workspace => [.tag 0]
  | .Channel cid => [.tag 1] ++ encodeStr cid

def encodeStrList : List String → List CanonAtom
  | [] => [.tag 0]
  | x :: xs => [.tag 1] ++ encodeStr x ++ encodeStrList xs

def encodeBody : EventBody → List CanonAtom
  | .WorkspaceCreated name => [.tag 1] ++ encodeStr name
  | .MemberInvited dev role => [.tag 2] ++ encodeStr dev ++ [encodeRole role]
  | .MemberRoleUpdated dev role => [.tag 3] ++ encodeStr dev ++ [encodeRole role]
  | .MemberRemoved dev => [.tag 4] ++ encodeStr dev
  | .WorkspaceInviteRecorded iid dev role => [.tag 5] ++ encodeStr iid ++ encodeStr dev ++ [encodeRole role]
  | .WorkspaceInviteCapabilityCreated iid role mc => [.tag 6] ++ encodeStr iid ++ [encodeRole role, .tag mc]
  | .WorkspaceInviteClaimed iid dev rid => [.tag 7] ++ encodeStr iid ++ encodeStr dev ++ encodeStr rid
  | .WorkspaceInviteResolved iid .Revoked => [.tag 8] ++ encodeStr iid
  | .ChannelCreated cid name priv => [.tag 9] ++ encodeStr cid ++ encodeStr name ++ [.bool priv]
  | .DirectMessageChannelCreated cid name devs => [.tag 10] ++ encodeStr cid ++ encodeStr name ++ encodeStrList devs
  | .ChannelMemberAdded cid dev => [.tag 11] ++ encodeStr cid ++ encodeStr dev
  | .ChannelMemberRemoved cid dev => [.tag 12] ++ encodeStr cid ++ encodeStr dev
  | .PersonDeviceLinked pid dev => [.tag 13] ++ encodeStr pid ++ encodeStr dev
  | .PersonProfileUpdated pid name => [.tag 14] ++ encodeStr pid ++ encodeStr name
  | .OpenMlsChannelGroupMemberAdded cid dev => [.tag 15] ++ encodeStr cid ++ encodeStr dev
  | .OpenMlsChannelGroupMemberRemoved cid dev => [.tag 16] ++ encodeStr cid ++ encodeStr dev
  | .OpenMlsChannelGroupSelfUpdated cid => [.tag 17] ++ encodeStr cid
  | .ContentKeyEpochPublished scope prev => [.tag 18] ++ encodeScope scope ++ [.bool prev]
  | .MessageCreated mid md => [.tag 19] ++ encodeStr mid ++ encodeStr md
  | .MessageReplyCreated mid rep md => [.tag 20] ++ encodeStr mid ++ encodeStr rep ++ encodeStr md
  | .MessageEdited mid md => [.tag 21] ++ encodeStr mid ++ encodeStr md
  | .MessageDeleted mid => [.tag 22] ++ encodeStr mid
  | .ReactionAdded mid r => [.tag 23] ++ encodeStr mid ++ encodeStr r
  | .ReactionRemoved mid r => [.tag 24] ++ encodeStr mid ++ encodeStr r
  | .ReadMarkerUpdated cid eid => [.tag 25] ++ encodeStr cid ++ encodeStr eid

def encodeEvent (ev : SignedEvent) : List CanonAtom :=
  encodeStr ev.eventId ++
    encodeStr ev.workspaceId ++
    encodeOptStr ev.channelId ++
    encodeStr ev.authorDeviceId ++
    encodeStrList ev.parents ++
    [.int ev.timestamp.physicalMs, .tag ev.timestamp.logical] ++
    encodeBody ev.body

def cmpAtom : CanonAtom → CanonAtom → Ordering
  | .tag a, .tag b => if a < b then .lt else if a = b then .eq else .gt
  | .tag _, _ => .lt
  | .int _, .tag _ => .gt
  | .int a, .int b => if a < b then .lt else if a = b then .eq else .gt
  | .int _, _ => .lt
  | .bool _, .tag _ => .gt
  | .bool _, .int _ => .gt
  | .bool false, .bool true => .lt
  | .bool true, .bool false => .gt
  | .bool _, .bool _ => .eq

def cmpAtoms : List CanonAtom → List CanonAtom → Ordering
  | [], [] => .eq
  | [], _ :: _ => .lt
  | _ :: _, [] => .gt
  | x :: xs, y :: ys =>
      match cmpAtom x y with
      | .eq => cmpAtoms xs ys
      | ord => ord

def evLe (a b : SignedEvent) : Bool :=
  cmpAtoms (encodeEvent a) (encodeEvent b) != .gt

def insertSortedEv (x : SignedEvent) : List SignedEvent → List SignedEvent
  | [] => [x]
  | y :: ys => if evLe x y then x :: y :: ys else y :: insertSortedEv x ys

def sortCanon : List SignedEvent → List SignedEvent
  | [] => []
  | x :: xs => insertSortedEv x (sortCanon xs)

def dedupByEventId (seen : List EventId) : List SignedEvent → List SignedEvent
  | [] => []
  | x :: xs =>
      if seen.contains x.eventId then dedupByEventId seen xs
      else x :: dedupByEventId (x.eventId :: seen) xs

def canonicalizeEvents (events : List SignedEvent) : List SignedEvent :=
  dedupByEventId [] (sortCanon events)

def isFatalAuthError : BecAuthError → Bool
  | .EventItemCountTooLarge _
  | .EventPayloadRequired _
  | .SelfReplyNotAllowed _
  | .PersonDeviceLinkDenied _ _ => true
  | _ => false

def selectMinReady (idx : BecAccessIndex) (cand : List SignedEvent) : Option SignedEvent :=
  cand.foldl (fun best ev =>
    match best with
    | none => some ev
    | some b => if becKeyLt (becKey idx ev) (becKey idx b) then some ev else some b) none

private def becMaterializeLoop
    (conflictingCids : List ChannelId)
    : Nat → BecWorkspaceState → List SignedEvent → List SignedEvent → List EventId
    → Except BecCoreError (BecWorkspaceState × List SignedEvent × List EventId)
  | 0, st, pending, _, appliedReport => .ok (st, pending, appliedReport)
  | fuel' + 1, st, pending, deferred, appliedReport =>
      let ready := pending.filter (fun ev =>
        !(CurrentModel.isChannelConflict conflictingCids ev) &&
        (CurrentModel.unappliedParents st.appliedEvents ev).isEmpty &&
        !(deferred.any (fun d => d.eventId == ev.eventId)))
      match selectMinReady st.accessIndex ready with
      | none => .ok (st, pending, appliedReport)
      | some ev =>
          if st.appliedEvents.contains ev.eventId then
            let pending' := pending.filter (fun p => p.eventId != ev.eventId)
            becMaterializeLoop conflictingCids fuel' st pending' deferred appliedReport
          else
            match applyReadyEvent st ev with
            | .ok st' =>
                let pending' := pending.filter (fun p => p.eventId != ev.eventId)
                becMaterializeLoop conflictingCids fuel' st' pending' [] (appliedReport ++ [ev.eventId])
            | .error (.Authorization authErr) =>
                if isFatalAuthError authErr then
                  .error (.Authorization authErr)
                else
                  becMaterializeLoop conflictingCids fuel' st pending (ev :: deferred) appliedReport
            | .error err => .error err

private def recordChannelCreation
    (cid : ChannelId) (eid : EventId)
    : List (ChannelId × List EventId) → List (ChannelId × List EventId)
  | [] => [(cid, [eid])]
  | (c, eids) :: rest =>
      if c == cid then (c, if eids.contains eid then eids else eids ++ [eid]) :: rest
      else (c, eids) :: recordChannelCreation cid eid rest

private def authorizedConflictsLoop
    : Nat → BecAccessIndex → List EventId → List SignedEvent → List SignedEvent → List (ChannelId × List EventId)
    → Except BecCoreError (List ChannelId)
  | 0, _, _, _, _, creations =>
      .ok ((creations.filter (fun (_, eids) => eids.length > 1)).map Prod.fst)
  | fuel' + 1, idx, appliedIds, pending, deferred, creations =>
      let ready := pending.filter (fun ev =>
        (CurrentModel.unappliedParents appliedIds ev).isEmpty &&
        !(deferred.any (fun d => d.eventId == ev.eventId)))
      match selectMinReady idx ready with
      | none =>
          .ok ((creations.filter (fun (_, eids) => eids.length > 1)).map Prod.fst)
      | some ev =>
          if appliedIds.contains ev.eventId then
            let pending' := pending.filter (fun p => p.eventId != ev.eventId)
            authorizedConflictsLoop fuel' idx appliedIds pending' deferred creations
          else
            match authorizeAndApplyIndex idx ev with
            | .ok idx' =>
                let creations' := match CurrentModel.eventCreatedChannelId ev with
                  | some cid => recordChannelCreation cid ev.eventId creations
                  | none => creations
                let pending' := pending.filter (fun p => p.eventId != ev.eventId)
                authorizedConflictsLoop fuel' idx' (appliedIds ++ [ev.eventId]) pending' [] creations'
            | .error (.ChannelAlreadyCreated cid') =>
                let creations' := match CurrentModel.eventCreatedChannelId ev with
                  | some cid =>
                      if cid == cid' then recordChannelCreation cid ev.eventId creations else creations
                  | none => creations
                authorizedConflictsLoop fuel' idx appliedIds pending (ev :: deferred) creations'
            | .error authErr =>
                if isFatalAuthError authErr then
                  .error (.Authorization authErr)
                else
                  authorizedConflictsLoop fuel' idx appliedIds pending (ev :: deferred) creations

def computeAuthorizedConflictingChannelIds
    (idx0 : BecAccessIndex) (applied0 : List EventId) (candidates : List SignedEvent)
    : Except BecCoreError (List ChannelId) :=
  let fuel := candidates.length * candidates.length + candidates.length + 1
  authorizedConflictsLoop fuel idx0 applied0 candidates [] []

def applyBatchCanonical (st0 : BecWorkspaceState) (candidates : List SignedEvent) : Except BecCoreError (BecWorkspaceState × MaterializationReport) :=
  match computeAuthorizedConflictingChannelIds st0.accessIndex st0.appliedEvents candidates with
  | .error err => .error err
  | .ok conflictingCids =>
      let fuel := candidates.length * candidates.length + candidates.length + 1
      match becMaterializeLoop conflictingCids fuel st0 candidates [] [] with
      | .error err => .error err
      | .ok (stFinal, pendingFinal, appliedReport) =>
          let gaps := pendingFinal.map (fun ev =>
            { eventId := ev.eventId, missingParentIds := CurrentModel.unappliedParents stFinal.appliedEvents ev })
          .ok (stFinal, { appliedEvents := appliedReport, gaps := gaps })

def applyBatch (st0 : BecWorkspaceState) (events : List SignedEvent) : Except BecCoreError (BecWorkspaceState × MaterializationReport) :=
  match events.find? (fun e => e.workspaceId != st0.workspaceId) with
  | some _ => .error .WrongWorkspace
  | none => applyBatchCanonical st0 (canonicalizeEvents events)

def authorizeEventWithHistory (history : List SignedEvent) (event : SignedEvent) : Except BecAuthError Unit :=
  let wsHistory := canonicalizeEvents (history.filter (fun h => h.workspaceId == event.workspaceId))
  match computeAuthorizedConflictingChannelIds (emptyAccessIndex event.workspaceId) [] wsHistory with
  | .error (.Authorization err) => .error err
  | .error .WrongWorkspace => .error .WrongWorkspace
  | .error .MissingChannel => .error .MissingChannelContext
  | .error (.MissingParents _ _) => .error .MissingWorkspaceRoot
  | .ok conflictingCids =>
      let conflictOrigin := CurrentModel.taintPass wsHistory conflictingCids (wsHistory.length + 1) []
      let declaredErr : Option BecAuthError := match eventDeclaredChannelId event with
        | some cid => if conflictingCids.contains cid then some (.ChannelAlreadyCreated cid) else none
        | none => none
      let parentErr : Option BecAuthError :=
        (event.parents.findSome? (fun p => assocGet p conflictOrigin)).map .ChannelAlreadyCreated
      match optOrElse declaredErr parentErr with
      | some err => .error err
      | none =>
          match applyBatchCanonical (emptyState event.workspaceId) wsHistory with
          | .error (.Authorization err) => .error err
          | .error .WrongWorkspace => .error .WrongWorkspace
          | .error .MissingChannel => .error .MissingChannelContext
          | .error (.MissingParents _ _) => .error .MissingWorkspaceRoot
          | .ok (stFinal, _) => authorizeIndex stFinal.accessIndex event

def indexToTrustSnapshot (idx : BecAccessIndex) : Except BecAuthError BecTrustSnapshot := do
  if !idx.rootSeen then
    .error .MissingWorkspaceRoot
  else
    match idx.rootDeviceId, idx.rootEventId with
    | some rootAuthor, some rootEid =>
        let rolesFinal := (assocRemove rootAuthor idx.roles).map (fun (d, r) =>
          { deviceId := d, role := r : TrustSnapshotRole })
        let channelsFinal := idx.channels.map (fun (cid, ch) =>
          { channelId := cid, isPrivate := ch.isPrivate, creatorDeviceId := ch.creatorDeviceId, memberDeviceIds := ch.members : TrustSnapshotChannel })
        let messagesFinal := idx.messages.map (fun (mid, m) =>
          { messageId := mid, channelId := m.channelId, authorDeviceId := m.authorDeviceId : TrustSnapshotMessage })
        let eventChannelsFinal := idx.eventChannels.map (fun (eid, cid) =>
          { eventId := eid, channelId := cid : TrustSnapshotEventChannel })
        let linksFinal := idx.personLinks.map (fun (dev, pid) =>
          { personId := pid, deviceId := dev : TrustSnapshotPersonDeviceLink })
        let invitesFinal := idx.invites.map (fun (iid, inv) =>
          { inviteId := iid
            maxClaims := inv.maxClaims
            claimCount := inv.claimCount
            revoked := inv.revoked
            inviteeDeviceId := inv.inviteeDeviceId
            claimedDeviceIds := inv.claimedDeviceIds
            claimedRequestIds := inv.claimedRequestIds : BecTrustSnapshotInvite })
        .ok {
          schemaVersion := 1
          workspaceId := idx.workspaceId
          rootEventId := rootEid
          rootAuthorDeviceId := rootAuthor
          roles := rolesFinal
          channels := channelsFinal
          messages := messagesFinal
          eventChannels := eventChannelsFinal
          personDeviceLinks := linksFinal
          invites := invitesFinal
          removedDeviceIds := idx.removedDeviceIds
        }
    | _, _ => .error .MissingWorkspaceRoot

def fromTrustSnapshot (snapshot : BecTrustSnapshot) : Except BecAuthError BecAccessIndex := do
  if snapshot.schemaVersion != 1 then
    .error .InvalidTrustSnapshot
  else
    let idx0 : BecAccessIndex :=
      { emptyAccessIndex snapshot.workspaceId with
        rootSeen := true
        rootDeviceId := some snapshot.rootAuthorDeviceId
        rootEventId := some snapshot.rootEventId
        roles := [(snapshot.rootAuthorDeviceId, .Owner)] }
    let idx1 ← snapshot.roles.foldlM (fun idx r =>
      if assocContains r.deviceId idx.roles then .error .InvalidTrustSnapshot
      else .ok { idx with roles := assocInsert r.deviceId r.role idx.roles }) idx0
    let idx2 ← snapshot.channels.foldlM (fun idx ch =>
      if assocContains ch.channelId idx.channels then .error .InvalidTrustSnapshot
      else if ch.memberDeviceIds.any (fun d => !assocContains d idx.roles) then .error .InvalidTrustSnapshot
      else
        let access : ChannelAccess := { isPrivate := ch.isPrivate, creatorDeviceId := ch.creatorDeviceId, members := ch.memberDeviceIds }
        .ok { idx with channels := assocInsert ch.channelId access idx.channels }) idx1
    let (idx3, _) ← snapshot.personDeviceLinks.foldlM (fun (idx, seenPersons) link =>
      if !assocContains link.deviceId idx.roles || assocContains link.deviceId idx.personLinks || seenPersons.contains link.personId then
        .error .InvalidTrustSnapshot
      else
        .ok ({ idx with personLinks := assocInsert link.deviceId link.personId idx.personLinks }, seenPersons ++ [link.personId])) (idx2, ([] : List PersonId))
    let idx4 ← snapshot.messages.foldlM (fun idx m =>
      if !assocContains m.channelId idx.channels || assocContains m.messageId idx.messages then .error .InvalidTrustSnapshot
      else .ok { idx with messages := assocInsert m.messageId { channelId := m.channelId, authorDeviceId := m.authorDeviceId } idx.messages }) idx3
    let idx5 ← snapshot.eventChannels.foldlM (fun idx ec =>
      if !assocContains ec.channelId idx.channels || assocContains ec.eventId idx.eventChannels then .error .InvalidTrustSnapshot
      else .ok { idx with eventChannels := assocInsert ec.eventId ec.channelId idx.eventChannels }) idx4
    let idx6 ← snapshot.invites.foldlM (fun idx inv =>
      if assocContains inv.inviteId idx.invites || inv.maxClaims == 0 || inv.maxClaims > 100 || inv.claimCount > inv.maxClaims then
        .error .InvalidTrustSnapshot
      else
        let access : BecInviteAccess := {
          maxClaims := inv.maxClaims
          claimCount := inv.claimCount
          revoked := inv.revoked
          inviteeDeviceId := inv.inviteeDeviceId
          claimedDeviceIds := inv.claimedDeviceIds
          claimedRequestIds := inv.claimedRequestIds
        }
        .ok { idx with invites := assocInsert inv.inviteId access idx.invites }) idx5
    snapshot.removedDeviceIds.foldlM (fun idx dev =>
      if assocContains dev idx.roles || idx.removedDeviceIds.contains dev then .error .InvalidTrustSnapshot
      else .ok { idx with removedDeviceIds := idx.removedDeviceIds ++ [dev] }) idx6

def authorizeEventWithTrustSnapshot (snapshot : BecTrustSnapshot) (event : SignedEvent) : Except BecAuthError Unit := do
  let idx ← fromTrustSnapshot snapshot
  authorizeIndex idx event

def trustSnapshotFromEvents (workspaceId : WorkspaceId) (events : List SignedEvent) : Except BecCoreError BecTrustSnapshot := do
  let (st, _) ← applyBatch (emptyState workspaceId) events
  match indexToTrustSnapshot st.accessIndex with
  | .ok snap => .ok snap
  | .error err => .error (.Authorization err)

structure DepClosure where
  devices : List DeviceId
  channels : List ChannelId
  messages : List MessageId
  eventChannels : List EventId
  persons : List PersonId
  invites : List InviteId
  deriving Repr, BEq, DecidableEq

def collectDirectDeps (ev : SignedEvent) (d : DepClosure) : DepClosure :=
  let devs0 := listInsertUnique ev.authorDeviceId d.devices
  let chans0 := match ev.channelId with
    | some cid => listInsertUnique cid d.channels
    | none => d.channels
  let base : DepClosure := { d with devices := devs0, channels := chans0 }
  match ev.body with
  | .MemberInvited inviteeDev _
  | .MemberRoleUpdated inviteeDev _
  | .MemberRemoved inviteeDev =>
      { base with devices := listInsertUnique inviteeDev base.devices }
  | .PersonDeviceLinked pid dev =>
      { base with devices := listInsertUnique dev base.devices, persons := listInsertUnique pid base.persons }
  | .PersonProfileUpdated pid _ =>
      { base with persons := listInsertUnique pid base.persons }
  | .ChannelCreated cid _ _ =>
      { base with channels := listInsertUnique cid base.channels }
  | .DirectMessageChannelCreated cid _ participantIds =>
      let devs1 := participantIds.foldl (fun acc x => listInsertUnique x acc) base.devices
      { base with devices := devs1, channels := listInsertUnique cid base.channels }
  | .ChannelMemberAdded cid memberDev
  | .ChannelMemberRemoved cid memberDev
  | .OpenMlsChannelGroupMemberAdded cid memberDev
  | .OpenMlsChannelGroupMemberRemoved cid memberDev =>
      { base with devices := listInsertUnique memberDev base.devices, channels := listInsertUnique cid base.channels }
  | .OpenMlsChannelGroupSelfUpdated cid =>
      { base with channels := listInsertUnique cid base.channels }
  | .ContentKeyEpochPublished (.Channel cid) _ =>
      { base with channels := listInsertUnique cid base.channels }
  | .WorkspaceInviteRecorded iid inviteeDev _
  | .WorkspaceInviteClaimed iid inviteeDev _ =>
      { base with devices := listInsertUnique inviteeDev base.devices, invites := listInsertUnique iid base.invites }
  | .WorkspaceInviteCapabilityCreated iid _ _
  | .WorkspaceInviteResolved iid _ =>
      { base with invites := listInsertUnique iid base.invites }
  | .MessageCreated mid _ =>
      { base with messages := listInsertUnique mid base.messages }
  | .MessageReplyCreated mid replyToMid _ =>
      { base with messages := listInsertUnique replyToMid (listInsertUnique mid base.messages) }
  | .MessageEdited mid _
  | .MessageDeleted mid
  | .ReactionAdded mid _
  | .ReactionRemoved mid _ =>
      { base with messages := listInsertUnique mid base.messages }
  | .ReadMarkerUpdated cid eid =>
      { base with channels := listInsertUnique cid base.channels, eventChannels := listInsertUnique eid base.eventChannels }
  | _ => base

private def expandPersonLinks : Nat → List TrustSnapshotPersonDeviceLink → DepClosure → DepClosure
  | 0, _, d => d
  | fuel' + 1, links, d =>
      let d' := links.foldl (fun acc link =>
        if acc.devices.contains link.deviceId || acc.persons.contains link.personId then
          { acc with
            devices := listInsertUnique link.deviceId acc.devices
            persons := listInsertUnique link.personId acc.persons }
        else acc) d
      expandPersonLinks fuel' links d'

def trustSnapshotForEvents (snapshot : BecTrustSnapshot) (targetEvents : List SignedEvent) : BecTrustSnapshot :=
  let init : DepClosure := {
    devices := [snapshot.rootAuthorDeviceId]
    channels := []
    messages := []
    eventChannels := []
    persons := []
    invites := []
  }
  let d1 := targetEvents.foldl (fun acc ev => collectDirectDeps ev acc) init
  let d2 := expandPersonLinks snapshot.personDeviceLinks.length snapshot.personDeviceLinks d1
  let d3 := snapshot.messages.foldl (fun acc msg =>
    if acc.messages.contains msg.messageId then
      let c' := listInsertUnique msg.channelId acc.channels
      let devs' := match msg.authorDeviceId with | some a => listInsertUnique a acc.devices | none => acc.devices
      { acc with channels := c', devices := devs' }
    else acc) d2
  let d4 := snapshot.eventChannels.foldl (fun acc ec =>
    if acc.eventChannels.contains ec.eventId then
      { acc with channels := listInsertUnique ec.channelId acc.channels }
    else acc) d3
  { snapshot with
    roles := snapshot.roles.filter (fun r => d4.devices.contains r.deviceId)
    channels := (snapshot.channels.filter (fun ch => d4.channels.contains ch.channelId)).map (fun ch =>
      { ch with memberDeviceIds := ch.memberDeviceIds.filter (fun dev => d4.devices.contains dev) })
    messages := snapshot.messages.filter (fun m => d4.messages.contains m.messageId)
    eventChannels := snapshot.eventChannels.filter (fun ec => d4.eventChannels.contains ec.eventId)
    personDeviceLinks := snapshot.personDeviceLinks.filter (fun l => d4.devices.contains l.deviceId || d4.persons.contains l.personId)
    invites := snapshot.invites.filter (fun inv => d4.invites.contains inv.inviteId)
    removedDeviceIds := snapshot.removedDeviceIds.filter (fun dev => d4.devices.contains dev) }

-- ============================================================================
-- Machine-checked BEC Theorems (ZERO `sorry`, ZERO `admit`, ZERO `axiom`)
-- ============================================================================

-- 1. Injectivity and total order for `canonicalizeEvents` -> `bec_apply_batch_perm_invariant`

private theorem encodeNatList_append_inj {a b : List Nat} {r1 r2 : List CanonAtom}
    (h : encodeNatList a ++ r1 = encodeNatList b ++ r2) : a = b ∧ r1 = r2 := by
  induction a generalizing b with
  | nil =>
      cases b with
      | nil => simp [encodeNatList] at h; exact ⟨rfl, h⟩
      | cons y ys => simp [encodeNatList] at h
  | cons x xs ih =>
      cases b with
      | nil => simp [encodeNatList] at h
      | cons y ys =>
          simp [encodeNatList] at h
          rcases h with ⟨rfl, hrest⟩
          rcases ih hrest with ⟨rfl, rfl⟩
          exact ⟨rfl, rfl⟩

private theorem map_char_toNat_inj {l1 l2 : List Char} (h : l1.map Char.toNat = l2.map Char.toNat) : l1 = l2 := by
  induction l1 generalizing l2 with
  | nil => cases l2 <;> simp at h ⊢
  | cons x xs ih =>
      cases l2 with
      | nil => simp at h
      | cons y ys =>
          simp at h
          rcases h with ⟨hx, hxs⟩
          have hxy : x = y := by
            have := congrArg Char.ofNat hx
            simpa [Char.ofNat_toNat] using this
          subst hxy
          exact congrArg (x :: ·) (ih hxs)

private theorem encodeStr_append_inj {a b : String} {r1 r2 : List CanonAtom}
    (h : encodeStr a ++ r1 = encodeStr b ++ r2) : a = b ∧ r1 = r2 := by
  rcases encodeNatList_append_inj h with ⟨hlist, hr⟩
  have hdata := map_char_toNat_inj hlist
  have hs : a = b := String.ext hdata
  exact ⟨hs, hr⟩

private theorem encodeOptStr_append_inj {a b : Option String} {r1 r2 : List CanonAtom}
    (h : encodeOptStr a ++ r1 = encodeOptStr b ++ r2) : a = b ∧ r1 = r2 := by
  cases a <;> cases b <;> simp [encodeOptStr] at h
  · exact ⟨rfl, h⟩
  · rcases encodeStr_append_inj h with ⟨rfl, rfl⟩; exact ⟨rfl, rfl⟩

private theorem encodeRole_inj {a b : WorkspaceRole} (h : encodeRole a = encodeRole b) : a = b := by
  cases a <;> cases b <;> simp [encodeRole] at h ⊢

private theorem encodeScope_append_inj {a b : ContentKeyScope} {r1 r2 : List CanonAtom}
    (h : encodeScope a ++ r1 = encodeScope b ++ r2) : a = b ∧ r1 = r2 := by
  cases a <;> cases b <;> simp [encodeScope] at h
  · exact ⟨rfl, h⟩
  · rcases encodeStr_append_inj h with ⟨rfl, rfl⟩; exact ⟨rfl, rfl⟩

private theorem encodeStrList_append_inj {a b : List String} {r1 r2 : List CanonAtom}
    (h : encodeStrList a ++ r1 = encodeStrList b ++ r2) : a = b ∧ r1 = r2 := by
  induction a generalizing b with
  | nil =>
      cases b with
      | nil => simp [encodeStrList] at h; exact ⟨rfl, h⟩
      | cons y ys => simp [encodeStrList] at h
  | cons x xs ih =>
      cases b with
      | nil => simp [encodeStrList] at h
      | cons y ys =>
          simp only [encodeStrList, List.cons_append, List.nil_append, List.append_assoc, List.cons.injEq] at h
          rcases h with ⟨_, hrest⟩
          rcases encodeStr_append_inj hrest with ⟨rfl, htail⟩
          rcases ih htail with ⟨rfl, rfl⟩
          exact ⟨rfl, rfl⟩

private theorem encodeStr_inj {a b : String} (h : encodeStr a = encodeStr b) : a = b :=
  (encodeStr_append_inj (by simpa using congrArg (· ++ []) h : encodeStr a ++ [] = encodeStr b ++ [])).1

private theorem encodeStrList_inj {a b : List String} (h : encodeStrList a = encodeStrList b) : a = b :=
  (encodeStrList_append_inj (by simpa using congrArg (· ++ []) h : encodeStrList a ++ [] = encodeStrList b ++ [])).1

private theorem encodeBody_inj {a b : EventBody} (h : encodeBody a = encodeBody b) : a = b := by
  cases a <;> cases b <;> simp only [encodeBody, List.cons_append, List.nil_append, List.append_assoc, List.cons.injEq] at h
  all_goals try (have h0 := h.1; injection h0 with h0'; omega)
  · rcases h with ⟨_, h1⟩; exact congrArg _ (encodeStr_inj h1)
  · rcases h with ⟨_, h1⟩; rcases encodeStr_append_inj h1 with ⟨rfl, h2⟩; simp only [List.cons.injEq] at h2; exact congrArg _ (encodeRole_inj h2.1)
  · rcases h with ⟨_, h1⟩; rcases encodeStr_append_inj h1 with ⟨rfl, h2⟩; simp only [List.cons.injEq] at h2; exact congrArg _ (encodeRole_inj h2.1)
  · rcases h with ⟨_, h1⟩; exact congrArg _ (encodeStr_inj h1)
  · rcases h with ⟨_, h1⟩; rcases encodeStr_append_inj h1 with ⟨rfl, h2⟩; rcases encodeStr_append_inj h2 with ⟨rfl, h3⟩; simp only [List.cons.injEq] at h3; exact congrArg _ (encodeRole_inj h3.1)
  · rcases h with ⟨_, h1⟩; rcases encodeStr_append_inj h1 with ⟨rfl, h2⟩; simp only [List.cons.injEq] at h2; rcases h2 with ⟨hr, hmc, _⟩; rw [encodeRole_inj hr]; injection hmc with hmc'; subst hmc'; rfl
  · rcases h with ⟨_, h1⟩; rcases encodeStr_append_inj h1 with ⟨rfl, h2⟩; rcases encodeStr_append_inj h2 with ⟨rfl, h3⟩; exact congrArg _ (encodeStr_inj h3)
  · rcases h with ⟨_, h1⟩; rcases encodeStr_inj h1 with rfl; cases ‹WorkspaceInviteResolution›; cases ‹WorkspaceInviteResolution›; rfl
  · rcases h with ⟨_, h1⟩; rcases encodeStr_append_inj h1 with ⟨rfl, h2⟩; rcases encodeStr_append_inj h2 with ⟨rfl, h3⟩; simp only [List.cons.injEq] at h3; rcases h3 with ⟨hp, _⟩; injection hp with hp'; subst hp'; rfl
  · rcases h with ⟨_, h1⟩; rcases encodeStr_append_inj h1 with ⟨rfl, h2⟩; rcases encodeStr_append_inj h2 with ⟨rfl, h3⟩; exact congrArg _ (encodeStrList_inj h3)
  · rcases h with ⟨_, h1⟩; rcases encodeStr_append_inj h1 with ⟨rfl, h2⟩; exact congrArg _ (encodeStr_inj h2)
  · rcases h with ⟨_, h1⟩; rcases encodeStr_append_inj h1 with ⟨rfl, h2⟩; exact congrArg _ (encodeStr_inj h2)
  · rcases h with ⟨_, h1⟩; rcases encodeStr_append_inj h1 with ⟨rfl, h2⟩; exact congrArg _ (encodeStr_inj h2)
  · rcases h with ⟨_, h1⟩; rcases encodeStr_append_inj h1 with ⟨rfl, h2⟩; exact congrArg _ (encodeStr_inj h2)
  · rcases h with ⟨_, h1⟩; rcases encodeStr_append_inj h1 with ⟨rfl, h2⟩; exact congrArg _ (encodeStr_inj h2)
  · rcases h with ⟨_, h1⟩; rcases encodeStr_append_inj h1 with ⟨rfl, h2⟩; exact congrArg _ (encodeStr_inj h2)
  · rcases h with ⟨_, h1⟩; exact congrArg _ (encodeStr_inj h1)
  · rcases h with ⟨_, h1⟩; rcases encodeScope_append_inj h1 with ⟨rfl, h2⟩; simp only [List.cons.injEq] at h2; rcases h2 with ⟨hp, _⟩; injection hp with hp'; subst hp'; rfl
  · rcases h with ⟨_, h1⟩; rcases encodeStr_append_inj h1 with ⟨rfl, h2⟩; exact congrArg _ (encodeStr_inj h2)
  · rcases h with ⟨_, h1⟩; rcases encodeStr_append_inj h1 with ⟨rfl, h2⟩; rcases encodeStr_append_inj h2 with ⟨rfl, h3⟩; exact congrArg _ (encodeStr_inj h3)
  · rcases h with ⟨_, h1⟩; rcases encodeStr_append_inj h1 with ⟨rfl, h2⟩; exact congrArg _ (encodeStr_inj h2)
  · rcases h with ⟨_, h1⟩; exact congrArg _ (encodeStr_inj h1)
  · rcases h with ⟨_, h1⟩; rcases encodeStr_append_inj h1 with ⟨rfl, h2⟩; exact congrArg _ (encodeStr_inj h2)
  · rcases h with ⟨_, h1⟩; rcases encodeStr_append_inj h1 with ⟨rfl, h2⟩; exact congrArg _ (encodeStr_inj h2)
  · rcases h with ⟨_, h1⟩; rcases encodeStr_append_inj h1 with ⟨rfl, h2⟩; exact congrArg _ (encodeStr_inj h2)

private theorem encodeEvent_inj {a b : SignedEvent} (h : encodeEvent a = encodeEvent b) : a = b := by
  cases a; cases b
  simp only [encodeEvent, List.append_assoc] at h
  rcases encodeStr_append_inj h with ⟨rfl, h1⟩
  rcases encodeStr_append_inj h1 with ⟨rfl, h2⟩
  rcases encodeOptStr_append_inj h2 with ⟨rfl, h3⟩
  rcases encodeStr_append_inj h3 with ⟨rfl, h4⟩
  rcases encodeStrList_append_inj h4 with ⟨rfl, h5⟩
  simp only [List.cons_append, List.cons.injEq] at h5
  rcases h5 with ⟨hp, hl, hbody⟩
  cases ‹HybridTimestamp›; cases ‹HybridTimestamp›
  simp at hp hl
  subst hp; subst hl
  exact congrArg _ (encodeBody_inj hbody)

private theorem cmpAtom_eq {x y : CanonAtom} (h : cmpAtom x y = .eq) : x = y := by
  cases x <;> cases y <;> simp [cmpAtom] at h
  · rename_i a b
    by_cases hlt : a < b
    · simp [hlt] at h
    · by_cases heq : a = b
      · subst heq; rfl
      · simp [hlt, heq] at h
  · rename_i a b
    by_cases hlt : a < b
    · simp [hlt] at h
    · by_cases heq : a = b
      · subst heq; rfl
      · simp [hlt, heq] at h
  · cases ‹Bool› <;> cases ‹Bool› <;> simp at h <;> rfl

private theorem cmpAtom_symm (x y : CanonAtom) :
    cmpAtom x y = (cmpAtom y x).swap := by
  cases x <;> cases y <;> simp only [cmpAtom, Ordering.swap]
  · rename_i a b
    by_cases hab : a < b
    · have hba : ¬(b < a) := by omega
      have hne : ¬(b = a) := by omega
      simp [hab, hba, hne, Ordering.swap]
    · by_cases hba : b < a
      · have hne : ¬(a = b) := by omega
        simp [hab, hba, hne, Ordering.swap]
      · have heq : a = b := by omega
        subst heq; simp [Ordering.swap]
  · rename_i a b
    by_cases hab : a < b
    · have hba : ¬(b < a) := by omega
      have hne : ¬(b = a) := by omega
      simp [hab, hba, hne, Ordering.swap]
    · by_cases hba : b < a
      · have hne : ¬(a = b) := by omega
        simp [hab, hba, hne, Ordering.swap]
      · have heq : a = b := by omega
        subst heq; simp [Ordering.swap]
  · cases ‹Bool› <;> cases ‹Bool› <;> rfl

private theorem cmpAtom_trans {x y z : CanonAtom}
    (h1 : cmpAtom x y = .lt) (h2 : cmpAtom y z = .lt) : cmpAtom x z = .lt := by
  cases x <;> cases y <;> cases z <;> simp only [cmpAtom] at h1 h2 ⊢
  all_goals try contradiction
  · rename_i a b c
    by_cases hab : a < b
    · by_cases hbc : b < c
      · have hac : a < c := by omega
        simp [hac]
      · simp [hbc] at h2; split at h2 <;> contradiction
    · simp [hab] at h1; split at h1 <;> contradiction
  · rename_i a b c
    by_cases hab : a < b
    · by_cases hbc : b < c
      · have hac : a < c := by omega
        simp [hac]
      · simp [hbc] at h2; split at h2 <;> contradiction
    · simp [hab] at h1; split at h1 <;> contradiction
  · cases ‹Bool› <;> cases ‹Bool› <;> cases ‹Bool› <;> simp at h1 h2 ⊢

private theorem cmpAtoms_eq {xs ys : List CanonAtom} (h : cmpAtoms xs ys = .eq) : xs = ys := by
  induction xs generalizing ys with
  | nil => cases ys <;> simp [cmpAtoms] at h ⊢
  | cons x xs ih =>
      cases ys with
      | nil => simp [cmpAtoms] at h
      | cons y ys =>
          simp only [cmpAtoms] at h
          cases hxy : cmpAtom x y with
          | lt => simp [hxy] at h
          | gt => simp [hxy] at h
          | eq =>
              simp [hxy] at h
              rw [cmpAtom_eq hxy, ih h]

private theorem cmpAtoms_symm (xs ys : List CanonAtom) :
    cmpAtoms xs ys = (cmpAtoms ys xs).swap := by
  induction xs generalizing ys with
  | nil => cases ys <;> simp [cmpAtoms, Ordering.swap]
  | cons x xs ih =>
      cases ys with
      | nil => simp [cmpAtoms, Ordering.swap]
      | cons y ys =>
          simp only [cmpAtoms, cmpAtom_symm x y]
          cases cmpAtom y x <;> simp [Ordering.swap, ih ys]

private theorem cmpAtoms_trans {xs ys zs : List CanonAtom}
    (h1 : cmpAtoms xs ys = .lt) (h2 : cmpAtoms ys zs = .lt) : cmpAtoms xs zs = .lt := by
  induction xs generalizing ys zs with
  | nil =>
      cases ys <;> cases zs <;> simp [cmpAtoms] at h1 h2 ⊢
  | cons x xs ih =>
      cases ys with
      | nil => simp [cmpAtoms] at h1
      | cons y ys =>
          cases zs with
          | nil => simp [cmpAtoms] at h2
          | cons z zs =>
              simp only [cmpAtoms] at h1 h2 ⊢
              cases hxy : cmpAtom x y <;> cases hyz : cmpAtom y z <;> simp [hxy, hyz] at h1 h2
              · simp [cmpAtom_trans hxy hyz]
              · have := cmpAtom_eq hyz; subst this; simp [hxy]
              · have := cmpAtom_eq hxy; subst this; simp [hyz]
              · have hxe := cmpAtom_eq hxy; have hye := cmpAtom_eq hyz
                subst hxe; subst hye
                have hxx : cmpAtom x x = .eq := by
                  cases x <;> simp [cmpAtom]
                  all_goals (try (cases ‹Bool› <;> rfl))
                simp [hxx, ih h1 h2]

private theorem cmpAtoms_refl (xs : List CanonAtom) : cmpAtoms xs xs = .eq := by
  cases h : cmpAtoms xs xs with
  | eq => rfl
  | lt => have hs := cmpAtoms_symm xs xs; rw [h] at hs; contradiction
  | gt => have hs := cmpAtoms_symm xs xs; rw [h] at hs; contradiction

private theorem evLe_iff (a b : SignedEvent) :
    evLe a b = true ↔ cmpAtoms (encodeEvent a) (encodeEvent b) ≠ .gt := by
  simp only [evLe]
  cases cmpAtoms (encodeEvent a) (encodeEvent b) <;> decide

private theorem evLe_total (a b : SignedEvent) : evLe a b = true ∨ evLe b a = true := by
  rw [evLe_iff, evLe_iff, cmpAtoms_symm (encodeEvent b) (encodeEvent a)]
  cases cmpAtoms (encodeEvent a) (encodeEvent b) <;> decide

private theorem evLe_antisymm {a b : SignedEvent} (h1 : evLe a b = true) (h2 : evLe b a = true) : a = b := by
  rw [evLe_iff] at h1 h2
  rw [cmpAtoms_symm (encodeEvent b) (encodeEvent a)] at h2
  cases h : cmpAtoms (encodeEvent a) (encodeEvent b) with
  | lt => simp [h, Ordering.swap] at h2
  | gt => simp [h] at h1
  | eq => exact encodeEvent_inj (cmpAtoms_eq h)

private theorem evLe_trans {a b c : SignedEvent} (h1 : evLe a b = true) (h2 : evLe b c = true) : evLe a c = true := by
  rw [evLe_iff] at h1 h2 ⊢
  cases hab : cmpAtoms (encodeEvent a) (encodeEvent b) <;>
    cases hbc : cmpAtoms (encodeEvent b) (encodeEvent c) <;>
    simp [hab] at h1 <;> simp [hbc] at h2
  · rw [cmpAtoms_trans hab hbc]; decide
  · have := encodeEvent_inj (cmpAtoms_eq hbc); subst this; rw [hab]; decide
  · have := encodeEvent_inj (cmpAtoms_eq hab); subst this; rw [hbc]; decide
  · have h1' := encodeEvent_inj (cmpAtoms_eq hab)
    have h2' := encodeEvent_inj (cmpAtoms_eq hbc)
    subst h1'; subst h2'; rw [cmpAtoms_refl]; decide

private theorem insertSortedEv_comm (a b : SignedEvent) (xs : List SignedEvent) :
    insertSortedEv a (insertSortedEv b xs) = insertSortedEv b (insertSortedEv a xs) := by
  induction xs with
  | nil =>
      simp only [insertSortedEv]
      by_cases hab : evLe a b = true
      · by_cases hba : evLe b a = true
        · have := evLe_antisymm hab hba; subst this; simp [hab]
        · simp [hab, hba]
      · have hba : evLe b a = true := (evLe_total a b).resolve_left hab
        simp [hab, hba]
  | cons x xs ih =>
      simp only [insertSortedEv]
      by_cases hax : evLe a x = true <;> by_cases hbx : evLe b x = true
      · by_cases hab : evLe a b = true
        · by_cases hba : evLe b a = true
          · have := evLe_antisymm hab hba; subst this; simp [hax, hab]
          · simp [insertSortedEv, hax, hbx, hab, hba]
        · have hba : evLe b a = true := (evLe_total a b).resolve_left hab
          simp [insertSortedEv, hax, hbx, hab, hba]
      · have hxb : evLe x b = true := (evLe_total b x).resolve_left hbx
        have hab : evLe a b = true := evLe_trans hax hxb
        have hba : ¬(evLe b a = true) := fun hba => hbx ((evLe_antisymm hab hba) ▸ hax)
        simp [insertSortedEv, hax, hbx, hab, hba]
      · have hxa : evLe x a = true := (evLe_total a x).resolve_left hax
        have hba : evLe b a = true := evLe_trans hbx hxa
        have hab : ¬(evLe a b = true) := fun hab => hax ((evLe_antisymm hab hba) ▸ hbx)
        simp [insertSortedEv, hax, hbx, hab, hba]
      · simp [insertSortedEv, hax, hbx, ih]

private theorem sortCanon_perm {xs ys : List SignedEvent} (h : List.Perm xs ys) :
    sortCanon xs = sortCanon ys := by
  induction h with
  | nil => rfl
  | cons x _ ih => simp [sortCanon, ih]
  | swap a b xs => simp [sortCanon, insertSortedEv_comm]
  | trans _ _ ih1 ih2 => exact Eq.trans ih1 ih2

theorem canonicalizeEvents_perm {xs ys : List SignedEvent} (h : List.Perm xs ys) :
    canonicalizeEvents xs = canonicalizeEvents ys :=
  congrArg (dedupByEventId []) (sortCanon_perm h)

theorem bec_apply_batch_perm_invariant (ws : WorkspaceId) (E₁ E₂ : List SignedEvent)
    (h : List.Perm E₁ E₂)
    (hWs₁ : ∀ e ∈ E₁, e.workspaceId = ws) :
    applyBatch (emptyState ws) E₁ = applyBatch (emptyState ws) E₂ := by
  have hWs₂ : ∀ e ∈ E₂, e.workspaceId = ws := fun e he => hWs₁ e (h.mem_iff.mpr he)
  have hFind₁ : E₁.find? (fun e => e.workspaceId != ws) = none := by
    apply List.find?_eq_none.mpr
    intro e he
    simp [hWs₁ e he]
  have hFind₂ : E₂.find? (fun e => e.workspaceId != ws) = none := by
    apply List.find?_eq_none.mpr
    intro e he
    simp [hWs₂ e he]
  simp only [applyBatch, emptyState, hFind₁, hFind₂]
  exact congrArg (applyBatchCanonical (emptyState ws)) (canonicalizeEvents_perm h)

-- 2. Root immutability & RBAC safety (`bec_root_immutable`, `bec_rbac_safety`)

def RootInvariant (idx : BecAccessIndex) : Prop :=
  idx.rootSeen = true → ∃ rdev, idx.rootDeviceId = some rdev ∧ assocGet rdev idx.roles = some .Owner

private theorem assocGet_assocInsert_ne [BEq K] [LawfulBEq K]
    {k k' : K} (hne : k ≠ k') (v' : V) (m : List (K × V)) :
    assocGet k (assocInsert k' v' m) = assocGet k m := by
  induction m with
  | nil => simp [assocInsert, assocGet, beq_false_of_ne hne]
  | cons p rest ih =>
      cases p with
      | mk pk pv =>
          simp only [assocInsert]
          by_cases hpk : k' == pk
          · have hpk' : k' = pk := eq_of_beq hpk
            subst hpk'
            simp [hpk, assocGet, beq_false_of_ne hne]
          · simp [hpk, assocGet]
            by_cases hkp : k == pk
            · simp [hkp]
            · simp [hkp, ih]

private theorem assocGet_assocInsert_self [BEq K] [LawfulBEq K]
    (k : K) (v : V) (m : List (K × V)) :
    assocGet k (assocInsert k v m) = some v := by
  induction m with
  | nil => simp [assocInsert, assocGet]
  | cons p rest ih =>
      cases p with
      | mk pk pv =>
          simp only [assocInsert]
          by_cases hpk : k == pk
          · simp [hpk, assocGet]
          · simp [hpk, assocGet, ih]

private theorem assocGet_assocRemove_ne [BEq K] [LawfulBEq K]
    {k k' : K} (hne : k ≠ k') (m : List (K × V)) :
    assocGet k (assocRemove k' m) = assocGet k m := by
  induction m with
  | nil => rfl
  | cons p rest ih =>
      cases p with
      | mk pk pv =>
          simp only [assocRemove]
          by_cases hpk : k' == pk
          · have hpk' : k' = pk := eq_of_beq hpk
            subst hpk'
            simp [hpk, assocGet, beq_false_of_ne hne, ih]
          · simp [hpk, assocGet]
            by_cases hkp : k == pk
            · simp [hkp]
            · simp [hkp, ih]

theorem bec_root_immutable_step
    (idx : BecAccessIndex) (ev : SignedEvent)
    (hRoot : RootInvariant idx)
    (hAuth : authorizeIndex idx ev = .ok ()) :
    RootInvariant (applyAuthorizedIndex idx ev) ∧
    (∀ rdev, idx.rootSeen = true → idx.rootDeviceId = some rdev →
      ev.body ≠ .MemberRemoved rdev ∧
      (∀ r, ev.body ≠ .MemberInvited rdev r) ∧
      (∀ r, ev.body ≠ .MemberRoleUpdated rdev r) ∧
      assocGet rdev (applyAuthorizedIndex idx ev).roles = some .Owner) := by
  have hInv : RootInvariant (applyAuthorizedIndex idx ev) := by
    intro hSeen'
    cases hBody : ev.body with
    | WorkspaceCreated _ =>
        simp only [authorizeIndex, hBody] at hAuth
        split at hAuth
        · contradiction
        · split at hAuth
          · contradiction
          · refine ⟨ev.authorDeviceId, ?_, ?_⟩
            · simp [applyAuthorizedIndex, hBody]
            · simp [applyAuthorizedIndex, hBody, assocGet_assocInsert_self]
    | MemberInvited invDev role =>
        simp only [authorizeIndex, hBody] at hAuth
        split at hAuth
        · contradiction
        · have hR := hRoot (Classical.byContradiction fun hns => by
            have hns' : idx.rootSeen = false := Bool.eq_false_iff.mpr hns
            simp [requireRootedMember, hns', bind, Except.bind] at hAuth)
          rcases hR with ⟨rdev, hrdev, hOwner⟩
          have hNotIn : assocContains invDev idx.roles = false :=
            Classical.byContradiction fun hc => by
              have hc' : assocContains invDev idx.roles = true := by
                cases hcv : assocContains invDev idx.roles <;> simp_all
              simp [bind, Except.bind] at hAuth
              cases hrm : requireRootedMember idx ev.authorDeviceId <;> simp [hrm, hc'] at hAuth
          have hne : rdev ≠ invDev := by
            intro heq; subst heq
            simp [assocContains, hOwner] at hNotIn
          refine ⟨rdev, ?_, ?_⟩
          · simp [applyAuthorizedIndex, hBody, hrdev]
          · simp [applyAuthorizedIndex, hBody, assocGet_assocInsert_ne hne, hOwner]
    | MemberRoleUpdated memDev role =>
        simp only [authorizeIndex, hBody] at hAuth
        split at hAuth
        · contradiction
        · have hR := hRoot (Classical.byContradiction fun hns => by
            have hns' : idx.rootSeen = false := Bool.eq_false_iff.mpr hns
            simp [requireRootedMember, hns', bind, Except.bind] at hAuth)
          rcases hR with ⟨rdev, hrdev, hOwner⟩
          have hne : rdev ≠ memDev := by
            intro heq; subst heq
            simp [bind, Except.bind] at hAuth
            cases hrm1 : requireRootedMember idx ev.authorDeviceId <;>
              cases hrm2 : requireRootedMember idx rdev <;>
              simp [hrm1, hrm2, hrdev] at hAuth
          refine ⟨rdev, ?_, ?_⟩
          · simp [applyAuthorizedIndex, hBody, hrdev]
          · simp [applyAuthorizedIndex, hBody, assocGet_assocInsert_ne hne, hOwner]
    | MemberRemoved remDev =>
        simp only [authorizeIndex, hBody] at hAuth
        split at hAuth
        · contradiction
        · have hR := hRoot (Classical.byContradiction fun hns => by
            have hns' : idx.rootSeen = false := Bool.eq_false_iff.mpr hns
            simp [requireRootedMember, hns', bind, Except.bind] at hAuth)
          rcases hR with ⟨rdev, hrdev, hOwner⟩
          have hne : rdev ≠ remDev := by
            intro heq; subst heq
            simp [bind, Except.bind] at hAuth
            cases hrm1 : requireRootedMember idx ev.authorDeviceId <;>
              cases hrm2 : requireRootedMember idx rdev <;>
              simp [hrm1, hrm2, hrdev] at hAuth
          refine ⟨rdev, ?_, ?_⟩
          · simp [applyAuthorizedIndex, hBody, hrdev]
          · simp [applyAuthorizedIndex, hBody, assocGet_assocRemove_ne hne, hOwner]
    | _ =>
        have hSame : (applyAuthorizedIndex idx ev).rootSeen = idx.rootSeen ∧
            (applyAuthorizedIndex idx ev).rootDeviceId = idx.rootDeviceId ∧
            (applyAuthorizedIndex idx ev).roles = idx.roles := by
          cases hB : ev.body <;> simp [applyAuthorizedIndex, hB] at hBody ⊢
          all_goals (try (split <;> simp))
        rw [hSame.1] at hSeen'
        rcases hRoot hSeen' with ⟨rdev, hrdev, hOwner⟩
        exact ⟨rdev, by rw [hSame.2.1]; exact hrdev, by rw [hSame.2.2]; exact hOwner⟩
  refine ⟨hInv, ?_⟩
  intro rdev hSeen hrdev
  rcases hRoot hSeen with ⟨rdev', hrdev', hOwner'⟩
  rw [hrdev] at hrdev'
  injection hrdev' with heq; subst heq
  refine ⟨?_, ?_, ?_, ?_⟩
  · intro hRem
    simp only [authorizeIndex, hRem, bind, Except.bind] at hAuth
    split at hAuth
    · contradiction
    · cases hrm1 : requireRootedMember idx ev.authorDeviceId <;>
        cases hrm2 : requireRootedMember idx rdev <;>
        simp [hrm1, hrm2, hrdev] at hAuth
  · intro r hInvEv
    simp only [authorizeIndex, hInvEv, bind, Except.bind] at hAuth
    split at hAuth
    · contradiction
    · cases hrm1 : requireRootedMember idx ev.authorDeviceId <;>
        simp [hrm1, assocContains, hOwner'] at hAuth
  · intro r hUpd
    simp only [authorizeIndex, hUpd, bind, Except.bind] at hAuth
    split at hAuth
    · contradiction
    · cases hrm1 : requireRootedMember idx ev.authorDeviceId <;>
        cases hrm2 : requireRootedMember idx rdev <;>
        simp [hrm1, hrm2, hrdev] at hAuth
  · have hSeen' : (applyAuthorizedIndex idx ev).rootSeen = true := by
      cases hB : ev.body <;> simp [applyAuthorizedIndex, hB, hSeen]
      all_goals (split <;> simp [hSeen])
    rcases hInv hSeen' with ⟨rdev2, hrdev2, hOwner2⟩
    have hSameRoot : (applyAuthorizedIndex idx ev).rootDeviceId = some rdev := by
      cases hB : ev.body with
      | WorkspaceCreated _ =>
          simp only [authorizeIndex, hB] at hAuth
          split at hAuth
          · contradiction
          · simp [hSeen] at hAuth
      | _ =>
          simp [applyAuthorizedIndex, hB, hrdev]
          all_goals (split <;> simp [hrdev])
    rw [hSameRoot] at hrdev2
    injection hrdev2 with heq2; subst heq2
    exact hOwner2

theorem bec_root_immutable
    (idx : BecAccessIndex) (ev : SignedEvent)
    (hRoot : RootInvariant idx)
    (hAuth : authorizeIndex idx ev = .ok ()) :
    RootInvariant (applyAuthorizedIndex idx ev) ∧
    (∀ rdev, idx.rootSeen = true → idx.rootDeviceId = some rdev →
      ev.body ≠ .MemberRemoved rdev ∧
      (∀ r, ev.body ≠ .MemberInvited rdev r) ∧
      (∀ r, ev.body ≠ .MemberRoleUpdated rdev r) ∧
      assocGet rdev (applyAuthorizedIndex idx ev).roles = some .Owner) :=
  bec_root_immutable_step idx ev hRoot hAuth

theorem bec_rbac_safety
    (idx : BecAccessIndex) (ev : SignedEvent) (authorRole : WorkspaceRole)
    (hAuthor : roleFor idx ev.authorDeviceId = some authorRole)
    (hNotOwner : authorRole ≠ .Owner) :
    (∀ d, ev.body = .MemberInvited d .Owner → authorizeIndex idx ev ≠ .ok ()) ∧
    (∀ d, ev.body = .MemberInvited d .Admin → authorizeIndex idx ev ≠ .ok ()) ∧
    (∀ d, ev.body = .MemberRoleUpdated d .Owner → authorizeIndex idx ev ≠ .ok ()) ∧
    (∀ d, ev.body = .MemberRoleUpdated d .Admin → authorizeIndex idx ev ≠ .ok ()) := by
  have hReqPriv : requireRole authorRole .ManagePrivilegedRoles ≠ .ok () := by
    cases authorRole
    · exact False.elim (hNotOwner rfl)
    · simp [requireRole]; decide
    · simp [requireRole]; decide
    · simp [requireRole]; decide
  refine ⟨?_, ?_, ?_, ?_⟩
  · intro d hb hOk
    simp only [authorizeIndex, hb, bind, Except.bind] at hOk
    split at hOk
    · contradiction
    · cases hrm1 : requireRootedMember idx ev.authorDeviceId with
      | error _ => simp [hrm1] at hOk
      | ok ar =>
          have har : ar = authorRole := by
            simp only [requireRootedMember, hAuthor] at hrm1
            split at hrm1 <;> cases hrm1; rfl
          subst har
          simp only [hrm1] at hOk
          split at hOk
          · contradiction
          · exact hReqPriv hOk
  · intro d hb hOk
    simp only [authorizeIndex, hb, bind, Except.bind] at hOk
    split at hOk
    · contradiction
    · cases hrm1 : requireRootedMember idx ev.authorDeviceId with
      | error _ => simp [hrm1] at hOk
      | ok ar =>
          have har : ar = authorRole := by
            simp only [requireRootedMember, hAuthor] at hrm1
            split at hrm1 <;> cases hrm1; rfl
          subst har
          simp only [hrm1] at hOk
          split at hOk
          · contradiction
          · exact hReqPriv hOk
  · intro d hb hOk
    simp only [authorizeIndex, hb, bind, Except.bind] at hOk
    split at hOk
    · contradiction
    · cases hrm1 : requireRootedMember idx ev.authorDeviceId with
      | error _ => simp [hrm1] at hOk
      | ok ar =>
          have har : ar = authorRole := by
            simp only [requireRootedMember, hAuthor] at hrm1
            split at hrm1 <;> cases hrm1; rfl
          subst har
          simp only [hrm1] at hOk
          cases hrm2 : requireRootedMember idx d with
          | error _ => simp [hrm2] at hOk
          | ok _ =>
              simp only [hrm2] at hOk
              split at hOk
              · contradiction
              · exact hReqPriv hOk
  · intro d hb hOk
    simp only [authorizeIndex, hb, bind, Except.bind] at hOk
    split at hOk
    · contradiction
    · cases hrm1 : requireRootedMember idx ev.authorDeviceId with
      | error _ => simp [hrm1] at hOk
      | ok ar =>
          have har : ar = authorRole := by
            simp only [requireRootedMember, hAuthor] at hrm1
            split at hrm1 <;> cases hrm1; rfl
          subst har
          simp only [hrm1] at hOk
          cases hrm2 : requireRootedMember idx d with
          | error _ => simp [hrm2] at hOk
          | ok _ =>
              simp only [hrm2] at hOk
              split at hOk
              · contradiction
              · exact hReqPriv hOk

-- 3. Message & Invite ID immutability (`bec_message_id_immutable`, `bec_invite_id_immutable`)

private theorem applyAuthorizedIndex_nonMsg_messages (idx : BecAccessIndex) (ev : SignedEvent)
    (h1 : ∀ a b, ev.body ≠ .MessageCreated a b)
    (h2 : ∀ a b c, ev.body ≠ .MessageReplyCreated a b c) :
    (applyAuthorizedIndex idx ev).messages = idx.messages := by
  cases hB : ev.body with
  | MessageCreated a b => exact False.elim (h1 a b hB)
  | MessageReplyCreated a b c => exact False.elim (h2 a b c hB)
  | _ =>
      simp [applyAuthorizedIndex, hB]
      all_goals (try (split <;> simp))

theorem bec_message_id_immutable
    (idx : BecAccessIndex) (mid : MessageId) (m : MessageAccess)
    (hExist : assocGet mid idx.messages = some m) :
    (∀ ev, (∃ md, ev.body = .MessageCreated mid md) → authorizeIndex idx ev ≠ .ok ()) ∧
    (∀ ev, (∃ rep md, ev.body = .MessageReplyCreated mid rep md) → authorizeIndex idx ev ≠ .ok ()) ∧
    (∀ ev, authorizeIndex idx ev = .ok () → assocGet mid (applyAuthorizedIndex idx ev).messages = some m) := by
  refine ⟨?_, ?_, ?_⟩
  · intro ev ⟨md, hb⟩ hOk
    simp only [authorizeIndex, hb, bind, Except.bind] at hOk
    split at hOk
    · contradiction
    · cases hrm : requireRootedMember idx ev.authorDeviceId with
      | error _ => simp [hrm] at hOk
      | ok _ =>
          simp only [hrm] at hOk
          cases hrc : requireEventChannel ev with
          | error _ => simp [hrc] at hOk
          | ok cid =>
              simp only [hrc] at hOk
              cases hca : requireChannelAccess idx cid ev.authorDeviceId with
              | error _ => simp [hca] at hOk
              | ok _ => simp [hca, assocContains, hExist] at hOk
  · intro ev ⟨rep, md, hb⟩ hOk
    simp only [authorizeIndex, hb, bind, Except.bind] at hOk
    split at hOk
    · contradiction
    · split at hOk
      · contradiction
      · cases hrm : requireRootedMember idx ev.authorDeviceId with
        | error _ => simp [hrm] at hOk
        | ok _ =>
            simp only [hrm] at hOk
            cases hrc : requireEventChannel ev with
            | error _ => simp [hrc] at hOk
            | ok cid =>
                simp only [hrc] at hOk
                cases hca : requireChannelAccess idx cid ev.authorDeviceId with
                | error _ => simp [hca] at hOk
                | ok _ => simp [hca, assocContains, hExist] at hOk
  · intro ev hOk
    by_cases h1 : ∃ a b, ev.body = .MessageCreated a b
    · rcases h1 with ⟨mid', md', hb⟩
      simp only [authorizeIndex, hb, bind, Except.bind] at hOk
      split at hOk
      · contradiction
      · have hne : mid ≠ mid' := by
          intro heq; subst heq
          cases hrm : requireRootedMember idx ev.authorDeviceId with
          | error _ => simp [hrm] at hOk
          | ok _ =>
              simp only [hrm] at hOk
              cases hrc : requireEventChannel ev with
              | error _ => simp [hrc] at hOk
              | ok cid =>
                  simp only [hrc] at hOk
                  cases hca : requireChannelAccess idx cid ev.authorDeviceId with
                  | error _ => simp [hca] at hOk
                  | ok _ => simp [hca, assocContains, hExist] at hOk
        simp only [applyAuthorizedIndex, hb]
        cases hch : ev.channelId with
        | none => exact hExist
        | some cid => simp [assocGet_assocInsert_ne hne, hExist]
    · by_cases h2 : ∃ a b c, ev.body = .MessageReplyCreated a b c
      · rcases h2 with ⟨mid', rep', md', hb⟩
        simp only [authorizeIndex, hb, bind, Except.bind] at hOk
        split at hOk
        · contradiction
        · split at hOk
          · contradiction
          · have hne : mid ≠ mid' := by
              intro heq; subst heq
              cases hrm : requireRootedMember idx ev.authorDeviceId with
              | error _ => simp [hrm] at hOk
              | ok _ =>
                  simp only [hrm] at hOk
                  cases hrc : requireEventChannel ev with
                  | error _ => simp [hrc] at hOk
                  | ok cid =>
                      simp only [hrc] at hOk
                      cases hca : requireChannelAccess idx cid ev.authorDeviceId with
                      | error _ => simp [hca] at hOk
                      | ok _ => simp [hca, assocContains, hExist] at hOk
            simp only [applyAuthorizedIndex, hb]
            cases hch : ev.channelId with
            | none => exact hExist
            | some cid => simp [assocGet_assocInsert_ne hne, hExist]
      · rw [applyAuthorizedIndex_nonMsg_messages idx ev
          (fun a b h => h1 ⟨a, b, h⟩)
          (fun a b c h => h2 ⟨a, b, c, h⟩)]
        exact hExist

private theorem applyAuthorizedIndex_nonInvite_invites (idx : BecAccessIndex) (ev : SignedEvent)
    (h1 : ∀ a b c, ev.body ≠ .WorkspaceInviteRecorded a b c)
    (h2 : ∀ a b c, ev.body ≠ .WorkspaceInviteCapabilityCreated a b c)
    (h3 : ∀ a b c, ev.body ≠ .WorkspaceInviteClaimed a b c)
    (h4 : ∀ a b, ev.body ≠ .WorkspaceInviteResolved a b) :
    (applyAuthorizedIndex idx ev).invites =
      assocModifyAll (fun inv =>
        if inv.inviteeDeviceId == some ev.authorDeviceId then { inv with claimCount := inv.maxClaims } else inv) idx.invites := by
  cases hB : ev.body with
  | WorkspaceInviteRecorded a b c => exact False.elim (h1 a b c hB)
  | WorkspaceInviteCapabilityCreated a b c => exact False.elim (h2 a b c hB)
  | WorkspaceInviteClaimed a b c => exact False.elim (h3 a b c hB)
  | WorkspaceInviteResolved a b => exact False.elim (h4 a b hB)
  | _ =>
      simp [applyAuthorizedIndex, hB]
      all_goals (try (split <;> simp))

theorem bec_invite_id_immutable
    (idx : BecAccessIndex) (iid : InviteId) (inv : BecInviteAccess)
    (hExist : assocGet iid idx.invites = some inv) :
    (∀ ev, (∃ dev role, ev.body = .WorkspaceInviteRecorded iid dev role) → authorizeIndex idx ev ≠ .ok ()) ∧
    (∀ ev, (∃ role mc, ev.body = .WorkspaceInviteCapabilityCreated iid role mc) → authorizeIndex idx ev ≠ .ok ()) ∧
    (inv.revoked = true → ∀ ev, authorizeIndex idx ev = .ok () →
      (assocGet iid (applyAuthorizedIndex idx ev).invites).map (·.revoked) = some true) ∧
    (inv.claimCount >= inv.maxClaims → ∀ ev, ev.body = .WorkspaceInviteResolved iid .Revoked →
      authorizeIndex idx ev ≠ .ok ()) := by
  have hMod : ∀ (m : List (InviteId × BecInviteAccess)) (f : BecInviteAccess → BecInviteAccess),
      (∀ x, (f x).revoked = x.revoked) →
      (assocGet iid (assocModifyAll f m)).map (·.revoked) = (assocGet iid m).map (·.revoked) := by
    intro m f hf
    induction m with
    | nil => rfl
    | cons p rest ih =>
        cases p with
        | mk pk pv =>
            simp only [assocModifyAll, assocGet]
            split
            · simp [hf]
            · exact ih
  refine ⟨?_, ?_, ?_, ?_⟩
  · intro ev ⟨dev, role, hb⟩ hOk
    simp only [authorizeIndex, hb, bind, Except.bind] at hOk
    split at hOk
    · contradiction
    · cases hrm : requireRootedMember idx ev.authorDeviceId <;> simp [hrm, assocContains, hExist] at hOk
  · intro ev ⟨role, mc, hb⟩ hOk
    simp only [authorizeIndex, hb, bind, Except.bind] at hOk
    split at hOk
    · contradiction
    · cases hrm : requireRootedMember idx ev.authorDeviceId <;> simp [hrm, assocContains, hExist] at hOk
  · intro hRev ev hOk
    by_cases h1 : ∃ a b c, ev.body = .WorkspaceInviteRecorded a b c
    · rcases h1 with ⟨iid', dev', role', hb⟩
      have hne : iid ≠ iid' := by
        intro heq; subst heq
        simp only [authorizeIndex, hb, bind, Except.bind] at hOk
        split at hOk
        · contradiction
        · cases hrm : requireRootedMember idx ev.authorDeviceId <;> simp [hrm, assocContains, hExist] at hOk
      simp [applyAuthorizedIndex, hb, assocGet_assocInsert_ne hne, hExist, hRev]
    · by_cases h2 : ∃ a b c, ev.body = .WorkspaceInviteCapabilityCreated a b c
      · rcases h2 with ⟨iid', role', mc', hb⟩
        have hne : iid ≠ iid' := by
          intro heq; subst heq
          simp only [authorizeIndex, hb, bind, Except.bind] at hOk
          split at hOk
          · contradiction
          · cases hrm : requireRootedMember idx ev.authorDeviceId <;> simp [hrm, assocContains, hExist] at hOk
        simp [applyAuthorizedIndex, hb, assocGet_assocInsert_ne hne, hExist, hRev]
      · by_cases h3 : ∃ a b c, ev.body = .WorkspaceInviteClaimed a b c
        · rcases h3 with ⟨iid', dev', rid', hb⟩
          by_cases heq : iid = iid'
          · subst heq
            simp [applyAuthorizedIndex, hb, hExist, assocGet_assocInsert_self, hRev]
          · simp only [applyAuthorizedIndex, hb, ite_true]
            cases hG : assocGet iid' idx.invites with
            | none => simp [hExist, hRev]
            | some inv' => simp [assocGet_assocInsert_ne heq, hExist, hRev]
        · by_cases h4 : ∃ a b, ev.body = .WorkspaceInviteResolved a b
          · rcases h4 with ⟨iid', res', hb⟩
            cases res'
            by_cases heq : iid = iid'
            · subst heq
              simp [applyAuthorizedIndex, hb, hExist, hRev]
            · simp only [applyAuthorizedIndex, hb, ite_true]
              cases hG : assocGet iid' idx.invites with
              | none => simp [hG, hExist, hRev]
              | some inv' =>
                  simp only [hG]
                  split
                  · rw [assocGet_assocInsert_ne heq]; simp [hExist, hRev]
                  · simp [hExist, hRev]
          · rw [applyAuthorizedIndex_nonInvite_invites idx ev
              (fun a b c h => h1 ⟨a, b, c, h⟩)
              (fun a b c h => h2 ⟨a, b, c, h⟩)
              (fun a b c h => h3 ⟨a, b, c, h⟩)
              (fun a b h => h4 ⟨a, b, h⟩)]
            rw [hMod _ _ (fun x => by split <;> rfl)]
            simp [hExist, hRev]
  · intro hFull ev hb hOk
    simp only [authorizeIndex, hb, bind, Except.bind] at hOk
    split at hOk
    · contradiction
    · cases hrm : requireRootedMember idx ev.authorDeviceId with
      | error e => simp [hrm] at hOk
      | ok ar =>
          simp only [hrm] at hOk
          cases hrr : requireRole ar .InviteMember with
          | error e => simp [hrr] at hOk
          | ok _ =>
              simp only [hrr, hExist] at hOk
              split at hOk
              · contradiction
              · have hNot : ¬(inv.maxClaims ≤ inv.claimCount) := by
                  intro hc; simp [hc] at hOk
                exact hNot hFull

-- 4. Revocation dominance (`bec_revocation_dominates`)

theorem bec_revocation_dominates
    (idx : BecAccessIndex) (remEv otherEv : SignedEvent) (target : DeviceId)
    (hRem : remEv.body = .MemberRemoved target)
    (hOther : actionPriorityClass otherEv.body ≥ 2) :
    becKeyLt (becKey idx remEv) (becKey idx otherEv) = true := by
  simp only [becKeyLt, becKey, hRem]
  have h1 : actionPriorityClass (.MemberRemoved target) = 1 := rfl
  rw [h1]
  have hlt : 1 < actionPriorityClass otherEv.body := Nat.lt_of_lt_of_le (by decide : 1 < 2) hOther
  have hne : (1 != actionPriorityClass otherEv.body) = true := by
    simp [bne]; omega
  rw [if_pos hne]
  exact decide_eq_true hlt

-- 5. Authorization & materialization agreement (`bec_auth_materialization_agreement`)

theorem bec_auth_materialization_agreement
    (history : List SignedEvent) (event : SignedEvent) (conflictingCids : List ChannelId)
    (hWs : ∀ h ∈ history, h.workspaceId = event.workspaceId)
    (hConf : computeAuthorizedConflictingChannelIds (emptyAccessIndex event.workspaceId) []
      (canonicalizeEvents history) = .ok conflictingCids)
    (hNoChConflict : ∀ cid, eventDeclaredChannelId event = some cid →
      !conflictingCids.contains cid)
    (hNoParentConflict : ∀ p ∈ event.parents,
      assocGet p (CurrentModel.taintPass (canonicalizeEvents history)
        conflictingCids ((canonicalizeEvents history).length + 1) []) = none) :
    authorizeEventWithHistory history event =
      match applyBatch (emptyState event.workspaceId) history with
      | .error (.Authorization err) => .error err
      | .error .WrongWorkspace => .error .WrongWorkspace
      | .error .MissingChannel => .error .MissingChannelContext
      | .error (.MissingParents _ _) => .error .MissingWorkspaceRoot
      | .ok (stFinal, _) => authorizeIndex stFinal.accessIndex event := by
  have hFilter : history.filter (fun h => h.workspaceId == event.workspaceId) = history := by
    clear hConf hNoChConflict hNoParentConflict
    induction history with
    | nil => rfl
    | cons x xs ih =>
        have hx : x.workspaceId = event.workspaceId := hWs x (by simp)
        have hxs : ∀ h ∈ xs, h.workspaceId = event.workspaceId := fun h hh => hWs h (by simp [hh])
        simp [List.filter, hx, ih hxs]
  have hFind : history.find? (fun e => e.workspaceId != event.workspaceId) = none := by
    apply List.find?_eq_none.mpr
    intro e he
    simp [hWs e he]
  have hDecl : (match eventDeclaredChannelId event with
      | some cid => if conflictingCids.contains cid
                    then some (BecAuthError.ChannelAlreadyCreated cid) else none
      | none => none) = none := by
    cases hdc : eventDeclaredChannelId event with
    | none => rfl
    | some cid =>
        have hn := hNoChConflict cid hdc
        simp at hn
        simp [hn]
  have hPar : ((event.parents.findSome? (fun p =>
      assocGet p (CurrentModel.taintPass (canonicalizeEvents history)
        conflictingCids ((canonicalizeEvents history).length + 1) []))).map BecAuthError.ChannelAlreadyCreated) = none := by
    have hfsAux : ∀ ps : List EventId,
        (∀ p ∈ ps, assocGet p (CurrentModel.taintPass (canonicalizeEvents history)
          conflictingCids ((canonicalizeEvents history).length + 1) []) = none) →
        ps.findSome? (fun p =>
          assocGet p (CurrentModel.taintPass (canonicalizeEvents history)
            conflictingCids ((canonicalizeEvents history).length + 1) [])) = none := by
      intro ps hps
      induction ps with
      | nil => rfl
      | cons p ps ih =>
          have hp := hps p (by simp)
          have hps' := ih (fun q hq => hps q (by simp [hq]))
          simp [List.findSome?, hp, hps']
    simp [hfsAux event.parents hNoParentConflict]
  simp only [authorizeEventWithHistory, hFilter, hConf, hDecl, hPar, optOrElse, applyBatch,
    emptyState, hFind, applyBatchCanonical]

-- 6. TrustSnapshot equivalence & dependency-closure pruning soundness
--    (`bec_snapshot_from_events_equiv`, `bec_snapshot_for_events_pruning_sound`)

def NoDupList [BEq A] : List A → Prop
  | [] => True
  | x :: xs => xs.contains x = false ∧ NoDupList xs

def NoDupKeys [BEq K] : List (K × V) → Prop
  | [] => True
  | (k, _) :: rest => assocContains k rest = false ∧ NoDupKeys rest

structure ValidIndex (idx : BecAccessIndex) : Prop where
  rootValid : idx.rootSeen = true →
    ∃ rdev reid, idx.rootDeviceId = some rdev ∧ idx.rootEventId = some reid ∧ assocGet rdev idx.roles = some .Owner
  rolesNoDup : NoDupKeys idx.roles
  channelsNoDup : NoDupKeys idx.channels
  channelsMembersInRoles : ∀ cid ch d, assocGet cid idx.channels = some ch → d ∈ ch.members → assocContains d idx.roles = true
  personLinksNoDup : NoDupKeys idx.personLinks
  personLinksUniquePerson : NoDupList (idx.personLinks.map Prod.snd)
  personLinksInRoles : ∀ dev pid, assocGet dev idx.personLinks = some pid → assocContains dev idx.roles = true
  messagesNoDup : NoDupKeys idx.messages
  messagesChannelsExist : ∀ mid m, assocGet mid idx.messages = some m → assocContains m.channelId idx.channels = true
  eventChannelsNoDup : NoDupKeys idx.eventChannels
  eventChannelsExist : ∀ eid cid, assocGet eid idx.eventChannels = some cid → assocContains cid idx.channels = true
  invitesNoDup : NoDupKeys idx.invites
  invitesBounds : ∀ iid inv, assocGet iid idx.invites = some inv → 1 ≤ inv.maxClaims ∧ inv.maxClaims ≤ 100 ∧ inv.claimCount ≤ inv.maxClaims
  removedNoDup : NoDupList idx.removedDeviceIds
  removedNotInRoles : ∀ d, d ∈ idx.removedDeviceIds → assocContains d idx.roles = false

structure IndexEquiv (a b : BecAccessIndex) : Prop where
  wsEq : a.workspaceId = b.workspaceId
  rootSeenEq : a.rootSeen = b.rootSeen
  rootDevEq : a.rootDeviceId = b.rootDeviceId
  rootEventEq : a.rootEventId = b.rootEventId
  rolesEq : ∀ d, assocGet d a.roles = assocGet d b.roles
  channelsEq : ∀ cid, assocGet cid a.channels = assocGet cid b.channels
  messagesEq : ∀ mid, assocGet mid a.messages = assocGet mid b.messages
  eventChannelsEq : ∀ eid, assocGet eid a.eventChannels = assocGet eid b.eventChannels
  invitesEq : ∀ iid, assocGet iid a.invites = assocGet iid b.invites
  personLinksEq : ∀ d, assocGet d a.personLinks = assocGet d b.personLinks
  personFindEq : ∀ p, findLinkedDeviceForPerson p a.personLinks = findLinkedDeviceForPerson p b.personLinks
  removedEq : ∀ d, a.removedDeviceIds.contains d = b.removedDeviceIds.contains d

private theorem list_contains_eq_true [BEq A] [LawfulBEq A] (x : A) (xs : List A) :
    xs.contains x = true ↔ x ∈ xs := by
  induction xs with
  | nil =>
      constructor
      · intro h; cases h
      · intro h; cases h
  | cons y ys ih =>
      change (match x == y with | true => true | false => ys.contains x) = true ↔ x ∈ y :: ys
      by_cases hxy : (x == y) = true
      · have hxy' := eq_of_beq hxy; subst hxy'
        simp [hxy]
      · have hne : x ≠ y := fun h => hxy (beq_iff_eq.mpr h)
        have hbf : (x == y) = false := beq_false_of_ne hne
        simp [hbf, hne, ih]

private theorem list_contains_eq_false [BEq A] [LawfulBEq A] (x : A) (xs : List A) :
    xs.contains x = false ↔ x ∉ xs := by
  constructor
  · intro h hx
    have ht := (list_contains_eq_true x xs).mpr hx
    rw [h] at ht; cases ht
  · intro hx
    cases hc : xs.contains x with
    | false => rfl
    | true => exact False.elim (hx ((list_contains_eq_true x xs).mp hc))

private theorem listInsertUnique_mem [BEq A] [LawfulBEq A] (a x : A) (xs : List A) :
    (listInsertUnique a xs).contains x = true ↔ x = a ∨ xs.contains x = true := by
  simp only [listInsertUnique]
  by_cases ha : xs.contains a = true
  · simp only [ha, ite_true, list_contains_eq_true]
    constructor
    · intro hx; exact Or.inr hx
    · intro h; rcases h with rfl | hx
      · exact (list_contains_eq_true x xs).mp ha
      · exact hx
  · have haf : xs.contains a = false := Bool.eq_false_iff.mpr ha
    simp only [haf, Bool.false_eq_true, ite_false, list_contains_eq_true, List.mem_append, List.mem_singleton]
    constructor
    · intro h; rcases h with hx | rfl
      · exact Or.inr hx
      · exact Or.inl rfl
    · intro h; rcases h with rfl | hx
      · exact Or.inr rfl
      · exact Or.inl hx

private theorem listInsertUnique_self [BEq A] [LawfulBEq A] (a : A) (xs : List A) :
    (listInsertUnique a xs).contains a = true :=
  (listInsertUnique_mem a a xs).mpr (Or.inl rfl)

private theorem listInsertUnique_mono [BEq A] [LawfulBEq A] (a x : A) (xs : List A)
    (h : xs.contains x = true) : (listInsertUnique a xs).contains x = true :=
  (listInsertUnique_mem a x xs).mpr (Or.inr h)

private theorem assocContains_eq_true [BEq K] [LawfulBEq K] (k : K) (m : List (K × V)) :
    assocContains k m = true ↔ ∃ v, assocGet k m = some v := by
  simp only [assocContains]
  cases assocGet k m <;> simp

private theorem assocContains_eq_false [BEq K] [LawfulBEq K] (k : K) (m : List (K × V)) :
    assocContains k m = false ↔ assocGet k m = none := by
  simp only [assocContains]
  cases assocGet k m <;> simp

private theorem assocGet_some_mem [BEq K] [LawfulBEq K] {k : K} {v : V} {m : List (K × V)}
    (h : assocGet k m = some v) : (k, v) ∈ m := by
  induction m with
  | nil => simp [assocGet] at h
  | cons p rest ih =>
      cases p with
      | mk pk pv =>
          simp only [assocGet] at h
          by_cases hkp : k == pk
          · simp [hkp] at h; rcases h with rfl; have := eq_of_beq hkp; subst this; simp
          · simp [hkp] at h; exact List.mem_cons_of_mem _ (ih h)

private theorem assocContains_mem_fst [BEq K] [LawfulBEq K] (k : K) (m : List (K × V)) :
    assocContains k m = true ↔ k ∈ m.map Prod.fst := by
  induction m with
  | nil => simp [assocContains, assocGet]
  | cons p rest ih =>
      cases p with
      | mk pk pv =>
          simp only [assocContains, assocGet] at ih ⊢
          by_cases hkp : k == pk
          · have := eq_of_beq hkp; subst this; simp [hkp]
          · have hne : k ≠ pk := fun h => hkp (beq_iff_eq.mpr h)
            simp [hkp, hne, ih]

private theorem noDupKeys_iff_noDupList [BEq K] [LawfulBEq K] (m : List (K × V)) :
    NoDupKeys m ↔ NoDupList (m.map Prod.fst) := by
  induction m with
  | nil => simp [NoDupKeys, NoDupList]
  | cons p rest ih =>
      cases p with
      | mk pk pv =>
          simp only [NoDupKeys, NoDupList, List.map_cons, list_contains_eq_false, assocContains_eq_false, ih]
          constructor
          · intro ⟨h1, h2⟩
            refine ⟨?_, h2⟩
            intro hmem
            have hc : assocContains pk rest = true := (assocContains_mem_fst pk rest).mpr hmem
            simp [assocContains, h1] at hc
          · intro ⟨h1, h2⟩
            refine ⟨?_, h2⟩
            cases hc : assocGet pk rest with
            | none => rfl
            | some v =>
                have hm := assocGet_some_mem hc
                have hm1 : pk ∈ rest.map Prod.fst := List.mem_map.mpr ⟨(pk, v), hm, rfl⟩
                exact False.elim (h1 hm1)

private theorem assocInsert_eq_append [BEq K] [LawfulBEq K]
    (k : K) (v : V) (m : List (K × V)) (hnc : assocContains k m = false) :
    assocInsert k v m = m ++ [(k, v)] := by
  induction m with
  | nil => rfl
  | cons p rest ih =>
      cases p with
      | mk pk pv =>
          simp only [assocContains, assocGet] at hnc
          by_cases hkp : k == pk
          · simp [hkp] at hnc
          · simp [hkp] at hnc
            simp only [assocInsert, hkp, Bool.false_eq_true, ite_false, List.cons_append]
            exact congrArg ((pk, pv) :: ·) (ih ((assocContains_eq_false k rest).mpr hnc))

private theorem assocGet_append [BEq K] (k : K) (m1 m2 : List (K × V)) :
    assocGet k (m1 ++ m2) = match assocGet k m1 with | some v => some v | none => assocGet k m2 := by
  induction m1 with
  | nil => rfl
  | cons p rest ih =>
      cases p with
      | mk pk pv =>
          simp only [List.cons_append, assocGet]
          by_cases hkp : k == pk
          · simp [hkp]
          · simp [hkp, ih]

private theorem assocGet_assocRemove_self [BEq K] [LawfulBEq K] (k : K) (m : List (K × V)) :
    assocGet k (assocRemove k m) = none := by
  induction m with
  | nil => rfl
  | cons p rest ih =>
      cases p with
      | mk pk pv =>
          simp only [assocRemove]
          by_cases hkp : k == pk
          · simp [hkp, ih]
          · simp [hkp, assocGet, ih]

private theorem noDupKeys_assocRemove [BEq K] [LawfulBEq K] (k : K) (m : List (K × V))
    (hnd : NoDupKeys m) : NoDupKeys (assocRemove k m) := by
  induction m with
  | nil => trivial
  | cons p rest ih =>
      cases p with
      | mk pk pv =>
          rcases hnd with ⟨hnc, hrest⟩
          simp only [assocRemove]
          by_cases hkp : k == pk
          · simp [hkp]; exact ih hrest
          · simp only [hkp, Bool.false_eq_true, ite_false, NoDupKeys]
            refine ⟨?_, ih hrest⟩
            rw [assocContains_eq_false]
            by_cases hpk : pk == k
            · have := eq_of_beq hpk; subst this; exact assocGet_assocRemove_self pk rest
            · have hne : pk ≠ k := fun h => hpk (beq_iff_eq.mpr h)
              rw [assocGet_assocRemove_ne hne]
              exact (assocContains_eq_false pk rest).mp hnc

private theorem assocGet_eq_some_of_noDupKeys [BEq K] [LawfulBEq K] {m : List (K × V)}
    (hnd : NoDupKeys m) {k : K} {v : V} (hmem : (k, v) ∈ m) : assocGet k m = some v := by
  induction m with
  | nil => simp at hmem
  | cons p rest ih =>
      cases p with
      | mk pk pv =>
          rcases hnd with ⟨hnc, hrest⟩
          simp only [List.mem_cons] at hmem
          rcases hmem with heq | hmemRest
          · cases heq; simp [assocGet]
          · by_cases hkp : k == pk
            · have := eq_of_beq hkp; subst this
              have hm1 : k ∈ rest.map Prod.fst := List.mem_map.mpr ⟨(k, v), hmemRest, rfl⟩
              have hc := (assocContains_mem_fst k rest).mpr hm1
              rw [hnc] at hc; cases hc
            · simp [assocGet, hkp, ih hrest hmemRest]

private theorem noDupList_filter [BEq A] [LawfulBEq A] (p : A → Bool) (xs : List A)
    (h : NoDupList xs) : NoDupList (xs.filter p) := by
  induction xs with
  | nil => trivial
  | cons x rest ih =>
      rcases h with ⟨hnc, hrest⟩
      simp only [List.filter]
      by_cases hpx : p x = true
      · simp only [hpx, NoDupList]
        refine ⟨?_, ih hrest⟩
        rw [list_contains_eq_false]
        intro hmem
        rw [List.mem_filter] at hmem
        exact ((list_contains_eq_false x rest).mp hnc) hmem.1
      · have hpxf : p x = false := Bool.eq_false_iff.mpr hpx
        simp [hpxf, ih hrest]

private theorem noDupList_map_filter [BEq B] [LawfulBEq B] (f : A → B) (p : A → Bool) (xs : List A)
    (h : NoDupList (xs.map f)) : NoDupList ((xs.filter p).map f) := by
  induction xs with
  | nil => trivial
  | cons x rest ih =>
      simp only [List.map_cons, NoDupList] at h
      rcases h with ⟨hnc, hrest⟩
      simp only [List.filter]
      by_cases hpx : p x = true
      · simp only [hpx, List.map_cons, NoDupList]
        refine ⟨?_, ih hrest⟩
        rw [list_contains_eq_false]
        intro hmem
        rw [List.mem_map] at hmem
        rcases hmem with ⟨y, hy, hyf⟩
        rw [List.mem_filter] at hy
        have hmf : f x ∈ rest.map f := List.mem_map.mpr ⟨y, hy.1, hyf⟩
        exact ((list_contains_eq_false (f x) (rest.map f)).mp hnc) hmf
      · have hpxf : p x = false := Bool.eq_false_iff.mpr hpx
        simp [hpxf, ih hrest]

private theorem assocContains_false_of_mem_not {K V : Type} [BEq K] [LawfulBEq K]
    (k : K) (m : List (K × V)) (h : ∀ kv ∈ m, kv.1 ≠ k) : assocContains k m = false := by
  rw [assocContains_eq_false]
  cases hg : assocGet k m with
  | none => rfl
  | some v => exact False.elim (h (k, v) (assocGet_some_mem hg) rfl)

private theorem foldlM_invariant {A S E : Type}
    (xs : List A) (step : S → A → Except E S)
    (P : List A → S → Prop)
    (hStep : ∀ pref x s, P pref s → (∃ suf, xs = pref ++ x :: suf) →
      ∃ s', step s x = .ok s' ∧ P (pref ++ [x]) s')
    (s0 : S) (h0 : P [] s0) :
    ∃ sFinal, xs.foldlM step s0 = .ok sFinal ∧ P xs sFinal := by
  have aux : ∀ suf pref s, xs = pref ++ suf → P pref s →
      ∃ sFinal, suf.foldlM step s = .ok sFinal ∧ P xs sFinal := by
    intro suf
    induction suf with
    | nil =>
        intro pref s hEq hP
        simp only [List.append_nil] at hEq
        subst hEq
        exact ⟨s, rfl, hP⟩
    | cons x rest ih =>
        intro pref s hEq hP
        rcases hStep pref x s hP ⟨rest, hEq⟩ with ⟨s', hs', hP'⟩
        simp only [List.foldlM_cons, hs', bind, Except.bind]
        have hEq' : xs = (pref ++ [x]) ++ rest := by simpa [List.append_assoc] using hEq
        exact ih (pref ++ [x]) s' hEq' hP'
  exact aux xs [] s0 rfl h0

private theorem foldlM_map_eq {M : Type → Type} [Monad M] [LawfulMonad M] {A B S : Type}
    (f : A → B) (g : S → B → M S) (xs : List A) (s : S) :
    (xs.map f).foldlM g s = xs.foldlM (fun acc x => g acc (f x)) s := by
  induction xs generalizing s with
  | nil => rfl
  | cons x xs ih => simp [List.foldlM_cons, ih]

private theorem noDupKeys_pref_not_contains [BEq K] [LawfulBEq K]
    {pref : List (K × V)} {x : K × V} {suf : List (K × V)}
    (hnd : NoDupKeys (pref ++ x :: suf)) :
    assocContains x.1 pref = false := by
  induction pref with
  | nil => rfl
  | cons p ps ih =>
      rcases hnd with ⟨hpnc, hps⟩
      have hne : x.1 ≠ p.1 := by
        intro heq
        have hm : p.1 ∈ (ps ++ x :: suf).map Prod.fst :=
          List.mem_map.mpr ⟨x, List.mem_append.mpr (Or.inr (List.mem_cons_self _ _)), heq⟩
        have hc := (assocContains_mem_fst p.1 (ps ++ x :: suf)).mpr hm
        change assocContains p.1 (ps ++ x :: suf) = false at hpnc
        rw [hpnc] at hc; cases hc
      simp [assocContains, assocGet, beq_false_of_ne hne]
      exact (assocContains_eq_false x.1 ps).mp (ih hps)

private theorem noDupList_pref_not_contains [BEq A] [LawfulBEq A]
    {pref : List A} {x : A} {suf : List A}
    (hnd : NoDupList (pref ++ x :: suf)) :
    pref.contains x = false := by
  induction pref with
  | nil => rfl
  | cons p ps ih =>
      rcases hnd with ⟨hpnc, hps⟩
      have hne : x ≠ p := by
        intro heq
        exact ((list_contains_eq_false p (ps ++ x :: suf)).mp hpnc)
          (List.mem_append.mpr (Or.inr (by simp [heq])))
      change (match x == p with | true => true | false => ps.contains x) = false
      rw [beq_false_of_ne hne]
      exact ih hps

private theorem noDupList_map_pref_list_not_contains [BEq K] [LawfulBEq K]
    {A : Type} (key : A → K) {pref : List A} {x : A} {suf : List A}
    (hnd : NoDupList ((pref ++ x :: suf).map key)) :
    (pref.map key).contains (key x) = false := by
  have hnd' : NoDupList (pref.map key ++ key x :: suf.map key) := by
    simpa [List.map_append, List.map_cons] using hnd
  exact noDupList_pref_not_contains hnd'

private theorem noDupList_map_pref_not_contains [BEq K] [LawfulBEq K]
    {A V : Type} (key : A → K) (val : A → V) {pref : List A} {x : A} {suf : List A}
    (hnd : NoDupList ((pref ++ x :: suf).map key)) :
    assocContains (key x) (pref.map (fun a => (key a, val a))) = false := by
  have hndList := noDupList_map_pref_list_not_contains key hnd
  rw [assocContains_eq_false]
  cases hg : assocGet (key x) (pref.map (fun a => (key a, val a))) with
  | none => rfl
  | some v =>
      have hm := assocGet_some_mem hg
      rw [List.mem_map] at hm
      rcases hm with ⟨a, haMem, haEq⟩
      have hka : key a = key x := (Prod.ext_iff.mp haEq).1
      have hIn : key x ∈ pref.map key := List.mem_map.mpr ⟨a, haMem, hka⟩
      have hc := (list_contains_eq_true (key x) (pref.map key)).mpr hIn
      rw [hndList] at hc; cases hc

theorem authorizeIndex_of_IndexEquiv {a b : BecAccessIndex} (heq : IndexEquiv a b) (ev : SignedEvent) :
    authorizeIndex a ev = authorizeIndex b ev := by
  have hRole : ∀ d, roleFor a d = roleFor b d := fun d => heq.rolesEq d
  have hRMem : ∀ d, requireRootedMember a d = requireRootedMember b d := fun d => by
    simp only [requireRootedMember, heq.rootSeenEq, hRole]
  have hRoleCont : ∀ d, assocContains d a.roles = assocContains d b.roles := fun d => by
    simp only [assocContains, heq.rolesEq]
  have hChanAcc : ∀ cid d, requireChannelAccess a cid d = requireChannelAccess b cid d := fun cid d => by
    simp only [requireChannelAccess, heq.channelsEq]
  have hChanGrant : ∀ cid d r, requireChannelMemberGrant a cid d r = requireChannelMemberGrant b cid d r := fun cid d r => by
    simp only [requireChannelMemberGrant, heq.channelsEq]
  have hNewChan : ∀ cid, requireNewChannelId a cid = requireNewChannelId b cid := fun cid => by
    simp only [requireNewChannelId, assocContains, heq.channelsEq]
  have hMsg : ∀ mid, requireMessage a mid = requireMessage b mid := fun mid => by
    simp only [requireMessage, heq.messagesEq]
  have hPdl : ∀ p d auth, requirePersonDeviceLink a p d auth = requirePersonDeviceLink b p d auth := fun p d auth => by
    simp only [requirePersonDeviceLink, heq.personLinksEq, heq.personFindEq]
  have hDmForM : ∀ (ps : List DeviceId),
      ps.forM (fun p => do let _ ← requireRootedMember a p; .ok ()) =
      ps.forM (fun p => do let _ ← requireRootedMember b p; .ok ()) := by
    intro ps
    induction ps with
    | nil => rfl
    | cons p ps ih =>
        simp only [bind, Except.bind] at ih
        simp only [List.forM, bind, Except.bind, hRMem p]
        cases hrm : requireRootedMember b p <;> simp [hrm, ih]
  simp only [authorizeIndex, heq.wsEq]
  split
  · rfl
  · cases hB : ev.body <;>
      simp only [authorizeIndex, hB, heq.rootSeenEq, heq.rootDevEq, hRMem, hRoleCont, hChanAcc,
        hChanGrant, hNewChan, hMsg, hPdl, heq.rolesEq, heq.channelsEq, heq.messagesEq,
        heq.eventChannelsEq, heq.invitesEq, heq.personLinksEq, hDmForM]
    all_goals (
      try (
        cases hrm : requireRootedMember b ev.authorDeviceId <;>
        simp [hrm, bind, Except.bind, hRMem, hRoleCont, hChanAcc, hChanGrant, hNewChan, hMsg, hPdl,
          assocContains, heq.rolesEq, heq.channelsEq, heq.messagesEq, heq.eventChannelsEq,
          heq.invitesEq, heq.personLinksEq, heq.rootDevEq, hDmForM]))

theorem bec_index_snapshot_roundtrip
    (idx : BecAccessIndex)
    (hValid : ValidIndex idx)
    (hRoot : idx.rootSeen = true) :
    ∃ snap idx',
      indexToTrustSnapshot idx = .ok snap ∧
      fromTrustSnapshot snap = .ok idx' ∧
      IndexEquiv idx idx' ∧
      (∀ ev, authorizeEventWithTrustSnapshot snap ev = authorizeIndex idx ev) := by
  rcases hValid.rootValid hRoot with ⟨rdev, reid, hrdev, hreid, hOwner⟩
  let snap : BecTrustSnapshot := {
      schemaVersion := 1
      workspaceId := idx.workspaceId
      rootEventId := reid
      rootAuthorDeviceId := rdev
      roles := (assocRemove rdev idx.roles).map (fun (d, r) => { deviceId := d, role := r })
      channels := idx.channels.map (fun (cid, ch) =>
        { channelId := cid, isPrivate := ch.isPrivate, creatorDeviceId := ch.creatorDeviceId, memberDeviceIds := ch.members })
      messages := idx.messages.map (fun (mid, m) =>
        { messageId := mid, channelId := m.channelId, authorDeviceId := m.authorDeviceId })
      eventChannels := idx.eventChannels.map (fun (eid, cid) => { eventId := eid, channelId := cid })
      personDeviceLinks := idx.personLinks.map (fun (dev, pid) => { personId := pid, deviceId := dev })
      invites := idx.invites.map (fun (iid, inv) =>
        { inviteId := iid, maxClaims := inv.maxClaims, claimCount := inv.claimCount, revoked := inv.revoked,
          inviteeDeviceId := inv.inviteeDeviceId, claimedDeviceIds := inv.claimedDeviceIds,
          claimedRequestIds := inv.claimedRequestIds })
      removedDeviceIds := idx.removedDeviceIds
    }
  have hSnap : indexToTrustSnapshot idx = .ok snap := by
    simp [snap, indexToTrustSnapshot, hRoot, hrdev, hreid]
  have hRolesRemNoDup : NoDupKeys (assocRemove rdev idx.roles) :=
    noDupKeys_assocRemove rdev idx.roles hValid.rolesNoDup
  have hRolesRemNoRoot : assocContains rdev (assocRemove rdev idx.roles) = false :=
    (assocContains_eq_false rdev _).mpr (assocGet_assocRemove_self rdev idx.roles)
  let idx0 : BecAccessIndex :=
    { emptyAccessIndex snap.workspaceId with
      rootSeen := true
      rootDeviceId := some snap.rootAuthorDeviceId
      rootEventId := some snap.rootEventId
      roles := [(snap.rootAuthorDeviceId, .Owner)] }
  -- Step 1: roles foldlM
  have hRolesFold := foldlM_invariant (assocRemove rdev idx.roles)
    (fun acc (r : DeviceId × WorkspaceRole) =>
      if assocContains r.1 acc.roles then Except.error BecAuthError.InvalidTrustSnapshot
      else Except.ok { acc with roles := assocInsert r.1 r.2 acc.roles })
    (fun pref acc => acc = { idx0 with roles := (rdev, .Owner) :: pref })
    (fun pref x acc hAcc ⟨suf, hSplit⟩ => by
      subst hAcc
      have hNoX : assocContains x.1 pref = false := noDupKeys_pref_not_contains (hSplit ▸ hRolesRemNoDup)
      have hNeRoot : x.1 ≠ rdev := by
        intro heq
        have hm : rdev ∈ (assocRemove rdev idx.roles).map Prod.fst :=
          List.mem_map.mpr ⟨x, hSplit ▸ by simp, heq⟩
        have hc := (assocContains_mem_fst rdev _).mpr hm
        rw [hRolesRemNoRoot] at hc; cases hc
      have hContFalse : assocContains x.1 ((rdev, WorkspaceRole.Owner) :: pref) = false := by
        simp [assocContains, assocGet, beq_false_of_ne hNeRoot, (assocContains_eq_false x.1 pref).mp hNoX]
      refine ⟨{ idx0 with roles := (rdev, .Owner) :: (pref ++ [x]) }, ?_, rfl⟩
      · dsimp only
        simp only [hContFalse, Bool.false_eq_true, ↓reduceIte, assocInsert_eq_append x.1 x.2 ((rdev, WorkspaceRole.Owner) :: pref) hContFalse]
        rfl)
    idx0 rfl
  rcases hRolesFold with ⟨idx1, hIdx1Raw, hIdx1Eq⟩
  have hIdx1Fold : snap.roles.foldlM (fun acc r =>
      if assocContains r.deviceId acc.roles then Except.error BecAuthError.InvalidTrustSnapshot
      else Except.ok { acc with roles := assocInsert r.deviceId r.role acc.roles }) idx0 = .ok idx1 := by
    dsimp only [snap]
    rw [foldlM_map_eq]
    exact hIdx1Raw
  have hIdx1RolesEq : ∀ d, assocGet d idx1.roles = assocGet d idx.roles := by
    intro d
    rw [hIdx1Eq]
    dsimp only [idx0]
    by_cases hdr : d = rdev
    · subst hdr; simp [assocGet, hOwner]
    · simp only [List.cons_append, List.nil_append, assocGet, beq_false_of_ne hdr, Bool.false_eq_true, ite_false]
      exact assocGet_assocRemove_ne hdr idx.roles
  have hIdx1RoleCont : ∀ d, assocContains d idx1.roles = assocContains d idx.roles := fun d => by
    simp only [assocContains, hIdx1RolesEq d]
  -- Step 2: channels foldlM
  have hChanFold := foldlM_invariant idx.channels
    (fun acc (c : ChannelId × ChannelAccess) =>
      if assocContains c.1 acc.channels then Except.error BecAuthError.InvalidTrustSnapshot
      else if c.2.members.any (fun d => !assocContains d acc.roles) then Except.error BecAuthError.InvalidTrustSnapshot
      else Except.ok { acc with channels := assocInsert c.1 c.2 acc.channels })
    (fun pref acc => acc = { idx1 with channels := pref })
    (fun pref x acc hAcc ⟨suf, hSplit⟩ => by
      subst hAcc
      have hNoX : assocContains x.1 pref = false := noDupKeys_pref_not_contains (hSplit ▸ hValid.channelsNoDup)
      have hMemOk : x.2.members.any (fun d => !assocContains d idx1.roles) = false := by
        cases hany : x.2.members.any (fun d => !assocContains d idx1.roles) with
        | false => rfl
        | true =>
            rw [List.any_eq_true] at hany
            rcases hany with ⟨d, hdMem, hdNot⟩
            have hget : assocGet x.1 idx.channels = some x.2 :=
              assocGet_eq_some_of_noDupKeys hValid.channelsNoDup (hSplit ▸ by simp)
            have hin := hValid.channelsMembersInRoles x.1 x.2 d hget hdMem
            rw [← hIdx1RoleCont d] at hin
            simp [hin] at hdNot
      refine ⟨{ idx1 with channels := pref ++ [x] }, ?_, rfl⟩
      · simp [hNoX, hMemOk, assocInsert_eq_append x.1 x.2 _ hNoX])
    idx1 (by simp [hIdx1Eq, idx0, emptyAccessIndex])
  rcases hChanFold with ⟨idx2, hIdx2Raw, hIdx2Eq⟩
  have hIdx2Fold : snap.channels.foldlM (fun (acc : BecAccessIndex) (ch : TrustSnapshotChannel) =>
      if assocContains ch.channelId acc.channels then (Except.error BecAuthError.InvalidTrustSnapshot : Except BecAuthError BecAccessIndex)
      else if ch.memberDeviceIds.any (fun d => !assocContains d acc.roles) then (Except.error BecAuthError.InvalidTrustSnapshot : Except BecAuthError BecAccessIndex)
      else Except.ok { acc with channels := assocInsert ch.channelId { isPrivate := ch.isPrivate, creatorDeviceId := ch.creatorDeviceId, members := ch.memberDeviceIds } acc.channels }) idx1 = Except.ok idx2 := by
    dsimp only [snap]
    rw [foldlM_map_eq]
    exact hIdx2Raw
  -- Step 3: personDeviceLinks foldlM
  have hPdlFold := foldlM_invariant idx.personLinks
    (fun (st : BecAccessIndex × List PersonId) (l : DeviceId × PersonId) =>
      if !assocContains l.1 st.1.roles || assocContains l.1 st.1.personLinks || st.2.contains l.2 then
        Except.error BecAuthError.InvalidTrustSnapshot
      else
        Except.ok ({ st.1 with personLinks := assocInsert l.1 l.2 st.1.personLinks }, st.2 ++ [l.2]))
    (fun pref st => st = ({ idx2 with personLinks := pref }, pref.map Prod.snd))
    (fun pref x st hSt ⟨suf, hSplit⟩ => by
      subst hSt
      have hNoX : assocContains x.1 pref = false := noDupKeys_pref_not_contains (hSplit ▸ hValid.personLinksNoDup)
      have hNoP : (pref.map Prod.snd).contains x.2 = false :=
        noDupList_map_pref_list_not_contains Prod.snd (hSplit ▸ hValid.personLinksUniquePerson)
      have hInRole : assocContains x.1 idx2.roles = true := by
        have hIdx2Roles : idx2.roles = idx1.roles := by rw [hIdx2Eq]
        rw [hIdx2Roles, hIdx1RoleCont]
        exact hValid.personLinksInRoles x.1 x.2 (assocGet_eq_some_of_noDupKeys hValid.personLinksNoDup (hSplit ▸ by simp))
      refine ⟨({ idx2 with personLinks := pref ++ [x] }, (pref ++ [x]).map Prod.snd), ?_, rfl⟩
      · have hCond : ((!assocContains x.1 idx2.roles || assocContains x.1 pref) || (pref.map Prod.snd).contains x.2) = false := by
          simp only [hInRole, hNoX, hNoP, Bool.not_true, Bool.false_or]
        dsimp only
        simp only [hCond, Bool.false_eq_true, ↓reduceIte, assocInsert_eq_append x.1 x.2 pref hNoX, List.map_append]
        rfl)
    (idx2, []) (by simp [hIdx2Eq, hIdx1Eq, idx0, emptyAccessIndex])
  rcases hPdlFold with ⟨⟨idx3, seenP⟩, hIdx3Raw, hIdx3Eq⟩
  have hIdx3Fold : snap.personDeviceLinks.foldlM (fun (acc, seenPersons) link =>
      if !assocContains link.deviceId acc.roles || assocContains link.deviceId acc.personLinks || seenPersons.contains link.personId then
        (Except.error BecAuthError.InvalidTrustSnapshot : Except BecAuthError (BecAccessIndex × List PersonId))
      else
        Except.ok ({ acc with personLinks := assocInsert link.deviceId link.personId acc.personLinks }, seenPersons ++ [link.personId])) (idx2, []) = Except.ok (idx3, seenP) := by
    dsimp only [snap]
    rw [foldlM_map_eq]
    exact hIdx3Raw
  have hIdx3Eq' : idx3 = { idx2 with personLinks := idx.personLinks } := (Prod.ext_iff.mp hIdx3Eq).1
  -- Step 4: messages foldlM
  have hMsgFold := foldlM_invariant idx.messages
    (fun acc (m : MessageId × MessageAccess) =>
      if !assocContains m.2.channelId acc.channels || assocContains m.1 acc.messages then
        Except.error BecAuthError.InvalidTrustSnapshot
      else Except.ok { acc with messages := assocInsert m.1 m.2 acc.messages })
    (fun pref acc => acc = { idx3 with messages := pref })
    (fun pref x acc hAcc ⟨suf, hSplit⟩ => by
      subst hAcc
      have hNoX : assocContains x.1 pref = false := noDupKeys_pref_not_contains (hSplit ▸ hValid.messagesNoDup)
      have hChOk : assocContains x.2.channelId idx3.channels = true := by
        have hIdx3Ch : idx3.channels = idx.channels := by rw [hIdx3Eq', hIdx2Eq]
        rw [hIdx3Ch]
        exact hValid.messagesChannelsExist x.1 x.2 (assocGet_eq_some_of_noDupKeys hValid.messagesNoDup (hSplit ▸ by simp))
      refine ⟨{ idx3 with messages := pref ++ [x] }, ?_, rfl⟩
      · simp [hChOk, hNoX, assocInsert_eq_append x.1 x.2 _ hNoX])
    idx3 (by simp [hIdx3Eq', hIdx2Eq, hIdx1Eq, idx0, emptyAccessIndex])
  rcases hMsgFold with ⟨idx4, hIdx4Raw, hIdx4Eq⟩
  have hIdx4Fold : snap.messages.foldlM (fun (acc : BecAccessIndex) (m : TrustSnapshotMessage) =>
      if !assocContains m.channelId acc.channels || assocContains m.messageId acc.messages then
        (Except.error BecAuthError.InvalidTrustSnapshot : Except BecAuthError BecAccessIndex)
      else Except.ok { acc with messages := assocInsert m.messageId { channelId := m.channelId, authorDeviceId := m.authorDeviceId } acc.messages }) idx3 = Except.ok idx4 := by
    dsimp only [snap]
    rw [foldlM_map_eq]
    exact hIdx4Raw
  -- Step 5: eventChannels foldlM
  have hEcFold := foldlM_invariant idx.eventChannels
    (fun acc (ec : EventId × ChannelId) =>
      if !assocContains ec.2 acc.channels || assocContains ec.1 acc.eventChannels then
        Except.error BecAuthError.InvalidTrustSnapshot
      else Except.ok { acc with eventChannels := assocInsert ec.1 ec.2 acc.eventChannels })
    (fun pref acc => acc = { idx4 with eventChannels := pref })
    (fun pref x acc hAcc ⟨suf, hSplit⟩ => by
      subst hAcc
      have hNoX : assocContains x.1 pref = false := noDupKeys_pref_not_contains (hSplit ▸ hValid.eventChannelsNoDup)
      have hChOk : assocContains x.2 idx4.channels = true := by
        have hIdx4Ch : idx4.channels = idx.channels := by rw [hIdx4Eq, hIdx3Eq', hIdx2Eq]
        rw [hIdx4Ch]
        exact hValid.eventChannelsExist x.1 x.2 (assocGet_eq_some_of_noDupKeys hValid.eventChannelsNoDup (hSplit ▸ by simp))
      refine ⟨{ idx4 with eventChannels := pref ++ [x] }, ?_, rfl⟩
      · simp [hChOk, hNoX, assocInsert_eq_append x.1 x.2 _ hNoX])
    idx4 (by simp [hIdx4Eq, hIdx3Eq', hIdx2Eq, hIdx1Eq, idx0, emptyAccessIndex])
  rcases hEcFold with ⟨idx5, hIdx5Raw, hIdx5Eq⟩
  have hIdx5Fold : snap.eventChannels.foldlM (fun (acc : BecAccessIndex) (ec : TrustSnapshotEventChannel) =>
      if !assocContains ec.channelId acc.channels || assocContains ec.eventId acc.eventChannels then
        (Except.error BecAuthError.InvalidTrustSnapshot : Except BecAuthError BecAccessIndex)
      else Except.ok { acc with eventChannels := assocInsert ec.eventId ec.channelId acc.eventChannels }) idx4 = Except.ok idx5 := by
    dsimp only [snap]
    rw [foldlM_map_eq]
    exact hIdx5Raw
  -- Step 6: invites foldlM
  have hInvFold := foldlM_invariant idx.invites
    (fun acc (iv : InviteId × BecInviteAccess) =>
      if assocContains iv.1 acc.invites || iv.2.maxClaims == 0 || iv.2.maxClaims > 100 || iv.2.claimCount > iv.2.maxClaims then
        Except.error BecAuthError.InvalidTrustSnapshot
      else Except.ok { acc with invites := assocInsert iv.1 iv.2 acc.invites })
    (fun pref acc => acc = { idx5 with invites := pref })
    (fun pref x acc hAcc ⟨suf, hSplit⟩ => by
      subst hAcc
      have hNoX : assocContains x.1 pref = false := noDupKeys_pref_not_contains (hSplit ▸ hValid.invitesNoDup)
      have hBounds := hValid.invitesBounds x.1 x.2 (assocGet_eq_some_of_noDupKeys hValid.invitesNoDup (hSplit ▸ by simp))
      have hb1 : (x.2.maxClaims == 0) = false := by simp; omega
      have hb2 : ¬(x.2.maxClaims > 100) := by omega
      have hb3 : ¬(x.2.claimCount > x.2.maxClaims) := by omega
      refine ⟨{ idx5 with invites := pref ++ [x] }, ?_, rfl⟩
      · simp [hNoX, hb1, hb2, hb3, assocInsert_eq_append x.1 x.2 _ hNoX])
    idx5 (by simp [hIdx5Eq, hIdx4Eq, hIdx3Eq', hIdx2Eq, hIdx1Eq, idx0, emptyAccessIndex])
  rcases hInvFold with ⟨idx6, hIdx6Raw, hIdx6Eq⟩
  have hIdx6Fold : snap.invites.foldlM (fun (acc : BecAccessIndex) (inv : BecTrustSnapshotInvite) =>
      if assocContains inv.inviteId acc.invites || inv.maxClaims == 0 || inv.maxClaims > 100 || inv.claimCount > inv.maxClaims then
        (Except.error BecAuthError.InvalidTrustSnapshot : Except BecAuthError BecAccessIndex)
      else
        Except.ok { acc with invites := assocInsert inv.inviteId { maxClaims := inv.maxClaims, claimCount := inv.claimCount, revoked := inv.revoked, inviteeDeviceId := inv.inviteeDeviceId, claimedDeviceIds := inv.claimedDeviceIds, claimedRequestIds := inv.claimedRequestIds } acc.invites }) idx5 = Except.ok idx6 := by
    dsimp only [snap]
    rw [foldlM_map_eq]
    exact hIdx6Raw
  -- Step 7: removedDeviceIds foldlM
  have hRemFold := foldlM_invariant idx.removedDeviceIds
    (fun acc dev =>
      if assocContains dev acc.roles || acc.removedDeviceIds.contains dev then Except.error BecAuthError.InvalidTrustSnapshot
      else Except.ok { acc with removedDeviceIds := acc.removedDeviceIds ++ [dev] })
    (fun pref acc => acc = { idx6 with removedDeviceIds := pref })
    (fun pref x acc hAcc ⟨suf, hSplit⟩ => by
      subst hAcc
      have hNoX : pref.contains x = false := noDupList_pref_not_contains (hSplit ▸ hValid.removedNoDup)
      have hNotRole : assocContains x idx6.roles = false := by
        have hIdx6R : idx6.roles = idx1.roles := by rw [hIdx6Eq, hIdx5Eq, hIdx4Eq, hIdx3Eq', hIdx2Eq]
        rw [hIdx6R, hIdx1RoleCont]
        exact hValid.removedNotInRoles x (hSplit ▸ by simp)
      refine ⟨{ idx6 with removedDeviceIds := pref ++ [x] }, ?_, rfl⟩
      · have hCond : (assocContains x idx6.roles || pref.contains x) = false := by
          simp only [hNotRole, hNoX, Bool.false_or]
        dsimp only
        simp only [hCond, Bool.false_eq_true, ↓reduceIte])
    idx6 (by simp [hIdx6Eq, hIdx5Eq, hIdx4Eq, hIdx3Eq', hIdx2Eq, hIdx1Eq, idx0, emptyAccessIndex])
  rcases hRemFold with ⟨idx7, hIdx7Fold, hIdx7Eq⟩
  have hFrom : fromTrustSnapshot snap = .ok idx7 := by
    simp only [fromTrustSnapshot, bind, Except.bind]
    have hsv : (snap.schemaVersion != 1) = false := rfl
    simp only [hsv, Bool.false_eq_true, ↓reduceIte]
    rw [hIdx1Fold]; simp only
    try dsimp only
    rw [hIdx2Fold]; simp only
    rw [hIdx3Fold]; simp only
    rw [hIdx4Fold]; simp only
    rw [hIdx5Fold]; simp only
    try dsimp only
    rw [hIdx6Fold]; simp only
    exact hIdx7Fold
  have hEquiv : IndexEquiv idx idx7 := {
    wsEq := by rw [hIdx7Eq, hIdx6Eq, hIdx5Eq, hIdx4Eq, hIdx3Eq', hIdx2Eq, hIdx1Eq]; rfl
    rootSeenEq := by rw [hIdx7Eq, hIdx6Eq, hIdx5Eq, hIdx4Eq, hIdx3Eq', hIdx2Eq, hIdx1Eq]; exact hRoot
    rootDevEq := by rw [hIdx7Eq, hIdx6Eq, hIdx5Eq, hIdx4Eq, hIdx3Eq', hIdx2Eq, hIdx1Eq]; exact hrdev
    rootEventEq := by rw [hIdx7Eq, hIdx6Eq, hIdx5Eq, hIdx4Eq, hIdx3Eq', hIdx2Eq, hIdx1Eq]; exact hreid
    rolesEq := fun d => by rw [hIdx7Eq, hIdx6Eq, hIdx5Eq, hIdx4Eq, hIdx3Eq', hIdx2Eq]; exact (hIdx1RolesEq d).symm
    channelsEq := fun cid => by rw [hIdx7Eq, hIdx6Eq, hIdx5Eq, hIdx4Eq, hIdx3Eq', hIdx2Eq]
    messagesEq := fun mid => by rw [hIdx7Eq, hIdx6Eq, hIdx5Eq, hIdx4Eq]
    eventChannelsEq := fun eid => by rw [hIdx7Eq, hIdx6Eq, hIdx5Eq]
    invitesEq := fun iid => by rw [hIdx7Eq, hIdx6Eq]
    personLinksEq := fun d => by rw [hIdx7Eq, hIdx6Eq, hIdx5Eq, hIdx4Eq, hIdx3Eq']
    personFindEq := fun p => by rw [hIdx7Eq, hIdx6Eq, hIdx5Eq, hIdx4Eq, hIdx3Eq']
    removedEq := fun d => by rw [hIdx7Eq]
  }
  refine ⟨snap, idx7, hSnap, hFrom, hEquiv, ?_⟩
  intro ev
  simp only [authorizeEventWithTrustSnapshot, hFrom, bind, Except.bind]
  exact (authorizeIndex_of_IndexEquiv hEquiv ev).symm

theorem bec_snapshot_from_events_equiv
    (ws : WorkspaceId) (events : List SignedEvent) (snap : BecTrustSnapshot)
    (stFinal : BecWorkspaceState) (rep : MaterializationReport)
    (hBatch : applyBatch (emptyState ws) events = .ok (stFinal, rep))
    (hSnap : trustSnapshotFromEvents ws events = .ok snap)
    (hValid : ValidIndex stFinal.accessIndex) :
    ∃ idx',
      fromTrustSnapshot snap = .ok idx' ∧
      IndexEquiv stFinal.accessIndex idx' ∧
      (∀ ev, authorizeEventWithTrustSnapshot snap ev = authorizeIndex stFinal.accessIndex ev) := by
  have hRoot : stFinal.accessIndex.rootSeen = true := by
    simp only [trustSnapshotFromEvents, hBatch, bind, Except.bind] at hSnap
    cases hIdxSnap : indexToTrustSnapshot stFinal.accessIndex with
    | error _ => simp [hIdxSnap] at hSnap
    | ok s =>
        simp only [indexToTrustSnapshot] at hIdxSnap
        cases hrs : stFinal.accessIndex.rootSeen with
        | true => rfl
        | false => simp [hrs] at hIdxSnap
  rcases bec_index_snapshot_roundtrip stFinal.accessIndex hValid hRoot with
    ⟨snap', idx', hIdxSnap, hFrom, hEquiv, hAuth⟩
  have hSnapEq : snap' = snap := by
    simp only [trustSnapshotFromEvents, hBatch, hIdxSnap, bind, Except.bind] at hSnap
    injection hSnap
  subst hSnapEq
  exact ⟨idx', hFrom, hEquiv, hAuth⟩

-- 7. Targeted snapshot pruning soundness (`bec_snapshot_for_events_pruning_sound`)

structure ValidSnapshot (snap : BecTrustSnapshot) : Prop where
  schemaValid : snap.schemaVersion = 1
  rolesNoRoot : assocContains snap.rootAuthorDeviceId (snap.roles.map (fun r => (r.deviceId, r.role))) = false
  rolesNoDup : NoDupList (snap.roles.map (·.deviceId))
  channelsNoDup : NoDupList (snap.channels.map (·.channelId))
  channelsMembersInRoles : ∀ ch ∈ snap.channels, ∀ d ∈ ch.memberDeviceIds,
    d = snap.rootAuthorDeviceId ∨ assocContains d (snap.roles.map (fun r => (r.deviceId, r.role))) = true
  personLinksNoDupDev : NoDupList (snap.personDeviceLinks.map (·.deviceId))
  personLinksNoDupPerson : NoDupList (snap.personDeviceLinks.map (·.personId))
  personLinksInRoles : ∀ l ∈ snap.personDeviceLinks,
    l.deviceId = snap.rootAuthorDeviceId ∨ assocContains l.deviceId (snap.roles.map (fun r => (r.deviceId, r.role))) = true
  messagesNoDup : NoDupList (snap.messages.map (·.messageId))
  messagesChannelsExist : ∀ m ∈ snap.messages,
    snap.channels.any (fun ch => ch.channelId == m.channelId) = true
  eventChannelsNoDup : NoDupList (snap.eventChannels.map (·.eventId))
  eventChannelsExist : ∀ ec ∈ snap.eventChannels,
    snap.channels.any (fun ch => ch.channelId == ec.channelId) = true
  invitesNoDup : NoDupList (snap.invites.map (·.inviteId))
  invitesBounds : ∀ inv ∈ snap.invites, 1 ≤ inv.maxClaims ∧ inv.maxClaims ≤ 100 ∧ inv.claimCount ≤ inv.maxClaims
  removedNoDup : NoDupList snap.removedDeviceIds
  removedNotInRoles : ∀ d ∈ snap.removedDeviceIds,
    d ≠ snap.rootAuthorDeviceId ∧ assocContains d (snap.roles.map (fun r => (r.deviceId, r.role))) = false

private def DepSub (a b : DepClosure) : Prop :=
  (∀ x, a.devices.contains x = true → b.devices.contains x = true) ∧
  (∀ x, a.channels.contains x = true → b.channels.contains x = true) ∧
  (∀ x, a.messages.contains x = true → b.messages.contains x = true) ∧
  (∀ x, a.eventChannels.contains x = true → b.eventChannels.contains x = true) ∧
  (∀ x, a.persons.contains x = true → b.persons.contains x = true) ∧
  (∀ x, a.invites.contains x = true → b.invites.contains x = true)

private theorem DepSub.refl (d : DepClosure) : DepSub d d :=
  ⟨fun _ h => h, fun _ h => h, fun _ h => h, fun _ h => h, fun _ h => h, fun _ h => h⟩

private theorem DepSub.trans {a b c : DepClosure} (h1 : DepSub a b) (h2 : DepSub b c) : DepSub a c :=
  ⟨fun x h => h2.1 x (h1.1 x h),
   fun x h => h2.2.1 x (h1.2.1 x h),
   fun x h => h2.2.2.1 x (h1.2.2.1 x h),
   fun x h => h2.2.2.2.1 x (h1.2.2.2.1 x h),
   fun x h => h2.2.2.2.2.1 x (h1.2.2.2.2.1 x h),
   fun x h => h2.2.2.2.2.2 x (h1.2.2.2.2.2 x h)⟩

private theorem foldl_listInsertUnique_mono (xs : List DeviceId) (base : List DeviceId) :
    ∀ d, base.contains d = true → (xs.foldl (fun acc x => listInsertUnique x acc) base).contains d = true := by
  induction xs generalizing base with
  | nil => intro d h; exact h
  | cons y ys ih =>
      intro d h
      exact ih (listInsertUnique y base) d (listInsertUnique_mono y d base h)

private theorem foldl_listInsertUnique_mem (xs : List DeviceId) (base : List DeviceId) :
    ∀ d ∈ xs, (xs.foldl (fun acc x => listInsertUnique x acc) base).contains d = true := by
  induction xs generalizing base with
  | nil => intro d h; cases h
  | cons y ys ih =>
      intro d hd
      simp only [List.mem_cons] at hd
      rcases hd with rfl | hys
      · exact foldl_listInsertUnique_mono ys (listInsertUnique d base) d (listInsertUnique_self d base)
      · exact ih (listInsertUnique y base) d hys

private theorem collectDirectDeps_mono (ev : SignedEvent) (d : DepClosure) :
    DepSub d (collectDirectDeps ev d) := by
  have hBase : DepSub d { d with
      devices := listInsertUnique ev.authorDeviceId d.devices
      channels := match ev.channelId with | some cid => listInsertUnique cid d.channels | none => d.channels } := by
    refine ⟨?_, ?_, fun _ h => h, fun _ h => h, fun _ h => h, fun _ h => h⟩
    · intro x hx; exact listInsertUnique_mono _ x _ hx
    · intro x hx
      cases ev.channelId with
      | none => exact hx
      | some cid => exact listInsertUnique_mono cid x _ hx
  cases hB : ev.body with
  | ContentKeyEpochPublished scope _ =>
      cases scope <;>
        simp only [collectDirectDeps, hB] <;>
        refine DepSub.trans hBase ?_ <;>
        refine ⟨?_, ?_, ?_, ?_, ?_, ?_⟩
      all_goals (
        intro x hx; dsimp only at hx ⊢
        try exact hx
        try exact listInsertUnique_mono _ x _ hx)
  | _ =>
      simp only [collectDirectDeps, hB]
      refine DepSub.trans hBase ?_
      refine ⟨?_, ?_, ?_, ?_, ?_, ?_⟩
      all_goals (
        intro x hx; dsimp only at hx ⊢
        try exact hx
        try exact listInsertUnique_mono _ x _ hx
        try exact foldl_listInsertUnique_mono _ _ x hx
        try exact listInsertUnique_mono _ x _ (listInsertUnique_mono _ x _ hx))

private theorem expandPersonLinks_mono (fuel : Nat) (links : List TrustSnapshotPersonDeviceLink) (d : DepClosure) :
    DepSub d (expandPersonLinks fuel links d) := by
  induction fuel generalizing d with
  | zero => exact DepSub.refl d
  | succ k ih =>
      have hStep : ∀ (ls : List TrustSnapshotPersonDeviceLink) (acc : DepClosure),
          DepSub acc (ls.foldl (fun a link =>
            if a.devices.contains link.deviceId || a.persons.contains link.personId then
              { a with devices := listInsertUnique link.deviceId a.devices, persons := listInsertUnique link.personId a.persons }
            else a) acc) := by
        intro ls
        induction ls with
        | nil => intro acc; exact DepSub.refl acc
        | cons l rest ihL =>
            intro acc
            dsimp only [List.foldl]
            by_cases hc : (acc.devices.contains l.deviceId || acc.persons.contains l.personId) = true
            · simp only [hc, ite_true]
              have h1 : DepSub acc { acc with devices := listInsertUnique l.deviceId acc.devices, persons := listInsertUnique l.personId acc.persons } := by
                refine ⟨fun x hx => listInsertUnique_mono _ x _ hx, fun _ h => h, fun _ h => h, fun _ h => h,
                  fun x hx => listInsertUnique_mono _ x _ hx, fun _ h => h⟩
              exact DepSub.trans h1 (ihL _)
            · simp only [hc, Bool.false_eq_true, ite_false]
              exact ihL acc
      exact DepSub.trans (hStep links d) (ih _)

private theorem expandPersonLinks_step_devices_of_person
    (links : List TrustSnapshotPersonDeviceLink) (d0 : DepClosure) :
    ∀ l ∈ links, d0.persons.contains l.personId = true →
      (links.foldl (fun a link =>
        if a.devices.contains link.deviceId || a.persons.contains link.personId then
          { a with devices := listInsertUnique link.deviceId a.devices, persons := listInsertUnique link.personId a.persons }
        else a) d0).devices.contains l.deviceId = true := by
  let step : DepClosure → TrustSnapshotPersonDeviceLink → DepClosure := fun a link =>
    if a.devices.contains link.deviceId || a.persons.contains link.personId then
      { a with devices := listInsertUnique link.deviceId a.devices, persons := listInsertUnique link.personId a.persons }
    else a
  have hMono : ∀ (ls : List TrustSnapshotPersonDeviceLink) (acc : DepClosure), DepSub acc (ls.foldl step acc) := by
    intro ls
    induction ls with
    | nil => intro acc; exact DepSub.refl acc
    | cons lk rest ih =>
        intro acc; dsimp only [List.foldl]
        by_cases hc : (acc.devices.contains lk.deviceId || acc.persons.contains lk.personId) = true
        · simp only [step, hc, ite_true]
          refine DepSub.trans ?_ (ih _)
          exact ⟨fun x hx => listInsertUnique_mono _ x _ hx, fun _ h => h, fun _ h => h, fun _ h => h,
            fun x hx => listInsertUnique_mono _ x _ hx, fun _ h => h⟩
        · have hcf : (acc.devices.contains lk.deviceId || acc.persons.contains lk.personId) = false :=
            Bool.eq_false_iff.mpr hc
          simp only [step, hcf, Bool.false_eq_true, ite_false]
          exact ih acc
  have hAux : ∀ (ls : List TrustSnapshotPersonDeviceLink) (acc : DepClosure),
      ∀ l ∈ ls, acc.persons.contains l.personId = true →
        (ls.foldl step acc).devices.contains l.deviceId = true := by
    intro ls
    induction ls with
    | nil => intro acc l hl _; cases hl
    | cons lk rest ih =>
        intro acc l hl hp
        simp only [List.mem_cons] at hl
        dsimp only [List.foldl]
        rcases hl with rfl | hrest
        · have hc : (acc.devices.contains l.deviceId || acc.persons.contains l.personId) = true := by
            simp only [hp, Bool.or_true]
          simp only [step, hc, ite_true]
          exact (hMono rest _).1 l.deviceId (listInsertUnique_self l.deviceId acc.devices)
        · exact ih (step acc lk) l hrest ((hMono [lk] acc).2.2.2.2.1 l.personId hp)
  exact fun l hl hp => hAux links d0 l hl hp

private theorem expandPersonLinks_person_witness
    (fuel : Nat) (links : List TrustSnapshotPersonDeviceLink) (d0 : DepClosure) :
    ∀ p, (expandPersonLinks fuel links d0).persons.contains p = true →
      d0.persons.contains p = true ∨ ∃ l ∈ links, l.personId = p ∧ (expandPersonLinks fuel links d0).devices.contains l.deviceId = true := by
  let step : DepClosure → TrustSnapshotPersonDeviceLink → DepClosure := fun a link =>
    if a.devices.contains link.deviceId || a.persons.contains link.personId then
      { a with devices := listInsertUnique link.deviceId a.devices, persons := listInsertUnique link.personId a.persons }
    else a
  have hFoldInv : ∀ (ls : List TrustSnapshotPersonDeviceLink) (acc : DepClosure),
      (∀ p, acc.persons.contains p = true →
        d0.persons.contains p = true ∨ ∃ l ∈ links, l.personId = p ∧ acc.devices.contains l.deviceId = true) →
      (∀ l ∈ ls, l ∈ links) →
      ∀ p, (ls.foldl step acc).persons.contains p = true →
        d0.persons.contains p = true ∨ ∃ l ∈ links, l.personId = p ∧ (ls.foldl step acc).devices.contains l.deviceId = true := by
    intro ls
    induction ls with
    | nil => intro acc hInv _ p hp; exact hInv p hp
    | cons lk rest ih =>
        intro acc hInv hSub p hp
        dsimp only [List.foldl] at hp ⊢
        apply ih (step acc lk) ?_ (fun x hx => hSub x (by simp [hx])) p hp
        intro q hq
        by_cases hc : (acc.devices.contains lk.deviceId || acc.persons.contains lk.personId) = true
        · simp only [step, hc, ite_true] at hq ⊢
          rcases (listInsertUnique_mem lk.personId q acc.persons).mp hq with rfl | hOld
          · rcases Bool.or_eq_true _ _ |>.mp hc with hDev | hPer
            · exact Or.inr ⟨lk, hSub lk (by simp), rfl, listInsertUnique_self lk.deviceId acc.devices⟩
            · rcases hInv lk.personId hPer with hd0 | ⟨l', hl'Mem, hl'P, hl'Dev⟩
              · exact Or.inl hd0
              · exact Or.inr ⟨l', hl'Mem, hl'P, listInsertUnique_mono lk.deviceId l'.deviceId acc.devices hl'Dev⟩
          · rcases hInv q hOld with hd0 | ⟨l', hl'Mem, hl'P, hl'Dev⟩
            · exact Or.inl hd0
            · exact Or.inr ⟨l', hl'Mem, hl'P, listInsertUnique_mono lk.deviceId l'.deviceId acc.devices hl'Dev⟩
        · simp only [step, hc, Bool.false_eq_true, ite_false] at hq ⊢
          exact hInv q hq
  have hGen : ∀ k acc,
      (∀ p, acc.persons.contains p = true →
        d0.persons.contains p = true ∨ ∃ l ∈ links, l.personId = p ∧ acc.devices.contains l.deviceId = true) →
      ∀ p, (expandPersonLinks k links acc).persons.contains p = true →
        d0.persons.contains p = true ∨ ∃ l ∈ links, l.personId = p ∧ (expandPersonLinks k links acc).devices.contains l.deviceId = true := by
    intro k
    induction k with
    | zero => intro acc hInv p hp; exact hInv p hp
    | succ k' ih =>
        intro acc hInv p hp
        exact ih _ (hFoldInv links acc hInv (fun _ hx => hx)) p hp
  exact hGen fuel d0 (fun _ h => Or.inl h)

private theorem noDupList_map_mem_eq {A B : Type} [BEq B] [LawfulBEq B]
    (f : A → B) {xs : List A} (hnd : NoDupList (xs.map f))
    {a b : A} (ha : a ∈ xs) (hb : b ∈ xs) (heq : f a = f b) : a = b := by
  induction xs with
  | nil => cases ha
  | cons x rest ih =>
      simp only [List.map_cons, NoDupList] at hnd
      rcases hnd with ⟨hnc, hrest⟩
      simp only [List.mem_cons] at ha hb
      rcases ha with rfl | haRest <;> rcases hb with rfl | hbRest
      · rfl
      · have hm : f a ∈ rest.map f := List.mem_map.mpr ⟨b, hbRest, heq.symm⟩
        exact False.elim (((list_contains_eq_false (f a) (rest.map f)).mp hnc) hm)
      · have hm : f b ∈ rest.map f := List.mem_map.mpr ⟨a, haRest, heq⟩
        exact False.elim (((list_contains_eq_false (f b) (rest.map f)).mp hnc) hm)
      · exact ih hrest haRest hbRest

private theorem fromTrustSnapshot_of_ValidSnapshot
    (snap : BecTrustSnapshot) (hValid : ValidSnapshot snap) :
    ∃ idx,
      fromTrustSnapshot snap = .ok idx ∧
      idx.workspaceId = snap.workspaceId ∧
      idx.rootSeen = true ∧
      idx.rootDeviceId = some snap.rootAuthorDeviceId ∧
      idx.rootEventId = some snap.rootEventId ∧
      idx.roles = (snap.rootAuthorDeviceId, .Owner) :: snap.roles.map (fun r => (r.deviceId, r.role)) ∧
      idx.channels = snap.channels.map (fun ch => (ch.channelId, { isPrivate := ch.isPrivate, creatorDeviceId := ch.creatorDeviceId, members := ch.memberDeviceIds })) ∧
      idx.personLinks = snap.personDeviceLinks.map (fun l => (l.deviceId, l.personId)) ∧
      idx.messages = snap.messages.map (fun m => (m.messageId, { channelId := m.channelId, authorDeviceId := m.authorDeviceId })) ∧
      idx.eventChannels = snap.eventChannels.map (fun ec => (ec.eventId, ec.channelId)) ∧
      idx.invites = snap.invites.map (fun inv => (inv.inviteId, {
        maxClaims := inv.maxClaims
        claimCount := inv.claimCount
        revoked := inv.revoked
        inviteeDeviceId := inv.inviteeDeviceId
        claimedDeviceIds := inv.claimedDeviceIds
        claimedRequestIds := inv.claimedRequestIds })) ∧
      idx.removedDeviceIds = snap.removedDeviceIds := by
  let idx0 : BecAccessIndex :=
    { emptyAccessIndex snap.workspaceId with
      rootSeen := true
      rootDeviceId := some snap.rootAuthorDeviceId
      rootEventId := some snap.rootEventId
      roles := [(snap.rootAuthorDeviceId, .Owner)] }
  -- 1. roles
  have hRoles := foldlM_invariant snap.roles
    (fun (acc : BecAccessIndex) (r : TrustSnapshotRole) =>
      if assocContains r.deviceId acc.roles then (Except.error BecAuthError.InvalidTrustSnapshot : Except BecAuthError BecAccessIndex)
      else Except.ok { acc with roles := assocInsert r.deviceId r.role acc.roles })
    (fun pref acc => acc = { idx0 with roles := (snap.rootAuthorDeviceId, .Owner) :: pref.map (fun r => (r.deviceId, r.role)) })
    (fun pref x acc hAcc ⟨suf, hSplit⟩ => by
      subst hAcc
      have hNoX : assocContains x.deviceId (pref.map (fun r => (r.deviceId, r.role))) = false :=
        noDupList_map_pref_not_contains (fun (r : TrustSnapshotRole) => r.deviceId) (fun (r : TrustSnapshotRole) => r.role)
          (by rw [← hSplit]; exact hValid.rolesNoDup)
      have hNeRoot : x.deviceId ≠ snap.rootAuthorDeviceId := by
        intro heq
        have hmem : (snap.rootAuthorDeviceId, x.role) ∈ snap.roles.map (fun r => (r.deviceId, r.role)) :=
          List.mem_map.mpr ⟨x, hSplit ▸ by simp, by simp [heq]⟩
        have hc := (assocContains_mem_fst snap.rootAuthorDeviceId _).mpr (List.mem_map.mpr ⟨_, hmem, rfl⟩)
        rw [hValid.rolesNoRoot] at hc; cases hc
      have hContFalse : assocContains x.deviceId ((snap.rootAuthorDeviceId, WorkspaceRole.Owner) :: pref.map (fun r => (r.deviceId, r.role))) = false := by
        simp [assocContains, assocGet, beq_false_of_ne hNeRoot, (assocContains_eq_false x.deviceId _).mp hNoX]
      refine ⟨{ idx0 with roles := (snap.rootAuthorDeviceId, .Owner) :: (pref ++ [x]).map (fun r => (r.deviceId, r.role)) }, ?_, rfl⟩
      · simp [hContFalse, assocInsert_eq_append x.deviceId x.role _ hContFalse, List.map_append])
    idx0 rfl
  rcases hRoles with ⟨idx1, hIdx1Fold, hIdx1Eq⟩
  -- 2. channels
  have hChans := foldlM_invariant snap.channels
    (fun (acc : BecAccessIndex) (ch : TrustSnapshotChannel) =>
      if assocContains ch.channelId acc.channels then (Except.error BecAuthError.InvalidTrustSnapshot : Except BecAuthError BecAccessIndex)
      else if ch.memberDeviceIds.any (fun d => !assocContains d acc.roles) then Except.error BecAuthError.InvalidTrustSnapshot
      else Except.ok { acc with channels := assocInsert ch.channelId { isPrivate := ch.isPrivate, creatorDeviceId := ch.creatorDeviceId, members := ch.memberDeviceIds } acc.channels })
    (fun pref acc => acc = { idx1 with channels := pref.map (fun ch => (ch.channelId, { isPrivate := ch.isPrivate, creatorDeviceId := ch.creatorDeviceId, members := ch.memberDeviceIds })) })
    (fun pref x acc hAcc ⟨suf, hSplit⟩ => by
      subst hAcc
      have hNoX : assocContains x.channelId (pref.map (fun ch => (ch.channelId, ({ isPrivate := ch.isPrivate, creatorDeviceId := ch.creatorDeviceId, members := ch.memberDeviceIds } : ChannelAccess)))) = false :=
        noDupList_map_pref_not_contains (fun (ch : TrustSnapshotChannel) => ch.channelId)
          (fun (ch : TrustSnapshotChannel) => ({ isPrivate := ch.isPrivate, creatorDeviceId := ch.creatorDeviceId, members := ch.memberDeviceIds } : ChannelAccess))
          (by rw [← hSplit]; exact hValid.channelsNoDup)
      have hMemOk : x.memberDeviceIds.any (fun d => !assocContains d idx1.roles) = false := by
        cases hany : x.memberDeviceIds.any (fun d => !assocContains d idx1.roles) with
        | false => rfl
        | true =>
            rw [List.any_eq_true] at hany
            rcases hany with ⟨d, hdMem, hdNot⟩
            have hin := hValid.channelsMembersInRoles x (hSplit ▸ by simp) d hdMem
            have hIdx1R : idx1.roles = (snap.rootAuthorDeviceId, .Owner) :: snap.roles.map (fun r => (r.deviceId, r.role)) := by
              rw [hIdx1Eq]
            rw [hIdx1R] at hdNot
            rcases hin with rfl | hInR
            · simp [assocContains, assocGet] at hdNot
            · rw [assocContains_eq_true] at hInR
              rcases hInR with ⟨r, hr⟩
              by_cases hdr : d = snap.rootAuthorDeviceId
              · subst hdr; simp [assocContains, assocGet] at hdNot
              · simp [assocContains, assocGet, beq_false_of_ne hdr, hr] at hdNot
      refine ⟨{ idx1 with channels := (pref ++ [x]).map (fun ch => (ch.channelId, { isPrivate := ch.isPrivate, creatorDeviceId := ch.creatorDeviceId, members := ch.memberDeviceIds })) }, ?_, rfl⟩
      · simp [hNoX, hMemOk, assocInsert_eq_append x.channelId _ _ hNoX, List.map_append])
    idx1 (by simp [hIdx1Eq, idx0, emptyAccessIndex])
  rcases hChans with ⟨idx2, hIdx2Fold, hIdx2Eq⟩
  -- 3. personDeviceLinks
  have hPdls := foldlM_invariant snap.personDeviceLinks
    (fun (st : BecAccessIndex × List PersonId) (link : TrustSnapshotPersonDeviceLink) =>
      if !assocContains link.deviceId st.1.roles || assocContains link.deviceId st.1.personLinks || st.2.contains link.personId then
        (Except.error BecAuthError.InvalidTrustSnapshot : Except BecAuthError (BecAccessIndex × List PersonId))
      else
        Except.ok ({ st.1 with personLinks := assocInsert link.deviceId link.personId st.1.personLinks }, st.2 ++ [link.personId]))
    (fun pref st => st = ({ idx2 with personLinks := pref.map (fun l => (l.deviceId, l.personId)) }, pref.map (·.personId)))
    (fun pref x st hSt ⟨suf, hSplit⟩ => by
      subst hSt
      have hNoD : assocContains x.deviceId (pref.map (fun l => (l.deviceId, l.personId))) = false :=
        noDupList_map_pref_not_contains (fun (l : TrustSnapshotPersonDeviceLink) => l.deviceId) (fun (l : TrustSnapshotPersonDeviceLink) => l.personId)
          (by rw [← hSplit]; exact hValid.personLinksNoDupDev)
      have hNoP : (pref.map (·.personId)).contains x.personId = false :=
        noDupList_map_pref_list_not_contains (fun (l : TrustSnapshotPersonDeviceLink) => l.personId)
          (by rw [← hSplit]; exact hValid.personLinksNoDupPerson)
      have hInRole : assocContains x.deviceId idx2.roles = true := by
        have hIdx2R : idx2.roles = (snap.rootAuthorDeviceId, .Owner) :: snap.roles.map (fun r => (r.deviceId, r.role)) := by
          rw [hIdx2Eq, hIdx1Eq]
        rw [hIdx2R]
        rcases hValid.personLinksInRoles x (hSplit ▸ by simp) with hEq | hInR
        · simp [hEq, assocContains, assocGet]
        · rw [assocContains_eq_true] at hInR
          rcases hInR with ⟨r, hr⟩
          by_cases hdr : x.deviceId = snap.rootAuthorDeviceId
          · simp [hdr, assocContains, assocGet]
          · simp [assocContains, assocGet, beq_false_of_ne hdr, hr]
      refine ⟨({ idx2 with personLinks := (pref ++ [x]).map (fun l => (l.deviceId, l.personId)) }, (pref ++ [x]).map (·.personId)), ?_, rfl⟩
      · have hCond : ((!assocContains x.deviceId idx2.roles || assocContains x.deviceId (pref.map (fun l => (l.deviceId, l.personId)))) || (pref.map (·.personId)).contains x.personId) = false := by
          simp only [hInRole, hNoD, hNoP, Bool.not_true, Bool.false_or]
        dsimp only
        simp only [hCond, Bool.false_eq_true, ↓reduceIte, assocInsert_eq_append x.deviceId x.personId _ hNoD, List.map_append, List.map_cons, List.map_nil])
    (idx2, []) (by simp [hIdx2Eq, hIdx1Eq, idx0, emptyAccessIndex])
  rcases hPdls with ⟨⟨idx3, seenP⟩, hIdx3Fold, hIdx3Eq⟩
  have hIdx3Eq' : idx3 = { idx2 with personLinks := snap.personDeviceLinks.map (fun l => (l.deviceId, l.personId)) } :=
    (Prod.ext_iff.mp hIdx3Eq).1
  -- 4. messages
  have hMsgs := foldlM_invariant snap.messages
    (fun (acc : BecAccessIndex) (m : TrustSnapshotMessage) =>
      if !assocContains m.channelId acc.channels || assocContains m.messageId acc.messages then
        (Except.error BecAuthError.InvalidTrustSnapshot : Except BecAuthError BecAccessIndex)
      else Except.ok { acc with messages := assocInsert m.messageId { channelId := m.channelId, authorDeviceId := m.authorDeviceId } acc.messages })
    (fun pref acc => acc = { idx3 with messages := pref.map (fun m => (m.messageId, { channelId := m.channelId, authorDeviceId := m.authorDeviceId })) })
    (fun pref x acc hAcc ⟨suf, hSplit⟩ => by
      subst hAcc
      have hNoX : assocContains x.messageId (pref.map (fun m => (m.messageId, ({ channelId := m.channelId, authorDeviceId := m.authorDeviceId } : MessageAccess)))) = false :=
        noDupList_map_pref_not_contains (fun (m : TrustSnapshotMessage) => m.messageId)
          (fun (m : TrustSnapshotMessage) => ({ channelId := m.channelId, authorDeviceId := m.authorDeviceId } : MessageAccess))
          (by rw [← hSplit]; exact hValid.messagesNoDup)
      have hChOk : assocContains x.channelId idx3.channels = true := by
        have hIdx3Ch : idx3.channels = snap.channels.map (fun ch => (ch.channelId, { isPrivate := ch.isPrivate, creatorDeviceId := ch.creatorDeviceId, members := ch.memberDeviceIds })) := by
          rw [hIdx3Eq', hIdx2Eq]
        rw [hIdx3Ch, assocContains_mem_fst]
        have hany := hValid.messagesChannelsExist x (hSplit ▸ by simp)
        rw [List.any_eq_true] at hany
        rcases hany with ⟨ch, hchMem, hchEq⟩
        have heq := eq_of_beq hchEq
        exact List.mem_map.mpr ⟨_, List.mem_map.mpr ⟨ch, hchMem, rfl⟩, heq⟩
      refine ⟨{ idx3 with messages := (pref ++ [x]).map (fun m => (m.messageId, { channelId := m.channelId, authorDeviceId := m.authorDeviceId })) }, ?_, rfl⟩
      · simp [hChOk, hNoX, assocInsert_eq_append x.messageId _ _ hNoX, List.map_append])
    idx3 (by simp [hIdx3Eq', hIdx2Eq, hIdx1Eq, idx0, emptyAccessIndex])
  rcases hMsgs with ⟨idx4, hIdx4Fold, hIdx4Eq⟩
  -- 5. eventChannels
  have hEcs := foldlM_invariant snap.eventChannels
    (fun (acc : BecAccessIndex) (ec : TrustSnapshotEventChannel) =>
      if !assocContains ec.channelId acc.channels || assocContains ec.eventId acc.eventChannels then
        (Except.error BecAuthError.InvalidTrustSnapshot : Except BecAuthError BecAccessIndex)
      else Except.ok { acc with eventChannels := assocInsert ec.eventId ec.channelId acc.eventChannels })
    (fun pref acc => acc = { idx4 with eventChannels := pref.map (fun ec => (ec.eventId, ec.channelId)) })
    (fun pref x acc hAcc ⟨suf, hSplit⟩ => by
      subst hAcc
      have hNoX : assocContains x.eventId (pref.map (fun ec => (ec.eventId, ec.channelId))) = false :=
        noDupList_map_pref_not_contains (fun (ec : TrustSnapshotEventChannel) => ec.eventId) (fun (ec : TrustSnapshotEventChannel) => ec.channelId)
          (by rw [← hSplit]; exact hValid.eventChannelsNoDup)
      have hChOk : assocContains x.channelId idx4.channels = true := by
        have hIdx4Ch : idx4.channels = snap.channels.map (fun ch => (ch.channelId, { isPrivate := ch.isPrivate, creatorDeviceId := ch.creatorDeviceId, members := ch.memberDeviceIds })) := by
          rw [hIdx4Eq, hIdx3Eq', hIdx2Eq]
        rw [hIdx4Ch, assocContains_mem_fst]
        have hany := hValid.eventChannelsExist x (hSplit ▸ by simp)
        rw [List.any_eq_true] at hany
        rcases hany with ⟨ch, hchMem, hchEq⟩
        have heq := eq_of_beq hchEq
        exact List.mem_map.mpr ⟨_, List.mem_map.mpr ⟨ch, hchMem, rfl⟩, heq⟩
      refine ⟨{ idx4 with eventChannels := (pref ++ [x]).map (fun ec => (ec.eventId, ec.channelId)) }, ?_, rfl⟩
      · simp [hChOk, hNoX, assocInsert_eq_append x.eventId _ _ hNoX, List.map_append])
    idx4 (by simp [hIdx4Eq, hIdx3Eq', hIdx2Eq, hIdx1Eq, idx0, emptyAccessIndex])
  rcases hEcs with ⟨idx5, hIdx5Fold, hIdx5Eq⟩
  -- 6. invites
  have hInvs := foldlM_invariant snap.invites
    (fun (acc : BecAccessIndex) (inv : BecTrustSnapshotInvite) =>
      if assocContains inv.inviteId acc.invites || inv.maxClaims == 0 || inv.maxClaims > 100 || inv.claimCount > inv.maxClaims then
        (Except.error BecAuthError.InvalidTrustSnapshot : Except BecAuthError BecAccessIndex)
      else
        Except.ok { acc with invites := assocInsert inv.inviteId { maxClaims := inv.maxClaims, claimCount := inv.claimCount, revoked := inv.revoked, inviteeDeviceId := inv.inviteeDeviceId, claimedDeviceIds := inv.claimedDeviceIds, claimedRequestIds := inv.claimedRequestIds } acc.invites })
    (fun pref acc => acc = { idx5 with invites := pref.map (fun inv => (inv.inviteId, { maxClaims := inv.maxClaims, claimCount := inv.claimCount, revoked := inv.revoked, inviteeDeviceId := inv.inviteeDeviceId, claimedDeviceIds := inv.claimedDeviceIds, claimedRequestIds := inv.claimedRequestIds })) })
    (fun pref x acc hAcc ⟨suf, hSplit⟩ => by
      subst hAcc
      have hNoX : assocContains x.inviteId (pref.map (fun inv => (inv.inviteId, ({ maxClaims := inv.maxClaims, claimCount := inv.claimCount, revoked := inv.revoked, inviteeDeviceId := inv.inviteeDeviceId, claimedDeviceIds := inv.claimedDeviceIds, claimedRequestIds := inv.claimedRequestIds } : BecInviteAccess)))) = false :=
        noDupList_map_pref_not_contains (fun (inv : BecTrustSnapshotInvite) => inv.inviteId)
          (fun (inv : BecTrustSnapshotInvite) => ({ maxClaims := inv.maxClaims, claimCount := inv.claimCount, revoked := inv.revoked, inviteeDeviceId := inv.inviteeDeviceId, claimedDeviceIds := inv.claimedDeviceIds, claimedRequestIds := inv.claimedRequestIds } : BecInviteAccess))
          (by rw [← hSplit]; exact hValid.invitesNoDup)
      have hBounds := hValid.invitesBounds x (hSplit ▸ by simp)
      have hb1 : (x.maxClaims == 0) = false := by simp; omega
      have hb2 : ¬(x.maxClaims > 100) := by omega
      have hb3 : ¬(x.claimCount > x.maxClaims) := by omega
      refine ⟨{ idx5 with invites := (pref ++ [x]).map (fun inv => (inv.inviteId, { maxClaims := inv.maxClaims, claimCount := inv.claimCount, revoked := inv.revoked, inviteeDeviceId := inv.inviteeDeviceId, claimedDeviceIds := inv.claimedDeviceIds, claimedRequestIds := inv.claimedRequestIds })) }, ?_, rfl⟩
      · simp [hNoX, hb1, hb2, hb3, assocInsert_eq_append x.inviteId _ _ hNoX, List.map_append])
    idx5 (by simp [hIdx5Eq, hIdx4Eq, hIdx3Eq', hIdx2Eq, hIdx1Eq, idx0, emptyAccessIndex])
  rcases hInvs with ⟨idx6, hIdx6Fold, hIdx6Eq⟩
  -- 7. removedDeviceIds
  have hRems := foldlM_invariant snap.removedDeviceIds
    (fun (acc : BecAccessIndex) (dev : DeviceId) =>
      if assocContains dev acc.roles || acc.removedDeviceIds.contains dev then
        (Except.error BecAuthError.InvalidTrustSnapshot : Except BecAuthError BecAccessIndex)
      else Except.ok { acc with removedDeviceIds := acc.removedDeviceIds ++ [dev] })
    (fun pref acc => acc = { idx6 with removedDeviceIds := pref })
    (fun pref x acc hAcc ⟨suf, hSplit⟩ => by
      subst hAcc
      have hNoX : pref.contains x = false := noDupList_pref_not_contains (by rw [← hSplit]; exact hValid.removedNoDup)
      have hNotRole : assocContains x idx6.roles = false := by
        have hIdx6R : idx6.roles = (snap.rootAuthorDeviceId, .Owner) :: snap.roles.map (fun r => (r.deviceId, r.role)) := by
          rw [hIdx6Eq, hIdx5Eq, hIdx4Eq, hIdx3Eq', hIdx2Eq, hIdx1Eq]
        have hnr := hValid.removedNotInRoles x (hSplit ▸ by simp)
        rw [hIdx6R]
        simp [assocContains, assocGet, beq_false_of_ne hnr.1]
        exact (assocContains_eq_false _ _).mp hnr.2
      refine ⟨{ idx6 with removedDeviceIds := pref ++ [x] }, ?_, rfl⟩
      · have hCond : (assocContains x idx6.roles || pref.contains x) = false := by
          simp only [hNotRole, hNoX, Bool.false_or]
        dsimp only
        simp only [hCond, Bool.false_eq_true, ↓reduceIte])
    idx6 (by simp [hIdx6Eq, hIdx5Eq, hIdx4Eq, hIdx3Eq', hIdx2Eq, hIdx1Eq, idx0, emptyAccessIndex])
  rcases hRems with ⟨idx7, hIdx7Fold, hIdx7Eq⟩
  have hFrom : fromTrustSnapshot snap = .ok idx7 := by
    simp only [fromTrustSnapshot, bind, Except.bind]
    have hsv : (snap.schemaVersion != 1) = false := by simp [hValid.schemaValid]
    simp only [hsv, Bool.false_eq_true, ↓reduceIte]
    rw [hIdx1Fold]; simp only
    try dsimp only
    rw [hIdx2Fold]; simp only
    rw [hIdx3Fold]; simp only
    rw [hIdx4Fold]; simp only
    rw [hIdx5Fold]; simp only
    try dsimp only
    rw [hIdx6Fold]; simp only
    exact hIdx7Fold
  refine ⟨idx7, hFrom, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_⟩
  · rw [hIdx7Eq, hIdx6Eq, hIdx5Eq, hIdx4Eq, hIdx3Eq', hIdx2Eq, hIdx1Eq]; rfl
  · rw [hIdx7Eq, hIdx6Eq, hIdx5Eq, hIdx4Eq, hIdx3Eq', hIdx2Eq, hIdx1Eq]
  · rw [hIdx7Eq, hIdx6Eq, hIdx5Eq, hIdx4Eq, hIdx3Eq', hIdx2Eq, hIdx1Eq]
  · rw [hIdx7Eq, hIdx6Eq, hIdx5Eq, hIdx4Eq, hIdx3Eq', hIdx2Eq, hIdx1Eq]
  · rw [hIdx7Eq, hIdx6Eq, hIdx5Eq, hIdx4Eq, hIdx3Eq', hIdx2Eq, hIdx1Eq]
  · rw [hIdx7Eq, hIdx6Eq, hIdx5Eq, hIdx4Eq, hIdx3Eq', hIdx2Eq]
  · rw [hIdx7Eq, hIdx6Eq, hIdx5Eq, hIdx4Eq, hIdx3Eq']
  · rw [hIdx7Eq, hIdx6Eq, hIdx5Eq, hIdx4Eq]
  · rw [hIdx7Eq, hIdx6Eq, hIdx5Eq]
  · rw [hIdx7Eq, hIdx6Eq]
  · rw [hIdx7Eq]

theorem bec_snapshot_for_events_pruning_sound
    (snap : BecTrustSnapshot) (targetEvents : List SignedEvent)
    (hValid : ValidSnapshot snap) :
    ∀ ev ∈ targetEvents,
      authorizeEventWithTrustSnapshot (trustSnapshotForEvents snap targetEvents) ev =
        authorizeEventWithTrustSnapshot snap ev := by
  let init : DepClosure := {
    devices := [snap.rootAuthorDeviceId]
    channels := []
    messages := []
    eventChannels := []
    persons := []
    invites := [] }
  let d1 := targetEvents.foldl (fun acc e => collectDirectDeps e acc) init
  let d2 := expandPersonLinks snap.personDeviceLinks.length snap.personDeviceLinks d1
  let d3 := snap.messages.foldl (fun acc msg =>
    if acc.messages.contains msg.messageId then
      let c' := listInsertUnique msg.channelId acc.channels
      let devs' := match msg.authorDeviceId with | some a => listInsertUnique a acc.devices | none => acc.devices
      { acc with channels := c', devices := devs' }
    else acc) d2
  let d4 := snap.eventChannels.foldl (fun acc ec =>
    if acc.eventChannels.contains ec.eventId then
      { acc with channels := listInsertUnique ec.channelId acc.channels }
    else acc) d3
  have hd12 : DepSub d1 d2 := expandPersonLinks_mono snap.personDeviceLinks.length snap.personDeviceLinks d1
  have hd23 : DepSub d2 d3 := by
    let step3 : DepClosure → TrustSnapshotMessage → DepClosure := fun acc msg =>
      if acc.messages.contains msg.messageId then
        let c' := listInsertUnique msg.channelId acc.channels
        let devs' := match msg.authorDeviceId with | some a => listInsertUnique a acc.devices | none => acc.devices
        { acc with channels := c', devices := devs' }
      else acc
    have aux : ∀ (ms : List TrustSnapshotMessage) (acc : DepClosure), DepSub acc (ms.foldl step3 acc) := by
      intro ms
      induction ms with
      | nil => intro acc; exact DepSub.refl acc
      | cons m rest ih =>
          intro acc; dsimp only [List.foldl]
          by_cases hm : acc.messages.contains m.messageId = true
          · simp only [step3, hm, ite_true]
            refine DepSub.trans ?_ (ih _)
            refine ⟨?_, fun x hx => listInsertUnique_mono _ x _ hx, fun _ h => h, fun _ h => h, fun _ h => h, fun _ h => h⟩
            intro x hx
            cases hauth : m.authorDeviceId with
            | none => exact hx
            | some a => exact listInsertUnique_mono a x _ hx
          · simp only [step3, hm, Bool.false_eq_true, ite_false]
            exact ih acc
    exact aux snap.messages d2
  have hd34 : DepSub d3 d4 := by
    let step4 : DepClosure → TrustSnapshotEventChannel → DepClosure := fun acc ec =>
      if acc.eventChannels.contains ec.eventId then
        { acc with channels := listInsertUnique ec.channelId acc.channels }
      else acc
    have aux : ∀ (ecs : List TrustSnapshotEventChannel) (acc : DepClosure), DepSub acc (ecs.foldl step4 acc) := by
      intro ecs
      induction ecs with
      | nil => intro acc; exact DepSub.refl acc
      | cons ec rest ih =>
          intro acc; dsimp only [List.foldl]
          by_cases hec : acc.eventChannels.contains ec.eventId = true
          · simp only [step4, hec, ite_true]
            have hS : DepSub acc { acc with channels := listInsertUnique ec.channelId acc.channels } :=
              ⟨fun _ h => h, fun x hx => listInsertUnique_mono _ x _ hx, fun _ h => h, fun _ h => h, fun _ h => h, fun _ h => h⟩
            exact DepSub.trans hS (ih _)
          · simp only [step4, hec, Bool.false_eq_true, ite_false]
            exact ih acc
    exact aux snap.eventChannels d3
  have hd14 : DepSub d1 d4 := DepSub.trans hd12 (DepSub.trans hd23 hd34)
  have hd24 : DepSub d2 d4 := DepSub.trans hd23 hd34
  have hD2Persons : d4.persons = d2.persons := by
    have h4 : d4.persons = d3.persons := by
      let step4 : DepClosure → TrustSnapshotEventChannel → DepClosure := fun acc ec =>
        if acc.eventChannels.contains ec.eventId then
          { acc with channels := listInsertUnique ec.channelId acc.channels }
        else acc
      have aux : ∀ (ecs : List TrustSnapshotEventChannel) (acc : DepClosure), (ecs.foldl step4 acc).persons = acc.persons := by
        intro ecs
        induction ecs with
        | nil => intro acc; rfl
        | cons ec rest ih =>
            intro acc; dsimp only [List.foldl]
            by_cases hec : acc.eventChannels.contains ec.eventId = true
            · simp only [step4, hec, ite_true]; exact ih _
            · simp only [step4, hec, Bool.false_eq_true, ite_false]; exact ih acc
      exact aux snap.eventChannels d3
    have h3 : d3.persons = d2.persons := by
      let step3 : DepClosure → TrustSnapshotMessage → DepClosure := fun acc msg =>
        if acc.messages.contains msg.messageId then
          let c' := listInsertUnique msg.channelId acc.channels
          let devs' := match msg.authorDeviceId with | some a => listInsertUnique a acc.devices | none => acc.devices
          { acc with channels := c', devices := devs' }
        else acc
      have aux : ∀ (ms : List TrustSnapshotMessage) (acc : DepClosure), (ms.foldl step3 acc).persons = acc.persons := by
        intro ms
        induction ms with
        | nil => intro acc; rfl
        | cons m rest ih =>
            intro acc; dsimp only [List.foldl]
            by_cases hm : acc.messages.contains m.messageId = true
            · simp only [step3, hm, ite_true]; exact ih _
            · simp only [step3, hm, Bool.false_eq_true, ite_false]; exact ih acc
      exact aux snap.messages d2
    rw [h4, h3]
  have hD3Messages : ∀ x, d3.messages.contains x = d2.messages.contains x := by
    let step3 : DepClosure → TrustSnapshotMessage → DepClosure := fun acc msg =>
      if acc.messages.contains msg.messageId then
        let c' := listInsertUnique msg.channelId acc.channels
        let devs' := match msg.authorDeviceId with | some a => listInsertUnique a acc.devices | none => acc.devices
        { acc with channels := c', devices := devs' }
      else acc
    have aux : ∀ (ms : List TrustSnapshotMessage) (acc : DepClosure), (ms.foldl step3 acc).messages = acc.messages := by
      intro ms
      induction ms with
      | nil => intro acc; rfl
      | cons m rest ih =>
          intro acc; dsimp only [List.foldl]
          by_cases hm : acc.messages.contains m.messageId = true
          · simp only [step3, hm, ite_true]; exact ih _
          · simp only [step3, hm, Bool.false_eq_true, ite_false]; exact ih acc
    intro x; rw [aux snap.messages d2]
  have hD4EventChannels : d4.eventChannels = d3.eventChannels := by
    let step4 : DepClosure → TrustSnapshotEventChannel → DepClosure := fun acc ec =>
      if acc.eventChannels.contains ec.eventId then
        { acc with channels := listInsertUnique ec.channelId acc.channels }
      else acc
    have aux : ∀ (ecs : List TrustSnapshotEventChannel) (acc : DepClosure), (ecs.foldl step4 acc).eventChannels = acc.eventChannels := by
      intro ecs
      induction ecs with
      | nil => intro acc; rfl
      | cons ec rest ih =>
          intro acc; dsimp only [List.foldl]
          by_cases hec : acc.eventChannels.contains ec.eventId = true
          · simp only [step4, hec, ite_true]; exact ih _
          · simp only [step4, hec, Bool.false_eq_true, ite_false]; exact ih acc
    exact aux snap.eventChannels d3
  have hMsgDep : ∀ m ∈ snap.messages, d4.messages.contains m.messageId = true → d4.channels.contains m.channelId = true := by
    intro m hmMem hmIn
    let step3 : DepClosure → TrustSnapshotMessage → DepClosure := fun acc msg =>
      if acc.messages.contains msg.messageId then
        let c' := listInsertUnique msg.channelId acc.channels
        let devs' := match msg.authorDeviceId with | some a => listInsertUnique a acc.devices | none => acc.devices
        { acc with channels := c', devices := devs' }
      else acc
    have hMsgsEq : d4.messages = d2.messages := by
      have aux4 : d4.messages = d3.messages := by
        let step4 : DepClosure → TrustSnapshotEventChannel → DepClosure := fun acc ec =>
          if acc.eventChannels.contains ec.eventId then
            { acc with channels := listInsertUnique ec.channelId acc.channels }
          else acc
        have aux : ∀ (ecs : List TrustSnapshotEventChannel) (acc : DepClosure), (ecs.foldl step4 acc).messages = acc.messages := by
          intro ecs; induction ecs with | nil => intro acc; rfl | cons ec rest ih =>
            intro acc; dsimp only [List.foldl]
            by_cases hee : acc.eventChannels.contains ec.eventId = true
            · simp only [step4, hee, ite_true]; exact ih _
            · simp only [step4, hee, Bool.false_eq_true, ite_false]; exact ih acc
        exact aux snap.eventChannels d3
      have aux3 : d3.messages = d2.messages := by
        have aux : ∀ (ms : List TrustSnapshotMessage) (acc : DepClosure), (ms.foldl step3 acc).messages = acc.messages := by
          intro ms; induction ms with | nil => intro acc; rfl | cons m' rest ih =>
            intro acc; dsimp only [List.foldl]
            by_cases hmm : acc.messages.contains m'.messageId = true
            · simp only [step3, hmm, ite_true]; exact ih _
            · simp only [step3, hmm, Bool.false_eq_true, ite_false]; exact ih acc
        exact aux snap.messages d2
      rw [aux4, aux3]
    rw [hMsgsEq] at hmIn
    have hStep3Mono : ∀ (ms : List TrustSnapshotMessage) (acc : DepClosure), DepSub acc (ms.foldl step3 acc) := by
      intro ms; induction ms with | nil => intro acc; exact DepSub.refl acc | cons m' rest ih =>
        intro acc; dsimp only [List.foldl]
        by_cases hm' : acc.messages.contains m'.messageId = true
        · simp only [step3, hm', ite_true]
          refine DepSub.trans ?_ (ih _)
          refine ⟨?_, fun x hx => listInsertUnique_mono _ x _ hx, fun _ h => h, fun _ h => h, fun _ h => h, fun _ h => h⟩
          intro x hx
          cases hauth : m'.authorDeviceId with
          | none => exact hx
          | some a => exact listInsertUnique_mono a x _ hx
        · simp only [step3, hm', Bool.false_eq_true, ite_false]; exact ih acc
    have hStep3Chan : ∀ (ms : List TrustSnapshotMessage) (acc : DepClosure), d2.messages = acc.messages → m ∈ ms →
        (ms.foldl step3 acc).channels.contains m.channelId = true := by
      intro ms
      induction ms with
      | nil => intro acc _ hm'; cases hm'
      | cons m' rest ih =>
          intro acc hEq hm'
          simp only [List.mem_cons] at hm'
          dsimp only [List.foldl]
          have hNextEq : d2.messages = (step3 acc m').messages := by
            by_cases hmm : acc.messages.contains m'.messageId = true
            · simp only [step3, hmm, ite_true]; exact hEq
            · simp only [step3, hmm, Bool.false_eq_true, ite_false]; exact hEq
          rcases hm' with rfl | hrest
          · have hmm : acc.messages.contains m.messageId = true := by rw [← hEq]; exact hmIn
            simp only [step3, hmm, ite_true]
            exact (hStep3Mono rest _).2.1 m.channelId (listInsertUnique_self m.channelId acc.channels)
          · exact ih (step3 acc m') hNextEq hrest
    exact hd34.2.1 m.channelId (hStep3Chan snap.messages d2 rfl hmMem)
  have hEcDep : ∀ ec ∈ snap.eventChannels, d4.eventChannels.contains ec.eventId = true → d4.channels.contains ec.channelId = true := by
    intro ec hecMem hecIn
    rw [hD4EventChannels] at hecIn
    let step4 : DepClosure → TrustSnapshotEventChannel → DepClosure := fun acc e =>
      if acc.eventChannels.contains e.eventId then
        { acc with channels := listInsertUnique e.channelId acc.channels }
      else acc
    have hStep4Mono : ∀ (ecs : List TrustSnapshotEventChannel) (acc : DepClosure), DepSub acc (ecs.foldl step4 acc) := by
      intro ecs; induction ecs with | nil => intro acc; exact DepSub.refl acc | cons e' rest ih =>
        intro acc; dsimp only [List.foldl]
        by_cases he' : acc.eventChannels.contains e'.eventId = true
        · simp only [step4, he', ite_true]
          have hS : DepSub acc { acc with channels := listInsertUnique e'.channelId acc.channels } :=
            ⟨fun _ h => h, fun x hx => listInsertUnique_mono _ x _ hx, fun _ h => h, fun _ h => h, fun _ h => h, fun _ h => h⟩
          exact DepSub.trans hS (ih _)
        · simp only [step4, he', Bool.false_eq_true, ite_false]; exact ih acc
    have hStep4Chan : ∀ (ecs : List TrustSnapshotEventChannel) (acc : DepClosure), d3.eventChannels = acc.eventChannels → ec ∈ ecs →
        (ecs.foldl step4 acc).channels.contains ec.channelId = true := by
      intro ecs
      induction ecs with
      | nil => intro acc _ he'; cases he'
      | cons e' rest ih =>
          intro acc hEq he'
          simp only [List.mem_cons] at he'
          dsimp only [List.foldl]
          have hNextEq : d3.eventChannels = (step4 acc e').eventChannels := by
            by_cases hee : acc.eventChannels.contains e'.eventId = true
            · simp only [step4, hee, ite_true]; exact hEq
            · simp only [step4, hee, Bool.false_eq_true, ite_false]; exact hEq
          rcases he' with rfl | hrest
          · have hee : acc.eventChannels.contains ec.eventId = true := by rw [← hEq]; exact hecIn
            simp only [step4, hee, ite_true]
            exact (hStep4Mono rest _).2.1 ec.channelId (listInsertUnique_self ec.channelId acc.channels)
          · exact ih (step4 acc e') hNextEq hrest
    exact hStep4Chan snap.eventChannels d3 rfl hecMem
  have hPdlDep : ∀ l ∈ snap.personDeviceLinks,
      (d4.devices.contains l.deviceId || d4.persons.contains l.personId) = true →
      d4.devices.contains l.deviceId = true := by
    intro l hlMem hKeep
    rcases Bool.or_eq_true _ _ |>.mp hKeep with hDev | hPer
    · exact hDev
    · rw [hD2Persons] at hPer
      rcases expandPersonLinks_person_witness snap.personDeviceLinks.length snap.personDeviceLinks d1 l.personId hPer with hd1P | ⟨l', hl'Mem, hl'P, hl'Dev⟩
      · have hLenPos : snap.personDeviceLinks.length ≥ 1 := by
          cases hLs : snap.personDeviceLinks with
          | nil => rw [hLs] at hlMem; cases hlMem
          | cons _ _ => simp
        obtain ⟨k, hk⟩ := Nat.exists_eq_succ_of_ne_zero (Nat.ne_of_gt hLenPos)
        have hd2Dev : d2.devices.contains l.deviceId = true := by
          dsimp only [d2]
          rw [hk]
          exact (expandPersonLinks_mono k snap.personDeviceLinks _).1 l.deviceId
            (expandPersonLinks_step_devices_of_person snap.personDeviceLinks d1 l hlMem hd1P)
        exact hd24.1 l.deviceId hd2Dev
      · have hSame : l' = l := noDupList_map_mem_eq (·.personId) hValid.personLinksNoDupPerson hl'Mem hlMem hl'P
        subst hSame
        exact hd24.1 l'.deviceId hl'Dev
  let snapP : BecTrustSnapshot := trustSnapshotForEvents snap targetEvents
  have hSnapPDef : snapP = { snap with
      roles := snap.roles.filter (fun r => d4.devices.contains r.deviceId)
      channels := (snap.channels.filter (fun ch => d4.channels.contains ch.channelId)).map (fun ch =>
        { ch with memberDeviceIds := ch.memberDeviceIds.filter (fun dev => d4.devices.contains dev) })
      messages := snap.messages.filter (fun m => d4.messages.contains m.messageId)
      eventChannels := snap.eventChannels.filter (fun ec => d4.eventChannels.contains ec.eventId)
      personDeviceLinks := snap.personDeviceLinks.filter (fun l => d4.devices.contains l.deviceId || d4.persons.contains l.personId)
      invites := snap.invites.filter (fun inv => d4.invites.contains inv.inviteId)
      removedDeviceIds := snap.removedDeviceIds.filter (fun dev => d4.devices.contains dev) } := rfl
  have hValidP : ValidSnapshot snapP := {
    schemaValid := by rw [hSnapPDef]; exact hValid.schemaValid
    rolesNoRoot := by
      rw [hSnapPDef]; dsimp only
      apply assocContains_false_of_mem_not
      intro kv hkv heq
      rw [List.mem_map] at hkv
      rcases hkv with ⟨r, hr, hkvEq⟩
      rw [List.mem_filter] at hr
      have hm : (snap.rootAuthorDeviceId, r.role) ∈ snap.roles.map (fun r => (r.deviceId, r.role)) :=
        List.mem_map.mpr ⟨r, hr.1, by cases hkvEq; simp [← heq]⟩
      have hc := (assocContains_mem_fst snap.rootAuthorDeviceId _).mpr (List.mem_map.mpr ⟨_, hm, rfl⟩)
      rw [hValid.rolesNoRoot] at hc; cases hc
    rolesNoDup := by
      rw [hSnapPDef]; dsimp only
      exact noDupList_map_filter (·.deviceId) _ snap.roles hValid.rolesNoDup
    channelsNoDup := by
      rw [hSnapPDef]; dsimp only
      have hMapEq : ((snap.channels.filter (fun ch => d4.channels.contains ch.channelId)).map
          (fun ch => { ch with memberDeviceIds := ch.memberDeviceIds.filter (fun dev => d4.devices.contains dev) })).map (·.channelId) =
          (snap.channels.filter (fun ch => d4.channels.contains ch.channelId)).map (·.channelId) := by
        simp [List.map_map, Function.comp]
      rw [hMapEq]
      exact noDupList_map_filter (·.channelId) _ snap.channels hValid.channelsNoDup
    channelsMembersInRoles := by
      rw [hSnapPDef]; dsimp only
      intro ch hch d hd
      rw [List.mem_map] at hch
      rcases hch with ⟨ch0, hch0, rfl⟩
      rw [List.mem_filter] at hch0
      rw [List.mem_filter] at hd
      rcases hValid.channelsMembersInRoles ch0 hch0.1 d hd.1 with rfl | hInR
      · exact Or.inl rfl
      · right
        rw [assocContains_eq_true] at hInR ⊢
        rcases hInR with ⟨role, hrole⟩
        have hm := assocGet_some_mem hrole
        rw [List.mem_map] at hm
        rcases hm with ⟨r, hrMem, hrEq⟩
        have hdr : r.deviceId = d := by cases hrEq; rfl
        have hKeep : d4.devices.contains r.deviceId = true := by rw [hdr]; exact hd.2
        have hmP : (d, r.role) ∈ (snap.roles.filter (fun r => d4.devices.contains r.deviceId)).map (fun r => (r.deviceId, r.role)) :=
          List.mem_map.mpr ⟨r, List.mem_filter.mpr ⟨hrMem, hKeep⟩, by simp [hdr]⟩
        have hndP : NoDupKeys ((snap.roles.filter (fun r => d4.devices.contains r.deviceId)).map (fun r => (r.deviceId, r.role))) := by
          rw [noDupKeys_iff_noDupList]
          simpa [List.map_map, Function.comp] using noDupList_map_filter (·.deviceId) _ snap.roles hValid.rolesNoDup
        exact ⟨r.role, assocGet_eq_some_of_noDupKeys hndP hmP⟩
    personLinksNoDupDev := by
      rw [hSnapPDef]; dsimp only
      exact noDupList_map_filter (·.deviceId) _ snap.personDeviceLinks hValid.personLinksNoDupDev
    personLinksNoDupPerson := by
      rw [hSnapPDef]; dsimp only
      exact noDupList_map_filter (·.personId) _ snap.personDeviceLinks hValid.personLinksNoDupPerson
    personLinksInRoles := by
      rw [hSnapPDef]; dsimp only
      intro l hl
      rw [List.mem_filter] at hl
      have hlDev := hPdlDep l hl.1 hl.2
      rcases hValid.personLinksInRoles l hl.1 with hRoot | hInR
      · exact Or.inl hRoot
      · right
        rw [assocContains_eq_true] at hInR ⊢
        rcases hInR with ⟨role, hrole⟩
        have hm := assocGet_some_mem hrole
        rw [List.mem_map] at hm
        rcases hm with ⟨r, hrMem, hrEq⟩
        have hdr : r.deviceId = l.deviceId := (Prod.ext_iff.mp hrEq).1
        have hKeep : d4.devices.contains r.deviceId = true := by rw [hdr]; exact hlDev
        have hmP : (l.deviceId, r.role) ∈ (snap.roles.filter (fun r => d4.devices.contains r.deviceId)).map (fun r => (r.deviceId, r.role)) :=
          List.mem_map.mpr ⟨r, List.mem_filter.mpr ⟨hrMem, hKeep⟩, by simp [hdr]⟩
        have hndP : NoDupKeys ((snap.roles.filter (fun r => d4.devices.contains r.deviceId)).map (fun r => (r.deviceId, r.role))) := by
          rw [noDupKeys_iff_noDupList]
          simpa [List.map_map, Function.comp] using noDupList_map_filter (·.deviceId) _ snap.roles hValid.rolesNoDup
        exact ⟨r.role, assocGet_eq_some_of_noDupKeys hndP hmP⟩
    messagesNoDup := by
      rw [hSnapPDef]; dsimp only
      exact noDupList_map_filter (·.messageId) _ snap.messages hValid.messagesNoDup
    messagesChannelsExist := by
      rw [hSnapPDef]; dsimp only
      intro m hm
      rw [List.mem_filter] at hm
      have hChIn := hMsgDep m hm.1 hm.2
      have hany := hValid.messagesChannelsExist m hm.1
      rw [List.any_eq_true] at hany ⊢
      rcases hany with ⟨ch, hchMem, hchEq⟩
      have hCid : ch.channelId = m.channelId := eq_of_beq hchEq
      refine ⟨{ ch with memberDeviceIds := ch.memberDeviceIds.filter (fun dev => d4.devices.contains dev) }, ?_, hchEq⟩
      exact List.mem_map.mpr ⟨ch, List.mem_filter.mpr ⟨hchMem, by rw [hCid]; exact hChIn⟩, rfl⟩
    eventChannelsNoDup := by
      rw [hSnapPDef]; dsimp only
      exact noDupList_map_filter (·.eventId) _ snap.eventChannels hValid.eventChannelsNoDup
    eventChannelsExist := by
      rw [hSnapPDef]; dsimp only
      intro ec hec
      rw [List.mem_filter] at hec
      have hChIn := hEcDep ec hec.1 hec.2
      have hany := hValid.eventChannelsExist ec hec.1
      rw [List.any_eq_true] at hany ⊢
      rcases hany with ⟨ch, hchMem, hchEq⟩
      have hCid : ch.channelId = ec.channelId := eq_of_beq hchEq
      refine ⟨{ ch with memberDeviceIds := ch.memberDeviceIds.filter (fun dev => d4.devices.contains dev) }, ?_, hchEq⟩
      exact List.mem_map.mpr ⟨ch, List.mem_filter.mpr ⟨hchMem, by rw [hCid]; exact hChIn⟩, rfl⟩
    invitesNoDup := by
      rw [hSnapPDef]; dsimp only
      exact noDupList_map_filter (·.inviteId) _ snap.invites hValid.invitesNoDup
    invitesBounds := by
      rw [hSnapPDef]; dsimp only
      intro inv hinv
      rw [List.mem_filter] at hinv
      exact hValid.invitesBounds inv hinv.1
    removedNoDup := by
      rw [hSnapPDef]; dsimp only
      exact noDupList_filter _ snap.removedDeviceIds hValid.removedNoDup
    removedNotInRoles := by
      rw [hSnapPDef]; dsimp only
      intro d hd
      rw [List.mem_filter] at hd
      have hnr := hValid.removedNotInRoles d hd.1
      refine ⟨hnr.1, ?_⟩
      apply assocContains_false_of_mem_not
      intro kv hkv heq
      rw [List.mem_map] at hkv
      rcases hkv with ⟨r, hr, hkvEq⟩
      rw [List.mem_filter] at hr
      have hm : (d, r.role) ∈ snap.roles.map (fun r => (r.deviceId, r.role)) :=
        List.mem_map.mpr ⟨r, hr.1, by cases hkvEq; simp [← heq]⟩
      have hc := (assocContains_mem_fst d _).mpr (List.mem_map.mpr ⟨_, hm, rfl⟩)
      rw [hnr.2] at hc; cases hc
  }
  rcases fromTrustSnapshot_of_ValidSnapshot snap hValid with
    ⟨idx, hFrom, hWs, hSeen, hRDev, hREid, hRoles, hChans, hPdls, hMsgs, hEcs, hInvs, hRems⟩
  rcases fromTrustSnapshot_of_ValidSnapshot snapP hValidP with
    ⟨idxP, hFromP, hWsP, hSeenP, hRDevP, hREidP, hRolesP, hChansP, hPdlsP, hMsgsP, hEcsP, hInvsP, hRemsP⟩
  -- Lookup agreement on all dependencies in `d4`
  have hRoleAgree : ∀ d, d4.devices.contains d = true → assocGet d idxP.roles = assocGet d idx.roles := by
    intro d hd
    rw [hRolesP, hRoles, hSnapPDef]
    dsimp only
    by_cases hdr : d = snap.rootAuthorDeviceId
    · subst hdr; simp [assocGet]
    · simp only [assocGet, beq_false_of_ne hdr, Bool.false_eq_true, ite_false]
      have hnd : NoDupKeys (snap.roles.map (fun r => (r.deviceId, r.role))) := by
        rw [noDupKeys_iff_noDupList]
        simpa [List.map_map, Function.comp] using hValid.rolesNoDup
      have hndP : NoDupKeys ((snap.roles.filter (fun r => d4.devices.contains r.deviceId)).map (fun r => (r.deviceId, r.role))) := by
        rw [noDupKeys_iff_noDupList]
        simpa [List.map_map, Function.comp] using noDupList_map_filter (·.deviceId) _ snap.roles hValid.rolesNoDup
      cases hg : assocGet d (snap.roles.map (fun r => (r.deviceId, r.role))) with
      | some role =>
          have hm := assocGet_some_mem hg
          rw [List.mem_map] at hm
          rcases hm with ⟨r, hrMem, hrEq⟩
          have hrd : r.deviceId = d := by cases hrEq; rfl
          have hmP : (d, role) ∈ (snap.roles.filter (fun r => d4.devices.contains r.deviceId)).map (fun r => (r.deviceId, r.role)) :=
            List.mem_map.mpr ⟨r, List.mem_filter.mpr ⟨hrMem, by rw [hrd]; exact hd⟩, hrEq⟩
          exact assocGet_eq_some_of_noDupKeys hndP hmP
      | none =>
          cases hgP : assocGet d ((snap.roles.filter (fun r => d4.devices.contains r.deviceId)).map (fun r => (r.deviceId, r.role))) with
          | none => rfl
          | some role =>
              have hmP := assocGet_some_mem hgP
              rw [List.mem_map] at hmP
              rcases hmP with ⟨r, hrMem, hrEq⟩
              rw [List.mem_filter] at hrMem
              have hm : (d, role) ∈ snap.roles.map (fun r => (r.deviceId, r.role)) :=
                List.mem_map.mpr ⟨r, hrMem.1, hrEq⟩
              rw [assocGet_eq_some_of_noDupKeys hnd hm] at hg
              cases hg
  have hChanAgree : ∀ cid, d4.channels.contains cid = true →
      (match assocGet cid idxP.channels, assocGet cid idx.channels with
       | none, none => True
       | some chP, some ch =>
           chP.isPrivate = ch.isPrivate ∧
           chP.creatorDeviceId = ch.creatorDeviceId ∧
           ∀ d, d4.devices.contains d = true → chP.members.contains d = ch.members.contains d
       | _, _ => False) := by
    intro cid hcid
    rw [hChansP, hChans, hSnapPDef]
    dsimp only
    have hnd : NoDupKeys (snap.channels.map (fun ch => (ch.channelId, ({ isPrivate := ch.isPrivate, creatorDeviceId := ch.creatorDeviceId, members := ch.memberDeviceIds } : ChannelAccess)))) := by
      rw [noDupKeys_iff_noDupList]
      simpa [List.map_map, Function.comp] using hValid.channelsNoDup
    have hndP : NoDupKeys (((snap.channels.filter (fun ch => d4.channels.contains ch.channelId)).map (fun ch => { ch with memberDeviceIds := ch.memberDeviceIds.filter (fun dev => d4.devices.contains dev) })).map
        (fun ch => (ch.channelId, ({ isPrivate := ch.isPrivate, creatorDeviceId := ch.creatorDeviceId, members := ch.memberDeviceIds } : ChannelAccess)))) := by
      rw [noDupKeys_iff_noDupList]
      simpa [List.map_map, Function.comp] using noDupList_map_filter (·.channelId) _ snap.channels hValid.channelsNoDup
    cases hg : assocGet cid (snap.channels.map (fun ch => (ch.channelId, ({ isPrivate := ch.isPrivate, creatorDeviceId := ch.creatorDeviceId, members := ch.memberDeviceIds } : ChannelAccess)))) with
    | some ch =>
        have hm := assocGet_some_mem hg
        rw [List.mem_map] at hm
        rcases hm with ⟨c0, hc0Mem, hc0Eq⟩
        have hcid0 : c0.channelId = cid := (Prod.ext_iff.mp hc0Eq).1
        have hmemP : (cid, ({ isPrivate := c0.isPrivate, creatorDeviceId := c0.creatorDeviceId, members := c0.memberDeviceIds.filter (fun dev => d4.devices.contains dev) } : ChannelAccess)) ∈
            ((snap.channels.filter (fun ch => d4.channels.contains ch.channelId)).map (fun ch => { ch with memberDeviceIds := ch.memberDeviceIds.filter (fun dev => d4.devices.contains dev) })).map
              (fun ch => (ch.channelId, ({ isPrivate := ch.isPrivate, creatorDeviceId := ch.creatorDeviceId, members := ch.memberDeviceIds } : ChannelAccess))) := by
          refine List.mem_map.mpr ⟨{ c0 with memberDeviceIds := c0.memberDeviceIds.filter (fun dev => d4.devices.contains dev) }, ?_, by simp [hcid0]⟩
          exact List.mem_map.mpr ⟨c0, List.mem_filter.mpr ⟨hc0Mem, by rw [hcid0]; exact hcid⟩, rfl⟩
        rw [assocGet_eq_some_of_noDupKeys hndP hmemP]
        have hchFields : ch = { isPrivate := c0.isPrivate, creatorDeviceId := c0.creatorDeviceId, members := c0.memberDeviceIds } :=
          (Prod.ext_iff.mp hc0Eq).2.symm
        subst hchFields
        refine ⟨rfl, rfl, fun d hd => ?_⟩
        apply Bool.eq_iff_iff.mpr
        have hdMem : d ∈ d4.devices := (list_contains_eq_true _ _).mp hd
        simp only [list_contains_eq_true, List.mem_filter]
        constructor
        · intro h; exact h.1
        · intro h; exact ⟨h, hdMem⟩
    | none =>
        cases hgP : assocGet cid (((snap.channels.filter (fun ch => d4.channels.contains ch.channelId)).map (fun ch => { ch with memberDeviceIds := ch.memberDeviceIds.filter (fun dev => d4.devices.contains dev) })).map
            (fun ch => (ch.channelId, ({ isPrivate := ch.isPrivate, creatorDeviceId := ch.creatorDeviceId, members := ch.memberDeviceIds } : ChannelAccess)))) with
        | none => trivial
        | some chP =>
            have hmP := assocGet_some_mem hgP
            rw [List.mem_map] at hmP
            rcases hmP with ⟨c1, hc1Mem, hc1Eq⟩
            rw [List.mem_map] at hc1Mem
            rcases hc1Mem with ⟨c0, hc0Mem, hc0Eq'⟩
            rw [List.mem_filter] at hc0Mem
            have hcid0 : c0.channelId = cid := by
              have h1 := (Prod.ext_iff.mp hc1Eq).1
              have h2 : c0.channelId = c1.channelId := congrArg (·.channelId) hc0Eq'
              exact h2.trans h1
            have hm : (cid, ({ isPrivate := c0.isPrivate, creatorDeviceId := c0.creatorDeviceId, members := c0.memberDeviceIds } : ChannelAccess)) ∈
                snap.channels.map (fun ch => (ch.channelId, ({ isPrivate := ch.isPrivate, creatorDeviceId := ch.creatorDeviceId, members := ch.memberDeviceIds } : ChannelAccess))) :=
              List.mem_map.mpr ⟨c0, hc0Mem.1, by simp [hcid0]⟩
            rw [assocGet_eq_some_of_noDupKeys hnd hm] at hg
            cases hg
  have hMsgAgree : ∀ mid, d4.messages.contains mid = true → assocGet mid idxP.messages = assocGet mid idx.messages := by
    intro mid hmid
    rw [hMsgsP, hMsgs, hSnapPDef]
    dsimp only
    have hnd : NoDupKeys (snap.messages.map (fun m => (m.messageId, ({ channelId := m.channelId, authorDeviceId := m.authorDeviceId } : MessageAccess)))) := by
      rw [noDupKeys_iff_noDupList]
      simpa [List.map_map, Function.comp] using hValid.messagesNoDup
    have hndP : NoDupKeys ((snap.messages.filter (fun m => d4.messages.contains m.messageId)).map (fun m => (m.messageId, ({ channelId := m.channelId, authorDeviceId := m.authorDeviceId } : MessageAccess)))) := by
      rw [noDupKeys_iff_noDupList]
      simpa [List.map_map, Function.comp] using noDupList_map_filter (·.messageId) _ snap.messages hValid.messagesNoDup
    cases hg : assocGet mid (snap.messages.map (fun m => (m.messageId, ({ channelId := m.channelId, authorDeviceId := m.authorDeviceId } : MessageAccess)))) with
    | some msg =>
        have hm := assocGet_some_mem hg
        rw [List.mem_map] at hm
        rcases hm with ⟨m0, hm0Mem, hm0Eq⟩
        have hmid0 : m0.messageId = mid := (Prod.ext_iff.mp hm0Eq).1
        have hmP : (mid, msg) ∈ (snap.messages.filter (fun m => d4.messages.contains m.messageId)).map (fun m => (m.messageId, ({ channelId := m.channelId, authorDeviceId := m.authorDeviceId } : MessageAccess))) :=
          List.mem_map.mpr ⟨m0, List.mem_filter.mpr ⟨hm0Mem, by rw [hmid0]; exact hmid⟩, hm0Eq⟩
        exact assocGet_eq_some_of_noDupKeys hndP hmP
    | none =>
        cases hgP : assocGet mid ((snap.messages.filter (fun m => d4.messages.contains m.messageId)).map (fun m => (m.messageId, ({ channelId := m.channelId, authorDeviceId := m.authorDeviceId } : MessageAccess)))) with
        | none => rfl
        | some msg =>
            have hmP := assocGet_some_mem hgP
            rw [List.mem_map] at hmP
            rcases hmP with ⟨m0, hm0Mem, hm0Eq⟩
            rw [List.mem_filter] at hm0Mem
            have hm : (mid, msg) ∈ snap.messages.map (fun m => (m.messageId, ({ channelId := m.channelId, authorDeviceId := m.authorDeviceId } : MessageAccess))) :=
              List.mem_map.mpr ⟨m0, hm0Mem.1, hm0Eq⟩
            rw [assocGet_eq_some_of_noDupKeys hnd hm] at hg
            cases hg
  have hEcAgree : ∀ eid, d4.eventChannels.contains eid = true → assocGet eid idxP.eventChannels = assocGet eid idx.eventChannels := by
    intro eid heid
    rw [hEcsP, hEcs, hSnapPDef]
    dsimp only
    have hnd : NoDupKeys (snap.eventChannels.map (fun ec => (ec.eventId, ec.channelId))) := by
      rw [noDupKeys_iff_noDupList]
      simpa [List.map_map, Function.comp] using hValid.eventChannelsNoDup
    have hndP : NoDupKeys ((snap.eventChannels.filter (fun ec => d4.eventChannels.contains ec.eventId)).map (fun ec => (ec.eventId, ec.channelId))) := by
      rw [noDupKeys_iff_noDupList]
      simpa [List.map_map, Function.comp] using noDupList_map_filter (·.eventId) _ snap.eventChannels hValid.eventChannelsNoDup
    cases hg : assocGet eid (snap.eventChannels.map (fun ec => (ec.eventId, ec.channelId))) with
    | some cid =>
        have hm := assocGet_some_mem hg
        rw [List.mem_map] at hm
        rcases hm with ⟨e0, he0Mem, he0Eq⟩
        have heid0 : e0.eventId = eid := (Prod.ext_iff.mp he0Eq).1
        have hmP : (eid, cid) ∈ (snap.eventChannels.filter (fun ec => d4.eventChannels.contains ec.eventId)).map (fun ec => (ec.eventId, ec.channelId)) :=
          List.mem_map.mpr ⟨e0, List.mem_filter.mpr ⟨he0Mem, by rw [heid0]; exact heid⟩, he0Eq⟩
        exact assocGet_eq_some_of_noDupKeys hndP hmP
    | none =>
        cases hgP : assocGet eid ((snap.eventChannels.filter (fun ec => d4.eventChannels.contains ec.eventId)).map (fun ec => (ec.eventId, ec.channelId))) with
        | none => rfl
        | some cid =>
            have hmP := assocGet_some_mem hgP
            rw [List.mem_map] at hmP
            rcases hmP with ⟨e0, he0Mem, he0Eq⟩
            rw [List.mem_filter] at he0Mem
            have hm : (eid, cid) ∈ snap.eventChannels.map (fun ec => (ec.eventId, ec.channelId)) :=
              List.mem_map.mpr ⟨e0, he0Mem.1, he0Eq⟩
            rw [assocGet_eq_some_of_noDupKeys hnd hm] at hg
            cases hg
  have hInvAgree : ∀ iid, d4.invites.contains iid = true → assocGet iid idxP.invites = assocGet iid idx.invites := by
    intro iid hiid
    rw [hInvsP, hInvs, hSnapPDef]
    dsimp only
    let toPair : BecTrustSnapshotInvite → InviteId × BecInviteAccess := fun inv => (inv.inviteId, BecInviteAccess.mk inv.maxClaims inv.claimCount inv.revoked inv.inviteeDeviceId inv.claimedDeviceIds inv.claimedRequestIds)
    have hnd : NoDupKeys (snap.invites.map toPair) := by
      rw [noDupKeys_iff_noDupList]
      simpa [toPair, List.map_map, Function.comp] using hValid.invitesNoDup
    have hndP : NoDupKeys ((snap.invites.filter (fun inv => d4.invites.contains inv.inviteId)).map toPair) := by
      rw [noDupKeys_iff_noDupList]
      simpa [toPair, List.map_map, Function.comp] using noDupList_map_filter (·.inviteId) _ snap.invites hValid.invitesNoDup
    cases hg : assocGet iid (snap.invites.map toPair) with
    | some inv =>
        have hm := assocGet_some_mem hg
        rw [List.mem_map] at hm
        rcases hm with ⟨i0, hi0Mem, hi0Eq⟩
        have hiid0 : i0.inviteId = iid := by cases hi0Eq; rfl
        have hmP : (iid, inv) ∈ (snap.invites.filter (fun inv => d4.invites.contains inv.inviteId)).map toPair :=
          List.mem_map.mpr ⟨i0, List.mem_filter.mpr ⟨hi0Mem, by rw [hiid0]; exact hiid⟩, hi0Eq⟩
        exact assocGet_eq_some_of_noDupKeys hndP hmP
    | none =>
        cases hgP : assocGet iid ((snap.invites.filter (fun inv => d4.invites.contains inv.inviteId)).map toPair) with
        | none => rfl
        | some inv =>
            have hmP := assocGet_some_mem hgP
            rw [List.mem_map] at hmP
            rcases hmP with ⟨i0, hi0Mem, hi0Eq⟩
            rw [List.mem_filter] at hi0Mem
            have hm : (iid, inv) ∈ snap.invites.map toPair := List.mem_map.mpr ⟨i0, hi0Mem.1, hi0Eq⟩
            rw [assocGet_eq_some_of_noDupKeys hnd hm] at hg
            cases hg
  have hPdlAgree : ∀ d, d4.devices.contains d = true → assocGet d idxP.personLinks = assocGet d idx.personLinks := by
    intro d hd
    rw [hPdlsP, hPdls, hSnapPDef]
    dsimp only
    have hnd : NoDupKeys (snap.personDeviceLinks.map (fun l => (l.deviceId, l.personId))) := by
      rw [noDupKeys_iff_noDupList]
      simpa [List.map_map, Function.comp] using hValid.personLinksNoDupDev
    have hndP : NoDupKeys ((snap.personDeviceLinks.filter (fun l => d4.devices.contains l.deviceId || d4.persons.contains l.personId)).map (fun l => (l.deviceId, l.personId))) := by
      rw [noDupKeys_iff_noDupList]
      simpa [List.map_map, Function.comp] using noDupList_map_filter (·.deviceId) _ snap.personDeviceLinks hValid.personLinksNoDupDev
    cases hg : assocGet d (snap.personDeviceLinks.map (fun l => (l.deviceId, l.personId))) with
    | some pid =>
        have hm := assocGet_some_mem hg
        rw [List.mem_map] at hm
        rcases hm with ⟨l0, hl0Mem, hl0Eq⟩
        have hd0 : l0.deviceId = d := (Prod.ext_iff.mp hl0Eq).1
        have hKeep : (d4.devices.contains l0.deviceId || d4.persons.contains l0.personId) = true := by
          rw [hd0, hd, Bool.true_or]
        have hmP : (d, pid) ∈ (snap.personDeviceLinks.filter (fun l => d4.devices.contains l.deviceId || d4.persons.contains l.personId)).map (fun l => (l.deviceId, l.personId)) :=
          List.mem_map.mpr ⟨l0, List.mem_filter.mpr ⟨hl0Mem, hKeep⟩, hl0Eq⟩
        exact assocGet_eq_some_of_noDupKeys hndP hmP
    | none =>
        cases hgP : assocGet d ((snap.personDeviceLinks.filter (fun l => d4.devices.contains l.deviceId || d4.persons.contains l.personId)).map (fun l => (l.deviceId, l.personId))) with
        | none => rfl
        | some pid =>
            have hmP := assocGet_some_mem hgP
            rw [List.mem_map] at hmP
            rcases hmP with ⟨l0, hl0Mem, hl0Eq⟩
            rw [List.mem_filter] at hl0Mem
            have hm : (d, pid) ∈ snap.personDeviceLinks.map (fun l => (l.deviceId, l.personId)) :=
              List.mem_map.mpr ⟨l0, hl0Mem.1, hl0Eq⟩
            rw [assocGet_eq_some_of_noDupKeys hnd hm] at hg
            cases hg
  have hPdlFindAgree : ∀ p, d4.persons.contains p = true →
      findLinkedDeviceForPerson p idxP.personLinks = findLinkedDeviceForPerson p idx.personLinks := by
    intro p hp
    rw [hPdlsP, hPdls, hSnapPDef]
    dsimp only
    have aux : ∀ (ls : List TrustSnapshotPersonDeviceLink),
        findLinkedDeviceForPerson p ((ls.filter (fun l => d4.devices.contains l.deviceId || d4.persons.contains l.personId)).map (fun l => (l.deviceId, l.personId))) =
        findLinkedDeviceForPerson p (ls.map (fun l => (l.deviceId, l.personId))) := by
      intro ls
      induction ls with
      | nil => rfl
      | cons l rest ih =>
          rw [List.filter_cons]
          by_cases hpEq : (l.personId == p) = true
          · have hp' : l.personId = p := eq_of_beq hpEq
            have hKeep : (d4.devices.contains l.deviceId || d4.persons.contains l.personId) = true := by
              rw [hp', hp, Bool.or_true]
            rw [if_pos hKeep, List.map_cons, List.map_cons]
            simp only [findLinkedDeviceForPerson, hpEq, ↓reduceIte]
          · cases hKeep : (d4.devices.contains l.deviceId || d4.persons.contains l.personId) with
            | true =>
                rw [if_pos rfl, List.map_cons, List.map_cons]
                simp only [findLinkedDeviceForPerson, hpEq, Bool.false_eq_true, ↓reduceIte, ih]
            | false =>
                rw [if_neg (by simp [hKeep]), List.map_cons]
                simp only [findLinkedDeviceForPerson, hpEq, Bool.false_eq_true, ↓reduceIte, ih]
    exact aux snap.personDeviceLinks
  -- Direct deps of any `ev ∈ targetEvents` sit inside `d1`, hence inside `d4`
  have hEvSubD1 : ∀ ev ∈ targetEvents, DepSub (collectDirectDeps ev init) d1 := by
    intro ev hev
    have aux : ∀ (es : List SignedEvent) (acc : DepClosure),
        acc.devices.contains snap.rootAuthorDeviceId = true →
        ev ∈ es → DepSub (collectDirectDeps ev init) (es.foldl (fun a e => collectDirectDeps e a) acc) := by
      have hFoldMono : ∀ (es' : List SignedEvent) (a : DepClosure), DepSub a (es'.foldl (fun x e => collectDirectDeps e x) a) := by
        intro es'; induction es' with
        | nil => intro a; exact DepSub.refl a
        | cons e' rest ih => intro a; exact DepSub.trans (collectDirectDeps_mono e' a) (ih _)
      have hColMono : ∀ a b, DepSub a b → DepSub (collectDirectDeps ev a) (collectDirectDeps ev b) := by
        intro a b hab
        have hBase : DepSub
            (DepClosure.mk (listInsertUnique ev.authorDeviceId a.devices)
              (match ev.channelId with | some cid => listInsertUnique cid a.channels | none => a.channels)
              a.messages a.eventChannels a.persons a.invites)
            (DepClosure.mk (listInsertUnique ev.authorDeviceId b.devices)
              (match ev.channelId with | some cid => listInsertUnique cid b.channels | none => b.channels)
              b.messages b.eventChannels b.persons b.invites) := by
          refine ⟨?_, ?_, hab.2.2.1, hab.2.2.2.1, hab.2.2.2.2.1, hab.2.2.2.2.2⟩ <;> dsimp only
          · intro x hx; rcases (listInsertUnique_mem _ x _).mp hx with rfl | hx'
            · exact listInsertUnique_self _ _
            · exact listInsertUnique_mono _ x _ (hab.1 x hx')
          · intro x hx
            cases hec : ev.channelId with
            | none =>
                simp only [hec] at hx ⊢
                exact hab.2.1 x hx
            | some cid =>
                simp only [hec] at hx ⊢
                rcases (listInsertUnique_mem cid x a.channels).mp hx with hEq | hx'
                · rw [hEq]; exact listInsertUnique_self cid b.channels
                · exact listInsertUnique_mono cid x b.channels (hab.2.1 x hx')
        have hInsMono : ∀ (u : String) (s1 s2 : List String),
            (∀ x, s1.contains x = true → s2.contains x = true) →
            (∀ x, (listInsertUnique u s1).contains x = true → (listInsertUnique u s2).contains x = true) := by
          intro u s1 s2 hs x hx
          rcases (listInsertUnique_mem u x s1).mp hx with hEq | hx'
          · rw [hEq]; exact listInsertUnique_self u s2
          · exact listInsertUnique_mono u x s2 (hs x hx')
        have hFoldInsMono : ∀ (us s1 s2 : List String),
            (∀ x, s1.contains x = true → s2.contains x = true) →
            (∀ x, (us.foldl (fun acc x => listInsertUnique x acc) s1).contains x = true →
                  (us.foldl (fun acc x => listInsertUnique x acc) s2).contains x = true) := by
          intro us; induction us with
          | nil => intro s1 s2 hs; exact hs
          | cons u rest ih =>
              intro s1 s2 hs; exact ih _ _ (hInsMono u s1 s2 hs)
        cases hB : ev.body with
        | ContentKeyEpochPublished scope _ =>
            cases scope <;> simp only [collectDirectDeps, hB] <;>
            refine ⟨hBase.1, ?_, hBase.2.2.1, hBase.2.2.2.1, hBase.2.2.2.2.1, hBase.2.2.2.2.2⟩
            · exact hBase.2.1
            · exact hInsMono _ _ _ hBase.2.1
        | _ =>
            simp only [collectDirectDeps, hB] <;>
            refine ⟨?_, ?_, ?_, ?_, ?_, ?_⟩ <;>
            first
            | exact hBase.1 | exact hBase.2.1 | exact hBase.2.2.1
            | exact hBase.2.2.2.1 | exact hBase.2.2.2.2.1 | exact hBase.2.2.2.2.2
            | exact hInsMono _ _ _ hBase.1 | exact hInsMono _ _ _ hBase.2.1
            | exact hInsMono _ _ _ hBase.2.2.1 | exact hInsMono _ _ _ hBase.2.2.2.1
            | exact hInsMono _ _ _ hBase.2.2.2.2.1 | exact hInsMono _ _ _ hBase.2.2.2.2.2
            | exact hFoldInsMono _ _ _ hBase.1
            | exact hInsMono _ _ _ (hInsMono _ _ _ hBase.2.2.1)
      have hInitSub : ∀ a, a.devices.contains snap.rootAuthorDeviceId = true → DepSub init a := by
        intro a ha; refine ⟨?_, fun _ h => by simp [init] at h, fun _ h => by simp [init] at h,
          fun _ h => by simp [init] at h, fun _ h => by simp [init] at h, fun _ h => by simp [init] at h⟩
        intro x hx
        rw [list_contains_eq_true] at hx
        dsimp only [init] at hx
        rw [List.mem_singleton.mp hx]
        exact ha
      intro es
      induction es with
      | nil => intro acc _ hm; cases hm
      | cons e rest ih =>
          intro acc hAccRoot hm
          dsimp only [List.foldl]
          rcases List.mem_cons.mp hm with rfl | hrest
          · exact DepSub.trans (hColMono init acc (hInitSub acc hAccRoot)) (hFoldMono rest _)
          · exact ih (collectDirectDeps e acc) ((collectDirectDeps_mono e acc).1 _ hAccRoot) hrest
    exact aux targetEvents init (by rw [list_contains_eq_true]; exact List.mem_singleton.mpr rfl) hev
  intro ev hev
  have hdEv4 : DepSub (collectDirectDeps ev init) d4 := DepSub.trans (hEvSubD1 ev hev) hd14
  have hAuthorDev : d4.devices.contains ev.authorDeviceId = true := by
    apply hdEv4.1
    cases hBody : ev.body with
    | ContentKeyEpochPublished scope _ =>
        cases scope <;> simp only [collectDirectDeps, hBody] <;> exact listInsertUnique_self _ _
    | _ =>
        simp only [collectDirectDeps, hBody] <;>
        first
        | exact listInsertUnique_mono _ _ _ (listInsertUnique_self _ _)
        | exact foldl_listInsertUnique_mono _ _ _ (listInsertUnique_self _ _)
        | exact listInsertUnique_self _ _
  have hOuterChan : ∀ cid, ev.channelId = some cid → d4.channels.contains cid = true := by
    intro cid hcid
    apply hdEv4.2.1
    cases hBody : ev.body with
    | ContentKeyEpochPublished scope _ =>
        cases scope <;> simp only [collectDirectDeps, hBody, hcid] <;>
        first
        | exact listInsertUnique_mono _ _ _ (listInsertUnique_self _ _)
        | exact listInsertUnique_self _ _
    | _ =>
        simp only [collectDirectDeps, hBody, hcid] <;>
        first
        | exact listInsertUnique_mono _ _ _ (listInsertUnique_self _ _)
        | exact listInsertUnique_self _ _
  have hReqAuthor : requireRootedMember idxP ev.authorDeviceId = requireRootedMember idx ev.authorDeviceId := by
    simp only [requireRootedMember, hSeenP, hSeen, roleFor, hRoleAgree ev.authorDeviceId hAuthorDev]
  have hReqDev : ∀ d, d4.devices.contains d = true → requireRootedMember idxP d = requireRootedMember idx d := by
    intro d hd
    simp only [requireRootedMember, hSeenP, hSeen, roleFor, hRoleAgree d hd]
  have hChanAcc : ∀ cid d, d4.channels.contains cid = true → d4.devices.contains d = true →
      requireChannelAccess idxP cid d = requireChannelAccess idx cid d := by
    intro cid d hcid hd
    have hCA := hChanAgree cid hcid
    simp only [requireChannelAccess]
    cases hgP : assocGet cid idxP.channels <;> cases hg : assocGet cid idx.channels <;> simp only [hgP, hg] at hCA
    · rfl
    · rcases hCA with ⟨hp, _, hm⟩
      dsimp only
      rw [hp, hm d hd]
  have hChanGrant : ∀ cid d r, d4.channels.contains cid = true →
      requireChannelMemberGrant idxP cid d r = requireChannelMemberGrant idx cid d r := by
    intro cid d r hcid
    have hCA := hChanAgree cid hcid
    simp only [requireChannelMemberGrant]
    cases hgP : assocGet cid idxP.channels <;> cases hg : assocGet cid idx.channels <;> simp only [hgP, hg] at hCA
    · rfl
    · rcases hCA with ⟨hp, hc, _⟩
      dsimp only
      rw [hp, hc]
  have hNewChan : ∀ cid, d4.channels.contains cid = true →
      requireNewChannelId idxP cid = requireNewChannelId idx cid := by
    intro cid hcid
    have hCA := hChanAgree cid hcid
    have hCont : assocContains cid idxP.channels = assocContains cid idx.channels := by
      cases hgP : assocGet cid idxP.channels <;> cases hg : assocGet cid idx.channels <;> simp only [hgP, hg] at hCA
      · simp [assocContains, hgP, hg]
      · simp [assocContains, hgP, hg]
    simp only [requireNewChannelId, hCont]
  simp only [authorizeEventWithTrustSnapshot]
  rw [show trustSnapshotForEvents snap targetEvents = snapP from rfl, hFromP, hFrom]
  simp only [bind, Except.bind]
  have hWsEq : snapP.workspaceId = snap.workspaceId := rfl
  have hRootEq : snapP.rootAuthorDeviceId = snap.rootAuthorDeviceId := rfl
  simp only [authorizeIndex, hWsP, hWs, hWsEq]
  split
  · rfl
  · cases hBody : ev.body with
    | WorkspaceCreated _ =>
        simp only [authorizeIndex, hSeenP, hSeen]
    | MemberInvited invDev role =>
        have hInvD : d4.devices.contains invDev = true := by
          apply hdEv4.1; simp only [collectDirectDeps, hBody]; exact listInsertUnique_self _ _
        simp only [authorizeIndex, hReqAuthor, assocContains, hRoleAgree invDev hInvD]
    | MemberRoleUpdated memDev role =>
        have hMemD : d4.devices.contains memDev = true := by
          apply hdEv4.1; simp only [collectDirectDeps, hBody]; exact listInsertUnique_self _ _
        simp only [authorizeIndex, hReqAuthor, hReqDev memDev hMemD, hRDevP, hRDev, hRootEq]
    | MemberRemoved remDev =>
        have hRemD : d4.devices.contains remDev = true := by
          apply hdEv4.1; simp only [collectDirectDeps, hBody]; exact listInsertUnique_self _ _
        simp only [authorizeIndex, hReqAuthor, hReqDev remDev hRemD, hRDevP, hRDev, hRootEq]
    | WorkspaceInviteRecorded iid dev role =>
        have hIid : d4.invites.contains iid = true := by
          apply hdEv4.2.2.2.2.2; simp only [collectDirectDeps, hBody]; exact listInsertUnique_self _ _
        simp only [authorizeIndex, hReqAuthor, assocContains, hInvAgree iid hIid]
    | WorkspaceInviteCapabilityCreated iid role mc =>
        have hIid : d4.invites.contains iid = true := by
          apply hdEv4.2.2.2.2.2; simp only [collectDirectDeps, hBody]; exact listInsertUnique_self _ _
        simp only [authorizeIndex, hReqAuthor, assocContains, hInvAgree iid hIid]
    | WorkspaceInviteClaimed iid dev rid =>
        have hIid : d4.invites.contains iid = true := by
          apply hdEv4.2.2.2.2.2; simp only [collectDirectDeps, hBody]; exact listInsertUnique_self _ _
        simp only [authorizeIndex, hReqAuthor, hInvAgree iid hIid]
    | WorkspaceInviteResolved iid res =>
        have hIid : d4.invites.contains iid = true := by
          apply hdEv4.2.2.2.2.2; simp only [collectDirectDeps, hBody]; exact listInsertUnique_self _ _
        simp only [authorizeIndex, hReqAuthor, hInvAgree iid hIid]
    | ChannelCreated cid _ _ =>
        have hCid : d4.channels.contains cid = true := by
          apply hdEv4.2.1; simp only [collectDirectDeps, hBody]; exact listInsertUnique_self _ _
        simp only [authorizeIndex, hReqAuthor, hNewChan cid hCid]
    | DirectMessageChannelCreated cid _ participantDeviceIds =>
        have hCid : d4.channels.contains cid = true := by
          apply hdEv4.2.1; simp only [collectDirectDeps, hBody]; exact listInsertUnique_self _ _
        have hPart : participantDeviceIds.forM (fun p => do let _ ← requireRootedMember idxP p; .ok ()) =
            participantDeviceIds.forM (fun p => do let _ ← requireRootedMember idx p; .ok ()) := by
          have hPMem : ∀ p ∈ participantDeviceIds, d4.devices.contains p = true := by
            intro p hp
            apply hdEv4.1
            simp only [collectDirectDeps, hBody]
            exact foldl_listInsertUnique_mem participantDeviceIds _ p hp
          clear hBody hOuterChan hReqAuthor hChanAcc hChanGrant hNewChan
          induction participantDeviceIds with
          | nil => rfl
          | cons p ps ih =>
              have hpD : d4.devices.contains p = true := hPMem p (by simp)
              have hpsD : ∀ q ∈ ps, d4.devices.contains q = true := fun q hq => hPMem q (by simp [hq])
              have hIh := ih hpsD
              simp only [bind, Except.bind] at hIh
              simp only [List.forM, bind, Except.bind, hReqDev p hpD, hIh]
        simp only [authorizeIndex, hReqAuthor, hNewChan cid hCid, hPart]
    | ChannelMemberAdded cid memDev =>
        have hCid : d4.channels.contains cid = true := by
          apply hdEv4.2.1; simp only [collectDirectDeps, hBody]; exact listInsertUnique_self _ _
        have hMemD : d4.devices.contains memDev = true := by
          apply hdEv4.1; simp only [collectDirectDeps, hBody]; exact listInsertUnique_self _ _
        simp only [authorizeIndex, hReqAuthor, hReqDev memDev hMemD, hChanGrant cid ev.authorDeviceId _ hCid]
    | ChannelMemberRemoved cid memDev =>
        have hCid : d4.channels.contains cid = true := by
          apply hdEv4.2.1; simp only [collectDirectDeps, hBody]; exact listInsertUnique_self _ _
        have hMemD : d4.devices.contains memDev = true := by
          apply hdEv4.1; simp only [collectDirectDeps, hBody]; exact listInsertUnique_self _ _
        simp only [authorizeIndex, hReqAuthor, hReqDev memDev hMemD, hChanGrant cid ev.authorDeviceId _ hCid, hChanAcc cid memDev hCid hMemD]
    | PersonDeviceLinked pid dev =>
        have hDevD : d4.devices.contains dev = true := by
          apply hdEv4.1; simp only [collectDirectDeps, hBody]; exact listInsertUnique_self _ _
        have hPidP : d4.persons.contains pid = true := by
          apply hdEv4.2.2.2.2.1; simp only [collectDirectDeps, hBody]; exact listInsertUnique_self _ _
        simp only [authorizeIndex, hReqAuthor, requirePersonDeviceLink, hPdlAgree dev hDevD, hPdlFindAgree pid hPidP]
    | PersonProfileUpdated pid _ =>
        have hPidP : d4.persons.contains pid = true := by
          apply hdEv4.2.2.2.2.1; simp only [collectDirectDeps, hBody]; exact listInsertUnique_self _ _
        simp only [authorizeIndex, hReqAuthor, hPdlAgree ev.authorDeviceId hAuthorDev]
    | OpenMlsChannelGroupMemberAdded cid invDev =>
        have hCid : d4.channels.contains cid = true := by
          apply hdEv4.2.1; simp only [collectDirectDeps, hBody]; exact listInsertUnique_self _ _
        have hInvD : d4.devices.contains invDev = true := by
          apply hdEv4.1; simp only [collectDirectDeps, hBody]; exact listInsertUnique_self _ _
        simp only [authorizeIndex, hReqAuthor, hReqDev invDev hInvD]
        cases hrc : requireEventChannel ev with
        | error _ => simp only [hrc, bind, Except.bind]
        | ok actualCid =>
            simp only [hrc, bind, Except.bind, hChanAcc cid ev.authorDeviceId hCid hAuthorDev, hChanAcc cid invDev hCid hInvD]
    | OpenMlsChannelGroupMemberRemoved cid remDev =>
        have hCid : d4.channels.contains cid = true := by
          apply hdEv4.2.1; simp only [collectDirectDeps, hBody]; exact listInsertUnique_self _ _
        have hRemD : d4.devices.contains remDev = true := by
          apply hdEv4.1; simp only [collectDirectDeps, hBody]; exact listInsertUnique_self _ _
        simp only [authorizeIndex, hReqAuthor, hReqDev remDev hRemD]
        cases hrc : requireEventChannel ev with
        | error _ => simp only [hrc, bind, Except.bind]
        | ok actualCid =>
            simp only [hrc, bind, Except.bind, hChanAcc cid ev.authorDeviceId hCid hAuthorDev, hChanAcc cid remDev hCid hRemD]
    | OpenMlsChannelGroupSelfUpdated cid =>
        have hCid : d4.channels.contains cid = true := by
          apply hdEv4.2.1; simp only [collectDirectDeps, hBody]; exact listInsertUnique_self _ _
        simp only [authorizeIndex, hReqAuthor]
        cases hrc : requireEventChannel ev with
        | error _ => simp only [hrc, bind, Except.bind]
        | ok actualCid =>
            simp only [hrc, bind, Except.bind, hChanAcc cid ev.authorDeviceId hCid hAuthorDev]
    | ContentKeyEpochPublished scope _ =>
        simp only [authorizeIndex, hReqAuthor]
        cases scope with
        | Workspace => rfl
        | Channel cid =>
            have hCid : d4.channels.contains cid = true := by
              apply hdEv4.2.1; simp only [collectDirectDeps, hBody]; exact listInsertUnique_self _ _
            cases hrc : requireEventChannel ev with
            | error _ => simp only [hrc, bind, Except.bind]
            | ok _ => simp only [hrc, bind, Except.bind, hChanGrant cid ev.authorDeviceId _ hCid]
    | MessageCreated mid _ =>
        have hMid : d4.messages.contains mid = true := by
          apply hdEv4.2.2.1; simp only [collectDirectDeps, hBody]; exact listInsertUnique_self _ _
        simp only [authorizeIndex, hReqAuthor]
        cases hrc : requireEventChannel ev with
        | error _ => simp only [hrc, bind, Except.bind]
        | ok cid =>
            have hCid : d4.channels.contains cid = true := by
              simp only [requireEventChannel] at hrc
              cases hec : ev.channelId with
              | none => simp [hec] at hrc
              | some c => simp only [hec, Except.ok.injEq] at hrc; rw [hrc] at hec; exact hOuterChan _ hec
            simp only [hrc, bind, Except.bind, hChanAcc cid ev.authorDeviceId hCid hAuthorDev, assocContains, hMsgAgree mid hMid]
    | MessageReplyCreated mid rep _ =>
        have hMid : d4.messages.contains mid = true := by
          apply hdEv4.2.2.1; simp only [collectDirectDeps, hBody]; exact listInsertUnique_mono _ _ _ (listInsertUnique_self _ _)
        have hRep : d4.messages.contains rep = true := by
          apply hdEv4.2.2.1; simp only [collectDirectDeps, hBody]; exact listInsertUnique_self _ _
        simp only [authorizeIndex, hReqAuthor, requireMessage, hMsgAgree rep hRep]
        split
        · rfl
        · cases hrc : requireEventChannel ev with
          | error _ => simp only [hrc, bind, Except.bind]
          | ok cid =>
              have hCid : d4.channels.contains cid = true := by
                simp only [requireEventChannel] at hrc
                cases hec : ev.channelId with
                | none => simp [hec] at hrc
                | some c => simp only [hec, Except.ok.injEq] at hrc; rw [hrc] at hec; exact hOuterChan _ hec
              simp only [hrc, bind, Except.bind, hChanAcc cid ev.authorDeviceId hCid hAuthorDev, assocContains, hMsgAgree mid hMid]
    | MessageEdited mid _ =>
        have hMid : d4.messages.contains mid = true := by
          apply hdEv4.2.2.1; simp only [collectDirectDeps, hBody]; exact listInsertUnique_self _ _
        simp only [authorizeIndex, hReqAuthor, requireMessage, hMsgAgree mid hMid]
        cases hgM : assocGet mid idx.messages with
        | none => rfl
        | some msg =>
            have hMsgCid : d4.channels.contains msg.channelId = true := by
              rw [hMsgs] at hgM
              have hm := assocGet_some_mem hgM
              rw [List.mem_map] at hm
              rcases hm with ⟨m0, hm0Mem, hm0Eq⟩
              have hm0id : m0.messageId = mid := by cases hm0Eq; rfl
              have hm0ch : m0.channelId = msg.channelId := by cases hm0Eq; rfl
              rw [← hm0ch]
              exact hMsgDep m0 hm0Mem (by rw [hm0id]; exact hMid)
            simp only [bind, Except.bind, hChanAcc msg.channelId ev.authorDeviceId hMsgCid hAuthorDev]
    | MessageDeleted mid =>
        have hMid : d4.messages.contains mid = true := by
          apply hdEv4.2.2.1; simp only [collectDirectDeps, hBody]; exact listInsertUnique_self _ _
        simp only [authorizeIndex, hReqAuthor, requireMessage, hMsgAgree mid hMid]
        cases hgM : assocGet mid idx.messages with
        | none => rfl
        | some msg =>
            have hMsgCid : d4.channels.contains msg.channelId = true := by
              rw [hMsgs] at hgM
              have hm := assocGet_some_mem hgM
              rw [List.mem_map] at hm
              rcases hm with ⟨m0, hm0Mem, hm0Eq⟩
              have hm0id : m0.messageId = mid := by cases hm0Eq; rfl
              have hm0ch : m0.channelId = msg.channelId := by cases hm0Eq; rfl
              rw [← hm0ch]
              exact hMsgDep m0 hm0Mem (by rw [hm0id]; exact hMid)
            simp only [bind, Except.bind, hChanAcc msg.channelId ev.authorDeviceId hMsgCid hAuthorDev]
    | ReactionAdded mid _ =>
        have hMid : d4.messages.contains mid = true := by
          apply hdEv4.2.2.1; simp only [collectDirectDeps, hBody]; exact listInsertUnique_self _ _
        simp only [authorizeIndex, hReqAuthor, requireMessage, hMsgAgree mid hMid]
        cases hgM : assocGet mid idx.messages with
        | none => rfl
        | some msg =>
            have hMsgCid : d4.channels.contains msg.channelId = true := by
              rw [hMsgs] at hgM
              have hm := assocGet_some_mem hgM
              rw [List.mem_map] at hm
              rcases hm with ⟨m0, hm0Mem, hm0Eq⟩
              have hm0id : m0.messageId = mid := by cases hm0Eq; rfl
              have hm0ch : m0.channelId = msg.channelId := by cases hm0Eq; rfl
              rw [← hm0ch]
              exact hMsgDep m0 hm0Mem (by rw [hm0id]; exact hMid)
            simp only [bind, Except.bind, hChanAcc msg.channelId ev.authorDeviceId hMsgCid hAuthorDev]
    | ReactionRemoved mid _ =>
        have hMid : d4.messages.contains mid = true := by
          apply hdEv4.2.2.1; simp only [collectDirectDeps, hBody]; exact listInsertUnique_self _ _
        simp only [authorizeIndex, hReqAuthor, requireMessage, hMsgAgree mid hMid]
        cases hgM : assocGet mid idx.messages with
        | none => rfl
        | some msg =>
            have hMsgCid : d4.channels.contains msg.channelId = true := by
              rw [hMsgs] at hgM
              have hm := assocGet_some_mem hgM
              rw [List.mem_map] at hm
              rcases hm with ⟨m0, hm0Mem, hm0Eq⟩
              have hm0id : m0.messageId = mid := by cases hm0Eq; rfl
              have hm0ch : m0.channelId = msg.channelId := by cases hm0Eq; rfl
              rw [← hm0ch]
              exact hMsgDep m0 hm0Mem (by rw [hm0id]; exact hMid)
            simp only [bind, Except.bind, hChanAcc msg.channelId ev.authorDeviceId hMsgCid hAuthorDev]
    | ReadMarkerUpdated cid eid =>
        have hCid : d4.channels.contains cid = true := by
          apply hdEv4.2.1; simp only [collectDirectDeps, hBody]; exact listInsertUnique_self _ _
        have hEid : d4.eventChannels.contains eid = true := by
          apply hdEv4.2.2.2.1; simp only [collectDirectDeps, hBody]; exact listInsertUnique_self _ _
        simp only [authorizeIndex, hReqAuthor, hEcAgree eid hEid]
        cases hrc : requireEventChannel ev with
        | error _ => simp only [hrc, bind, Except.bind]
        | ok _ => simp only [hrc, bind, Except.bind, hChanAcc cid ev.authorDeviceId hCid hAuthorDev]

end BecModel

end ChaftFormal.DomainCoreAuth
