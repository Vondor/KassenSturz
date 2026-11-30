// SPDX-FileCopyrightText: 2026 KassenSturz contributors
// SPDX-License-Identifier: GPL-3.0-or-later
// check-panel: request review in the chat's window

// Opens AiRequestReview.qml on the stand-ins for the Rust objects (fakes/)
// and checks that the look at a request opens in the window the chat is
// in (issues #1511, #1512): the chat panel moves between the main window's
// sidebar and a window of its own (Main.qml, `detachChat`), and the review
// went with Kirigami's own choice of parent, the main window, so it showed
// behind the chat window. `tools/check-panel.sh` runs it and fails on the
// first FAIL line or on any QML warning about a binding or a type.

import QtQuick
import QtQuick.Controls as Controls
import org.kde.kirigami as Kirigami
import io.github.vondor.kassensturz

Kirigami.ApplicationWindow {
    id: window

    width: 800
    height: 700
    visible: true
    property bool failed: false
    property int step: 0

    function check(ok, what) {
        if (!ok) {
            console.log("FAIL: " + what);
            failed = true;
        }
    }

    AiSwitch {
        id: ai
    }

    AiChat {
        id: chat
    }

    // Where the chat sits in the main window.
    Item {
        id: sidebar

        anchors.fill: parent
        readonly property Item overlay: Controls.Overlay.overlay

        AiRequestReview {
            id: review

            ai: ai
            chat: chat
        }
    }

    // The chat's own window, as Main.qml's `chatWindow`.
    Controls.ApplicationWindow {
        id: chatWindow

        width: 400
        height: 600
        visible: true

        Item {
            id: chatHolder

            anchors.fill: parent
            readonly property Item overlay: Controls.Overlay.overlay
        }
    }

    // The window of the review, a popup among the item's data.
    function dialog() {
        for (let i = 0; i < review.data.length; ++i) {
            if (review.data[i].customFooterActions !== undefined) {
                return review.data[i];
            }
        }
        return null;
    }

    function request(body) {
        return {address: "https://ai.example.org/v1", model: "example-model", body: body, leftOut: 0};
    }

    Timer {
        interval: 700
        repeat: true
        running: true
        onTriggered: {
            const shown = window.dialog();
            switch (window.step) {
            case 0:
                window.check(shown !== null, "the review has a window");
                window.check(sidebar.overlay !== null && chatHolder.overlay !== null && sidebar.overlay !== chatHolder.overlay, "the two windows have overlays of their own");
                window.check(shown.parent === sidebar.overlay, "in the sidebar the review belongs to the main window");
                // The chat moves into its own window.
                review.parent = chatHolder;
                break;
            case 1:
                window.check(shown.parent === chatHolder.overlay, "with the chat in its own window, so does the review");
                review.show(window.request("first"));
                break;
            case 2:
                window.check(shown.visible, "the request is shown");
                window.check(shown.parent === chatHolder.overlay, "in the chat's window");
                shown.customFooterActions[1].trigger();
                break;
            case 3:
                window.check(!shown.visible, "closed after Don't send");
                // And back into the sidebar, once the window has closed (the
                // panel moves only when the user moves it).
                review.parent = sidebar;
                break;
            case 4:
                window.check(shown.parent === sidebar.overlay, "back in the sidebar, the review belongs to the main window again");
                review.show(window.request("second"));
                break;
            case 5:
                window.check(shown.visible && shown.parent === sidebar.overlay, "the next request shows in the main window");
                shown.customFooterActions[1].trigger();
                break;
            default:
                window.check(JSON.stringify(chat.reviewAnswers) === JSON.stringify(["stop", "stop"]), "two stops: " + JSON.stringify(chat.reviewAnswers));
                Qt.exit(window.failed ? 1 : 0);
            }
            window.step += 1;
        }
    }
}
