#!/usr/bin/env python3
"""Static guardrails for the desktop's local-first reactivity contract."""

from pathlib import Path
import re


ROOT = Path(__file__).resolve().parents[1]
SRC_DIR = ROOT / "src"
MAIN = "\n".join(
    path.read_text(encoding="utf-8")
    for path in sorted(list(SRC_DIR.rglob("*.h")) + list(SRC_DIR.rglob("*.cpp")))
)
QML_DIR = ROOT / "qml" / "Chaft"
APP = "\n".join(
    path.read_text(encoding="utf-8")
    for path in sorted(
        [QML_DIR / "App.qml"]
        + list((QML_DIR / "features" / "shell").rglob("*.qml"))
        + list((QML_DIR / "features" / "shell").rglob("*.mjs"))
    )
    if path.is_file()
)
COMPOSER = (ROOT / "qml/Chaft/features/composer/ComposerBar.qml").read_text(
    encoding="utf-8"
)
TIMELINE = (ROOT / "qml/Chaft/features/timeline/TimelineView.qml").read_text(
    encoding="utf-8"
)


def require(condition: bool, message: str) -> None:
    if not condition:
        raise AssertionError(message)


def balanced_block(text: str, anchor: str, from_index: int = 0) -> str:
    anchor_pos = text.index(anchor, from_index)
    start = text.index("{", anchor_pos)
    depth = 0
    in_string: str | None = None
    in_line_comment = False
    in_block_comment = False
    i = start
    while i < len(text):
        ch = text[i]
        nxt = text[i + 1] if i + 1 < len(text) else ""
        if in_line_comment:
            if ch == "\n":
                in_line_comment = False
            i += 1
            continue
        if in_block_comment:
            if ch == "*" and nxt == "/":
                in_block_comment = False
                i += 2
                continue
            i += 1
            continue
        if in_string is not None:
            if ch == "\\":
                i += 2
                continue
            if ch == in_string:
                in_string = None
            i += 1
            continue
        if ch == "/" and nxt == "/":
            in_line_comment = True
            i += 2
            continue
        if ch == "/" and nxt == "*":
            in_block_comment = True
            i += 2
            continue
        if ch in ('"', "'"):
            in_string = ch
            i += 1
            continue
        if ch == "{":
            depth += 1
        elif ch == "}":
            depth -= 1
            if depth == 0:
                return text[start : i + 1]
        i += 1
    raise AssertionError(f"unbalanced block starting at {anchor}")


require("QFileSystemWatcher" in MAIN, "runtime event store changes must be watched")
require('QStringLiteral("events.db-wal")' not in MAIN, "WAL path must derive from events.db")
require('storePath + QStringLiteral("-wal")' in MAIN, "SQLite WAL changes must be watched")
require(
    "emit localWorkspaceMutationCommitted();" in MAIN,
    "confirmed local mutations must wake outbound sync",
)
watcher = balanced_block(MAIN, "void ChaftController::handleRuntimeStorePathChanged(")
require(
    "emit localWorkspaceMutationCommitted();" not in watcher,
    "ambiguous filesystem notifications must not echo inbound writes to a peer",
)
require(
    "periodic inventory sync" in watcher,
    "the watcher boundary must document the bounded relay fallback",
)
require(
    "kOpenMlsAccessOwnWriteQuietPeriodMs" in watcher,
    "late watcher signals from access maintenance must not defeat backoff",
)

ffi_json_helpers = (SRC_DIR / "ffi/FfiJsonHelpers.cpp").read_text(encoding="utf-8")
friendly_status = balanced_block(ffi_json_helpers, "QString friendlyRuntimeStatusText(")
friendly_rendered = re.sub(r'"\s*"', "", friendly_status)
for runtime_marker in (
    "openmlschannelrevocationpending",
    "open_mls_channel_revocation_pending",
    "openmlsworkspacerevocationpending",
    "open_mls_workspace_revocation_pending",
):
    require(
        runtime_marker in friendly_status,
        f"desktop must map revocation guard marker {runtime_marker}",
    )
for user_copy in (
    "Secure room access could not be revoked on this device",
    "room membership was not changed",
    "admin device that can open this room",
    "Secure workspace access could not be revoked on this device",
    "membership was not changed",
    "admin device that can open this workspace",
):
    require(
        user_copy in friendly_rendered,
        f"revocation guard needs safe actionable copy: {user_copy}",
    )

auto_sync = re.search(
    r"id:\s*autoSyncTimer(?P<body>.*?)(?:\n\s*}\n)", APP, re.DOTALL
)
require(auto_sync is not None, "auto-sync recovery timer is required")
interval = re.search(
    r'interval:\s*Qt\.platform\.os !== "osx"\s*\|\|\s*'
    r'\(root\.visible && Qt\.application\.state === Qt\.ApplicationActive\)\s*'
    r'\?\s*(\d+)\s*:\s*(\d+)',
    auto_sync.group("body"),
)
require(interval is not None, "macOS must space out fallback checks while inactive or hidden")
require(
    0 < int(interval.group(1)) <= 5000
    and int(interval.group(1)) < int(interval.group(2)) <= 10000,
    "the active-window fallback must stay responsive, and background checks must still run",
)
require(
    "function onRecoveryRequested() { recoverRuntimeAfterNetworkChange() }" in APP,
    "native network or wake notifications must trigger recovery outside the fallback timer",
)
require("function scheduleImmediatePeerSync()" in APP, "local writes must sync immediately")
require(
    "function onLocalWorkspaceMutationCommitted()" in APP,
    "the controller mutation signal must reach the immediate-sync scheduler",
)

reconcile = balanced_block(MAIN, "void ChaftController::runRuntimeSnapshotReconcile(")
require(
    "m_reconcileOpenMlsAccessJson" in reconcile,
    "hosted changes must reconcile private-room access",
)
require(
    reconcile.index("reconcileAccessFn(")
    < reconcile.index("latestRuntimeSnapshotValuePreservingTimeline("),
    "private-room access must reconcile before the UI snapshot",
)
require(
    re.search(
        r"finishHostedStoreRefreshAttempt\(\s*operationId,\s*snapshotAccepted\s*\)",
        reconcile,
    )
    is not None,
    "a valid UI snapshot must clear hosted watcher retries even if access maintenance fails",
)
require(
    "snapshotAccepted && reconcileAccessError.isEmpty()" not in reconcile,
    "access maintenance errors must not force the 500ms hosted refresh retry loop",
)
require(
    "private-room access is " in reconcile and "still catching up" in reconcile,
    "access maintenance failures need generic user-facing status copy",
)
require(
    "shouldAttemptOpenMlsAccessReconcile" in reconcile
    and "recordOpenMlsAccessReconcileFailure" in reconcile,
    "access maintenance retries must use bounded backoff",
)
require(
    "retry in about %1" in reconcile,
    "access maintenance status must state the actual retry timing",
)

peer_state = balanced_block(MAIN, "void ChaftController::setPeerUpdateState(")
require(
    "kPeerUpdateFinishedNotifyIntervalMs" in peer_state,
    "unchanged finished timestamps must be coalesced before notifying QML",
)

for field in ("accessState", "localContentReady"):
    require(field in APP, f"App.qml must consume ChannelSnapshot.{field}")
for field in ("provisioningState", "provisioningError"):
    require(field in MAIN, f"desktop actions must consume result DTO field {field}")

require("property string blockedReason" in COMPOSER, "composer needs an explicit block reason")
require("signal blockedActionRequested()" in COMPOSER, "blocked composer needs recovery action")
require(
    "!root.blocked && !root.operationPending" in COMPOSER
    and "!root.canSubmit" in balanced_block(COMPOSER, "function submitDraft("),
    "blocked or duplicate sends must be rejected",
)
picker = balanced_block(APP, "id: attachmentDialog")
drop = balanced_block(COMPOSER, "onDropped: function (drop)")
require(
    "stageAttachments(pendingDraftContext, selectedFiles)" in picker
    and "stageAttachments(root.attachmentDraftContext, drop.urls)" in drop,
    "file selection and drop must stage the full selection in the active draft",
)
require(
    "sendAttachments" not in picker and "sendRequested" not in drop,
    "choosing files must never dispatch a message",
)
require("pendingLocal" in TIMELINE, "pending local messages must be rendered")
require("pendingDeliveryStatus" in TIMELINE, "pending messages need visible delivery state")
require(
    "timelineWithPendingComposerFeedback" in APP,
    "composer operations must be represented optimistically in the timeline",
)

closing = balanced_block(APP, "onClosing: function(closeEvent)")
for fragment in (
    'String(exportJob.state || "idle") === "running"',
    "closeEvent.accepted = false",
    "if (!root.closeAfterWorkspaceExport)",
    "root.closeAfterWorkspaceExport = true",
    "Finishing the workspace export. The window will close when it’s done.",
    '"Keep open"',
    '"keep-open-during-workspace-export"',
):
    require(
        fragment in closing,
        f"window close must wait visibly for a running workspace export: {fragment}",
    )
require(
    closing.index("closeEvent.accepted = false")
    < closing.index("if (!root.closeAfterWorkspaceExport)"),
    "every repeated close attempt must remain rejected while export is running",
)
require(
    'id === "keep-open-during-workspace-export"' in APP
    and "root.closeAfterWorkspaceExport = false" in APP,
    "the deferred close notice must let the user keep Chaft open",
)

export_finished = balanced_block(
    APP, "function onWorkspaceExportFinished(success, outputPath, message)"
)
for fragment in (
    "var closeWhenFinished = root.closeAfterWorkspaceExport",
    "root.closeAfterWorkspaceExport = false",
    "Qt.callLater(function()",
    "root.close()",
):
    require(
        fragment in export_finished,
        f"a deferred window close must resume after export completion: {fragment}",
    )

review_action = balanced_block(APP, 'id.indexOf("review-workspace-export:") === 0')
for fragment in (
    "if (!root.selectWorkspaceId(workspaceId))",
    "Couldn’t switch to the export’s workspace.",
    '"Try again"',
):
    require(
        fragment in review_action,
        f"blocked export-review navigation needs a visible retry: {fragment}",
    )

print("desktop reactivity contract: ok")
