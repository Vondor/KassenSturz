// SPDX-FileCopyrightText: 2026 KassenSturz contributors
// SPDX-License-Identifier: GPL-3.0-or-later

// One account's transactions and its balance (M3.5, D-118), laid out like
// the lines of a household book where the page is wide enough (round 1): date,
// from or to, category, payment, deposit and what the account held after it.
// The rows come from a Rust list model, sorted there. Newest first unless the
// user sorts otherwise. A click opens the transaction to change or remove it;
// "Add transaction" adds one to this account, and "About this account" opens
// its name, its closing and the check against the bank.

import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import org.kde.ki18n
import io.github.vondor.kassensturz

Kirigami.ScrollablePage {
    id: page

    // The app's register model, shared by the screens; this page shows
    // `accountId` in it.
    required property AccountRegister register
    required property string accountId
    // The Rules, which suggest one when the same payee was sorted into the
    // same category by hand several times (M3.11, D-071).
    required property RuleBook rules
    // The AI switch, for what a lock means while AI is on (#1518, D-1018);
    // none says it as while AI is off.
    property AiSwitch ai: null

    // The lines were read and a picture with them was drawn.
    signal ready()

    // Add a transaction to this account.
    signal addTransactionClicked(string accountId)
    // Import a file from the bank into this account (M3.10).
    signal importClicked(string accountId)
    // Fetch this account's new transactions from the bank (M4.7).
    signal getTransactionsClicked(string accountId)
    // Whether bank connections can be used here, so the action is offered.
    property bool bankReady: false
    // Whether the action that sorts this account's transactions with help
    // is offered; Main.qml binds it to the switch that turns that help off
    // (M5.9, D-222).
    property bool suggestionsShown: false
    // The user wants categories suggested for this account's transactions.
    signal suggestCategoriesClicked(string accountId)
    // The account's name, closing and check against the bank.
    signal detailsClicked(string accountId)
    // Open a transaction to change or remove it.
    signal transactionClicked(string accountId, string transactionId)
    // The user wants the Rule that is suggested.
    signal createRuleFromSuggestion(string payee, string category)

    readonly property KI18nContext i18nContext: KI18nContext {
        translationDomain: "kassensturz"
    }

    // The balance, with `amount` as shown or exactly. A debt reads "You owe"
    // (D-067).
    function balanceText(amount: string): string {
        return register.owes
            ? i18nContext.i18nc("@label %1 is an amount of money", "You owe: %1", amount)
            : i18nContext.i18nc("@label %1 is an amount of money", "Balance: %1", amount);
    }

    // A click on a column title sorts by that column: smallest or earliest
    // first, and the next click on the same title turns the order around
    // (US1.18).
    function sortByTitle(key: string) {
        register.sortBy(key, register.sortKey === key ? !register.descending : false);
    }

    // Kept as a property, not as a child: a child item would become the
    // page's content.
    readonly property Loader lockNote: Loader {
        active: page.ai !== null
        sourceComponent: AiLockNote {
            ai: page.ai
        }
    }

    // What a lock means (#1518, D-1018), for the lock's tooltip: with AI
    // on, the AI is named too.
    readonly property string lockMeaning: {
        const plain = i18nContext.i18nc("@info what locking a transaction does", "Rules leave this transaction as it is. You can still change it yourself.");
        return lockNote.item ? lockNote.item.meaning(plain) : plain;
    }
    readonly property string lockedHint: i18nContext.i18nc("@info:tooltip %1 says what the lock does", "Locked. %1", lockMeaning)

    // Locks the transaction, or unlocks it, from its quick button; Undo
    // takes it back.
    function setLocked(id: string, locked: bool) {
        rowError.result = register.setLocked(page.accountId, id, locked);
    }

    // Whether the register shows the column with this key.
    function shows(key: string): bool {
        return register.columns.split(",").indexOf(key) >= 0;
    }

    function columnName(key: string): string {
        switch (key) {
        case "category":
            return i18nContext.i18nc("@item:inmenu a column of the transactions", "Category");
        case "balance":
            return i18nContext.i18nc("@item:inmenu a column of the transactions: what the account held after each one", "Balance after");
        case "other-party-iban":
            return i18nContext.i18nc("@item:inmenu a column of the transactions: the IBAN of whom the money came from or went to", "Their IBAN");
        case "purpose":
            return i18nContext.i18nc("@item:inmenu a column of the transactions: what the payment came with (German: Verwendungszweck)", "Purpose");
        case "quick-actions":
            return i18nContext.i18nc("@item:inmenu the small buttons at the end of each transaction: remove, lock", "Quick buttons");
        default:
            return i18nContext.i18nc("@item:inmenu a column of the transactions: the day the money counts from or until (German: Wertstellung)", "Value date");
        }
    }

    function sortName(key: string): string {
        switch (key) {
        case "amount":
            return i18nContext.i18nc("@item:inmenu sort the transactions by", "Amount");
        case "other-party":
            return i18nContext.i18nc("@item:inmenu sort the transactions by whom the money came from or went to", "From or to");
        case "category":
            return i18nContext.i18nc("@item:inmenu sort the transactions by", "Category");
        case "other-party-iban":
        case "purpose":
        case "value-date":
            return columnName(key);
        default:
            return i18nContext.i18nc("@item:inmenu sort the transactions by", "Date");
        }
    }

    // Undo or redo may have removed this account, in which case the page
    // closes (M3.8). The transactions in it refresh by themselves.
    function survivesUndo(): bool {
        return register.accountChoices().findIndex(choice => choice.id === accountId) >= 0;
    }

    // Columns need room: the row's two lines are used on a narrow page.
    readonly property bool wide: width >= Kirigami.Units.gridUnit * 50
    // The same room at the end of every row and of the column titles, for the
    // "New" badge and the remove button, so the columns line up whether a row
    // has a badge, a button or neither (B-400).
    // The lock's and the remove button's room only while the quick buttons
    // are shown (#1518, D-1018).
    readonly property real trailingWidth: newBadgeMetrics.advanceWidth
        + Kirigami.Units.smallSpacing * 4
        + (shows("quick-actions")
            ? (Kirigami.Units.iconSizes.smallMedium + Kirigami.Units.largeSpacing * 2) * 2
            : 0)
    readonly property string newBadgeText: i18nContext.i18nc("@info a transaction added since the app started", "New")

    TextMetrics {
        id: newBadgeMetrics

        font: Kirigami.Theme.smallFont
        text: page.newBadgeText
    }

    // Staged loading (M4.U, D-156). The page opens at once with the account's
    // name, and its transactions are read when the list has its size. A list
    // that is filled while the page is still being made has no size yet and
    // makes a row for every transaction instead of the few in view: 500
    // transactions took seconds to open, 3,000 took a minute. Until then
    // the list has no model, so it shows nothing of an account seen before.
    property bool loaded: false

    // The account's name from the list of accounts, for the title until the
    // register is read.
    readonly property string chosenName: {
        const choices = register.accountChoices();
        const found = choices.findIndex(choice => choice.id === accountId);
        return found >= 0 ? choices[found].name : "";
    }

    function load() {
        if (loaded) {
            return;
        }
        register.show(accountId);
        loaded = true;
        // The first picture with the lines in it, for the developer mode's
        // timing of how long the register takes.
        const window = Window.window;
        if (window) {
            const drawn = () => {
                window.frameSwapped.disconnect(drawn);
                // The page can be gone before its first frame (a book switch,
                // or leaving the register at once, B-317).
                if (page !== null) {
                    page.ready();
                }
            };
            window.frameSwapped.connect(drawn);
        }
    }

    title: Plain.plain(loaded ? register.accountName : chosenName)
    Component.onCompleted: {
        // The filter box of a new page starts empty.
        register.setFilter("");
        if (list.height > 0) {
            Qt.callLater(page.load);
        }
    }

    // Should the list never get a size, e.g. in a window that is hidden, the
    // account is read anyway, so nothing waits for a size forever.
    Timer {
        interval: 500
        running: !page.loaded
        onTriggered: page.load()
    }

    actions: [
        Kirigami.Action {
            icon.name: "list-add"
            text: page.i18nContext.i18nc("@action:button", "Add transaction")
            onTriggered: {
                ActionLog.taken("RegisterPage_addTransaction")
                page.addTransactionClicked(page.accountId)
            }
        },
        Kirigami.Action {
            icon.name: "mail-receive"
            visible: page.bankReady
            text: page.i18nContext.i18nc("@action:button get this account's new transactions from the bank over the internet", "Get new transactions")
            onTriggered: {
                ActionLog.taken("RegisterPage_getNewTransactions")
                page.getTransactionsClicked(page.accountId)
            }
        },
        Kirigami.Action {
            icon.name: "document-import"
            text: page.i18nContext.i18nc("@action:button", "Import from my bank")
            onTriggered: {
                ActionLog.taken("RegisterPage_importBank")
                page.importClicked(page.accountId)
            }
        },
        Kirigami.Action {
            icon.name: "tag-new"
            visible: page.suggestionsShown
            text: page.i18nContext.i18nc("@action:button asks for a category for each transaction of this account that has none; the answer is shown for you to check", "Suggest categories")
            onTriggered: {
                ActionLog.taken("RegisterPage_suggestCategories")
                page.suggestCategoriesClicked(page.accountId)
            }
        },
        Kirigami.Action {
            icon.name: "configure"
            text: page.i18nContext.i18nc("@action:button settings of one account: its name, closing it, checking it against the bank", "About this account")
            onTriggered: {
                ActionLog.taken("RegisterPage_aboutAccount")
                page.detailsClicked(page.accountId)
            }
        },
        Kirigami.Action {
            icon.name: "view-sort"
            text: page.i18nContext.i18nc("@action:button %1 says what the list is sorted by", "Sorted by %1", page.sortName(page.register.sortKey))

            Kirigami.Action {
                text: page.sortName("date")
                checkable: true
                checked: page.register.sortKey === "date"
                onTriggered: {
                    ActionLog.taken("RegisterPage_date")
                    page.register.sortBy("date", true)
                }
            }
            Kirigami.Action {
                text: page.sortName("amount")
                checkable: true
                checked: page.register.sortKey === "amount"
                onTriggered: {
                    ActionLog.taken("RegisterPage_amount")
                    page.register.sortBy("amount", true)
                }
            }
            Kirigami.Action {
                text: page.sortName("other-party")
                checkable: true
                checked: page.register.sortKey === "other-party"
                onTriggered: {
                    ActionLog.taken("RegisterPage_otherParty")
                    page.register.sortBy("other-party", false)
                }
            }
            Kirigami.Action {
                text: page.sortName("category")
                checkable: true
                checked: page.register.sortKey === "category"
                onTriggered: {
                    ActionLog.taken("RegisterPage_category")
                    page.register.sortBy("category", false)
                }
            }
            Kirigami.Action {
                separator: true
            }
            Kirigami.Action {
                text: page.register.sortKey === "date"
                    ? page.i18nContext.i18nc("@action:inmenu turn the sort order around", "Oldest first")
                    : page.register.sortKey === "amount"
                        ? page.i18nContext.i18nc("@action:inmenu turn the sort order around", "Smallest first")
                        : page.i18nContext.i18nc("@action:inmenu turn the sort order around", "Z to A")
                checkable: true
                checked: page.register.sortKey === "date" || page.register.sortKey === "amount"
                    ? !page.register.descending
                    : page.register.descending
                onTriggered: {
                    ActionLog.taken("RegisterPage_date_2")
                    page.register.sortBy(page.register.sortKey, !page.register.descending)
                }
            }
        },
        Kirigami.Action {
            icon.name: "view-list-details"
            text: page.i18nContext.i18nc("@action:button choose which details the list of transactions shows as columns", "Columns")

            Kirigami.Action {
                text: page.columnName("category")
                checkable: true
                checked: page.shows("category")
                onTriggered: {
                    ActionLog.taken("RegisterPage_columnCategory")
                    page.register.setColumn(page.accountId, "category", !page.shows("category"))
                }
            }
            Kirigami.Action {
                text: page.columnName("balance")
                checkable: true
                checked: page.shows("balance")
                onTriggered: {
                    ActionLog.taken("RegisterPage_columnBalance")
                    page.register.setColumn(page.accountId, "balance", !page.shows("balance"))
                }
            }
            Kirigami.Action {
                text: page.columnName("other-party-iban")
                checkable: true
                checked: page.shows("other-party-iban")
                onTriggered: {
                    ActionLog.taken("RegisterPage_columnIban")
                    page.register.setColumn(page.accountId, "other-party-iban", !page.shows("other-party-iban"))
                }
            }
            Kirigami.Action {
                text: page.columnName("purpose")
                checkable: true
                checked: page.shows("purpose")
                onTriggered: {
                    ActionLog.taken("RegisterPage_columnPurpose")
                    page.register.setColumn(page.accountId, "purpose", !page.shows("purpose"))
                }
            }
            Kirigami.Action {
                text: page.columnName("value-date")
                checkable: true
                checked: page.shows("value-date")
                onTriggered: {
                    ActionLog.taken("RegisterPage_columnValueDate")
                    page.register.setColumn(page.accountId, "value-date", !page.shows("value-date"))
                }
            }
            Kirigami.Action {
                text: page.columnName("quick-actions")
                checkable: true
                checked: page.shows("quick-actions")
                onTriggered: {
                    ActionLog.taken("RegisterPage_columnQuickActions")
                    page.register.setColumn(page.accountId, "quick-actions", !page.shows("quick-actions"))
                }
            }
        }
    ]

    // The suggestion that has been waiting longest, if any.
    readonly property var suggestion: (rules.view.suggestions ?? [])[0]

    header: ColumnLayout {
        spacing: 0

        // Why a row's remove button did nothing, if it didn't.
        FormError {
            id: rowError

            Layout.fillWidth: true
        }

        // The quick filter, like the search above a mailbox: it narrows the
        // lines to those with every typed word in them (round 2). The balance
        // below still counts all of the account.
        // Next to it, the Tag chooser keeps the lines with the tag on the
        // whole entry or on one of its parts (US4.8, Q-493).
        RowLayout {
            Layout.fillWidth: true
            Layout.margins: Kirigami.Units.smallSpacing
            visible: page.loaded && page.register.unfiltered > 0

            Kirigami.SearchField {
                id: quickFilter

                Layout.fillWidth: true
                placeholderText: page.i18nContext.i18nc("@info:placeholder", "Filter these transactions")
                Accessible.name: page.i18nContext.i18nc("@label", "Filter transactions")
                onTextChanged: page.register.setFilter(text)
                // A page for another account starts empty; text kept here would
                // filter nothing.
                Connections {
                    target: page.register
                    function onFilterChanged() {
                        if (quickFilter.text !== page.register.filter) {
                            quickFilter.text = page.register.filter;
                        }
                    }
                }
            }

            Controls.ComboBox {
                id: tagFilter

                // "All tags" first, then the book's tags by name; read again
                // when the lines are, so a tag made in the form is offered.
                property var tagChoices: []

                visible: tagChoices.length > 0
                model: [{ id: "", name: page.i18nContext.i18nc("@item:inlistbox no tag filter", "All tags") }].concat(tagChoices)
                textRole: "name"
                valueRole: "id"
                Accessible.name: page.i18nContext.i18nc("@label:listbox", "Show only transactions with this tag")
                Component.onCompleted: tagChoices = page.register.tagChoices()
                onActivated: {
                    ActionLog.taken("RegisterPage_tagFilter")
                    page.register.setTagFilter(currentValue)
                }

                Connections {
                    target: page.register
                    function onModelReset() {
                        tagFilter.tagChoices = page.register.tagChoices();
                        tagFilter.currentIndex = Math.max(0, tagFilter.indexOfValue(page.register.tagFilter));
                    }
                    function onTagFilterChanged() {
                        tagFilter.currentIndex = Math.max(0, tagFilter.indexOfValue(page.register.tagFilter));
                    }
                }
            }
        }

        // The balance after each entry is only true in date order, so any
        // other order leaves it out (US1.18).
        Controls.Label {
            Layout.fillWidth: true
            Layout.margins: Kirigami.Units.smallSpacing
            visible: page.loaded && page.register.sortKey !== "date" && page.shows("balance")
            textFormat: Text.PlainText
            wrapMode: Text.WordWrap
            font: Kirigami.Theme.smallFont
            text: page.i18nContext.i18nc("@info", "The balance after each transaction is shown only when the list is sorted by date.")
        }

        Kirigami.InlineMessage {
            id: ruleSuggestion

            Layout.fillWidth: true
            position: Kirigami.InlineMessage.Position.Header
            visible: page.suggestion !== undefined
            type: Kirigami.MessageType.Information
            text: page.suggestion === undefined
                ? ""
                : Plain.plain(page.i18nContext.i18ncp("@info %1 is a number, %2 a name, %3 a category", "You have sorted %2 into %3 by hand %1 time. Want KassenSturz to do it for you from now on?", "You have sorted %2 into %3 by hand %1 times. Want KassenSturz to do it for you from now on?", parseInt(page.suggestion.count), page.suggestion.payee, page.suggestion.categoryPath))
            actions: [
                Kirigami.Action {
                    icon.name: "view-filter"
                    text: page.i18nContext.i18nc("@action:button", "Create a Rule")
                    onTriggered: {
                        ActionLog.taken("RegisterPage_createRule")
                        page.createRuleFromSuggestion(page.suggestion.payee, page.suggestion.category)
                    }
                },
                Kirigami.Action {
                    text: page.i18nContext.i18nc("@action:button", "No, thanks")
                    onTriggered: {
                        ActionLog.taken("RegisterPage_noThanks")
                        page.rules.dismissSuggestion(page.suggestion.payee, page.suggestion.category)
                    }
                }
            ]
        }
    }

    footer: Controls.ToolBar {
        visible: page.loaded
        contentItem: AmountLabel {
            textFormat: Text.PlainText
            text: page.balanceText(page.register.balance)
            exactText: page.balanceText(page.register.exactBalance)
            font.bold: true
            horizontalAlignment: Text.AlignRight
        }
    }

    ListView {
        id: list

        // Set once the account is read (`page.load`).
        model: page.loaded ? page.register : null
        // Not while the page is still being made (M6-B227): the list then
        // isn't inside the page's scroll view yet, and the scroll view took
        // the height of all the lines as its own, so the list made a line for
        // every transaction. In a wide window, with the column titles, that
        // froze the app for minutes on an account with 3,000 transactions.
        onHeightChanged: {
            if (height > 0) {
                Qt.callLater(page.load);
            }
        }
        // The page shows the chosen account; the model also serves the
        // transaction page, which may have shown another one.
        onVisibleChanged: if (visible && page.loaded) { page.register.show(page.accountId); }

        // The book's column titles stay in view while the lines scroll.
        headerPositioning: ListView.OverlayHeader
        header: Controls.ItemDelegate {
            z: 2
            width: ListView.view.width
            visible: page.wide
            height: visible ? implicitHeight : 0
            hoverEnabled: false
            down: false
            // Opaque, so lines scrolling beneath it don't show through.
            background: Rectangle {
                color: Kirigami.Theme.backgroundColor

                Kirigami.Separator {
                    anchors.bottom: parent.bottom
                    width: parent.width
                }
            }
            contentItem: RowLayout {
                spacing: Kirigami.Units.smallSpacing

                TransactionRow {
                    Layout.fillWidth: true
                    ledger: true
                    header: true
                    owes: page.register.owes
                    columns: page.register.columns
                    balanceShown: page.register.balanceShown
                    sortKey: page.register.sortKey
                    descending: page.register.descending
                    onSortRequested: key => page.sortByTitle(key)
                }

                // Above the rows' badge and remove button (B-400).
                Item {
                    Layout.preferredWidth: page.trailingWidth
                }
            }
        }

        Kirigami.PlaceholderMessage {
            anchors.centerIn: parent
            width: parent.width - Kirigami.Units.largeSpacing * 4
            visible: page.loaded && list.count === 0
            readonly property bool filtered: page.register.unfiltered > 0
            text: filtered
                ? page.i18nContext.i18nc("@info nothing fits what was typed in the filter", "No transaction fits")
                : page.i18nContext.i18nc("@info", "Nothing here yet")
            explanation: filtered
                ? page.i18nContext.i18nc("@info", "Try other words, or clear the filter to see all transactions.")
                : page.i18nContext.i18nc("@info", "Add what you paid or received from this account, and it shows up here with what was left afterwards.")
            helpfulAction: filtered ? null : addAction
            property Kirigami.Action addAction: Kirigami.Action {
                icon.name: "list-add"
                text: page.i18nContext.i18nc("@action:button", "Add transaction")
                onTriggered: {
                    ActionLog.taken("RegisterPage_addTransaction_2")
                    page.addTransactionClicked(page.accountId)
                }
            }
        }

        delegate: Controls.ItemDelegate {
            id: delegate

            // Tighter rows when a layout plugin asks for them (D-927).
            topPadding: Look.compactLists ? Look.compactRowPadding : undefined
            bottomPadding: Look.compactLists ? Look.compactRowPadding : undefined

            required property int index
            required property string transactionId
            required property string date
            required property string otherParty
            required property string category
            required property string amount
            required property string exactAmount
            required property bool incoming
            required property string kind
            required property string balance
            required property string exactBalance
            required property string note
            required property string tags
            required property string waitsFor
            required property string otherPartyIban
            required property string purpose
            required property string valueDate
            required property bool locked

            width: ListView.view.width
            Accessible.name: transaction.Accessible.name
            onClicked: {
                ActionLog.taken("RegisterPage_transactionClicked")
                page.transactionClicked(page.accountId, transactionId)
            }
            // Every second line shaded, to follow it across the columns.
            background: Rectangle {
                // The line under the pointer or the keyboard focus is lit.
                readonly property bool lit: delegate.down || delegate.hovered || delegate.visualFocus
                // The line a change just added, changed or brought back,
                // for a moment (B-384, D-857).
                readonly property bool changed: ChangedRows.lit(delegate.transactionId)

                color: lit || changed
                    ? Kirigami.Theme.highlightColor
                    : delegate.index % 2 === 1 ? Kirigami.Theme.alternateBackgroundColor : "transparent"
                opacity: changed ? 0.5 : lit ? 0.3 : 1

                Behavior on opacity {
                    NumberAnimation {
                        duration: Kirigami.Units.longDuration
                    }
                }
            }

            contentItem: RowLayout {
                spacing: Kirigami.Units.smallSpacing

                TransactionRow {
                    id: transaction

                    Layout.fillWidth: true
                    ledger: page.wide
                    date: delegate.date
                    otherParty: delegate.otherParty
                    category: delegate.category
                    amount: delegate.amount
                    exactAmount: delegate.exactAmount
                    incoming: delegate.incoming
                    kind: delegate.kind
                    balance: delegate.balance
                    exactBalance: delegate.exactBalance
                    owes: page.register.owes
                    note: delegate.note
                    tags: delegate.tags
                    waitsFor: delegate.waitsFor
                    columns: page.register.columns
                    balanceShown: page.register.balanceShown
                    otherPartyIban: delegate.otherPartyIban
                    purpose: delegate.purpose
                    valueDate: delegate.valueDate
                    locked: delegate.locked
                    lockedHint: page.lockedHint
                }

                // The badge and the buttons share a fixed room at the row's end,
                // as wide as the one under the column titles (B-400).
                RowLayout {
                    Layout.preferredWidth: page.trailingWidth
                    Layout.maximumWidth: page.trailingWidth
                    spacing: Kirigami.Units.smallSpacing

                    Item {
                        Layout.fillWidth: true
                    }

                    // A transaction the user typed in since the start says so until
                    // the app closes (B-394, D-869); never saved in the book.
                    Controls.Label {
                        visible: ChangedRows.isNew(delegate.transactionId)
                        text: page.newBadgeText
                        textFormat: Text.PlainText
                        font: Kirigami.Theme.smallFont
                        color: Kirigami.Theme.highlightedTextColor
                        leftPadding: Kirigami.Units.smallSpacing
                        rightPadding: Kirigami.Units.smallSpacing
                        background: Rectangle {
                            color: Kirigami.Theme.highlightColor
                            radius: height / 2
                        }
                    }

                    // Locks the entry, so no Rule changes it, or unlocks it
                    // (#1518, D-1018); the transaction page has the same
                    // switch. Like the remove button, it hides with the quick
                    // buttons.
                    Controls.ToolButton {
                        visible: page.shows("quick-actions") && delegate.kind !== "starting-balance"
                        icon.name: delegate.locked ? "object-unlocked" : "object-locked"
                        display: Controls.AbstractButton.IconOnly
                        text: Plain.plain(delegate.locked
                            ? page.i18nContext.i18nc("@action:button unlock this transaction", "Unlock")
                            : page.i18nContext.i18nc("@action:button lock this transaction, so Rules leave it as it is", "Lock"))
                        Accessible.name: delegate.locked
                            ? page.i18nContext.i18nc("@action:button %1 is who was paid or who paid, %2 an amount", "Unlock %1, %2", delegate.otherParty, delegate.amount)
                            : page.i18nContext.i18nc("@action:button %1 is who was paid or who paid, %2 an amount", "Lock %1, %2", delegate.otherParty, delegate.amount)
                        Controls.ToolTip.text: delegate.locked ? text : page.lockMeaning
                        Controls.ToolTip.visible: hovered
                        Controls.ToolTip.delay: Kirigami.Units.toolTipDelay
                        onClicked: {
                            ActionLog.taken("RegisterPage_lockRow")
                            page.setLocked(delegate.transactionId, !delegate.locked)
                        }
                    }

                    // Every row can be removed from the list, and Undo brings it back
                    // instead of a question first (B-394, D-869). One with what a
                    // bank or file delivered still gets the plain warning (D-375).
                    Controls.ToolButton {
                        visible: page.shows("quick-actions") && delegate.kind !== "starting-balance"
                        icon.name: "edit-delete"
                        display: Controls.AbstractButton.IconOnly
                        text: page.i18nContext.i18nc("@action:button remove this transaction", "Remove")
                        Accessible.name: page.i18nContext.i18nc("@action:button %1 is who was paid or who paid, %2 an amount", "Remove %1, %2", delegate.otherParty, delegate.amount)
                        Controls.ToolTip.text: text
                        Controls.ToolTip.visible: hovered
                        Controls.ToolTip.delay: Kirigami.Units.toolTipDelay
                        onClicked: {
                            ActionLog.taken("RegisterPage_removeRow")
                            page.removeRow(delegate.transactionId)
                        }
                    }
                }
            }
        }
    }

    // Asks before removing a transaction that holds a bank's or file's
    // original (D-375); the others go at once, with Undo in the notice.
    RemoveOriginalDialog {
        id: removeOriginal

        property string transactionId: ""

        onRemoveConfirmed: page.removeNow(transactionId)
    }

    function removeRow(id: string) {
        const notice = register.removalNotice(page.accountId, id);
        if (notice.code !== undefined) {
            rowError.result = notice;
        } else if (notice.holdsOriginal) {
            removeOriginal.transactionId = id;
            removeOriginal.ask(notice);
        } else {
            page.removeNow(id);
        }
    }

    function removeNow(id: string) {
        rowError.result = register.removeTransaction(page.accountId, id);
    }

    // The list goes to the row a change just added or brought back, so it is
    // in view when it lights up (B-394, D-869).
    Connections {
        target: ChangedRows

        function onIdsChanged() {
            const row = ChangedRows.ids.length === 1 ? page.register.rowOf(ChangedRows.ids[0]) : -1;
            if (row >= 0) {
                list.positionViewAtIndex(row, ListView.Contain);
            }
        }
    }
}
