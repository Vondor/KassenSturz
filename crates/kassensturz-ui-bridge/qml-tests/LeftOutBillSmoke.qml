// SPDX-FileCopyrightText: 2026 KassenSturz contributors
// SPDX-License-Identifier: GPL-3.0-or-later
// check-panel: left-out bill in a narrow pane
// check-panel-desktop: left-out bill in a narrow pane, desktop style

// Opens AiChangeReviewPage.qml in a pane as narrow as the review next to a
// widened chat (#1505) on a set whose one bill starts left out because its
// total differs from the bank's (D-751), and checks that the card says the
// file and both amounts in full: the text wraps instead of being cut off,
// stays inside the card, and the "Put it back" button is still there.
// `tools/check-panel.sh` runs it and fails on the first FAIL line or on any
// QML warning about a binding or a type.

import QtQuick
import QtQuick.Controls as Controls
import org.kde.kirigami as Kirigami
import io.github.vondor.kassensturz

Kirigami.ApplicationWindow {
    id: window

    width: 300
    height: 700
    visible: true
    property bool failed: false

    AiSwitch {
        id: ai
    }

    AiChat {
        id: chat
    }

    pageStack.initialPage: AiChangeReviewPage {
        id: page

        ai: ai
        chat: chat
        setId: "leftOutBill"
    }

    function check(ok, what) {
        if (!ok) {
            console.log("FAIL: " + what);
            failed = true;
        }
    }

    function named(item, name, out) {
        for (let i = 0; i < item.children.length; ++i) {
            const child = item.children[i];
            if (child.objectName === name) {
                out.push(child);
            }
            named(child, name, out);
        }
        return out;
    }

    function texts(item, out) {
        for (let i = 0; i < item.children.length; ++i) {
            const child = item.children[i];
            if (child.visible && typeof child.text === "string") {
                out.push(child.text);
            }
            texts(child, out);
        }
        return out;
    }

    Timer {
        interval: 500
        running: true
        onTriggered: {
            window.check(page.kept.length === 0 && page.leftOut.length === 1, "the bill starts left out");
            const label = window.named(page, "leftOutText", []);
            window.check(label.length === 1, "one left-out card, got " + label.length);
            if (label.length === 1) {
                const text = label[0];
                window.check(text.text === "mismatch-010.pdf · The bill says 49,90 €, your bank booked -42,50 €.", "the file and both amounts, got " + text.text);
                window.check(!text.truncated, "the text is not cut off");
                window.check(text.lineCount > 1, "the text wraps in a narrow pane, got " + text.lineCount + " line(s)");
                window.check(text.contentWidth <= text.width + 1, "the text stays inside its label");
                const card = text.parent.parent;
                window.check(text.mapToItem(card, text.width, 0).x <= card.width + 1, "the label stays inside the card");
            }
            window.check(window.texts(page, []).includes("Put it back"), "the bill can be put back");
            console.log(window.failed ? "left-out bill: FAILED" : "left-out bill: ok");
            Qt.exit(window.failed ? 1 : 0);
        }
    }
}
