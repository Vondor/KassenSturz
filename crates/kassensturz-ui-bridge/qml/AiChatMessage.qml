// SPDX-FileCopyrightText: 2026 KassenSturz contributors
// SPDX-License-Identifier: GPL-3.0-or-later

// One message of the chat (M5.8): the user's question, the AI's answer, an
// error, the changes the AI prepared, or a problem report it drafted, which
// the user reads before opening KassenSturz's report page in the browser
// (D-228). The AI's answer is untrusted text:
// it is shown as plain text and labelled as the AI's, and the numbers in it
// that no function of KassenSturz produced are named, so nobody takes them
// for figures from the book (D-188, threats T-26 and T-34). Hidden with the
// rest of AI while the switch is off (D-013).

import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import org.kde.ki18n
import io.github.vondor.kassensturz

ColumnLayout {
    id: item

    required property AiSwitch ai
    // The AI settings, for which of the notices the user wants (D-324).
    required property AiSettings settings
    // What the panel keeps for this message: its `kind` (`question`,
    // `answer`, `error`, `changes`, `changesDone`, `chart`, `chartFailed`,
    // `noChange`, `note`, `noteSuggestion`, `page` or `issue`) and the fields
    // of it.
    required property var message

    // The `AiChat`, for the chart cards.
    property var chat: null
    // The name of the dashboard the Overview shows (M6d.1).
    property string dashboardName: ""

    // The user wants to read the changes of the set with this ID.
    signal reviewClicked(string setId)
    // The user throws the set with this ID away.
    signal discardClicked(string setId)
    property bool retryAvailable: false
    signal retryClicked(var request)
    signal settingsClicked()
    // The user wants the chart of a card made in the Statistic Builder.
    signal chartChangeClicked(string title, string component, string period)
    // The user dealt with the chart of a card: `kept`, `builder` or `left`.
    signal chartHandled(string outcome)
    // The user wants the kept chart of a card on the Overview (D-428).
    signal chartAddToOverviewClicked(string component, string period)
    // The user wants the Statistic Builder, starting from the dataset the AI
    // understood (empty for none), after it gave up on a chart.
    signal builderClicked(string dataset)
    // The user opened the report page (`opened`) or copied the report's text
    // (`copied`).
    signal issueUsed(string how)

    readonly property KI18nContext i18nContext: KI18nContext {
        translationDomain: "kassensturz"
    }

    visible: ai.enabled
    spacing: Kirigami.Units.smallSpacing

    component MessageBody: Controls.TextArea {
        padding: 0
        background: null
        readOnly: true
        selectByMouse: true
        selectByKeyboard: true
        activeFocusOnTab: true
        wrapMode: TextEdit.Wrap
        textFormat: TextEdit.PlainText
    }

    // The user's question.
    Rectangle {
        Layout.alignment: Qt.AlignRight
        Layout.maximumWidth: item.width - Kirigami.Units.gridUnit * 2
        visible: item.message.kind === "question"
        implicitWidth: questionWidth.implicitWidth + Kirigami.Units.largeSpacing * 2
        implicitHeight: questionBody.implicitHeight + Kirigami.Units.largeSpacing
        radius: Look.radius(Kirigami.Units.cornerRadius)
        color: Kirigami.Theme.highlightColor

        // Measure the unwrapped text so the bubble's width does not depend
        // on a TextArea that is already wrapping to the bubble's width.
        Text {
            id: questionWidth

            visible: false
            font: questionBody.font
            text: questionBody.text
            textFormat: Text.PlainText
        }

        MessageBody {
            id: questionBody

            objectName: "chatQuestionBody"
            anchors.fill: parent
            anchors.margins: Kirigami.Units.smallSpacing
            color: Kirigami.Theme.highlightedTextColor
            selectionColor: Kirigami.Theme.highlightedTextColor
            selectedTextColor: Kirigami.Theme.highlightColor
            text: item.message.kind === "question" ? item.message.text : ""
        }
    }

    // The AI's answer.
    Kirigami.AbstractCard {
        Layout.fillWidth: true
        visible: item.message.kind === "answer"

        contentItem: ColumnLayout {
            spacing: Kirigami.Units.smallSpacing

            Controls.Label {
                font.bold: true
                textFormat: Text.PlainText
                text: item.i18nContext.i18nc("@label the answer was written by an AI, not by KassenSturz", "Answer from the AI")
            }

            MessageBody {
                objectName: "chatAnswerBody"
                Layout.fillWidth: true
                text: item.message.kind === "answer" ? item.message.text : ""
                visible: item.message.kind === "answer" && item.message.text.trim() !== ""
            }

            Controls.Label {
                Layout.fillWidth: true
                wrapMode: Text.Wrap
                textFormat: Text.PlainText
                visible: item.message.kind === "answer" && item.message.text.trim() === ""
                text: item.i18nContext.i18nc("@info", "The AI sent no text this time. You can ask again, or ask in other words.")
            }

            Kirigami.InlineMessage {
                Layout.fillWidth: true
                type: Kirigami.MessageType.Warning
                visible: item.message.kind === "answer" && item.message.unverified.length > 0
                text: visible ? Plain.plain(item.i18nContext.i18nc("@info %1 is a list of numbers", "Don't rely on these numbers in the answer: they don't come from your book, so the AI may have made them up: %1", item.message.unverified.join(", "))) : ""
            }

            // What each figure that came from KassenSturz's own functions is
            // in the book (D-952): the account, category, payee or budget
            // and the days it covers. The figures are the answer's own and
            // unchanged; this only names them. Plain text, the names come
            // from the book (T-34).
            ColumnLayout {
                id: figureLabels

                readonly property var figures: item.message.kind === "answer" ? (item.message.labelled ?? []) : []

                Layout.fillWidth: true
                spacing: 0
                visible: figures.length > 0

                Controls.Label {
                    Layout.fillWidth: true
                    font.pointSize: Kirigami.Theme.smallFont.pointSize
                    font.bold: true
                    // Wrap in a narrow sidebar instead of clipping (#1500).
                    wrapMode: Text.Wrap
                    textFormat: Text.PlainText
                    text: item.i18nContext.i18nc("@label heads the list saying what each figure in the answer is in the user's book", "What the figures in this answer are in your book")
                }

                Repeater {
                    model: figureLabels.figures

                    Controls.Label {
                        required property var modelData

                        Layout.fillWidth: true
                        wrapMode: Text.Wrap
                        font: Kirigami.Theme.smallFont
                        textFormat: Text.PlainText
                        text: item.figureLine(modelData)
                    }
                }
            }

            Kirigami.InlineMessage {
                Layout.fillWidth: true
                type: Kirigami.MessageType.Information
                visible: item.message.kind === "answer" && item.message.overview === true && item.settings.notice("overview")
                text: item.i18nContext.i18nc("@info", "This answer comes from a short overview of your accounts, because this model does not call KassenSturz's functions. Questions the overview does not cover cannot be answered exactly. A model that supports “tools” or “function calling” works best.")
            }

            Kirigami.InlineMessage {
                Layout.fillWidth: true
                type: Kirigami.MessageType.Warning
                visible: item.message.kind === "answer" && item.message.contextCut === true && item.settings.notice("context")
                text: item.i18nContext.i18nc("@info", "The AI may not have seen all of this conversation: the provider counted far fewer tokens than KassenSturz sent. This happens with a local model whose context length is small. Raise the context length in the program that runs the model (16000 or more), or start a new chat.")
            }

            Kirigami.InlineMessage {
                Layout.fillWidth: true
                type: Kirigami.MessageType.Information
                visible: item.message.kind === "answer" && item.message.cut === true && item.settings.notice("cut")
                text: item.i18nContext.i18nc("@info", "The answer was cut off because it got too long. Ask about less at a time.")
            }

            Kirigami.InlineMessage {
                Layout.fillWidth: true
                type: Kirigami.MessageType.Information
                visible: item.message.kind === "answer" && item.message.filtered === true
                text: item.i18nContext.i18nc("@info", "The provider cut this answer short or held it back for a reason of its own, for example its safety rules. You can ask again in other words.")
            }
        }
    }

    // Why a question was not answered.
    AiErrorMessage {
        Layout.fillWidth: true
        ai: item.ai
        settings: item.settings
        offerSettings: true
        onSettingsClicked: item.settingsClicked()
        visible: item.message.kind === "error"
        result: item.message.kind === "error" ? item.message.result : ({})
    }

    // Changes the AI prepared: nothing is applied before the user confirms
    // on the review screen (D-200).
    Kirigami.AbstractCard {
        Layout.fillWidth: true
        visible: item.message.kind === "changes"

        contentItem: ColumnLayout {
            spacing: Kirigami.Units.smallSpacing

            Controls.Label {
                Layout.fillWidth: true
                wrapMode: Text.Wrap
                textFormat: Text.PlainText
                text: item.message.kind !== "changes" ? ""
                    : item.message.fromTool === true
                        ? item.i18nContext.i18ncp("@info %1 is a number", "One of your own AI tools prepared %1 change for you. Nothing is changed until you have read it and confirmed.", "One of your own AI tools prepared %1 changes for you. Nothing is changed until you have read them and confirmed.", parseInt(item.message.count))
                        : item.i18nContext.i18ncp("@info %1 is a number", "The AI prepared %1 change for you. Nothing is changed until you have read it and confirmed.", "The AI prepared %1 changes for you. Nothing is changed until you have read them and confirmed.", parseInt(item.message.count))
            }

            RowLayout {
                Layout.fillWidth: true

                Controls.Button {
                    icon.name: "document-edit"
                    text: item.i18nContext.i18nc("@action:button", "Read and confirm…")
                    onClicked: {
                        ActionLog.taken("AiChatMessage_readConfirm")
                        item.reviewClicked(item.message.setId)
                    }
                }

                Controls.Button {
                    icon.name: "edit-delete"
                    text: item.i18nContext.i18nc("@action:button throw the prepared changes away", "Throw away")
                    onClicked: {
                        ActionLog.taken("AiChatMessage_throwAway")
                        item.discardClicked(item.message.setId)
                    }
                }
            }
        }
    }

    // A chart the AI prepared, drawn from the book, with Keep, Change… and
    // Leave out (M6c.9, D-355).
    AiChartCard {
        id: chartCard

        Layout.fillWidth: true
        // Shown for a chart only; the card is inside this message, which
        // is hidden with the rest of AI (D-013).
        visible: item.message.kind === "chart"
        ai: item.ai
        chat: item.chat
        setId: item.message.kind === "chart" ? item.message.setId : ""
        unverified: item.message.kind === "chart" ? (item.message.unverified ?? []) : []
        dashboardName: item.dashboardName
        onChangeClicked: (title, component, period) => item.chartChangeClicked(title, component, period)
        onAddToOverviewClicked: (component, period) => item.chartAddToOverviewClicked(component, period)
        onHandled: outcome => item.chartHandled(outcome)
    }

    // The card sets its own `outcome` when a button is pressed, which would
    // end a plain binding; a Binding keeps following the message, so a chart
    // taken back with Undo shows it (B-358).
    Binding {
        target: chartCard
        property: "outcome"
        value: item.message.kind === "chart" ? (item.message.outcome ?? "") : ""
    }

    // The AI's last attempt at a change was refused and nothing waits:
    // KassenSturz says so itself, whatever the answer claims (D-595).
    Controls.Label {
        Layout.fillWidth: true
        visible: item.message.kind === "noChange"
        wrapMode: Text.Wrap
        textFormat: Text.PlainText
        font.italic: true
        text: {
            const status = item.i18nContext.i18nc("@info said by KassenSturz under an AI answer", "No change was prepared. Nothing waits for your review.");
            const error = item.message.error;
            if (item.message.kind !== "noChange" || !error)
                return status;
            if (error.reason === "no-tag-change")
                return status + " " + item.i18nContext.i18nc("@info a refused AI proposal", "The AI requested a tag change without saying which tag to add or remove. Ask it to specify a tag or leave the tag change out.");
            if (error.code === "ai-tools.field-locked" || error.code === "ai-tools.not-allowed")
                return status + " " + item.i18nContext.i18nc("@info a refused AI proposal", "Your AI settings do not allow this change. Ask for a change that your settings allow.");
            if (error.code === "ai-tools.bill-not-found")
                return status + " " + item.i18nContext.i18nc("@info a refused AI proposal", "The receipt could not be found. Check the selected folder and ask again.");
            if (error.argument)
                return status + " " + item.i18nContext.i18nc("@info %1 is a fixed tool field name", "The proposal contains an invalid value for %1. Ask the AI to correct that field.", error.argument);
            return status + " " + item.i18nContext.i18nc("@info %1 is a fixed error code", "KassenSturz could not validate the proposal (%1). Ask the AI to revise it.", error.code);
        }
    }

    Kirigami.InlineMessage {
        objectName: "chatMissingProposal"
        Layout.fillWidth: true
        visible: item.message.kind === "missingProposal"
        type: Kirigami.MessageType.Warning
        text: item.i18nContext.i18nc("@info said by KassenSturz after an unsupported AI claim", "No proposal was created. There is nothing to confirm.")
        actions: [
            Kirigami.Action {
                icon.name: "view-refresh"
                text: item.i18nContext.i18nc("@action:button repeat the original AI chat request", "Retry original request")
                enabled: item.retryAvailable && !!item.message.request
                onTriggered: {
                    ActionLog.taken("AiChatMessage_retryOriginal")
                    item.retryClicked(item.message.request)
                }
            }
        ]
    }

    // A fixed note under an answer that claims something that did not
    // happen or was not checked: KassenSturz says it in its own words
    // (#848, #849, #862).
    Controls.Label {
        Layout.fillWidth: true
        visible: item.message.kind === "note"
        wrapMode: Text.Wrap
        textFormat: Text.PlainText
        font.italic: true
        text: {
            switch (item.message.note) {
            case "nothing-prepared":
                return item.i18nContext.i18nc("@info said by KassenSturz under an AI answer", "No change was prepared, whatever the answer says. Nothing waits for your review. Ask again if you want the AI to try once more.");
            case "checked-only":
                return item.i18nContext.i18nc("@info said by KassenSturz after validation without submission", "KassenSturz checked the proposal. There is nothing to confirm. Ask the AI to submit it when you want to review it.");
            case "nothing-opened":
                return item.i18nContext.i18nc("@info said by KassenSturz under an AI answer", "No page was opened, whatever the answer says. Ask again, or open the page yourself.");
            case "not-checked":
                return item.i18nContext.i18nc("@info said by KassenSturz under an AI answer", "This answer was not checked against your book: the AI looked nothing up for it. Ask again, or look in KassenSturz yourself before you rely on it.");
            case "cannot-pay":
                return item.i18nContext.i18nc("@info said by KassenSturz under an AI answer", "KassenSturz can't pay bills or send money, whatever the answer says. Do that in your bank's own app or website.");
            case "web-address-left-out":
                return item.i18nContext.i18nc("@info said by KassenSturz under an AI answer; […] is shown where the web address was", "The AI wrote a web address, which KassenSturz left out ([…]): KassenSturz never asks you to open one, and such an address can send your figures to someone else.");
            case "all-categories-total":
                return item.i18nContext.i18nc("@info said by KassenSturz under an AI answer", "Check this answer: its figure is the total of all categories together, not of the category you asked about. Ask again and name the category, or look under Categories.");
            default:
                return "";
            }
        }
    }

    // The AI could not prepare the chart, even after two corrections: said
    // plainly, with the way on (D-355, D-402).
    Kirigami.AbstractCard {
        Layout.fillWidth: true
        visible: item.message.kind === "chartFailed"

        contentItem: ColumnLayout {
            spacing: Kirigami.Units.smallSpacing

            Controls.Label {
                Layout.fillWidth: true
                wrapMode: Text.Wrap
                textFormat: Text.PlainText
                text: item.i18nContext.i18nc("@info", "The AI could not prepare this chart, even after two corrections. Nothing was changed. You can make the chart yourself in the Statistic Builder.")
            }

            Controls.Button {
                icon.name: "view-statistics"
                text: item.i18nContext.i18nc("@action:button open the Statistic Builder to make a chart yourself", "Open the Statistic Builder")
                onClicked: {
                    ActionLog.taken("AiChatMessage_openStatisticBuilder")
                    item.builderClicked(item.message.kind === "chartFailed" ? (item.message.dataset ?? "") : "")
                }
            }
        }
    }

    Controls.Label {
        Layout.fillWidth: true
        visible: item.message.kind === "changesDone"
        wrapMode: Text.Wrap
        font: Kirigami.Theme.smallFont
        textFormat: Text.PlainText
        text: item.message.kind === "changesDone"
            ? (item.message.applied
                ? (item.message.undone === true
                    ? item.i18nContext.i18nc("@info", "The prepared changes were made, then taken back with Undo. They are no longer in your book.")
                    : item.i18nContext.i18nc("@info", "The prepared changes were made. You can take them back with Undo."))
                : item.i18nContext.i18nc("@info", "The prepared changes were thrown away. Nothing was changed."))
            : ""
    }

    // A page the AI opened for the user (D-265): only a note, the page was
    // shown by the window. Opening a page changes nothing.
    Controls.Label {
        Layout.fillWidth: true
        visible: item.message.kind === "page"
        wrapMode: Text.Wrap
        font: Kirigami.Theme.smallFont
        textFormat: Text.PlainText
        text: item.message.kind === "page" ? item.pageNote(item.message.page, item.message.hasId === true) : ""
    }

    // One line of the list that says what a figure is (D-952): the number as
    // the answer wrote it, then what it is in the book. A number that can be
    // two things says so.
    function figureLine(figure): string {
        const what = figure.labels.map(label => item.figureWhat(label));
        if (what.length === 1)
            return item.i18nContext.i18nc("@info %1 is a number, %2 says what the figure is in the book", "%1: %2", figure.number, what[0]);
        return item.i18nContext.i18nc("@info %1 is a number, %2 lists what the figure could be in the book, separated by semicolons", "%1 is one of these: %2", figure.number, what.join("; "));
    }

    // What one label says a figure is.
    function figureWhat(label): string {
        const ctx = item.i18nContext;
        switch (label.kind) {
        case "account-balance":
            return ctx.i18nc("@info %1 is an account name, %2 a date", "balance of the account %1 on %2", label.name, label.from);
        case "account-after-today":
            return ctx.i18nc("@info %1 is an account name", "what the entries of the account %1 dated after today add", label.name);
        case "accounts-together":
            return ctx.i18nc("@info %1 is a date", "all your accounts in this currency added up on %1", label.from);
        case "money-in":
            return ctx.i18nc("@info %1 and %2 are dates", "all money that came in from %1 to %2", label.from, label.to);
        case "money-out":
            return ctx.i18nc("@info %1 and %2 are dates", "all money that went out from %1 to %2", label.from, label.to);
        case "money-left":
            return ctx.i18nc("@info %1 and %2 are dates", "money in minus money out from %1 to %2", label.from, label.to);
        case "category-total":
            return ctx.i18nc("@info %1 is a category name, %2 and %3 are dates", "the category %1, with everything inside it, from %2 to %3", label.name, label.from, label.to);
        case "payee-total":
            return label.name === ""
                ? ctx.i18nc("@info %1 and %2 are dates", "entries with no other party from %1 to %2", label.from, label.to)
                : ctx.i18nc("@info %1 is the name of the other party, %2 and %3 are dates", "the other party %1 from %2 to %3", label.name, label.from, label.to);
        case "budget-available":
            return ctx.i18nc("@info %1 is a budget name, %2 and %3 are dates", "what the budget %1 has available from %2 to %3", label.name, label.from, label.to);
        case "budget-spent":
            return ctx.i18nc("@info %1 is a budget name, %2 and %3 are dates", "what the budget %1 has spent from %2 to %3", label.name, label.from, label.to);
        case "budget-left":
            return ctx.i18nc("@info %1 is a budget name, %2 and %3 are dates", "what the budget %1 has left from %2 to %3", label.name, label.from, label.to);
        case "from-book":
            // An amount a function gave that has no closer label (#1513).
            return ctx.i18nc("@info what a figure in an AI answer is", "an amount from your book that the AI looked up");
        default:
            return "";
        }
    }

    // What to tell the user the AI opened.
    function pageNote(page: string, hasId: bool): string {
        switch (page) {
        case "overview":
            return item.i18nContext.i18nc("@info the AI opened a page", "The AI opened the overview.");
        case "accounts":
            return item.i18nContext.i18nc("@info the AI opened a page", "The AI opened your accounts.");
        case "categories":
            return item.i18nContext.i18nc("@info the AI opened a page", "The AI opened your categories.");
        case "account":
            return item.i18nContext.i18nc("@info the AI opened a page", "The AI opened the transactions of an account.");
        default:
            return hasId
                ? item.i18nContext.i18nc("@info the AI opened a page", "The AI opened your Rules and selected one.")
                : item.i18nContext.i18nc("@info the AI opened a page", "The AI opened your Rules.");
        }
    }

    // A line the AI suggested for the user's "Notes for the AI" (US7, #808):
    // shown word for word. Nothing is saved until the user presses the
    // button; the AI cannot add to the notes by itself.
    Kirigami.AbstractCard {
        id: noteCard

        // "" until the user decided: "added", "duplicate", "full",
        // "refused" or "failed", or "dismissed".
        property string result: ""

        Layout.fillWidth: true
        visible: item.message.kind === "noteSuggestion"

        contentItem: ColumnLayout {
            spacing: Kirigami.Units.smallSpacing

            Controls.Label {
                Layout.fillWidth: true
                font.bold: true
                wrapMode: Text.Wrap
                textFormat: Text.PlainText
                text: item.i18nContext.i18nc("@label a line the AI suggests for the user's notes", "The AI suggests this line for your notes")
            }

            Controls.Label {
                Layout.fillWidth: true
                wrapMode: Text.Wrap
                textFormat: Text.PlainText
                text: item.message.kind === "noteSuggestion" ? item.message.line : ""
            }

            Controls.Label {
                Layout.fillWidth: true
                visible: noteCard.result === ""
                wrapMode: Text.Wrap
                textFormat: Text.PlainText
                font: Kirigami.Theme.smallFont
                text: item.i18nContext.i18nc("@info", "Nothing is saved yet. If you add it, the line goes with every later question to your AI.")
            }

            Controls.Label {
                Layout.fillWidth: true
                visible: noteCard.result !== ""
                wrapMode: Text.Wrap
                textFormat: Text.PlainText
                text: item.noteResultText(noteCard.result)
            }

            RowLayout {
                Layout.fillWidth: true
                visible: noteCard.result === ""

                Controls.Button {
                    icon.name: "list-add"
                    text: item.i18nContext.i18nc("@action:button adds the suggested line to the notes", "Add to my notes")
                    onClicked: {
                        ActionLog.taken("AiChatMessage_addNote")
                        noteCard.result = item.settings.addNote(item.message.line);
                    }
                }

                Controls.Button {
                    icon.name: "dialog-cancel"
                    text: item.i18nContext.i18nc("@action:button turns the suggested line down", "No thanks")
                    onClicked: {
                        ActionLog.taken("AiChatMessage_dismissNote")
                        noteCard.result = "dismissed"
                    }
                }
            }
        }
    }

    // What to tell the user about the suggested line they decided on.
    function noteResultText(result: string): string {
        switch (result) {
        case "added":
            return item.i18nContext.i18nc("@info", "Added to your notes.");
        case "duplicate":
            return item.i18nContext.i18nc("@info", "This line is already in your notes.");
        case "full":
            return item.i18nContext.i18nc("@info", "Your notes are full. Shorten them in the AI settings, then ask again.");
        case "dismissed":
            return item.i18nContext.i18nc("@info", "Not added.");
        default:
            return item.i18nContext.i18nc("@info", "The line could not be added to your notes.");
        }
    }

    // A problem report the AI drafted: shown exactly as the page would get
    // it. KassenSturz sends nothing; the page opens in the user's browser,
    // where they decide (D-173, D-228).
    Kirigami.AbstractCard {
        Layout.fillWidth: true
        visible: item.message.kind === "issue"

        contentItem: ColumnLayout {
            spacing: Kirigami.Units.smallSpacing

            Controls.Label {
                Layout.fillWidth: true
                font.bold: true
                wrapMode: Text.Wrap
                textFormat: Text.PlainText
                text: item.i18nContext.i18nc("@label a report of a problem in KassenSturz, written by an AI", "Problem report drafted by the AI")
            }

            Controls.Label {
                Layout.fillWidth: true
                wrapMode: Text.Wrap
                textFormat: Text.PlainText
                text: item.i18nContext.i18nc("@info", "Read it first. KassenSturz sends nothing: the button opens KassenSturz's report page on GitHub in your browser with this text filled in, and there you can still change it and decide whether to send it. Reports on GitHub can be read by anyone.")
            }

            Controls.Label {
                Layout.fillWidth: true
                font.bold: true
                wrapMode: Text.Wrap
                textFormat: Text.PlainText
                text: item.message.kind === "issue" ? item.message.title : ""
            }

            Controls.TextArea {
                id: issueBody

                Layout.fillWidth: true
                readOnly: true
                selectByMouse: true
                wrapMode: TextEdit.Wrap
                textFormat: TextEdit.PlainText
                text: item.message.kind === "issue" ? item.message.body : ""
            }

            Controls.Label {
                Layout.fillWidth: true
                visible: item.message.kind === "issue" && item.message.wholeInLink !== true
                wrapMode: Text.Wrap
                textFormat: Text.PlainText
                text: item.i18nContext.i18nc("@info", "The text is too long to fill in for you. Copy it, open the page and paste it there.")
            }

            RowLayout {
                Layout.fillWidth: true

                Controls.Button {
                    icon.name: "internet-services"
                    text: item.i18nContext.i18nc("@action:button opens the problem report page in the browser", "Open the report page")
                    onClicked: {
                        ActionLog.taken("AiChatMessage_openReportPage")
                        Qt.openUrlExternally(item.message.link);
                        item.issueUsed("opened");
                    }
                }

                Controls.Button {
                    icon.name: "edit-copy"
                    text: item.i18nContext.i18nc("@action:button copies the report's text", "Copy the text")
                    onClicked: {
                        ActionLog.taken("AiChatMessage_copyText")
                        issueBody.selectAll();
                        issueBody.copy();
                        issueBody.deselect();
                        item.issueUsed("copied");
                    }
                }
            }
        }
    }
}
