// SPDX-FileCopyrightText: 2026 KassenSturz contributors
// SPDX-License-Identifier: GPL-3.0-or-later
// check-panel: copy selectable AI chat history
// check-panel-desktop: copy selectable AI chat history in the desktop style

import QtQuick
import QtTest
import org.kde.kirigami as Kirigami
import io.github.vondor.kassensturz

Kirigami.ApplicationWindow {
    id: window

    width: 380
    height: 680
    visible: true

    property bool failed: false
    property bool sent: false
    readonly property string longWord: "unbroken".repeat(14)
    readonly property string prompt: "First paragraph\n\nSecond paragraph " + longWord
    readonly property string reply: "<b>Literal text</b>\n\nSecond paragraph " + longWord

    function check(ok, description) {
        if (!ok) {
            console.log("FAIL: " + description);
            failed = true;
        }
    }

    function find(item, matches) {
        if (item.visible && matches(item))
            return item;
        for (const child of item.children ?? []) {
            const match = find(child, matches);
            if (match !== null)
                return match;
        }
        return null;
    }

    // Waits (up to a second) until `condition()` holds. Focus changes and the
    // clipboard settle after the event that causes them, not during it, so
    // a check right after the key press is racy on a loaded machine (#1485).
    function settle(condition) {
        for (let i = 0; i < 50 && !condition(); ++i)
            input.wait(20);
        return condition();
    }

    function copyToDraft(editor, expected, description) {
        input.keyClick(Qt.Key_C, Qt.ControlModifier);
        input.wait(50);
        editor.clear();
        editor.forceActiveFocus();
        settle(() => editor.activeFocus);
        input.keyClick(Qt.Key_V, Qt.ControlModifier);
        settle(() => editor.text === expected);
        check(editor.text === expected, description + " keeps the original paragraph breaks and adds no visual breaks");
    }

    function verifyMessage(body, editor, original, description) {
        check(body.readOnly && body.text === original, description + " is read-only plain text");

        // Reach the message with Tab, then select from its beginning across
        // both paragraphs with the keyboard.
        const before = body.nextItemInFocusChain(false);
        before.forceActiveFocus();
        settle(() => before.activeFocus);
        input.keyClick(Qt.Key_Tab);
        settle(() => body.activeFocus);
        check(body.activeFocus, description + " can be reached by Tab");
        input.keyClick(Qt.Key_Home, Qt.ControlModifier);
        input.keyClick(Qt.Key_End, Qt.ControlModifier | Qt.ShiftModifier);
        settle(() => body.selectedText.length > 0);
        copyToDraft(editor, original, description + " copied by keyboard");

        const start = 3;
        const end = original.length - 5;
        const firstParagraph = body.positionToRectangle(start);
        const secondParagraph = body.positionToRectangle(original.lastIndexOf("\n") + 1);
        const wrappedLine = body.positionToRectangle(end);
        check(wrappedLine.y > secondParagraph.y, description + " wraps within the second paragraph");
        input.mouseDrag(body, firstParagraph.x, firstParagraph.y + firstParagraph.height / 2,
            wrappedLine.x - firstParagraph.x, wrappedLine.y - firstParagraph.y);
        settle(() => body.activeFocus && body.selectedText.length > 0);
        check(body.activeFocus, description + " takes focus on mouse selection");
        copyToDraft(editor, original.slice(start, end), description + " passage copied after a mouse drag");

        // Editing the pasted draft and typing into the focused history
        // must both leave the original untouched.
        input.keyClick(Qt.Key_X);
        check(editor.text === original.slice(start, end) + "x", "the pasted draft is editable");
        body.forceActiveFocus();
        settle(() => body.activeFocus);
        input.keyClick(Qt.Key_A, Qt.ControlModifier);
        input.keyClick(Qt.Key_X);
        check(body.text === original, description + " remains unchanged after editing");
    }

    AiSwitch { id: aiSwitch }
    AiChat { id: chat }
    AiSettings { id: settings }
    TestCase { id: input; when: false }

    pageStack.initialPage: Kirigami.Page {
        AiChatPanel {
            id: panel

            anchors.fill: parent
            ai: aiSwitch
            chat: chat
            settings: settings
        }
    }

    Timer {
        id: tick

        interval: 100
        running: true
        repeat: true
        onTriggered: {
            const editor = window.find(panel,
                item => item.Accessible.name === "Your question for the AI" && item.cursorPosition !== undefined);
            if (editor === null) {
                console.log("FAIL: the chat input is visible");
                Qt.exit(1);
                return;
            }
            if (!window.sent) {
                editor.text = window.prompt;
                panel.ask();
                chat.finished({ text: window.reply, unverified: [], sets: [], charts: [] });
                window.sent = true;
                return;
            }

            const question = window.find(panel, item => item.objectName === "chatQuestionBody");
            const answer = window.find(panel, item => item.objectName === "chatAnswerBody");
            window.check(question !== null && answer !== null, "both message bodies are visible");
            // The waits below spin the event loop: without this the timer
            // would start the checks a second time inside them.
            tick.stop();
            if (!window.failed) {
                window.verifyMessage(question, editor, window.prompt, "the sent prompt");
                window.verifyMessage(answer, editor, window.reply, "the AI reply");
            }
            Qt.exit(window.failed ? 1 : 0);
        }
    }
}
