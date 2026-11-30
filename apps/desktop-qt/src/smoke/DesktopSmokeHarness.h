#pragma once

#include <QCoreApplication>
#include <QQmlApplicationEngine>

namespace chaft::desktop {

class ChaftController;

void applyDesktopLaunchEnvironment(int argc, char *argv[]);
void configureDesktopSmoke(QCoreApplication *app, ChaftController *controller,
                           QQmlApplicationEngine *engine);

} // namespace chaft::desktop
