/-
  PortableExportNonInterference.lean
  ----------------------------------
  Clean foundational definitions for Wave 2/3 portable export non-interference proofs:
    - Channel/workspace scoping, participant roles, export scope projection
    - Non-interference predicate ensuring secret/out-of-scope records cannot influence
      exported artifacts.
-/

namespace ChaftFormal.PortableExportNonInterference

/-- Workspace/channel role lattice. -/
inductive Role where
  | Owner
  | Admin
  | Member
  | Guest
  deriving DecidableEq, Repr

/-- Visibility scope of a portable export request. -/
structure ExportScope where
  workspaceId : String
  allowedChannels : List String
  includePrivateMlsState : Bool
  deriving DecidableEq, Repr

/-- Abstract persisted record eligible for filtering during portable export. -/
structure ExportRecord where
  recordId : String
  workspaceId : String
  channelId : Option String
  isPrivateKeyMaterial : Bool
  payload : String
  deriving DecidableEq, Repr

/-- Redact private key material when `includePrivateMlsState = false` and restrict to
    records matching the target workspace and allowed channels. -/
def isVisibleInScope (scope : ExportScope) (rec : ExportRecord) : Bool :=
  rec.workspaceId == scope.workspaceId &&
  (scope.includePrivateMlsState || !rec.isPrivateKeyMaterial) &&
  match rec.channelId with
  | none => true
  | some ch => scope.allowedChannels.contains ch

/-- Deterministic projection of visible records under `scope`. -/
def projectVisible (scope : ExportScope) (records : List ExportRecord) : List ExportRecord :=
  records.filter (isVisibleInScope scope)

/-- Portable export bundle produced solely from the scoped projection. -/
structure PortableExportBundle where
  workspaceId : String
  exportedRecords : List ExportRecord
  deriving DecidableEq, Repr

def buildPortableExport (scope : ExportScope) (records : List ExportRecord) : PortableExportBundle :=
  { workspaceId := scope.workspaceId
    exportedRecords := projectVisible scope records }

/-- Non-interference: two histories agreeing on all `scope`-visible records yield
    bit-identical `PortableExportBundle` outputs. -/
def ExportNonInterference (scope : ExportScope) (h1 h2 : List ExportRecord) : Prop :=
  projectVisible scope h1 = projectVisible scope h2 →
  buildPortableExport scope h1 = buildPortableExport scope h2

theorem export_non_interference_holds
    (scope : ExportScope) (h1 h2 : List ExportRecord) :
    ExportNonInterference scope h1 h2 := by
  intro hEq
  simp [buildPortableExport, hEq]

/-!
  GreenModel: Reader-scoped private-channel non-interference and safe archive path
  validation for `runtime/src/portable_export/**` (RUN-05).
-/
namespace GreenModel

/-- Kinds of records that can exist in a workspace history. -/
inductive RecordKind where
  | Message
  | HistoryGap
  | ChannelMetadata
  | AttachmentLink
  deriving DecidableEq, Repr

/-- Channel access-control entry for reader-scoped portable export projection. -/
structure ChannelAcl where
  channelId : String
  isPrivate : Bool
  memberDeviceIds : List String
  deriving DecidableEq, Repr

/-- Rich workspace record tagged with workspace, optional channel, record kind, and payload. -/
structure WorkspaceRecord where
  recordId : String
  workspaceId : String
  channelId : Option String
  kind : RecordKind
  isPrivateKeyMaterial : Bool
  payload : String
  deriving DecidableEq, Repr

/-- Whether `readerDeviceId` is authorized to read `channelId` in `acls`.
    Public channels are readable by active workspace members; private/DM channels require
    explicit membership; unknown/unattributed channels fail closed (`false`). -/
def canReadChannel (readerDeviceId : String) (acls : List ChannelAcl) (chId : String) : Bool :=
  match acls.find? (fun acl => acl.channelId == chId) with
  | none => false
  | some acl => !acl.isPrivate || acl.memberDeviceIds.contains readerDeviceId

/-- Visibility predicate for a reader-scoped portable export:
    1. Record must belong to the target workspace.
    2. Private key material is never exported (`!rec.isPrivateKeyMaterial`).
    3. Channel-scoped records (messages, gaps, channel metadata, attachment links) are
       visible iff `canReadChannel readerDeviceId acls chId = true`.
    4. Unresolved/unattributed channel records fail closed. -/
def isVisibleToReader
    (readerDeviceId : String)
    (targetWorkspaceId : String)
    (acls : List ChannelAcl)
    (rec : WorkspaceRecord) : Bool :=
  rec.workspaceId == targetWorkspaceId &&
  !rec.isPrivateKeyMaterial &&
  match rec.channelId with
  | none => true
  | some chId => canReadChannel readerDeviceId acls chId

/-- Deterministic reader-scoped projection of visible records. -/
def projectReaderRecords
    (readerDeviceId : String)
    (targetWorkspaceId : String)
    (acls : List ChannelAcl)
    (history : List WorkspaceRecord) : List WorkspaceRecord :=
  history.filter (isVisibleToReader readerDeviceId targetWorkspaceId acls)

/-- Deterministic reader-scoped projection of readable channel ACLs/metadata. -/
def projectReadableChannels
    (readerDeviceId : String)
    (acls : List ChannelAcl) : List ChannelAcl :=
  acls.filter (fun acl => !acl.isPrivate || acl.memberDeviceIds.contains readerDeviceId)

/-- Safe relative archive path predicate: non-empty, no leading/trailing `/`,
    no `\` or NUL byte, and no empty / `.` / `..` segments. -/
def isSafeArchiveRelativePath (segments : List String) : Bool :=
  !segments.isEmpty &&
  segments.all (fun seg =>
    !seg.isEmpty &&
    seg != "." &&
    seg != ".." &&
    !seg.toList.any (fun c => c == '/' || c == '\\' || c == '\x00'))

/-- Reader-scoped portable export bundle produced exclusively from visible projections. -/
structure ReaderPortableExport where
  workspaceId : String
  readerDeviceId : String
  exportedChannels : List ChannelAcl
  exportedMessages : List WorkspaceRecord
  exportedGaps : List WorkspaceRecord
  exportedMetadata : List WorkspaceRecord
  exportedAttachmentLinks : List WorkspaceRecord
  exportedRecordCount : Nat
  deriving DecidableEq, Repr

def buildReaderPortableExport
    (readerDeviceId : String)
    (targetWorkspaceId : String)
    (acls : List ChannelAcl)
    (history : List WorkspaceRecord) : ReaderPortableExport :=
  let visible := projectReaderRecords readerDeviceId targetWorkspaceId acls history
  { workspaceId := targetWorkspaceId
    readerDeviceId := readerDeviceId
    exportedChannels := projectReadableChannels readerDeviceId acls
    exportedMessages := visible.filter (fun r => r.kind == RecordKind.Message)
    exportedGaps := visible.filter (fun r => r.kind == RecordKind.HistoryGap)
    exportedMetadata := visible.filter (fun r => r.kind == RecordKind.ChannelMetadata)
    exportedAttachmentLinks := visible.filter (fun r => r.kind == RecordKind.AttachmentLink)
    exportedRecordCount := visible.length }

/-- Non-interference: any two workspace histories differing arbitrarily on inaccessible
    private-channel messages, gaps, metadata, attachment links, or private keys (i.e.,
    agreeing on `projectReaderRecords`) produce bit-identical `ReaderPortableExport` bundles. -/
theorem green_reader_non_interference
    (readerDeviceId targetWorkspaceId : String)
    (acls : List ChannelAcl)
    (h1 h2 : List WorkspaceRecord)
    (hVisibleEq :
      projectReaderRecords readerDeviceId targetWorkspaceId acls h1 =
      projectReaderRecords readerDeviceId targetWorkspaceId acls h2) :
    buildReaderPortableExport readerDeviceId targetWorkspaceId acls h1 =
    buildReaderPortableExport readerDeviceId targetWorkspaceId acls h2 := by
  simp [buildReaderPortableExport, hVisibleEq]

/-- No record belonging to an inaccessible private channel (message, gap, metadata,
    or attachment link) can ever pass `isVisibleToReader`. -/
theorem green_inaccessible_private_record_excluded
    (readerDeviceId targetWorkspaceId : String)
    (acls : List ChannelAcl)
    (rec : WorkspaceRecord)
    (chId : String)
    (hCh : rec.channelId = some chId)
    (hDenied : canReadChannel readerDeviceId acls chId = false) :
    isVisibleToReader readerDeviceId targetWorkspaceId acls rec = false := by
  simp [isVisibleToReader, hCh, hDenied]

/-- No private channel missing `readerDeviceId` from `memberDeviceIds` appears
    in `exportedChannels`. -/
theorem green_inaccessible_private_channel_absent
    (readerDeviceId targetWorkspaceId : String)
    (acls : List ChannelAcl)
    (history : List WorkspaceRecord)
    (acl : ChannelAcl)
    (hMem : acl ∈ (buildReaderPortableExport readerDeviceId targetWorkspaceId acls history).exportedChannels)
    (hPriv : acl.isPrivate = true) :
    acl.memberDeviceIds.contains readerDeviceId = true := by
  simp only [buildReaderPortableExport, projectReadableChannels, List.mem_filter] at hMem
  have hCrit := hMem.2
  simp [hPriv] at hCrit
  exact List.contains_iff_mem.mpr hCrit

/-- Archive path safety rejects traversal segments (`..`) and dot segments (`.`). -/
theorem green_archive_path_rejects_traversal :
    isSafeArchiveRelativePath ["files", "..", "secret.txt"] = false ∧
    isSafeArchiveRelativePath [".", "index.html"] = false ∧
    isSafeArchiveRelativePath ["files", "ch_1", "msg_1", "000-note.txt"] = true := by
  decide

end GreenModel

end ChaftFormal.PortableExportNonInterference
