// Qt only has a C++ interface, so this connects it to Rust.
#include <QGuiApplication>
#include <QQmlApplicationEngine>
#include <QVariant>
#include <QtWebEngineQuick/qtwebenginequickglobal.h>

extern "C" int run_browser(int argc, char **argv, const char *qml, bool check) {
  QtWebEngineQuick::initialize();
  QGuiApplication app(argc, argv);
  app.setApplicationName("TinyBrowser");
  app.setDesktopFileName("tinybrowser");
  QQmlApplicationEngine engine;
  engine.loadData(qml, QUrl("qrc:/browser.qml"));
  if (engine.rootObjects().isEmpty()) return 1;
  if (!check) return app.exec();
  QVariant ok;
  QMetaObject::invokeMethod(engine.rootObjects().first(), "selfCheck", Q_RETURN_ARG(QVariant, ok));
  return ok.toBool() ? 0 : 1;
}
