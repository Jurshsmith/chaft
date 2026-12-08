#pragma once

#include <QString>

namespace chaft::desktop {

struct MacInstallContext {
  QString mode; // "atomic_bundle", "homebrew", or "manual_dmg"
  QString appBundlePath;
  QString helperPath;
  QString reason;
};

MacInstallContext
detectMacInstallContext(const QString &executablePathOverride = {});

bool launchMacBundleSwap(const MacInstallContext &context,
                         const QString &stagedBundleDir,
                         const QString &stagedAppPath,
                         const QString &resultPath,
                         QString *errorMessage = nullptr);

} // namespace chaft::desktop
