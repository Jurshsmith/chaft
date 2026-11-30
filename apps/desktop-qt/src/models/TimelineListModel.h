#pragma once

#include <QAbstractListModel>
#include <QByteArray>
#include <QHash>
#include <QString>
#include <QVariant>
#include <QVariantList>
#include <QVariantMap>
#include <QVector>

namespace chaft::desktop {

/// Incremental `QAbstractListModel` for workspace timeline rows.
///
/// Diffs updated timeline arrays by stable row identity (`eventId` / `messageId`
/// / `id`) so appending a new message, toggling a reaction, or editing text
/// updates only the changed rows instead of tearing down every QML delegate.
class TimelineListModel : public QAbstractListModel {
  Q_OBJECT
  Q_PROPERTY(int count READ rowCount NOTIFY countChanged)

public:
  enum Roles {
    RowDataRole = Qt::UserRole + 1,
    RowKeyRole,
    MessageIdRole,
    EventIdRole,
    ChannelIdRole,
    AuthorDeviceIdRole,
    AuthorNameRole,
    BodyTextRole,
    KindRole,
    CreatedAtMsRole,
  };

  explicit TimelineListModel(QObject *parent = nullptr);

  int rowCount(const QModelIndex &parent = QModelIndex()) const override;
  QVariant data(const QModelIndex &index,
                int role = Qt::DisplayRole) const override;
  QHash<int, QByteArray> roleNames() const override;

  void syncFromVariantList(const QVariantList &rows);
  void clear();

  Q_INVOKABLE QVariantMap rowAt(int index) const;
  Q_INVOKABLE int indexOfKey(const QString &key) const;

signals:
  void countChanged();

private:
  struct Entry {
    QString key;
    QVariantMap data;
  };

  static QString stableKeyForRow(const QVariantMap &row, int fallbackIndex);

  QVector<Entry> m_entries;
};

} // namespace chaft::desktop
