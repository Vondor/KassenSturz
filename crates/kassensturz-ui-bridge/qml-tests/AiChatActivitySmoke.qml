// SPDX-FileCopyrightText: 2026 KassenSturz contributors
// SPDX-License-Identifier: GPL-3.0-or-later
// check-panel: AI chat activity wrapping and details
// check-panel-desktop: AI chat activity wrapping and details in the desktop style

import QtQuick
import org.kde.kirigami as Kirigami
import io.github.vondor.kassensturz

Kirigami.ApplicationWindow {
    id: window

    width: 520
    height: 620
    visible: true

    property int step: 0
    property bool failed: false
    property real initialSummaryHeight: 0
    readonly property string longWord: "unbroken".repeat(24)
    readonly property string prompt: "1. " + "A long line of plain text ".repeat(12)
        + "\n2. <b>Literal text</b> " + longWord
        + "\n3. " + "Another long line of plain text ".repeat(12)
    readonly property string sentBody: '{"messages":[]}'
    readonly property string callArguments: '{"query":"sample"}'
    readonly property string callResult: '{"items":[]}'

    function check(ok, description) {
        if (!ok) {
            console.log("FAIL: " + description);
            failed = true;
        }
    }

    function find(item, name) {
        if (!item) {
            return null;
        }
        if (item.objectName === name) {
            return item;
        }
        for (const child of item.children) {
            const match = find(child, name);
            if (match !== null) {
                return match;
            }
        }
        return null;
    }

    AiSwitch { id: aiSwitch }
    AiChat { id: chat }
    AiSettings { id: settings }

    pageStack.initialPage: Kirigami.Page {
        AiChatPanel {
            id: panel

            width: Math.min(parent.width, 480)
            height: parent.height
            ai: aiSwitch
            chat: chat
            settings: settings
        }
    }

    Timer {
        interval: 100
        running: true
        repeat: true
        onTriggered: {
            const log = window.find(panel, "chatLog");
            switch (window.step++) {
            case 0:
                window.find(panel, "chatTabs").currentIndex = 1;
                chat.logged({ kind: "asked", question: window.prompt });
                chat.logged({ kind: "sent", round: 1, body: window.sentBody });
                chat.logged({ kind: "called", function: window.longWord, error: "",
                    arguments: window.callArguments, result: window.callResult });
                chat.logged({ kind: "answered", unverified: 0 });
                break;
            case 1: {
                const summary = window.find(log.itemAtIndex(0), "chatLogSummary");
                window.check(summary !== null, "the prompt row has a wrapped summary label");
                if (summary === null) {
                    Qt.exit(1);
                    return;
                }
                window.initialSummaryHeight = summary.height;
                panel.width = 320;
                summary.font.pixelSize = Math.ceil(summary.font.pixelSize * 1.4);
                break;
            }
            case 2: {
                const row = log.itemAtIndex(0);
                const summary = window.find(row, "chatLogSummary");
                window.check(summary.enabled && summary.opacity === 1, "informational summary uses normal text contrast");
                window.check(summary.text.endsWith(window.prompt) && summary.textFormat === Text.PlainText,
                    "the summary keeps the full prompt as plain text");
                window.check(log.contentHeight > log.height, "the activity log needs a vertical scrollbar");
                window.check(row.width <= log.width - Kirigami.Units.smallSpacing
                    && row.height > window.initialSummaryHeight, "the row grows and leaves space for the scrollbar");
                window.check(summary.contentWidth <= summary.width - summary.leftPadding - summary.rightPadding + 1,
                    "the entire summary wraps at the narrower width and larger font");
                log.positionViewAtEnd();
                break;
            }
            case 3: {
                const request = log.itemAtIndex(1);
                const tool = log.itemAtIndex(2);
                const toolSummary = window.find(tool, "chatLogExpandableSummary");
                const answered = window.find(log.itemAtIndex(3), "chatLogSummary");
                window.check(answered !== null && answered.enabled && answered.opacity === 1,
                    "answer status also uses normal text contrast");
                window.check(toolSummary.contentWidth <= toolSummary.width + 1
                    && toolSummary.height > toolSummary.font.pixelSize * 2,
                    "the expandable summary wraps its long unbroken token");
                window.find(request, "chatLogExpandableRow").click();
                window.find(tool, "chatLogExpandableRow").click();
                const requestDetails = window.find(request, "chatLogDetails");
                const toolDetails = window.find(tool, "chatLogDetails");
                window.check(requestDetails.visible && requestDetails.text === window.sentBody,
                    "the request opens to show its exact body");
                window.check(toolDetails.visible && toolDetails.text === window.callArguments + "\n\n" + window.callResult,
                    "the tool row opens to show its arguments and result");
                window.find(tool, "chatLogExpandableRow").click();
                window.check(!toolDetails.visible, "the tool row closes again");
                window.failed ? Qt.exit(1) : Qt.quit();
                break;
            }
            }
        }
    }
}
