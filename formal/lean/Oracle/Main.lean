import Lean.Data.Json
import ChaftFormal.CryptoAxioms
import ChaftFormal.DomainCoreAuth
import ChaftFormal.MediaChunkAlgebra
import ChaftFormal.CryptoDomainSeparation
import ChaftFormal.WireCodecBijection
import ChaftFormal.ThresholdGovernance

open Lean
open ChaftFormal.CryptoAxioms
open ChaftFormal.DomainCoreAuth
open ChaftFormal.MediaChunkAlgebra
open ChaftFormal.CryptoDomainSeparation
open ChaftFormal.WireCodecBijection
open ChaftFormal.ThresholdGovernance

namespace ChaftOracle

def getField (j : Json) (k : String) : Except String Json :=
  j.getObjVal? k

def getOptField (j : Json) (k : String) : Option Json :=
  match j.getObjVal? k with
  | .ok Json.null => none
  | .ok v => some v
  | .error _ => none

def getStrField (j : Json) (k : String) : Except String String := do
  let v ← getField j k
  v.getStr?

def getOptStrField (j : Json) (k : String) : Except String (Option String) := do
  match getOptField j k with
  | none => .ok none
  | some v => some <$> v.getStr?

def getNatField (j : Json) (k : String) : Except String Nat := do
  let v ← getField j k
  v.getNat?

def getOptNatField (j : Json) (k : String) : Except String (Option Nat) := do
  match getOptField j k with
  | none => .ok none
  | some v => some <$> v.getNat?

def getIntField (j : Json) (k : String) : Except String Int := do
  let v ← getField j k
  v.getInt?

def getBoolField (j : Json) (k : String) : Except String Bool := do
  let v ← getField j k
  v.getBool?

def getArrField (j : Json) (k : String) : Except String (List Json) := do
  let v ← getField j k
  let arr ← v.getArr?
  .ok arr.toList

def getStrListField (j : Json) (k : String) : Except String (List String) := do
  let arr ← getArrField j k
  arr.mapM Json.getStr?

def u64Le (n : Nat) : Bytes :=
  [ UInt8.ofNat (n % 256),
    UInt8.ofNat ((n / 256) % 256),
    UInt8.ofNat ((n / 65536) % 256),
    UInt8.ofNat ((n / 16777216) % 256),
    UInt8.ofNat ((n / 4294967296) % 256),
    UInt8.ofNat ((n / 1099511627776) % 256),
    UInt8.ofNat ((n / 281474976710656) % 256),
    UInt8.ofNat ((n / 72057594037927936) % 256) ]

private def hexDigitChar (n : Nat) : Char :=
  if n < 10 then Char.ofNat ('0'.toNat + n)
  else Char.ofNat ('a'.toNat + (n - 10))

def bytesToHex (bs : Bytes) : String :=
  bs.foldl (fun acc b =>
    let hi := b.toNat / 16
    let lo := b.toNat % 16
    acc.push (hexDigitChar hi) |>.push (hexDigitChar lo)) ""

private def parseHexNibble (c : Char) : Except String Nat :=
  if '0' ≤ c && c ≤ '9' then .ok (c.toNat - '0'.toNat)
  else if 'a' ≤ c && c ≤ 'f' then .ok (10 + c.toNat - 'a'.toNat)
  else if 'A' ≤ c && c ≤ 'F' then .ok (10 + c.toNat - 'A'.toNat)
  else .error s!"invalid hex character: {c}"

private def hexCharsToBytes : List Char → Except String Bytes
  | [] => .ok []
  | [_] => .error "odd-length hex string"
  | c1 :: c2 :: rest => do
      let hi ← parseHexNibble c1
      let lo ← parseHexNibble c2
      let tl ← hexCharsToBytes rest
      .ok (UInt8.ofNat (hi * 16 + lo) :: tl)

def hexToBytes (s : String) : Except String Bytes :=
  hexCharsToBytes s.toList

def parseWorkspaceRole : String → Except String WorkspaceRole
  | "Owner" | "owner" => .ok .Owner
  | "Admin" | "admin" => .ok .Admin
  | "Member" | "member" => .ok .Member
  | "Guest" | "guest" => .ok .Guest
  | other => .error s!"unknown WorkspaceRole: {other}"

def roleToString : WorkspaceRole → String
  | .Owner => "Owner"
  | .Admin => "Admin"
  | .Member => "Member"
  | .Guest => "Guest"

def parseContentKeyScope (j : Json) : Except String ContentKeyScope := do
  let kind ← getStrField j "kind"
  match kind with
  | "Workspace" | "workspace" => .ok .Workspace
  | "Channel" | "channel" => do
      let cid ← getStrField j "channelId"
      .ok (.Channel cid)
  | other => .error s!"unknown ContentKeyScope: {other}"

def parseInviteResolution : String → Except String WorkspaceInviteResolution
  | "Revoked" | "revoked" => .ok .Revoked
  | other => .error s!"unknown WorkspaceInviteResolution: {other}"

def parseEventBody (j : Json) : Except String EventBody := do
  let kind ← getStrField j "kind"
  match kind with
  | "WorkspaceCreated" =>
      .WorkspaceCreated <$> getStrField j "name"
  | "MemberInvited" => do
      let dev ← getStrField j "inviteeDeviceId"
      let r ← getStrField j "role" >>= parseWorkspaceRole
      .ok (.MemberInvited dev r)
  | "MemberRoleUpdated" => do
      let dev ← getStrField j "memberDeviceId"
      let r ← getStrField j "role" >>= parseWorkspaceRole
      .ok (.MemberRoleUpdated dev r)
  | "MemberRemoved" =>
      .MemberRemoved <$> getStrField j "removedDeviceId"
  | "WorkspaceInviteRecorded" => do
      let iid ← getStrField j "inviteId"
      let dev ← getStrField j "inviteeDeviceId"
      let r ← getStrField j "role" >>= parseWorkspaceRole
      .ok (.WorkspaceInviteRecorded iid dev r)
  | "WorkspaceInviteCapabilityCreated" => do
      let iid ← getStrField j "inviteId"
      let r ← getStrField j "role" >>= parseWorkspaceRole
      let mc := match getOptNatField j "maxClaims" with
        | .ok (some n) => n
        | _ => 1
      .ok (.WorkspaceInviteCapabilityCreated iid r mc)
  | "WorkspaceInviteClaimed" => do
      let iid ← getStrField j "inviteId"
      let dev ← getStrField j "inviteeDeviceId"
      let rid ← getStrField j "requestId"
      .ok (.WorkspaceInviteClaimed iid dev rid)
  | "WorkspaceInviteResolved" => do
      let iid ← getStrField j "inviteId"
      let res ← getStrField j "resolution" >>= parseInviteResolution
      .ok (.WorkspaceInviteResolved iid res)
  | "ChannelCreated" => do
      let cid ← getStrField j "channelId"
      let name ← getStrField j "name"
      let priv ← getBoolField j "isPrivate"
      .ok (.ChannelCreated cid name priv)
  | "DirectMessageChannelCreated" => do
      let cid ← getStrField j "channelId"
      let name ← getStrField j "name"
      let parts ← getStrListField j "participantDeviceIds"
      .ok (.DirectMessageChannelCreated cid name parts)
  | "ChannelMemberAdded" => do
      let cid ← getStrField j "channelId"
      let dev ← getStrField j "memberDeviceId"
      .ok (.ChannelMemberAdded cid dev)
  | "ChannelMemberRemoved" => do
      let cid ← getStrField j "channelId"
      let dev ← getStrField j "memberDeviceId"
      .ok (.ChannelMemberRemoved cid dev)
  | "PersonDeviceLinked" => do
      let pid ← getStrField j "personId"
      let dev ← getStrField j "deviceId"
      .ok (.PersonDeviceLinked pid dev)
  | "PersonProfileUpdated" => do
      let pid ← getStrField j "personId"
      let name ← getStrField j "displayName"
      .ok (.PersonProfileUpdated pid name)
  | "OpenMlsChannelGroupMemberAdded" => do
      let cid ← getStrField j "channelId"
      let dev ← getStrField j "inviteeDeviceId"
      .ok (.OpenMlsChannelGroupMemberAdded cid dev)
  | "OpenMlsChannelGroupMemberRemoved" => do
      let cid ← getStrField j "channelId"
      let dev ← getStrField j "removedDeviceId"
      .ok (.OpenMlsChannelGroupMemberRemoved cid dev)
  | "OpenMlsChannelGroupSelfUpdated" =>
      .OpenMlsChannelGroupSelfUpdated <$> getStrField j "channelId"
  | "ContentKeyEpochPublished" => do
      let scopeJ ← getField j "scope"
      let scope ← parseContentKeyScope scopeJ
      let hasPrev ← getBoolField j "hasPreviousKey"
      .ok (.ContentKeyEpochPublished scope hasPrev)
  | "MessageCreated" => do
      let mid ← getStrField j "messageId"
      let md ← getStrField j "markdown"
      .ok (.MessageCreated mid md)
  | "MessageReplyCreated" => do
      let mid ← getStrField j "messageId"
      let rmid ← getStrField j "replyToMessageId"
      let md ← getStrField j "markdown"
      .ok (.MessageReplyCreated mid rmid md)
  | "MessageEdited" => do
      let mid ← getStrField j "messageId"
      let md ← getStrField j "markdown"
      .ok (.MessageEdited mid md)
  | "MessageDeleted" =>
      .MessageDeleted <$> getStrField j "messageId"
  | "ReactionAdded" => do
      let mid ← getStrField j "messageId"
      let rx ← getStrField j "reaction"
      .ok (.ReactionAdded mid rx)
  | "ReactionRemoved" => do
      let mid ← getStrField j "messageId"
      let rx ← getStrField j "reaction"
      .ok (.ReactionRemoved mid rx)
  | "ReadMarkerUpdated" => do
      let cid ← getStrField j "channelId"
      let eid ← getStrField j "targetEventId"
      .ok (.ReadMarkerUpdated cid eid)
  | other => .error s!"unknown EventBody kind: {other}"

def parseSignedEvent (j : Json) : Except String SignedEvent := do
  let eid ← getStrField j "eventId"
  let wsId ← getStrField j "workspaceId"
  let chId ← getOptStrField j "channelId"
  let author ← getStrField j "authorDeviceId"
  let parents ← getStrListField j "parents"
  let tsJ ← getField j "timestamp"
  let physMs ← getIntField tsJ "physicalMs"
  let logical ← getNatField tsJ "logical"
  let bodyJ ← getField j "body"
  let body ← parseEventBody bodyJ
  .ok {
    eventId := eid
    workspaceId := wsId
    channelId := chId
    authorDeviceId := author
    parents := parents
    timestamp := { physicalMs := physMs, logical := logical }
    body := body
  }

def parseBlobDescriptor (j : Json) : Except String BlobDescriptor := do
  let hash ← getStrField j "hash"
  let byteLen ← getNatField j "byteLen"
  let chunkSize ← getNatField j "chunkSize"
  let chunkHashes ← getStrListField j "chunkHashes"
  .ok {
    hash := hash
    byteLen := byteLen
    chunkSize := chunkSize
    chunkHashes := chunkHashes
  }

def parseBlobAvailability (j : Json) : Except String BlobAvailability := do
  let hash ← getStrField j "hash"
  let hasWholeBlob ← getBoolField j "hasWholeBlob"
  let descriptor ← match getOptField j "descriptor" with
    | none => .ok none
    | some dj => some <$> parseBlobDescriptor dj
  let avail ← getStrListField j "availableChunkHashes"
  let miss ← getStrListField j "missingChunkHashes"
  .ok {
    hash := hash
    hasWholeBlob := hasWholeBlob
    descriptor := descriptor
    availableChunkHashes := avail
    missingChunkHashes := miss
  }

def parseGovernanceAction (j : Json) : Except String GovernanceAction := do
  let kind ← getStrField j "kind"
  match kind with
  | "TransferRootOwnership" =>
      .TransferRootOwnership <$> getStrField j "newOwner"
  | "EmergencyGuardianRecovery" => do
      let target ← getStrField j "target"
      let keyHex ← getStrField j "recoveryKeyHex"
      let keyBytes ← hexToBytes keyHex
      .ok (.EmergencyGuardianRecovery target { raw := keyBytes })
  | other => .error s!"unknown GovernanceAction kind: {other}"

def parseGovernancePolicy (j : Json) : Except String GovernancePolicy := do
  let pid ← getStrField j "policyId"
  let threshold ← getNatField j "threshold"
  let guardians ← getStrListField j "guardians"
  let gvkHex ← match getOptStrField j "groupVerifyingKeyHex" with
    | .ok (some h) => .ok h
    | .ok none => .ok (String.mk (List.replicate 64 '0'))
    | .error e => .error e
  let gvkBytes ← hexToBytes gvkHex
  let epoch ← match getOptNatField j "governanceEpoch" with
    | .ok (some e) => .ok e
    | .ok none => .ok 1
    | .error e => .error e
  .ok {
    policyId := pid
    threshold := threshold
    guardians := guardians
    groupVerifyingKey := { raw := gvkBytes }
    governanceEpoch := epoch
  }

def wireErrorToString : WireError → String
  | .frameTooLarge => "frameTooLarge"
  | .jsonParseError => "jsonParseError"
  | .protoDecodeError => "protoDecodeError"
  | .trustSnapshotFieldMissing f => s!"trustSnapshotFieldMissing:{f}"
  | .eventIdMismatch e a => s!"eventIdMismatch:{e}:{a}"
  | .invalidReplicaStorageClass r => s!"invalidReplicaStorageClass:{r}"
  | .eventBodyKindMissing => "eventBodyKindMissing"
  | .sealedPayloadMissing => "sealedPayloadMissing"
  | .conflictingEventBody => "conflictingEventBody"
  | .invalidSchemaVersion v => s!"invalidSchemaVersion:{v}"
  | .invalidParentIdUtf8 => "invalidParentIdUtf8"
  | .invalidRawSignableBytes => "invalidRawSignableBytes"

private def errResp (msg : String) : Json :=
  Json.mkObj [("ok", Json.bool false), ("error", Json.str msg)]

private def sortStrings (xs : List String) : List String :=
  (xs.toArray.qsort (· < ·)).toList

private def handleBecApplyBatch (req : Json) : Except String Json := do
  let wsId ← getStrField req "workspaceId"
  let evsJson ← getArrField req "events"
  let events ← evsJson.mapM parseSignedEvent
  match BecModel.applyBatch (BecModel.emptyState wsId) events with
  | .error err =>
      .ok (errResp (reprStr err))
  | .ok (st, report) =>
      let appliedSorted := sortStrings report.appliedEvents
      let rolesSorted := (st.accessIndex.roles.toArray.qsort (fun a b => a.1 < b.1)).toList.map
        (fun (dev, role) => Json.mkObj [("deviceId", Json.str dev), ("role", Json.str (roleToString role))])
      let channelsSorted := (st.channels.toArray.qsort (fun a b => a.1 < b.1)).toList.map
        (fun (_, ch) => Json.mkObj [
          ("channelId", Json.str ch.channelId),
          ("name", Json.str ch.name),
          ("isPrivate", Json.bool ch.isPrivate),
          ("memberDeviceIds", Json.arr ((sortStrings ch.memberDeviceIds).map Json.str).toArray),
          ("directMessage", Json.bool ch.directMessage)
        ])
      let messagesSorted := (st.messages.toArray.qsort (fun a b => a.1 < b.1)).toList.map
        (fun (_, msg) => Json.mkObj [
          ("messageId", Json.str msg.messageId),
          ("channelId", Json.str msg.channelId),
          ("authorEventId", Json.str msg.authorEventId),
          ("replyToMessageId", match msg.replyToMessageId with | none => Json.null | some r => Json.str r),
          ("markdown", Json.str msg.markdown),
          ("deleted", Json.bool msg.deleted)
        ])
      let gapsSorted := (report.gaps.toArray.qsort (fun a b => a.eventId < b.eventId)).toList.map
        (fun g => Json.mkObj [
          ("eventId", Json.str g.eventId),
          ("missingParentIds", Json.arr ((sortStrings g.missingParentIds).map Json.str).toArray)
        ])
      .ok (Json.mkObj [
        ("ok", Json.bool true),
        ("appliedEvents", Json.arr (appliedSorted.map Json.str).toArray),
        ("appliedOrder", Json.arr (report.appliedEvents.map Json.str).toArray),
        ("roles", Json.arr rolesSorted.toArray),
        ("channels", Json.arr channelsSorted.toArray),
        ("messages", Json.arr messagesSorted.toArray),
        ("gaps", Json.arr gapsSorted.toArray)
      ])

private def handleBecTrustSnapshotAuth (req : Json) : Except String Json := do
  let wsId ← getStrField req "workspaceId"
  let histJson ← getArrField req "history"
  let history ← histJson.mapM parseSignedEvent
  let targetJson ← getField req "targetEvent"
  let targetEvent ← parseSignedEvent targetJson
  match BecModel.trustSnapshotFromEvents wsId history with
  | .error err =>
      .ok (errResp (reprStr err))
  | .ok fullSnap =>
      let scopedSnap := BecModel.trustSnapshotForEvents fullSnap [targetEvent]
      let (histOk, histErr) := match BecModel.authorizeEventWithHistory history targetEvent with
        | .ok _ => (true, Json.null)
        | .error e => (false, Json.str (reprStr e))
      let (snapOk, snapErr) := match BecModel.authorizeEventWithTrustSnapshot scopedSnap targetEvent with
        | .ok _ => (true, Json.null)
        | .error e => (false, Json.str (reprStr e))
      .ok (Json.mkObj [
        ("ok", Json.bool true),
        ("historyAuthorized", Json.bool histOk),
        ("snapshotAuthorized", Json.bool snapOk),
        ("historyError", histErr),
        ("snapshotError", snapErr)
      ])

private def handleMediaValidateDescriptor (req : Json) : Except String Json := do
  let d ← parseBlobDescriptor req
  let valid := ChaftFormal.MediaChunkAlgebra.GreenModel.validateDescriptor d
  let expCount := ChaftFormal.MediaChunkAlgebra.GreenModel.expectedChunkCount d.byteLen d.chunkSize
  .ok (Json.mkObj [
    ("ok", Json.bool true),
    ("valid", Json.bool valid),
    ("expectedChunkCount", match expCount with | none => Json.null | some n => Json.num n)
  ])

private def parseOnDiskMap (j : Json) : Except String (String → Option Nat) := do
  let arr ← getArrField j "onDisk"
  let pairs ← arr.mapM (fun item => do
    match item.getArr? with
    | .ok pair =>
        if h : pair.size == 2 then do
          let h0 ← pair[0]'(by have := beq_iff_eq.mp h; omega) |>.getStr?
          let len ← pair[1]'(by have := beq_iff_eq.mp h; omega) |>.getNat?
          .ok (h0, len)
        else
          .error "onDisk entry must be [hash, byteLen]"
    | .error _ => do
        let h ← getStrField item "hash"
        let len ← getNatField item "byteLen"
        .ok (h, len))
  .ok (fun target =>
    match pairs.find? (fun (h, _) => h == target) with
    | some (_, len) => some len
    | none => none)

private def handleMediaPlanMissingChunks (req : Json) : Except String Json := do
  let onDiskFn ← parseOnDiskMap req
  let remoteJson ← getField req "remote"
  let remote ← parseBlobAvailability remoteJson
  let availValid := ChaftFormal.MediaChunkAlgebra.GreenModel.validateBlobAvailability remote
  let missing := ChaftFormal.MediaChunkAlgebra.GreenModel.planMissingChunks onDiskFn remote
  .ok (Json.mkObj [
    ("ok", Json.bool true),
    ("availabilityValid", Json.bool availValid),
    ("missing", Json.arr (missing.map Json.str).toArray)
  ])

private def handleCryptoAadV2 (req : Json) : Except String Json := do
  let kind ← getStrField req "kind"
  let wsId ← getStrField req "workspaceId"
  let chId ← getStrField req "channelId"
  let keyId ← match getOptStrField req "keyId" with
    | .ok (some k) => .ok k
    | .ok none => .ok ""
    | .error e => .error e
  let ptLen ← match getOptNatField req "plaintextByteLen" with
    | .ok (some n) => .ok n
    | .ok none => .ok 0
    | .error e => .error e
  let bytes ← match kind with
    | "message_markdown" => do
        let msgId ← getStrField req "messageId"
        .ok (ChaftFormal.CryptoDomainSeparation.GreenModel.messageMarkdownAadV2 wsId chId msgId keyId (u64Le ptLen))
    | "attachment_blob" => do
        let attId ← match getOptStrField req "attachmentId" with
          | .ok (some a) => .ok a
          | .ok none => getStrField req "messageId"
          | .error e => .error e
        let idx ← match getOptNatField req "attachmentIndex" with
          | .ok (some i) => .ok i
          | .ok none => .ok 0
          | .error e => .error e
        .ok (ChaftFormal.CryptoDomainSeparation.GreenModel.attachmentBlobAadV2 wsId chId attId (u64Le idx) keyId (u64Le ptLen))
    | other => .error s!"unknown crypto_aad_v2 kind: {other}"
  .ok (Json.mkObj [
    ("ok", Json.bool true),
    ("aadHex", Json.str (bytesToHex bytes))
  ])

private def handleWireTrustSnapshotMagic (req : Json) : Except String Json := do
  match getOptStrField req "bytesHex" with
  | .ok (some hexStr) => do
      let bytes ← hexToBytes hexStr
      match ChaftFormal.WireCodecBijection.GreenModel.decodeFramedTrustSnapshot (fun _ => .error .jsonParseError) bytes with
      | .error err => .ok (errResp (wireErrorToString err))
      | .ok s =>
          .ok (Json.mkObj [
            ("ok", Json.bool true),
            ("snapshotPayloadHex", Json.str (bytesToHex s.snapshotPayload)),
            ("rootEventBytesHex", Json.str (bytesToHex s.rootEventBytes)),
            ("authorPublicKeyHex", Json.str (bytesToHex s.authorPublicKey)),
            ("signatureHex", Json.str (bytesToHex s.signature))
          ])
  | .ok none => do
      let snapHex ← getStrField req "snapshotPayloadHex"
      let rootHex ← getStrField req "rootEventBytesHex"
      let pkHex ← getStrField req "authorPublicKeyHex"
      let sigHex ← getStrField req "signatureHex"
      let snap ← hexToBytes snapHex
      let rootEv ← hexToBytes rootHex
      let pk ← hexToBytes pkHex
      let sig ← hexToBytes sigHex
      let s : ChaftFormal.WireCodecBijection.SignedTrustSnapshot := {
        snapshotPayload := snap
        rootEventBytes := rootEv
        authorPublicKey := pk
        signature := sig
      }
      let encoded := ChaftFormal.WireCodecBijection.GreenModel.encodeTrustSnapshot s
      .ok (Json.mkObj [
        ("ok", Json.bool true),
        ("encodedHex", Json.str (bytesToHex encoded))
      ])
  | .error e => .error e

private def validateStorageClass (raw : String) : Option String :=
  if raw == "ephemeral_peer" || raw == "metadata_index" || raw == "partial_history" ||
     raw == "full_history" || raw == "full_history_with_blobs" then
    some raw
  else
    none

private def handleWirePeerEndpoint (req : Json) : Except String Json := do
  let epId ← getStrField req "endpointId"
  let ep ← getStrField req "endpoint"
  let tr ← getStrField req "transport"
  let isBackup ← getBoolField req "isBackupPeer"
  let exp ← getOptNatField req "expiresAtMs"
  let cls ← getOptStrField req "replicaStorageClass"
  let hint ← getOptStrField req "replicaRetentionHint"
  let w : WirePeerEndpointPublished := {
    endpointId := epId
    endpoint := ep
    transport := tr
    isBackupPeer := isBackup
    expiresAtMs := exp
    replicaStorageClass := cls
    replicaRetentionHint := hint
  }
  match ChaftFormal.WireCodecBijection.GreenModel.decodePeerEndpoint validateStorageClass w with
  | .error err => .ok (errResp (wireErrorToString err))
  | .ok decoded =>
      .ok (Json.mkObj [
        ("ok", Json.bool true),
        ("endpointId", Json.str decoded.endpointId),
        ("endpoint", Json.str decoded.endpoint),
        ("transport", Json.str decoded.transport),
        ("isBackupPeer", Json.bool decoded.isBackupPeer),
        ("expiresAtMs", match decoded.expiresAtMs with | none => Json.null | some n => Json.num n),
        ("replicaStorageClass", match decoded.replicaStorageClass with | none => Json.null | some s => Json.str s),
        ("replicaRetentionHint", match decoded.replicaRetentionHint with | none => Json.null | some s => Json.str s)
      ])

private def parseInitialProposals (arr : List Json) :
    Except String (List ProposalId × (ProposalId → Option GovernanceProposal)) := do
  let mut ids : List ProposalId := []
  let mut mapFn : ProposalId → Option GovernanceProposal := fun _ => none
  for item in arr do
    let pid ← getStrField item "proposalId"
    let act ← getField item "action" >>= parseGovernanceAction
    let epoch ← getNatField item "governanceEpoch"
    let exp ← getIntField item "expiresAtMs"
    let prop : GovernanceProposal := {
      proposalId := pid
      action := act
      governanceEpoch := epoch
      expiresAtMs := exp
      submittedShares := []
      finalized := false
    }
    ids := pid :: ids
    let prev := mapFn
    mapFn := fun q => if q == pid then some prop else prev q
  .ok (ids.reverse, mapFn)

private def createProposalStep (st : GovernanceState) (pid : ProposalId) (act : GovernanceAction)
    (epoch : Nat) (expiresAtMs : Int) : Option GovernanceState :=
  match st.policy with
  | none => none
  | some _ =>
      if epoch != st.activeEpoch || expiresAtMs <= 0 then
        none
      else if (st.proposals pid).isSome then
        none
      else
        let prop : GovernanceProposal := {
          proposalId := pid
          action := act
          governanceEpoch := epoch
          expiresAtMs := expiresAtMs
          submittedShares := []
          finalized := false
        }
        some { st with proposals := fun id => if id == pid then some prop else st.proposals id }

private def collectFinalized (st : GovernanceState) (pids : List ProposalId) : List ProposalId :=
  let fin := pids.filter (fun pid =>
    match st.proposals pid with
    | some prop => prop.finalized
    | none => false)
  sortStrings fin

private def handleThresholdGovernance (req : Json) : Except String Json := do
  let activeEpoch ← match getOptNatField req "activeEpoch" with
    | .ok (some e) => .ok e
    | .ok none => .ok 1
    | .error e => .error e
  let rootOwner ← match getOptStrField req "rootOwner" with
    | .ok (some r) => .ok r
    | .ok none => .ok "owner"
    | .error e => .error e
  let polOpt ← match getOptField req "policy" with
    | none => .ok none
    | some pj => some <$> parseGovernancePolicy pj
  let propsArr ← match getOptField req "proposals" with
    | none => .ok []
    | some arrJ => do
        let arr ← arrJ.getArr?
        .ok arr.toList
  let (initPids, initPropFn) ← parseInitialProposals propsArr
  let continueOnReject ← match getOptField req "continueOnRejectedStep" with
    | none => .ok false
    | some bJ => bJ.getBool?
  let steps ← getArrField req "steps"

  let mut st : GovernanceState := {
    activeEpoch := activeEpoch
    policy := polOpt
    proposals := initPropFn
    rootOwner := rootOwner
    recoveryKeys := []
  }
  let mut pids : List ProposalId := initPids
  let mut stepResults : List Bool := []
  let mut stepIdx : Nat := 0

  for stepJ in steps do
    let kind ← getStrField stepJ "kind"
    let (nextOpt, maybeNewPid) ← match kind with
      | "create" => do
          let pid ← getStrField stepJ "proposalId"
          let act ← getField stepJ "action" >>= parseGovernanceAction
          let epoch ← getNatField stepJ "governanceEpoch"
          let exp ← getIntField stepJ "expiresAtMs"
          .ok (createProposalStep st pid act epoch exp, some pid)
      | "submit" => do
          let pid ← getStrField stepJ "proposalId"
          let guardian ← getStrField stepJ "guardian"
          let shareEpoch ← getNatField stepJ "shareEpoch"
          let nowMs ← getIntField stepJ "nowMs"
          .ok (ChaftFormal.ThresholdGovernance.submitShare st pid guardian shareEpoch nowMs, none)
      | "finalize" => do
          let pid ← getStrField stepJ "proposalId"
          let act ← getField stepJ "action" >>= parseGovernanceAction
          let finEpoch ← getNatField stepJ "finEpoch"
          let nowMs ← getIntField stepJ "nowMs"
          let sigBytes ← match getOptStrField stepJ "sigHex" with
            | .ok (some h) => hexToBytes h
            | .ok none => .ok (List.replicate 64 0)
            | .error e => .error e
          let msgBytes ← match getOptStrField stepJ "msgHex" with
            | .ok (some h) => hexToBytes h
            | .ok none => .ok []
            | .error e => .error e
          let sigValid ← match getOptField stepJ "sigValid" with
            | none => .ok true
            | some bJ => bJ.getBool?
          let res := ChaftFormal.ThresholdGovernance.finalizeProposal
            st pid act finEpoch nowMs { raw := sigBytes } msgBytes (fun _ _ _ => sigValid)
          .ok (res, none)
      | other => .error s!"unknown threshold_governance step kind: {other}"

    match nextOpt with
    | some st' =>
        st := st'
        if let some np := maybeNewPid then
          if !pids.contains np then
            pids := pids ++ [np]
        stepResults := stepResults ++ [true]
    | none =>
        if !continueOnReject then
          let executed := collectFinalized st pids
          return Json.mkObj [
            ("ok", Json.bool false),
            ("error", Json.str s!"step {stepIdx} ({kind}) rejected"),
            ("failedStep", Json.num stepIdx),
            ("activeEpoch", Json.num st.activeEpoch),
            ("rootOwner", Json.str st.rootOwner),
            ("finalizedCount", Json.num executed.length),
            ("executedProposals", Json.arr (executed.map Json.str).toArray)
          ]
        else
          stepResults := stepResults ++ [false]
    stepIdx := stepIdx + 1

  let executed := collectFinalized st pids
  .ok (Json.mkObj [
    ("ok", Json.bool true),
    ("activeEpoch", Json.num st.activeEpoch),
    ("rootOwner", Json.str st.rootOwner),
    ("finalizedCount", Json.num executed.length),
    ("executedProposals", Json.arr (executed.map Json.str).toArray),
    ("stepResults", Json.arr (stepResults.map Json.bool).toArray)
  ])

def handleRequest (req : Json) : Json :=
  match getStrField req "op" with
  | .error e => errResp e
  | .ok op =>
      let res : Except String Json := match op with
        | "bec_apply_batch" => handleBecApplyBatch req
        | "bec_trust_snapshot_auth" => handleBecTrustSnapshotAuth req
        | "media_validate_descriptor" => handleMediaValidateDescriptor req
        | "media_plan_missing_chunks" => handleMediaPlanMissingChunks req
        | "crypto_aad_v2" => handleCryptoAadV2 req
        | "wire_trust_snapshot_magic" => handleWireTrustSnapshotMagic req
        | "wire_peer_endpoint" => handleWirePeerEndpoint req
        | "threshold_governance" => handleThresholdGovernance req
        | other => .error s!"unknown op: {other}"
      match res with
      | .ok j => j
      | .error e => errResp e

partial def loop (stdin stdout : IO.FS.Stream) : IO Unit := do
  let line ← stdin.getLine
  if line.isEmpty then
    pure ()
  else
    let trimmed := line.trim
    if !trimmed.isEmpty then
      let resp := match Json.parse trimmed with
        | .error e => errResp s!"json parse error: {e}"
        | .ok req => handleRequest req
      stdout.putStrLn (Json.compress resp)
      stdout.flush
    loop stdin stdout

end ChaftOracle

def main : IO Unit := do
  let stdin ← IO.getStdin
  let stdout ← IO.getStdout
  ChaftOracle.loop stdin stdout
