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
        requireNewChannelId idx channelId
        if participantDeviceIds.length != 2 then
          .error (.EventItemCountTooLarge "direct message participants")
        else if !participantDeviceIds.contains event.authorDeviceId then
          .error (.EventPayloadRequired "direct message author participant")
        else
          participantDeviceIds.forM (fun p => do let _ ← requireRootedMember idx p; .ok ())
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

-- Reserved for Wave 2 (BEC & Auth-CRDT Green Model + Confluence/Security Proofs)
namespace BecModel
end BecModel

end ChaftFormal.DomainCoreAuth
