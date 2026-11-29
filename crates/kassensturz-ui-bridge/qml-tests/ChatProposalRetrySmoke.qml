// SPDX-FileCopyrightText: 2026 KassenSturz contributors
// SPDX-License-Identifier: GPL-3.0-or-later
// check-panel: retry a chat turn with no proposal

import QtQuick
import org.kde.kirigami as Kirigami
import io.github.vondor.kassensturz

Kirigami.ApplicationWindow {
    id: window

    width: 600
    height: 900
    visible: true
    readonly property string original: "Match the receipt.\nPrepare filing it for review."
    property bool failed: false
    property int step: 0
    property string openedReview: ""

    AiSwitch {
        id: aiSwitch
    }

    AiSettings {
        id: aiSettings
    }

    AiChat {
        id: chat
    }

    pageStack.initialPage: Kirigami.Page {
        AiChatPanel {
            id: panel

            anchors.fill: parent
            ai: aiSwitch
            chat: chat
            settings: aiSettings
            onReviewChangesClicked: setId => window.openedReview = setId
        }
    }

    function check(ok, description) {
        if (!ok) {
            console.log("FAIL: " + description);
            failed = true;
        }
    }

    function visibleItems(item, matches) {
        const found = [];
        if (item.visible && matches(item)) {
            found.push(item);
        }
        for (const child of item.children ?? []) {
            found.push(...visibleItems(child, matches));
        }
        return found;
    }

    Timer {
        interval: 300
        repeat: true
        running: true
        onTriggered: {
            if (window.step === 0) {
                panel.sendQuestion(window.original);
                chat.finished({
                    text: "The proposal is ready.",
                    unverified: [],
                    sets: [],
                    charts: [],
                    notes: ["nothing-prepared"]
                });
            } else if (window.step === 1) {
                const warnings = window.visibleItems(panel, item => item.objectName === "chatMissingProposal");
                window.check(warnings.length === 1, "there is one app warning");
                window.check(window.visibleItems(panel, item => item.text === "Read and confirm…").length === 0,
                    "the unsupported claim creates no review card");
                window.check(chat.asked.length === 1, "no retry starts automatically");
                if (warnings.length === 1) {
                    window.check(warnings[0].text.startsWith("No proposal was created."), "the app states the outcome");
                    const retry = warnings[0].actions[0];
                    window.check(retry.enabled, "the warning offers a deliberate retry");
                    retry.trigger();
                }
                window.check(JSON.stringify(chat.asked) === JSON.stringify([window.original, window.original]),
                    "retry sends the exact original request through chat.ask");
                chat.finished({
                    text: "The proposal is ready.",
                    unverified: [],
                    sets: [{ id: "receipt-review", count: 1 }],
                    charts: []
                });
            } else {
                const reviewButtons = window.visibleItems(panel, item => item.text === "Read and confirm…" && item.clicked !== undefined);
                window.check(reviewButtons.length === 1, "only the submitted set creates a review card");
                if (reviewButtons.length === 1) {
                    reviewButtons[0].clicked();
                }
                window.check(window.openedReview === "receipt-review", "the card opens review");
                window.check(chat.confirmed.length === 0, "opening review does not confirm changes");
                Qt.exit(window.failed ? 1 : 0);
            }
            window.step += 1;
        }
    }
}
