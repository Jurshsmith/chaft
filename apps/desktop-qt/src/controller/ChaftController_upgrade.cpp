#include "controller/ChaftController.h"

#include "ffi/FfiJsonHelpers.h"
#include "ffi/FfiStringPtr.h"

#include <QDateTime>
#include <QDir>
#include <QFileInfo>
#include <QJsonObject>
#include <QMetaObject>
#include <QPointer>
#include <QUrl>
#include <QUuid>

#include <memory>

namespace chaft::desktop {

QObject *ChaftController::timelineModel() { return &m_timelineModel; }

bool ChaftController::refreshStorageFormatStatus() {
  if (!m_ffiReady || m_rawEventStoreMode ||
      m_storageFormatStatusJson == nullptr || m_freeString == nullptr ||
      !validateRuntimeDataDirForDispatch()) {
    return false;
  }
  const auto runtimeDir = m_runtimeDir;
  const auto identityFile = m_identityFile;
  const auto statusFn = m_storageFormatStatusJson;
  const auto freeString = m_freeString;
  const QPointer<ChaftController> guard(this);
  const auto alive = m_executor.aliveToken();

  return m_executor.submit([alive, guard, statusFn, freeString, runtimeDir,
                            identityFile]() {
    if (!alive->load(std::memory_order_acquire)) {
      return;
    }
    const auto runtimeDirBytes = runtimeDir.toUtf8();
    const auto identityFileBytes = identityFile.toUtf8();
    char *raw = statusFn(runtimeDirBytes.constData(),
                         nullableUtf8(identityFileBytes));
    QString error;
    const auto json = takeFfiString(raw, freeString, &error);
    const auto value =
        error.isEmpty() ? resultValueFromJson(json, &error) : QJsonObject();
    if (!alive->load(std::memory_order_acquire) || guard.isNull()) {
      return;
    }
    QMetaObject::invokeMethod(
        guard.data(),
        [guard, value]() {
          if (guard.isNull() || value.isEmpty()) {
            return;
          }
          const auto map = value.toVariantMap();
          if (guard->m_storageFormatStatus != map) {
            guard->m_storageFormatStatus = map;
            emit guard->storageFormatStatusChanged();
          }
        },
        Qt::QueuedConnection);
  });
}

bool ChaftController::prepareForUpgradeShutdown() {
  if (!m_ffiReady || m_rawEventStoreMode ||
      m_prepareForUpgradeShutdownJson == nullptr || m_freeString == nullptr ||
      !validateRuntimeDataDirForDispatch()) {
    return false;
  }
  const auto runtimeDirBytes = m_runtimeDir.toUtf8();
  const auto identityFileBytes = m_identityFile.toUtf8();
  char *raw = m_prepareForUpgradeShutdownJson(runtimeDirBytes.constData(),
                                              nullableUtf8(identityFileBytes));
  QString error;
  const auto json = takeFfiString(raw, m_freeString, &error);
  const auto value =
      error.isEmpty() ? resultValueFromJson(json, &error) : QJsonObject();
  return !value.isEmpty() && value.value(QStringLiteral("checkpointed")).toBool();
}

QString ChaftController::verifyUpdateFeedV2Json(const QString &requestJson) const {
  if (!m_ffiReady || m_verifyUpdateFeedV2Json == nullptr ||
      m_freeString == nullptr) {
    return {};
  }
  const auto bytes = requestJson.toUtf8();
  char *raw = m_verifyUpdateFeedV2Json(bytes.constData());
  QString error;
  return takeFfiString(raw, m_freeString, &error);
}

void ChaftController::setUpdateSyncBlocked(bool blocked) {
  m_updateSyncBlocked = blocked;
}

bool ChaftController::encryptedBackupSourceAvailable() const {
  if (!m_ffiReady || m_rawEventStoreMode || m_exportEncryptedBackupJson == nullptr ||
      m_freeString == nullptr || !desktopPathWithinLimit(m_runtimeDir)) {
    return false;
  }
  const auto path = m_identityFile.isEmpty()
                        ? QDir(m_runtimeDir).filePath(QStringLiteral("device.json"))
                        : m_identityFile;
  return desktopPathWithinLimit(path) && QFileInfo(path).isFile();
}

bool ChaftController::exportEncryptedBackup(const QString &destinationPath,
                                            const QString &passphrase,
                                            bool includeBlobs) {
  if (!m_ffiReady || m_rawEventStoreMode ||
      m_exportEncryptedBackupJson == nullptr || m_freeString == nullptr) {
    emit encryptedBackupFinished(
        false, QStringLiteral("Encrypted backup is not available."), {});
    return false;
  }
  if (m_encryptedBackupInFlight) {
    emit encryptedBackupFinished(
        false, QStringLiteral("Another backup operation is already running."),
        {});
    return false;
  }

  auto normalizedDest = destinationPath.trimmed();
  const QUrl maybeUrl(normalizedDest);
  if (maybeUrl.isLocalFile()) {
    normalizedDest = maybeUrl.toLocalFile();
  }
  if (!desktopPathWithinLimit(normalizedDest)) {
    emit encryptedBackupFinished(
        false, QStringLiteral("Choose a valid destination file path."), {});
    return false;
  }
  if (passphrase.trimmed().size() < kMinDecryptionKeyKitPassphraseCharacters) {
    emit encryptedBackupFinished(
        false,
        QStringLiteral("Use a backup passphrase with at least %1 characters.")
            .arg(kMinDecryptionKeyKitPassphraseCharacters),
        {});
    return false;
  }
  if (m_runtimeAccessSuspendedUntilUnlock || m_runtimeUnlockRequired) {
    emit encryptedBackupFinished(
        false,
        QStringLiteral(
            "Unlock the workspace before creating an encrypted backup."),
        {});
    return false;
  }
  if (!validateRuntimeDataDirForDispatch()) {
    emit encryptedBackupFinished(
        false, QStringLiteral("Runtime data directory is invalid."), {});
    return false;
  }

  m_encryptedBackupInFlight = true;
  emit encryptedBackupInFlightChanged();

  const auto runtimeDir = m_runtimeDir;
  const auto identityFile = m_identityFile;
  const auto exportFn = m_exportEncryptedBackupJson;
  const auto freeString = m_freeString;
  const QPointer<ChaftController> guard(this);
  const auto alive = m_executor.aliveToken();
  auto passBytes = std::shared_ptr<QByteArray>(
      new QByteArray(passphrase.toUtf8()), [](QByteArray *buf) {
        if (buf != nullptr) {
          secureWipeByteArray(*buf);
          delete buf;
        }
      });

  const bool submitted = m_executor.submit([alive, guard, exportFn, freeString,
                                            runtimeDir, identityFile,
                                            normalizedDest, passBytes,
                                            includeBlobs]() {
    if (!alive->load(std::memory_order_acquire)) {
      secureWipeByteArray(*passBytes);
      return;
    }

    const auto runtimeDirBytes = runtimeDir.toUtf8();
    const auto identityFileBytes = identityFile.toUtf8();
    const auto destBytes = normalizedDest.toUtf8();
    char *raw = exportFn(runtimeDirBytes.constData(),
                         nullableUtf8(identityFileBytes),
                         destBytes.constData(), passBytes->constData(),
                         includeBlobs);
    secureWipeByteArray(*passBytes);

    QString error;
    const auto json = takeFfiString(raw, freeString, &error);
    const auto value =
        error.isEmpty() ? resultValueFromJson(json, &error) : QJsonObject();
    if (!alive->load(std::memory_order_acquire) || guard.isNull()) {
      return;
    }
    QMetaObject::invokeMethod(
        guard.data(),
        [guard, value, error, normalizedDest]() {
          if (guard.isNull()) {
            return;
          }
          guard->m_encryptedBackupInFlight = false;
          emit guard->encryptedBackupInFlightChanged();
          if (value.isEmpty()) {
            guard->handleRuntimeUnlockFailure(error);
            emit guard->encryptedBackupFinished(
                false,
                error.isEmpty()
                    ? QStringLiteral("Encrypted backup failed.")
                    : friendlyRuntimeStatusText(error),
                {});
            return;
          }
          emit guard->encryptedBackupFinished(
              true,
              QStringLiteral("Encrypted backup saved to %1.")
                  .arg(QDir::toNativeSeparators(normalizedDest)),
              value.toVariantMap());
        },
        Qt::QueuedConnection);
  });
  if (!submitted) {
    secureWipeByteArray(*passBytes);
    m_encryptedBackupInFlight = false;
    emit encryptedBackupInFlightChanged();
    emit encryptedBackupFinished(
        false, QStringLiteral("Encrypted backup could not start."), {});
    return false;
  }
  return true;
}

bool ChaftController::restoreEncryptedBackup(const QString &backupPath,
                                             const QString &targetDataDir,
                                             const QString &passphrase) {
  if (!m_ffiReady || m_restoreEncryptedBackupJson == nullptr ||
      m_freeString == nullptr) {
    emit encryptedBackupRestored(
        false, QStringLiteral("Encrypted backup restore is not available."),
        {});
    return false;
  }
  if (m_encryptedBackupInFlight) {
    emit encryptedBackupRestored(
        false, QStringLiteral("Another backup operation is already running."),
        {});
    return false;
  }

  auto normalizedBackup = backupPath.trimmed();
  const QUrl maybeBackupUrl(normalizedBackup);
  if (maybeBackupUrl.isLocalFile()) {
    normalizedBackup = maybeBackupUrl.toLocalFile();
  }
  auto normalizedTarget = targetDataDir.trimmed();
  const QUrl maybeTargetUrl(normalizedTarget);
  if (maybeTargetUrl.isLocalFile()) {
    normalizedTarget = maybeTargetUrl.toLocalFile();
  }
  if (targetDataDir.trimmed().isEmpty() && desktopPathWithinLimit(m_runtimeDir)) {
    // The runtime verifies the archive before creating this separate profile.
    // Keep it alongside the active data directory so restore never writes into it.
    const auto folderName =
        QStringLiteral("Chaft Restored %1 %2")
            .arg(QDateTime::currentDateTimeUtc().toString(QStringLiteral("yyyy-MM-dd")),
                 QUuid::createUuid().toString(QUuid::WithoutBraces));
    normalizedTarget = QFileInfo(m_runtimeDir).absoluteDir().filePath(folderName);
  }
  if (!desktopPathWithinLimit(normalizedBackup) ||
      !desktopPathWithinLimit(normalizedTarget)) {
    emit encryptedBackupRestored(
        false, QStringLiteral("Choose valid backup and target paths."), {});
    return false;
  }
  const auto activeProfile = QFileInfo(m_runtimeDir).canonicalFilePath();
  const QFileInfo targetInfo(normalizedTarget);
  auto resolvedTarget = targetInfo.canonicalFilePath();
  if (resolvedTarget.isEmpty()) {
    const auto parent = targetInfo.dir().canonicalPath();
    resolvedTarget = parent.isEmpty() ? targetInfo.absoluteFilePath()
                                     : QDir(parent).absoluteFilePath(targetInfo.fileName());
  }
  if (!activeProfile.isEmpty()) {
    const auto relative = QDir(activeProfile).relativeFilePath(resolvedTarget);
    if (!QFileInfo(relative).isAbsolute() && relative != QStringLiteral("..") &&
        !relative.startsWith(QStringLiteral("../"))) {
      emit encryptedBackupRestored(
          false, QStringLiteral("Choose a restore folder outside the current profile."), {});
      return false;
    }
  }
  if (passphrase.trimmed().isEmpty()) {
    emit encryptedBackupRestored(
        false, QStringLiteral("Enter the backup passphrase to restore."), {});
    return false;
  }

  m_encryptedBackupInFlight = true;
  emit encryptedBackupInFlightChanged();

  const auto restoreFn = m_restoreEncryptedBackupJson;
  const auto freeString = m_freeString;
  const QPointer<ChaftController> guard(this);
  const auto alive = m_executor.aliveToken();
  auto passBytes = std::shared_ptr<QByteArray>(
      new QByteArray(passphrase.toUtf8()), [](QByteArray *buf) {
        if (buf != nullptr) {
          secureWipeByteArray(*buf);
          delete buf;
        }
      });

  const bool submitted = m_executor.submit([alive, guard, restoreFn, freeString,
                                            normalizedBackup, normalizedTarget,
                                            passBytes]() {
    if (!alive->load(std::memory_order_acquire)) {
      secureWipeByteArray(*passBytes);
      return;
    }

    const auto backupBytes = normalizedBackup.toUtf8();
    const auto targetBytes = normalizedTarget.toUtf8();
    char *raw = restoreFn(backupBytes.constData(), targetBytes.constData(),
                          passBytes->constData());
    secureWipeByteArray(*passBytes);

    QString error;
    const auto json = takeFfiString(raw, freeString, &error);
    const auto value =
        error.isEmpty() ? resultValueFromJson(json, &error) : QJsonObject();
    if (!alive->load(std::memory_order_acquire) || guard.isNull()) {
      return;
    }
    QMetaObject::invokeMethod(
        guard.data(),
        [guard, value, error, normalizedTarget]() {
          if (guard.isNull()) {
            return;
          }
          guard->m_encryptedBackupInFlight = false;
          emit guard->encryptedBackupInFlightChanged();
          if (value.isEmpty()) {
            emit guard->encryptedBackupRestored(
                false,
                error.isEmpty()
                    ? QStringLiteral("Encrypted backup restore failed.")
                    : friendlyRuntimeStatusText(error),
                {});
            return;
          }
          auto summary = value.toVariantMap();
          const auto target = summary.value(QStringLiteral("targetDataDir"), normalizedTarget).toString();
          summary.insert(QStringLiteral("savedToLocalProfiles"),
                         guard->rememberRestoredRuntimeProfile(target));
          emit guard->encryptedBackupRestored(
              true,
              QStringLiteral("Backup verified and restored to %1.")
                  .arg(QDir::toNativeSeparators(target)),
              summary);
        },
        Qt::QueuedConnection);
  });
  if (!submitted) {
    secureWipeByteArray(*passBytes);
    m_encryptedBackupInFlight = false;
    emit encryptedBackupInFlightChanged();
    emit encryptedBackupRestored(
        false, QStringLiteral("Encrypted backup restore could not start."), {});
    return false;
  }
  return true;
}

} // namespace chaft::desktop
