#pragma once

#include <QString>

namespace chaft::desktop {

QString macOpenAtLoginStatus();
bool macSetOpenAtLoginEnabled(bool enabled);
bool macOpenLoginItemsSettings();

} // namespace chaft::desktop
