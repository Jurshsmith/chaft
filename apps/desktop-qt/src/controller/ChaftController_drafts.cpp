#include "controller/ChaftController.h"

#include "config/DesktopConfigStore.h"
#include "ffi/FfiJsonHelpers.h"
#include "ffi/FfiStringPtr.h"

#include <QJsonDocument>
#include <QMetaObject>
#include <QMutexLocker>
#include <QPointer>

#include <utility>

namespace chaft::desktop {

void ChaftController::loadPrivateComposerDrafts() {
  if (m_composerDraftStoreChecked || m_runtimeAccessSuspendedUntilUnlock ||
      m_runtimeUnlockRequired) {
    return;
  }
  m_composerDraftStoreChecked = true;
  if (m_loadDesktopDrafts == nullptr || m_saveDesktopDrafts == nullptr ||
      !validateRuntimePathsForDispatch()) {
    emit composerDraftsChanged();
    return;
  }
  const auto runtimeDir = m_runtimeDir.toUtf8();
  const auto identityFile = m_identityFile.toUtf8();
  QString error;
  auto json = takeFfiString(
      m_loadDesktopDrafts(runtimeDir.constData(),
                          identityFile.isEmpty() ? nullptr : identityFile.constData()),
      m_freeString, &error);
  const auto value = error.isEmpty() ? resultValueFromJson(json, &error) : QJsonObject();
  json.fill('\0');
  if (value.isEmpty()) {
    emit composerDraftsChanged();
    return;
  }

  m_composerDraftsLoaded = true;
  const auto saved = value.value(QStringLiteral("drafts"));
  const auto legacy = loadLegacyComposerDrafts(m_runtimeDir);
  m_legacyDraftsAwaitingMigration = !legacy.isEmpty();
  if (saved.isObject()) {
    rememberComposerDraftWrite(saved.toObject().toVariantMap(), true);
  } else if (m_legacyDraftsAwaitingMigration) {
    m_composerDrafts = {{QStringLiteral("text"), legacy}};
    m_draftSaveNeedsRetry = true;
    saveComposerDrafts(m_composerDrafts);
  }
  emit composerDraftsChanged();
}

bool ChaftController::writeComposerDraftSnapshot(
    const std::shared_ptr<DraftSaveGate> &gate, quint64 ticket,
    const QVariantMap &drafts, const QByteArray &runtimeDir,
    const QByteArray &identityFile, RuntimeSaveDesktopDraftsResultJsonFn save,
    FreeStringFn freeString) {
  const QMutexLocker lock(&gate->mutex);
  if (ticket <= gate->latestTicket) {
    return false;
  }
  // An explicit save or lock makes queued jobs carrying older snapshots stale,
  // even when its own disk write fails and the user chooses to discard.
  gate->latestTicket = ticket;
  auto payload = QJsonDocument(QJsonObject::fromVariantMap(drafts))
                     .toJson(QJsonDocument::Compact);
  QString error;
  const auto json = takeFfiString(
      save(runtimeDir.constData(),
           identityFile.isEmpty() ? nullptr : identityFile.constData(),
           payload.constData()),
      freeString, &error);
  payload.fill('\0');
  const auto result = error.isEmpty() ? resultValueFromJson(json, &error) : QJsonObject();
  return result.value(QStringLiteral("saved")).toBool();
}

void ChaftController::rememberComposerDraftWrite(const QVariantMap &drafts, bool saved) {
  m_draftSaveNeedsRetry = !saved;
  if (!saved) {
    return;
  }
  m_composerDrafts = drafts;
  if (m_legacyDraftsAwaitingMigration) {
    m_legacyDraftsAwaitingMigration = false;
    m_removeLegacyComposerDrafts = true;
    persistDesktopConfig();
  }
}

bool ChaftController::saveComposerDrafts(const QVariantMap &drafts) {
  if (m_runtimeAccessSuspendedUntilUnlock || m_runtimeUnlockRequired ||
      !m_composerDraftsLoaded || m_saveDesktopDrafts == nullptr) {
    return false;
  }
  const auto hadWorker = m_runningDraftSaveTicket != 0;
  m_runningDraftSaveTicket = 0;
  m_queuedComposerDraftSave.reset();
  if (!hadWorker && !m_draftSaveNeedsRetry && m_composerDrafts == drafts) {
    return true;
  }
  const auto saved = writeComposerDraftSnapshot(
      m_draftSaveGate, ++m_nextDraftSaveTicket, drafts, m_runtimeDir.toUtf8(),
      m_identityFile.toUtf8(), m_saveDesktopDrafts, m_freeString);
  rememberComposerDraftWrite(drafts, saved);
  return saved;
}

bool ChaftController::queueComposerDraftSave(const QVariantMap &drafts, int revision) {
  if (m_runtimeAccessSuspendedUntilUnlock || m_runtimeUnlockRequired ||
      !m_composerDraftsLoaded || m_saveDesktopDrafts == nullptr ||
      m_executor.isShuttingDown()) {
    return false;
  }
  m_queuedComposerDraftSave = DraftSaveRequest{drafts, revision};
  startQueuedComposerDraftSave();
  return true;
}

void ChaftController::startQueuedComposerDraftSave() {
  if (m_runningDraftSaveTicket != 0 || !m_queuedComposerDraftSave) {
    return;
  }

  auto job = std::move(*m_queuedComposerDraftSave);
  m_queuedComposerDraftSave.reset();
  const auto revision = job.revision;
  const auto ticket = ++m_nextDraftSaveTicket;
  m_runningDraftSaveTicket = ticket;
  const QPointer<ChaftController> guard(this);
  if (!m_executor.submit([guard, job = std::move(job), ticket, gate = m_draftSaveGate,
                         runtimeDir = m_runtimeDir.toUtf8(), identityFile = m_identityFile.toUtf8(),
                         save = m_saveDesktopDrafts, freeString = m_freeString]() {
        const auto saved = writeComposerDraftSnapshot(
            gate, ticket, job.drafts, runtimeDir, identityFile, save, freeString);
        if (!guard) {
          return;
        }
        QMetaObject::invokeMethod(
            guard.data(),
            [guard, job, saved, ticket]() {
              if (!guard || guard->m_runningDraftSaveTicket != ticket) {
                return;
              }
              guard->m_runningDraftSaveTicket = 0;
              guard->rememberComposerDraftWrite(job.drafts, saved);
              emit guard->composerDraftSaveFinished(job.revision, saved);
              guard->startQueuedComposerDraftSave();
            },
            Qt::QueuedConnection);
      })) {
    m_runningDraftSaveTicket = 0;
    emit composerDraftSaveFinished(revision, false);
  }
}

void ChaftController::invalidateComposerDraftSaves() {
  m_runningDraftSaveTicket = 0;
  m_queuedComposerDraftSave.reset();
  m_legacyDraftsAwaitingMigration = false;
  const QMutexLocker lock(&m_draftSaveGate->mutex);
  m_draftSaveGate->latestTicket = ++m_nextDraftSaveTicket;
}

} // namespace chaft::desktop
