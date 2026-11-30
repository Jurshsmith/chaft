#include "models/TimelineListModel.h"

#include <QHash>
#include <QSet>

namespace chaft::desktop {

TimelineListModel::TimelineListModel(QObject *parent)
    : QAbstractListModel(parent) {}

int TimelineListModel::rowCount(const QModelIndex &parent) const {
  if (parent.isValid()) {
    return 0;
  }
  return static_cast<int>(m_entries.size());
}

QVariant TimelineListModel::data(const QModelIndex &index, int role) const {
  if (!index.isValid() || index.row() < 0 ||
      index.row() >= static_cast<int>(m_entries.size())) {
    return {};
  }
  const auto &entry = m_entries.at(index.row());
  switch (role) {
  case RowDataRole:
    return entry.data;
  case RowKeyRole:
    return entry.key;
  case MessageIdRole:
    return entry.data.value(QStringLiteral("messageId"));
  case EventIdRole:
    return entry.data.value(QStringLiteral("eventId"));
  case ChannelIdRole:
    return entry.data.value(QStringLiteral("channelId"));
  case AuthorDeviceIdRole:
    return entry.data.value(QStringLiteral("authorDeviceId"));
  case AuthorNameRole:
    return entry.data.value(QStringLiteral("authorName"));
  case BodyTextRole:
    return entry.data.value(QStringLiteral("bodyText"));
  case KindRole:
    return entry.data.value(QStringLiteral("kind"));
  case CreatedAtMsRole:
    return entry.data.value(QStringLiteral("createdAtMs"));
  default:
    return {};
  }
}

QHash<int, QByteArray> TimelineListModel::roleNames() const {
  return {
      {RowDataRole, "rowData"},
      {RowKeyRole, "rowKey"},
      {MessageIdRole, "messageId"},
      {EventIdRole, "eventId"},
      {ChannelIdRole, "channelId"},
      {AuthorDeviceIdRole, "authorDeviceId"},
      {AuthorNameRole, "authorName"},
      {BodyTextRole, "bodyText"},
      {KindRole, "kind"},
      {CreatedAtMsRole, "createdAtMs"},
  };
}

QString TimelineListModel::stableKeyForRow(const QVariantMap &row,
                                           int fallbackIndex) {
  const auto eventId = row.value(QStringLiteral("eventId")).toString().trimmed();
  if (!eventId.isEmpty()) {
    return QStringLiteral("evt:") + eventId;
  }
  const auto messageId =
      row.value(QStringLiteral("messageId")).toString().trimmed();
  if (!messageId.isEmpty()) {
    return QStringLiteral("msg:") + messageId;
  }
  const auto id = row.value(QStringLiteral("id")).toString().trimmed();
  if (!id.isEmpty()) {
    return QStringLiteral("id:") + id;
  }
  return QStringLiteral("idx:%1").arg(fallbackIndex);
}

void TimelineListModel::clear() {
  if (m_entries.isEmpty()) {
    return;
  }
  beginRemoveRows(QModelIndex(), 0, static_cast<int>(m_entries.size()) - 1);
  m_entries.clear();
  endRemoveRows();
  emit countChanged();
}

void TimelineListModel::syncFromVariantList(const QVariantList &rows) {
  QVector<Entry> nextEntries;
  nextEntries.reserve(rows.size());
  QHash<QString, int> nextDupSuffix;
  nextDupSuffix.reserve(rows.size());
  QSet<QString> usedKeys;
  usedKeys.reserve(rows.size());
  for (int i = 0; i < rows.size(); ++i) {
    const auto map = rows.at(i).toMap();
    const auto baseKey = stableKeyForRow(map, i);
    auto key = baseKey;
    if (usedKeys.contains(key)) {
      int suffix = nextDupSuffix.value(baseKey, 1);
      do {
        key = QStringLiteral("%1#dup:%2").arg(baseKey).arg(suffix);
        ++suffix;
      } while (usedKeys.contains(key));
      nextDupSuffix.insert(baseKey, suffix);
    }
    usedKeys.insert(key);
    nextEntries.push_back(Entry{std::move(key), map});
  }

  const int oldCount = static_cast<int>(m_entries.size());
  const int newCount = static_cast<int>(nextEntries.size());

  // Fast path: empty -> non-empty
  if (oldCount == 0 && newCount > 0) {
    beginInsertRows(QModelIndex(), 0, newCount - 1);
    m_entries = std::move(nextEntries);
    endInsertRows();
    emit countChanged();
    return;
  }

  // Fast path: non-empty -> empty
  if (newCount == 0) {
    clear();
    return;
  }

  // Fast path: pure append (common case when sending/receiving messages)
  bool isPureAppend = newCount >= oldCount;
  if (isPureAppend) {
    for (int i = 0; i < oldCount; ++i) {
      if (m_entries[i].key != nextEntries[i].key) {
        isPureAppend = false;
        break;
      }
    }
  }
  if (isPureAppend) {
    for (int i = 0; i < oldCount; ++i) {
      if (m_entries[i].data != nextEntries[i].data) {
        m_entries[i].data = nextEntries[i].data;
        const auto idx = index(i, 0);
        emit dataChanged(idx, idx);
      }
    }
    if (newCount > oldCount) {
      beginInsertRows(QModelIndex(), oldCount, newCount - 1);
      for (int i = oldCount; i < newCount; ++i) {
        m_entries.push_back(std::move(nextEntries[i]));
      }
      endInsertRows();
      emit countChanged();
    }
    return;
  }

  // General incremental diff: remove stale keys, then insert/update in order.
  QHash<QString, int> nextPositions;
  nextPositions.reserve(newCount);
  for (int i = 0; i < newCount; ++i) {
    nextPositions.insert(nextEntries[i].key, i);
  }

  bool countDidChange = false;
  for (int i = static_cast<int>(m_entries.size()) - 1; i >= 0; --i) {
    if (!nextPositions.contains(m_entries[i].key)) {
      beginRemoveRows(QModelIndex(), i, i);
      m_entries.removeAt(i);
      endRemoveRows();
      countDidChange = true;
    }
  }

  for (int target = 0; target < newCount; ++target) {
    const auto &desired = nextEntries[target];
    int existing = -1;
    for (int j = target; j < static_cast<int>(m_entries.size()); ++j) {
      if (m_entries[j].key == desired.key) {
        existing = j;
        break;
      }
    }

    if (existing == -1) {
      beginInsertRows(QModelIndex(), target, target);
      m_entries.insert(target, desired);
      endInsertRows();
      countDidChange = true;
    } else {
      if (existing != target) {
        beginMoveRows(QModelIndex(), existing, existing, QModelIndex(), target);
        m_entries.move(existing, target);
        endMoveRows();
      }
      if (m_entries[target].data != desired.data) {
        m_entries[target].data = desired.data;
        const auto idx = index(target, 0);
        emit dataChanged(idx, idx);
      }
    }
  }

  if (static_cast<int>(m_entries.size()) > newCount) {
    beginRemoveRows(QModelIndex(), newCount,
                    static_cast<int>(m_entries.size()) - 1);
    m_entries.resize(newCount);
    endRemoveRows();
    countDidChange = true;
  }

  if (countDidChange) {
    emit countChanged();
  }
}

QVariantMap TimelineListModel::rowAt(int index) const {
  if (index < 0 || index >= static_cast<int>(m_entries.size())) {
    return {};
  }
  return m_entries.at(index).data;
}

int TimelineListModel::indexOfKey(const QString &key) const {
  for (int i = 0; i < static_cast<int>(m_entries.size()); ++i) {
    if (m_entries[i].key == key) {
      return i;
    }
  }
  return -1;
}

} // namespace chaft::desktop
