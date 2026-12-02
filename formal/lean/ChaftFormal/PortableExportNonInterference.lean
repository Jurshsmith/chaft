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

end ChaftFormal.PortableExportNonInterference
