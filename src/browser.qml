import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import QtWebEngine

ApplicationWindow {
    id: win

    readonly property string home: "https://duckduckgo.com/"
    readonly property string start: Qt.application.arguments[1] || ""

    function toUrl(text) {
        const t = text.trim();
        if (!t) return home;
        if (/^(https?|file):\/\//i.test(t) || /^about:/i.test(t)) return t;
        if (t.startsWith("/")) return "file://" + t.split("/").map(encodeURIComponent).join("/");
        if (/^(localhost|127\.0\.0\.1)([:\/]|$)/i.test(t)) return "http://" + t;
        if (/^[^\s\/]+\.[^\s.]/.test(t) && !/\s/.test(t)) return "https://" + t;
        return home + "?q=" + encodeURIComponent(t);
    }

    function selfCheck() {
        return [
            ["", home], ["example.com/a b", home + "?q=example.com%2Fa%20b"],
            ["example.com/a?b=c", "https://example.com/a?b=c"],
            ["HTTP://a.com", "HTTP://a.com"], ["localhost:80", "http://localhost:80"],
            ["/a b#.html", "file:///a%20b%23.html"], ["rust & c++", home + "?q=rust%20%26%20c%2B%2B"],
            ["javascript:alert(1)", home + "?q=javascript%3Aalert(1)"],
        ].every(([text, url]) => toUrl(text) === url);
    }

    width: 1100
    height: 760
    minimumWidth: 400
    minimumHeight: 300
    visible: true
    title: web.title ? web.title + " - TinyBrowser" : "TinyBrowser"
    palette { window: "#1c1d24"; windowText: "#e8e8f0"; button: "#1c1d24"; buttonText: "#e8e8f0"
              base: "#2b2d38"; text: "#f2f2f7"; placeholderText: "#9a9cb0"; mid: "#3a3d4c"
              highlight: "#3d5bc4"; highlightedText: "#ffffff" }

    Shortcut { sequence: "Ctrl+L"; onActivated: address.forceActiveFocus() }
    Shortcut { sequences: ["F5", "Ctrl+R"]; onActivated: web.reload() }
    Shortcut { sequence: "Alt+Left"; onActivated: web.goBack() }
    Shortcut { sequence: "Alt+Right"; onActivated: web.goForward() }
    Shortcut {
        // Only when needed, so websites can use Esc too.
        sequence: "Escape"
        enabled: web.isFullScreen || web.loading || address.activeFocus
        onActivated: {
            if (web.isFullScreen) web.triggerWebAction(WebEngineView.ExitFullScreen);
            else if (web.loading) web.stop();
            web.forceActiveFocus();
        }
    }

    header: ToolBar {
        visible: !web.isFullScreen
        RowLayout {
            anchors.fill: parent
            ToolButton { text: "‹"; Accessible.name: "Back"; enabled: web.canGoBack; onClicked: web.goBack() }
            ToolButton { text: "›"; Accessible.name: "Forward"; enabled: web.canGoForward; onClicked: web.goForward() }
            ToolButton {
                text: web.loading ? "×" : "↻"
                Accessible.name: web.loading ? "Stop" : "Reload"
                onClicked: web.loading ? web.stop() : web.reload()
            }
            Label {
                text: "Not secure"
                color: "#ff8a7a"
                visible: web.url.toString().startsWith("http:")
            }
            TextField {
                id: address
                objectName: "address"
                Layout.fillWidth: true
                placeholderText: "Search or type an address"
                Accessible.name: "Address"
                // Show the start, so a long address can't hide the website's name.
                function showUrl() { text = web.url; cursorPosition = 0; }
                onActiveFocusChanged: activeFocus ? selectAll() : showUrl()
                onAccepted: {
                    web.url = win.toUrl(text);
                    web.forceActiveFocus();
                }
            }
        }
    }

    WebEngineView {
        id: web
        objectName: "web"
        anchors.fill: parent
        focus: true
        url: win.start === "--check" ? "about:blank" : win.toUrl(win.start)
        // Nothing is saved to disk: no cookies, history or cached files.
        profile: WebEngineProfile { offTheRecord: true }
        settings.fullScreenSupportEnabled: true

        onUrlChanged: if (!address.activeFocus) address.showUrl()
        // shortcut: new windows replace this page, so some login popups fail. Add tabs to fix this.
        // Setting url skips Chromium's checks, so only allow web addresses.
        onNewWindowRequested: request => {
            if (request.userInitiated && /^https?:/.test(request.requestedUrl))
                url = request.requestedUrl;
        }
        onFullScreenRequested: request => {
            request.toggleOn ? win.showFullScreen() : win.showNormal();
            request.accept();
        }
        onLoadingChanged: if (loading) crashed.visible = false
        onRenderProcessTerminated: status => {
            crashed.visible = status !== WebEngineView.NormalTerminationStatus;
        }

        Label {
            id: crashed
            anchors.centerIn: parent
            visible: false
            padding: 16
            text: "This page crashed. Press F5 to reload it."
            background: Rectangle { color: "#1c1d24" }
        }
    }
}
