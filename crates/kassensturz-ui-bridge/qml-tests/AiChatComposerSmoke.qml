// SPDX-FileCopyrightText: 2026 KassenSturz contributors
// SPDX-License-Identifier: GPL-3.0-or-later
// check-panel: AI chat multiline composer
// check-panel-desktop: AI chat multiline composer in the desktop style

import QtQuick
import QtQuick.Controls as Controls
import QtTest
import org.kde.kirigami as Kirigami
import io.github.vondor.kassensturz

Kirigami.ApplicationWindow {
    id: window

    width: 360
    height: 680
    visible: true

    property int step: 0
    property bool failed: false
    property real compactHeight: 0
    readonly property string prompt: "1. First step\n\n2. Old middle step\n\n3. Last step\n\n"

    function check(ok, description) {
        if (!ok) {
            console.log("FAIL: " + description);
            failed = true;
        }
    }

    AiSwitch { id: aiSwitch }
    AiChat { id: chat }
    AiSettings { id: settings }
    TestEvent { id: events }

    pageStack.initialPage: Kirigami.Page {
        AiChatPanel {
            id: panel

            anchors.fill: parent
            ai: aiSwitch
            chat: chat
            settings: settings
        }
    }

    TestCase {
        id: finder
    }

    Timer {
        interval: 100
        running: true
        repeat: true
        onTriggered: {
            const editor = finder.findChild(panel, "chatComposer");
            const composer = finder.findChild(panel, "chatComposerScroll");
            switch (window.step++) {
            case 0:
                window.compactHeight = composer.height;
                // The keyboard hint belongs to the visible box, not to the
                // text that grows beyond it (issue #1496).
                window.check(composer.Controls.ToolTip.text !== "" && editor.Controls.ToolTip.text === "",
                    "the hint hangs on the visible box, not on the growing text");
                editor.text = "First paragraph";
                editor.cursorPosition = editor.length;
                editor.forceActiveFocus();
                events.keyClick(Qt.Key_Return, Qt.ShiftModifier, 0);
                events.keyClick(Qt.Key_Return, Qt.ShiftModifier, 0);
                window.check(editor.text === "First paragraph\n\n" && chat.asked.length === 0,
                    "Shift+Enter inserts line breaks without sending");
                break;
            case 1:
                window.check(composer.height > window.compactHeight, "explicit newlines grow the composer");
                editor.text = "unbroken".repeat(24);
                break;
            case 2:
                window.check(composer.height > window.compactHeight && editor.contentWidth <= editor.availableWidth + 1,
                    "long unbroken text wraps within the narrow composer");
                editor.text = "More lines\n".repeat(40);
                editor.cursorPosition = editor.length;
                break;
            case 3: {
                window.check(composer.contentHeight > composer.height && composer.height <= panel.height / 4,
                    "long drafts exceed the capped viewport");
                window.check(composer.contentItem.contentY > 0, "the viewport follows the cursor past the cap");
                // Seed the clipboard from the editor, then paste into an empty draft.
                editor.text = window.prompt;
                editor.selectAll();
                editor.copy();
                editor.clear();
                editor.paste();
                const start = editor.text.indexOf("Old");
                window.check(editor.text === window.prompt && start >= 0, "paste preserves line breaks");
                editor.remove(start, start + 3);
                editor.insert(start, "New");
                events.keyClick(Qt.Key_Tab, Qt.NoModifier, 0);
                window.check(!editor.activeFocus, "Tab moves focus out of the editor");
                events.keyClick(Qt.Key_Tab, Qt.ShiftModifier, 0);
                window.check(editor.activeFocus, "Shift+Tab returns focus to the editor");
                events.keyClick(Qt.Key_Return, Qt.NoModifier, 0);
                window.check(chat.asked.length === 1 && chat.asked[0] === window.prompt.replace("Old", "New")
                    && editor.text === "", "Enter sends the edited paragraphs and clears the draft");
                break;
            }
            case 4:
                window.check(composer.height === window.compactHeight, "sending returns the composer to one line");
                editor.text = " \n ";
                events.keyClick(Qt.Key_Return, Qt.NoModifier, 0);
                window.check(chat.asked.length === 1, "a whitespace-only draft is not sent");
                window.failed ? Qt.exit(1) : Qt.quit();
                break;
            }
        }
    }
}
