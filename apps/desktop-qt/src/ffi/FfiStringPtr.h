#pragma once

#include <QByteArray>
#include <QString>
#include <QtGlobal>

#include <cstddef>
#include <cstring>
#include <memory>

#if defined(Q_OS_WIN)
#ifndef NOMINMAX
#define NOMINMAX
#endif
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#include <windows.h>
#elif defined(__GLIBC__) || defined(__linux__) || defined(__FreeBSD__) || \
    defined(__OpenBSD__)
#include <strings.h>
#endif

namespace chaft::desktop {

using FreeStringFn = void (*)(char *);

struct FfiStringDeleter {
  FreeStringFn freeFn = nullptr;

  void operator()(char *ptr) const noexcept {
    if (ptr != nullptr && freeFn != nullptr) {
      freeFn(ptr);
    }
  }
};

using FfiStringPtr = std::unique_ptr<char, FfiStringDeleter>;

inline FfiStringPtr wrapFfiString(char *raw, FreeStringFn freeFn) noexcept {
  return FfiStringPtr(raw, FfiStringDeleter{freeFn});
}

inline QByteArray takeBoundedFfiString(char *raw, FreeStringFn freeFn,
                                       qsizetype maxBytes,
                                       const QString &label,
                                       QString *errorMessage = nullptr) {
  const auto owned = wrapFfiString(raw, freeFn);
  if (!owned) {
    if (errorMessage != nullptr) {
      *errorMessage = label.isEmpty()
                          ? QStringLiteral("Chaft core returned a null string")
                          : QStringLiteral("%1 returned no data").arg(label);
    }
    return {};
  }

  const char *cursor = owned.get();
  qsizetype length = 0;
  while (length <= maxBytes && cursor[length] != '\0') {
    ++length;
  }
  if (length > maxBytes) {
    if (errorMessage != nullptr) {
      *errorMessage =
          label.isEmpty()
              ? QStringLiteral(
                    "Chaft core response exceeded desktop safety limit")
              : QStringLiteral("%1 response exceeded desktop safety limit")
                    .arg(label);
    }
    return {};
  }
  return QByteArray(cursor, length);
}

inline QByteArray takeBoundedFfiString(char *raw, FreeStringFn freeFn,
                                       qsizetype maxBytes,
                                       QString *errorMessage = nullptr) {
  return takeBoundedFfiString(raw, freeFn, maxBytes, QString(), errorMessage);
}

inline QByteArray takeFfiString(char *raw, FreeStringFn freeFn,
                                QString *errorMessage = nullptr,
                                qsizetype maxBytes = 16 * 1024 * 1024) {
  return takeBoundedFfiString(raw, freeFn, maxBytes, errorMessage);
}

inline void secureWipeBytes(void *data, std::size_t size) noexcept {
  if (data == nullptr || size == 0) {
    return;
  }
#if defined(Q_OS_WIN)
  SecureZeroMemory(data, size);
#elif defined(__APPLE__)
  memset_s(data, size, 0, size);
#elif defined(__GLIBC__) || defined(__linux__) || defined(__FreeBSD__) || \
    defined(__OpenBSD__)
  explicit_bzero(data, size);
#else
  volatile unsigned char *p = static_cast<volatile unsigned char *>(data);
  for (std::size_t i = 0; i < size; ++i) {
    p[i] = 0;
  }
#endif
}

inline void secureWipeByteArray(QByteArray &buffer) noexcept {
  if (!buffer.isEmpty()) {
    secureWipeBytes(buffer.data(), static_cast<std::size_t>(buffer.size()));
    buffer.clear();
  }
}

inline void secureWipeString(QString &text) noexcept {
  if (!text.isEmpty()) {
    secureWipeBytes(text.data(),
                    static_cast<std::size_t>(text.size()) * sizeof(QChar));
    text.clear();
  }
}

} // namespace chaft::desktop
