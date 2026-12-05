// SPDX-FileCopyrightText: 2026 KassenSturz contributors
// SPDX-License-Identifier: GPL-3.0-or-later

// The app's window: it opens the book (D-033) and shows one screen at a
// time, each in a QML file of its own, chosen from the side menu. Until the
// book has an account, the first-run steps show instead (D-116): welcome and
// currency, the first account, an optional first transaction.
//
// Adding a screen: write its page in a file of its own, add it to
// `build.rs`, and give it a `Component` and an entry in `screens` and in the
// drawer's actions below. Pages are opened with `pushPage` and
// `replacePage`, not with the page stack's own `push` and `replace` (#77).
// Undo and redo are in the drawer too, with their shortcuts, and name the
// change they act on (M3.8). The import of a bank's file (M3.10) starts
// from the register and runs through its own pages.
// Saving a copy of the data, and starting a book from a file, are reached
// from Settings, and the second also from the first screen (M3.12).
// Amounts and dates arrive as finished text and go back as typed text
// (D-065), so nothing here calculates with them.

import QtQuick
import QtQuick.Dialogs as Dialogs
import QtQuick.Controls as Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import org.kde.ki18n
import io.github.vondor.kassensturz

Kirigami.ApplicationWindow {
    id: root

    // Translations come from the "kassensturz" catalog (D-034), set up from
    // QML alone (D-074). Qt then warns once at startup that it "cannot filter
    // events for objects in a different thread" (#77): KI18n's QML library
    // keeps its language watcher in a static object, made on the thread that
    // loads the library, which is Qt's QML loader thread, and this context
    // puts it to work on the main thread. Translating works; only switching
    // languages while the app runs wouldn't.
    readonly property KI18nContext i18nContext: KI18nContext {
        translationDomain: "kassensturz"
    }

    // The screens the side menu leads to, by name.
    readonly property var screens: ({
        "overview": overviewPage,
        "accounts": accountsPage,
        "categories": categoriesPage,
        "budgets": budgetsPage,
        "plans": plansPage,
        "rules": rulesPage,
        "statistics": statisticsPage,
        "settings": settingsPage,
    })
    // The window width, in grid units, from which the chat sidebar sits
    // beside the page: the sidebar's own 22 and 28 for the page.
    readonly property int chatBesideMinWidth: 50
    // The menu stays beside the page from this width (in grid units). Not
    // `wideScreen`, which flipped after a review of AI changes and turned
    // the menu into an overlay (#197).
    readonly property int menuBesideMinWidth: 50
    // The left menu's width (#205): it doesn't grow with its longest text, which
    // is cut with "…", so a long "Undo: …" can't squeeze the page. It starts at
    // `menuStandardWidth`, the user can drag its edge between `menuMinWidth` and
    // `menuMaxWidth`, and the width is kept between sessions.
    readonly property int menuStandardWidth: Kirigami.Units.gridUnit * 12
    readonly property int menuMinWidth: Kirigami.Units.gridUnit * 9
    readonly property int menuMaxWidth: Math.min(Kirigami.Units.gridUnit * 28, Math.round(root.width / 2))
    property int menuWidth: windowState.menuWidth > 0 ? windowState.menuWidth : menuStandardWidth
    // The chat sidebar's width the same way (#218): 22 grid units to begin
    // with, the user drags its left edge, and the width is kept.
    readonly property int chatStandardWidth: Kirigami.Units.gridUnit * 22
    readonly property int chatMinWidth: Kirigami.Units.gridUnit * 16
    readonly property int chatMaxWidth: Math.max(root.chatMinWidth, Math.min(Kirigami.Units.gridUnit * 50, Math.round(root.width * 2 / 3)))
    property int chatWidth: windowState.chatWidth > 0 ? windowState.chatWidth : chatStandardWidth
    // Whether the first-run steps are done, so the side menu is offered.
    readonly property bool started: bookSession.open && firstStartState.hasAccount
    // The menu's screen shown, or the one the shown page was opened from:
    // Undo asks first for a change that belongs to another (B-395, D-870).
    property string currentScreen: "overview"
    // The household's currency, chosen on the setup wizard's first page and
    // written only when the book is created (M7a.9).
    property string wizardCurrency: ""
    // A statistic left in the Statistic Builder before Finish (M6-B164),
    // kept while the app runs so that it is back when the builder opens
    // again; empty for none.
    property var statisticDraft: ({})
    // The book was just created in the setup wizard, in this session: the
    // overview shows its first-look message. Kept in memory only, so it needs
    // no stored setting.
    property bool freshBook: false
    property bool bankMoveTold: false
    property bool snapFolderTold: false

    // The steps of the guided setup (#1031, docs/GUIDED_SETUP.md), in their
    // order. How far the user got is not stored anywhere (D-921): the pages
    // on the stack are all there is.
    // The open book changed, by a screen or by Undo: for a page that keeps
    // what it read from the book.
    signal bookWasChanged()

    // The last step asks about a local AI and is left out where this build
    // has none or the test profile hides it (D-039, D-922).
    readonly property var guidedSteps: ["transactions", "balance", "sort", "chart", "budget", "start"].concat(aiSwitch.available ? ["ai"] : [])
    // How many pages the step count runs over: the accounts page, which
    // comes first and is step 1, then `guidedSteps` (B-422).
    readonly property int guidedCount: guidedSteps.length + 1

    // The app's name, which isn't translated, and in the developer mode a
    // marker that stays as long as it runs (D-227). With only the bank log
    // on, the marker names that mode, as its banner does (D-603, M6-B243).
    title: developerMode.on
        ? "KassenSturz – " + i18nContext.i18nc("@title:window marker that KassenSturz was started in its developer mode", "developer mode")
        : developerMode.bankLogOn
            ? "KassenSturz – " + i18nContext.i18nc("@title:window marker that KassenSturz was started with only its log of bank connections", "developer mode for bank connections")
            : "KassenSturz"
    // The size, place and maximized state of the last close come back (the
    // fallbacks are for the first start, or a settings file that can't be read).
    width: windowState.known ? windowState.width : Kirigami.Units.gridUnit * 40
    height: windowState.known ? windowState.height : Kirigami.Units.gridUnit * 38
    minimumWidth: Kirigami.Units.gridUnit * 20
    minimumHeight: Kirigami.Units.gridUnit * 20

    BookSession {
        id: bookSession

        onOpened: {
            bookMover.refresh();
            root.showBook();
            if ((bookMover.place?.snapDataFolder ?? false) && !root.snapFolderTold) {
                // B-442: the snap could not use Documents, so its books are in
                // the snap's own folder, which removing the snap deletes.
                root.snapFolderTold = true;
                showPassiveNotification(i18nContext.i18nc("@info", "KassenSturz could not use your Documents folder, so your books are kept in the program's own folder. Removing KassenSturz (snap remove) deletes that folder with them. Make a backup copy of your book to a safe place, or move your book to another folder."), "long");
            }
            // A book the Store app kept where Windows deletes it with the
            // app: offered a move once a start (D-856).
            if ((bookMover.place?.offerMove ?? false) && !bookInPackage.asked) {
                bookInPackage.asked = true;
                Qt.callLater(bookInPackage.ask);
            } else if ((bookMover.place?.offerSyncMove ?? false) && !bookInSyncFolder.asked) {
                // A book in OneDrive in the Store app: offered once (D-968).
                bookInSyncFolder.asked = true;
                Qt.callLater(bookInSyncFolder.ask);
            } else if ((bookMover.place?.offerBankMove ?? false) && !bankFolder.asked) {
                // An earlier version's bank folder in Documents (D-967).
                bankFolder.asked = true;
                Qt.callLater(bankFolder.ask);
            }
            if ((bookMover.place?.bankMoveFailed ?? false) && !root.bankMoveTold) {
                // B-450: say it, since a Windows app shows no console.
                root.bankMoveTold = true;
                showPassiveNotification(i18nContext.i18nc("@info", "Your bank connection's settings were copied to the private folder, but the old folder could not be removed, probably because OneDrive was using it. Your bank connection still works. KassenSturz finishes the move at the next start; if this keeps showing, close OneDrive for a moment and restart KassenSturz."), "long");
            }
            root.tellSettledBills(changeHistory.settleBills());
        }
        onFailed: root.showProblem()
    }

    // A book that takes long to open, e.g. on a slow network drive, is
    // opened in the background: the window stays alive and says so, instead
    // of staying blank (B-326).
    Controls.Popup {
        parent: Controls.Overlay.overlay
        anchors.centerIn: parent
        modal: true
        closePolicy: Controls.Popup.NoAutoClose
        visible: bookSession.opening
        padding: Kirigami.Units.largeSpacing * 2

        contentItem: ColumnLayout {
            spacing: Kirigami.Units.largeSpacing

            Controls.BusyIndicator {
                Layout.alignment: Qt.AlignHCenter
                running: bookSession.opening
            }

            Controls.Label {
                Layout.alignment: Qt.AlignHCenter
                text: root.i18nContext.i18nc("@info:status shown while a book is being opened", "Opening your book …")
            }

            Controls.Label {
                Layout.alignment: Qt.AlignHCenter
                Layout.maximumWidth: Kirigami.Units.gridUnit * 22
                horizontalAlignment: Text.AlignHCenter
                wrapMode: Text.WordWrap
                opacity: 0.7
                text: root.i18nContext.i18nc("@info:status", "A book on a network drive can take a little while. Please wait.")
            }
        }
    }

    // Where the book is kept, and moving it (D-731). Made before the first
    // book opens: a move that was cut short decides which book that is.
    // Its id isn't `bookMove`: in a Component below, `bookMove: bookMove`
    // read the page's own empty property, not this object (M6-B239).
    BookMove {
        id: bookMover
    }

    // What a move that was cut short left, said at the start (D-731).
    BookMoveInterruptedDialog {
        id: bookMoveInterrupted

        bookMove: bookMover
        onSettleFailed: reason => root.showPassiveNotification(reason, 10000)
    }

    // A book in the folder Windows deletes with the Store app (D-856).
    BookInPackageDialog {
        id: bookInPackage

        // Asked once a start, also when another book opens later.
        property bool asked: false

        bookMove: bookMover
        onMoveChosen: root.pushPage(bookMovePage, { startOwn: true })
    }

    // A book in a OneDrive folder in the Store app (D-968, B-438).
    BookInSyncFolderDialog {
        id: bookInSyncFolder

        // Asked once a start; "Keep it there" stops it for good.
        property bool asked: false

        bookMove: bookMover
        onMoveChosen: root.pushPage(bookMovePage, { startOwn: true })
        onClosed: {
            if ((bookMover.place?.offerBankMove ?? false) && !bankFolder.asked) {
                bankFolder.asked = true;
                Qt.callLater(bankFolder.ask);
            }
        }
    }

    // An earlier version's bank folder in Documents in the Store app
    // (D-967, B-437).
    BankFolderDialog {
        id: bankFolder

        property bool asked: false

        bookMove: bookMover
    }

    // The first start (M3.4).
    FirstStart {
        id: firstStartState
    }

    // The overview (M3.9): accounts, one month's money in and out, the
    // latest transactions.
    BookOverview {
        id: bookOverview
    }

    // The views saved in the Statistics workbench (M6a.7). A change is in the
    // history, so the notice offers Undo like for any other screen.
    // The Overview's dashboard and its grid editor (M6b.3).
    DashboardLayout {
        id: dashboardLayout

        // The built-in Overview's name in the user's language, which the
        // tabs show and an action stores it under (M6d.1).
        Component.onCompleted: setBuiltInName(root.i18nContext.i18nc("@title the name of the built-in dashboard", "Overview"))
        // A dashboard action changed the book: every screen reads it again
        // and the notice offers Undo.
        onChanged: root.screenChangedBook()
    }

    GridNames {
        id: layoutNames
    }

    SavedViews {
        id: savedViews

        onChanged: root.screenChangedBook()
    }

    // The accounts and categories screens (M3.3). A change in one of them
    // is read again by all the others.
    AccountList {
        id: accountList

        onChanged: root.screenChangedBook()
        onAdded: root.accountAdded()
    }

    CategoryTree {
        id: categoryTree

        onChanged: root.screenChangedBook()
    }

    // The book's tags for Settings › Tags (US4.8).
    BookTags {
        id: bookTags

        onChanged: root.screenChangedBook()
    }

    // My groups and the hide list of the charts (M6b.5c).
    CategoryGroups {
        id: categoryGroups

        onChanged: root.screenChangedBook()
    }

    // The budgets and how much of each is spent (M6c.5).
    BudgetBook {
        id: budgetBook

        onChanged: root.screenChangedBook()
    }

    // The Rules and their suggestions (M3.11). A change in them is read
    // again by all the other screens, because a Rule can sort transactions.
    RuleBook {
        id: ruleBook

        onChanged: root.screenChangedBook()
    }

    // The register and its pages (M3.5): one list model, shown for the
    // account whose page is open.
    GuidedSort {
        id: guidedSort

        onChanged: root.screenChangedBook()
    }

    AccountRegister {
        id: accountRegister

        onChanged: root.screenChangedBook()
    }

    // The planned payments (US7.1, D-769): the Accounts page, "Plan this
    // again…" and the start screen read them. A change made here is one the
    // user can undo from the notice.
    PlannedPayments {
        id: plannedPayments

        onChanged: root.screenChangedBook()
    }

    // The Planned payments window and the form for a new plan, as the start
    // screen's *Left this month* and *Coming up* tiles open them (US7,
    // D-769, D-770). The Accounts page has the same window of its own.
    PlannedPaymentsDialog {
        id: overviewPlans

        plans: plannedPayments
        register: accountRegister
    }

    PlanFormDialog {
        id: overviewPlanForm

        plans: plannedPayments
        register: accountRegister
    }

    // Importing a file from the bank into an account (M3.10): one file at a
    // time, from the file dialog to the summary.
    // Named differently from the pages' `statementImport` property, which
    // would otherwise bind to itself.
    StatementImport {
        id: statementImporter

        onChanged: root.screenChangedBook()
        onDone: result => {
            // The file was read and its preview is ready (B-362).
            const then = root.afterImportStart;
            root.afterImportStart = null;
            if (then !== null) {
                then(result);
            }
        }
    }

    // What to do once the preview a new import started on its thread is
    // ready (B-362); null when nothing waits.
    property var afterImportStart: null

    // While a preview or an import runs on its thread (B-362): how far it
    // got, and a way to cancel it. The book is lent to that thread
    // meanwhile, so the window can't be used for anything else.
    Kirigami.Dialog {
        id: importWorkDialog

        property var progress: ({ done: 0, total: 0, importing: false, saving: false })

        // The import writes, the preview only reads; once the import
        // saves, it can't be cancelled anymore (B-367).
        title: Plain.plain(importWorkDialog.progress.importing
            ? root.i18nContext.i18nc("@title:window", "Importing the statement")
            : root.i18nContext.i18nc("@title:window", "Reading the statement"))
        padding: Kirigami.Units.largeSpacing
        preferredWidth: Kirigami.Units.gridUnit * 22
        modal: true
        showCloseButton: false
        closePolicy: Controls.Popup.NoAutoClose
        standardButtons: Kirigami.Dialog.NoButton
        customFooterActions: [
            Kirigami.Action {
                text: root.i18nContext.i18nc("@action:button", "Cancel")
                icon.name: "dialog-cancel"
                visible: !importWorkDialog.progress.saving
                onTriggered: {
                    ActionLog.taken("Main_cancelImportWork")
                    statementImporter.cancelWork()
                }
            }
        ]

        ColumnLayout {
            spacing: Kirigami.Units.largeSpacing

            Controls.Label {
                Layout.fillWidth: true
                wrapMode: Text.Wrap
                textFormat: Text.PlainText
                text: importWorkDialog.progress.saving
                    ? root.i18nContext.i18nc("@info", "Saving the entries in the book. This can't be cancelled anymore.")
                    : importWorkDialog.progress.total > 0
                        && importWorkDialog.progress.done >= importWorkDialog.progress.total
                        ? root.i18nContext.i18nc("@info", "Looking for Transfers and applying your Rules…")
                        : importWorkDialog.progress.total > 0
                            ? root.i18nContext.i18nc("@info %1 and %2 are numbers of entries", "%1 of %2 entries", importWorkDialog.progress.done, importWorkDialog.progress.total)
                            : root.i18nContext.i18nc("@info", "Getting ready…")
            }

            Controls.ProgressBar {
                Layout.fillWidth: true
                from: 0
                to: Math.max(1, importWorkDialog.progress.total)
                value: importWorkDialog.progress.done
                indeterminate: importWorkDialog.progress.total === 0
                    || importWorkDialog.progress.done >= importWorkDialog.progress.total
                Accessible.name: root.i18nContext.i18nc("@info:whatsthis", "How far the import got")
            }
        }

        Timer {
            interval: 200
            repeat: true
            running: importWorkDialog.visible
            onTriggered: importWorkDialog.progress = statementImporter.progress()
        }

        Connections {
            target: statementImporter

            function onWorkingChanged() {
                if (statementImporter.working) {
                    importWorkDialog.progress = { done: 0, total: 0, importing: false, saving: false };
                    importWorkDialog.open();
                } else {
                    importWorkDialog.close();
                }
            }
        }
    }

    // Saving a copy of the data in a new file (M3.12).
    DataExport {
        id: dataExporter
    }

    // Starting a book from a complete export or a KMyMoney book (M3.12). It
    // fills the open book if that is still empty (`changed`), otherwise it
    // makes a new one and opens it (`created`); the report comes next.
    BookFromFile {
        id: bookFromFileState

        onChanged: {
            root.bookChanged();
            root.replacePage(bookFromFileDonePage);
        }
        onCreated: {
            bookSession.adoptOpenBook();
            root.pushPage(bookFromFileDonePage);
        }
    }

    // The example books that come with the app (M7a.2). A pick makes a new
    // book and opens it; the window shows it, as for any book that was made.
    ExampleBooks {
        id: exampleBooksState

        onCreated: {
            bookSession.adoptOpenBook();
            root.showBook();
        }
    }

    // Writes error codes as messages, for a notice.
    FormError {
        id: errorTexts

        visible: false
    }

    // Undo, redo and the list of changes (M3.8). Undoing or redoing changes
    // the book, so all the screens read it again.
    ChangeHistory {
        id: changeHistory

        onChanged: root.bookChanged()
    }

    // While the switch is on, the history names a confirmed set after the
    // AI that prepared it (D-198).
    ChangeNames {
        id: changeNames

        appliedName: aiSwitch.enabled ? chatPanel.appliedName : ""
    }

    // The bank connection (M4.6): one per app, with the dialogs for what a
    // bank asks while it is contacted.
    BankConnection {
        id: bankConnection
    }

    BankDialogs {
        bank: bankConnection
    }

    // What Update all accounts booked shows on every page (M6d.7, D-449).
    Connections {
        target: bankConnection

        function onUpdateAllFinished() {
            root.bookChanged();
        }
    }

    // The developer mode (D-227): on only when KassenSturz was started from
    // a terminal for it. It is told every screen that comes up, which the
    // chat's problem reports name too (D-228).
    DeveloperMode {
        id: developerMode
    }

    TestProfile {
        id: testProfile
    }

    InstallKind {
        id: installKind
    }

    Connections {
        target: root.pageStack

        function onCurrentItemChanged() {
            developerMode.screenShown(String(root.pageStack.currentItem));
        }
    }

    // The one AI switch (D-013): every AI element in the screens hides
    // behind its `enabled`.
    AiSwitch {
        id: aiSwitch
    }

    // The provider and the consent (M5.7); the screens that use it hide
    // behind the switch.
    AiSettings {
        id: aiSettings
    }

    // The conversation and the changes it prepares (M5.8). A confirmed set
    // changed the book, so all the screens read it again.
    AiChat {
        id: aiChat

        onChanged: root.bookChanged()
        // The archive's folder for bills without a category (US7, #333).
        Component.onCompleted: nameUnsortedFolder(root.i18nContext.i18nc("@item the name of a folder for bills whose transaction has no category", "Not sorted yet"))
    }

    // Closing the sidebar and forgetting the conversation when the switch
    // goes off: nothing of it stays or runs (D-013).
    Connections {
        target: aiSwitch

        function onEnabledChanged() {
            if (!aiSwitch.enabled) {
                root.attachChat(false);
                chatDrawer.close();
                chatPanel.startOver();
            }
        }
    }

    // When the overview reminds the user to get new transactions (D-180).
    FetchGapSettings {
        id: fetchGapSettings
    }

    // The language (D-127), which applies at the next start.
    LanguageSettings {
        id: languageSettings
    }

    // The theme (D-925), which applies at the next start; its corner
    // radius reaches every box through `Look`.
    ThemeSettings {
        id: themeSettings
    }

    Binding {
        target: Look
        property: "themeRadius"
        value: themeSettings.cornerRadius
    }

    // The layout (D-927), which applies at once; its switches reach every
    // list, tile and explanation through `Look`.
    DensitySettings {
        id: densitySettings
    }

    Binding {
        target: Look
        property: "compactLists"
        value: densitySettings.compactLists
    }

    Binding {
        target: Look
        property: "hideHints"
        value: densitySettings.hideHints
    }

    Binding {
        target: Look
        property: "compactTiles"
        value: densitySettings.compactTiles
    }

    // The colors of the charts (M7a.10, D-589): what the user chose in
    // Settings reaches every chart through `ChartPalette`. A screen that
    // wants the palette changed asks with `ChartPalette.editRequested()`.
    ChartPaletteSettings {
        id: chartPaletteSettings
    }

    Binding {
        target: ChartPalette
        property: "colors"
        value: chartPaletteSettings.colors
    }

    Connections {
        target: ChartPalette

        function onEditRequested() {
            root.showScreen("settings");
        }
    }

    // How amounts look (D-002): the screens show them again when it changes.
    NumberFormatSettings {
        id: numberFormatSettings

        onChoicesChanged: {
            bookOverview.refresh();
            accountList.refresh();
            accountRegister.refresh();
        }
    }

    // An app left open over midnight or a month end: when the day changed,
    // every screen reads the book again, so "today" and "this month" are not
    // the old day's (#831). The look is cheap; once a minute is enough.
    DayClock {
        id: dayClock
    }

    Timer {
        interval: 60000
        repeat: true
        running: root.started
        onTriggered: {
            if (dayClock.check()) {
                root.bookChanged();
            }
        }
    }

    // The app's own book is called this in the user's language, e.g.
    // Haushalt.ksz in German.
    WindowState {
        id: windowState
    }

    // The window's size and place while it isn't maximized, which is what the
    // next start gets back before it maximizes again. Recorded a moment after
    // the last change, so the size of a maximize in progress never counts.
    property rect normalGeometry: Qt.rect(x, y, width, height)

    Timer {
        id: geometryTimer
        interval: 300
        onTriggered: {
            if (root.visibility === Window.Windowed) {
                root.normalGeometry = Qt.rect(root.x, root.y, root.width, root.height);
            }
        }
    }
    onWidthChanged: geometryTimer.restart()
    onHeightChanged: geometryTimer.restart()
    onXChanged: geometryTimer.restart()
    onYChanged: geometryTimer.restart()

    onClosing: {
        // The chat window must not keep the app running.
        if (chatWindowLoader.item) {
            chatWindowLoader.item.hide();
        }
        const maximized = root.visibility === Window.Maximized;
        const g = maximized ? root.normalGeometry : Qt.rect(root.x, root.y, root.width, root.height);
        windowState.save(g.width, g.height, g.x, g.y, maximized);
    }

    Component.onCompleted: {
        if (windowState.known) {
            // Only where the window is still on the screen; on Wayland the
            // desktop decides the place and ignores this.
            const fits = windowState.x >= 0 && windowState.y >= 0
                && windowState.x + 100 <= Screen.desktopAvailableWidth
                && windowState.y + 100 <= Screen.desktopAvailableHeight;
            if (fits) {
                root.x = windowState.x;
                root.y = windowState.y;
            }
            if (windowState.maximized) {
                root.showMaximized();
            }
        }
        // Books left in KassenSturz's own folder with none to open, as after
        // the Store app was installed again, are offered on the welcome
        // page before anything is made (B-404, D-872).
        const found = bookSession.foundBooks(ownBookName());
        if (found.names.length > 0) {
            pageStack.clear();
            pushPage(welcomePage, { found: found });
        } else {
            bookSession.openLast(ownBookName());
        }
        if (bookMover.interrupted?.after !== undefined) {
            Qt.callLater(() => bookMoveInterrupted.ask(bookMover.interrupted));
        }
    }

    // The file name of the app's own book, in the user's language.
    function ownBookName(): string {
        return i18nContext.i18nc("@item the file name of the app's own book, without its extension", "Household");
    }

    // Shows the book that was just opened: the setup wizard if it has no
    // account yet (M7a.9), otherwise the overview.
    function showBook() {
        // A conversation is about one book.
        chatPanel.startOver();
        // A layout session belongs to the book it was started on, and a book
        // opens at its own default dashboard (D-448).
        dashboardLayout.reopen();
        // So is a statistic left unfinished in the builder (M6-B164).
        statisticDraft = ({});
        bookChanged();
        if (!firstStartState.hasAccount) {
            pageStack.clear();
            pushPage(welcomePage);
        } else {
            showScreen("overview");
        }
    }

    // The book changed on one of its screens: every screen reads it again.
    function bookChanged() {
        bookWasChanged();
        firstStartState.refresh();
        bookOverview.refresh();
        accountList.refresh();
        categoryTree.refresh();
        bookTags.refresh();
        categoryGroups.refresh();
        budgetBook.refresh();
        ruleBook.refresh();
        accountRegister.refresh();
        plannedPayments.refresh();
        savedViews.refresh();
        followStatisticDraft();
        dashboardLayout.refresh();
        changeHistory.refresh();
    }

    // The statistic left unfinished in the Builder follows the formulas the
    // saved views were rewritten to, such as by Undo of a category rename
    // (B-485).
    function followStatisticDraft() {
        if (statisticDraft.component === undefined) {
            return;
        }
        const followed = savedViews.followFormulas(statisticDraft.component);
        if (followed !== statisticDraft.component) {
            statisticDraft = Object.assign({}, statisticDraft, {component: followed});
        }
    }

    // An account was added: only what lists accounts or counts money reads
    // the book again. The register, the categories and their groups, the
    // saved views and the layout show nothing of a new account, and reading
    // them again made saving it wait (M6-B8).
    function accountAdded() {
        firstStartState.refresh();
        bookOverview.refresh();
        ruleBook.refresh();
        changeHistory.refresh();
        offerUndo();
    }

    // A screen changed the book: every screen reads it again, and the user
    // can undo the change from the notice (M3.8, D-086).
    function screenChangedBook() {
        bookChanged();
        offerUndo();
    }

    function offerUndo() {
        if (started && changeHistory.undoChange?.action !== undefined) {
            // The rows of the change light up, and the notice names the one
            // transaction it touched (B-384, D-857).
            ChangedRows.light(changeHistory.undoChange.summary?.transactions);
            showPassiveNotification(changeNames.describe(changeHistory.undoChange), 8000, i18nContext.i18nc("@action:button take the last change back", "Undo"), () => root.undoLast());
        }
    }

    // The page that is arranging the layout, if the current one is: its Undo
    // and Redo take back its own edits, not the book's changes (D-288).
    readonly property var arrangingPage: pageStack.currentItem && pageStack.currentItem.layoutEditing === true ? pageStack.currentItem : null

    function undoLast() {
        if (arrangingPage) {
            arrangingPage.undoLayout();
            return;
        }
        afterStep(changeHistory.undo(), false);
    }

    // Undo from the menu or its shortcut (B-395, D-870): a change that
    // belongs to another screen than the one shown is named first and
    // undone only when the user says so, since Undo is easily taken for
    // "back". On its own screen it is undone at once.
    function undoFromMenu() {
        const change = changeHistory.undoChange;
        // The history page lists every change, so there it needs no question.
        const onHistory = pageStack.currentItem?.stepped !== undefined;
        if (!arrangingPage && !onHistory && change?.action !== undefined && changeNames.placeOf(change) !== currentScreen) {
            undoConfirm.change = change;
            undoConfirm.open();
            return;
        }
        undoLast();
    }

    // The name of a screen of the menu, as the menu shows it.
    function screenName(key: string): string {
        switch (key) {
        case "overview":
            return i18nContext.i18nc("@action:inmenu a screen", "Overview");
        case "accounts":
            return i18nContext.i18nc("@action:inmenu a screen", "Accounts");
        case "categories":
            return i18nContext.i18nc("@action:inmenu a screen", "Categories");
        case "budgets":
            return i18nContext.i18nc("@action:inmenu a screen", "Budgets");
        case "rules":
            return i18nContext.i18nc("@action:inmenu a screen", "Rules");
        case "statistics":
            return i18nContext.i18nc("@action:inmenu a screen", "Statistic Builder");
        case "settings":
            return i18nContext.i18nc("@action:inmenu a screen", "Settings");
        }
        return "";
    }

    Kirigami.PromptDialog {
        id: undoConfirm

        property var change: ({})
        readonly property string where: root.screenName(changeNames.placeOf(change))

        title: root.i18nContext.i18nc("@title:window", "Undo?")
        subtitle: where !== ""
            ? root.i18nContext.i18nc("@info %1 is what was done, %2 the name of a screen", "This takes back “%1”, a change on the screen “%2”, not on the one you are looking at.", changeNames.describe(change), where)
            : root.i18nContext.i18nc("@info %1 is what was done", "This takes back “%1”, which isn't a change on the screen you are looking at.", changeNames.describe(change))
        standardButtons: Kirigami.Dialog.NoButton
        customFooterActions: [
            Kirigami.Action {
                text: root.i18nContext.i18nc("@action:button take the last change back", "Undo")
                icon.name: "edit-undo"
                onTriggered: {
                    ActionLog.taken("Main_undoConfirmed")
                    undoConfirm.close();
                    root.undoLast();
                }
            },
            Kirigami.Action {
                text: root.i18nContext.i18nc("@action:button", "Cancel")
                icon.name: "dialog-cancel"
                onTriggered: {
                    ActionLog.taken("Main_undoCancelled")
                    undoConfirm.close()
                }
            }
        ]
    }

    function redoLast() {
        if (arrangingPage) {
            arrangingPage.redoLayout();
            return;
        }
        afterStep(changeHistory.redo(), true);
    }

    // What settling the receipt inbox's moves after a crash found (US7,
    // #333): only what the user should know, never a guess.
    function tellSettledBills(notes: var) {
        for (const note of notes) {
            let text;
            switch (note.kind) {
            case "unlinked":
                text = i18nContext.i18nc("@info %1 is a path", "A bill is in your archive without a link: %1", note.path);
                break;
            case "notWhereLinked":
                text = i18nContext.i18nc("@info %1 is a path", "A filed bill is back in your inbox: %1. Its link points to the archive, where it isn't.", note.path);
                break;
            case "bothKept":
                text = i18nContext.i18nc("@info %1 and %2 are paths", "Two different copies of a bill were kept, so none was lost: %1 and %2", note.path, note.other);
                break;
            case "onlyPart":
                text = i18nContext.i18nc("@info %1 is a path", "Only an unchecked copy of a bill was left, so it was kept: %1", note.path);
                break;
            default:
                text = i18nContext.i18nc("@info %1 is a path", "A bill that was being filed isn't there any more: %1", note.path);
            }
            showPassiveNotification(text, "long");
        }
    }

    // Says what undo or redo did, or why it didn't work.
    function afterStep(result: var, redone: bool) {
        if (result.code === "bill.undo-blocked" || result.code === "bill.redo-blocked") {
            // Only the history page offers "Undo anyway" (US7, #333).
            const shown = pageStack.currentItem;
            if (shown && shown.stepped !== undefined) {
                shown.failure = result;
            } else {
                pushPage(historyPage, { failure: result });
            }
            return;
        }
        if (result.code !== undefined) {
            const page = pageStack.currentItem;
            if (page && page.failure !== undefined) {
                page.failure = result;
            } else {
                pushPage(historyPage, { failure: result });
            }
            return;
        }
        if (result.change === undefined) {
            return;
        }
        leaveStalePages();
        stepEffects(result, redone);
        const what = changeNames.describe(result.change);
        if (redone) {
            showPassiveNotification(i18nContext.i18nc("@info %1 is what was done, e.g. Added a transaction", "Made again: %1", what), 10000, i18nContext.i18nc("@action:button", "Undo"), () => root.undoLast());
        } else {
            // Where the change was, when that isn't the screen shown
            // (B-395, D-870).
            const where = changeNames.placeOf(result.change);
            const message = where !== "" && where !== currentScreen
                ? i18nContext.i18nc("@info %1 is what was done, e.g. Added a transaction; %2 the name of a screen", "Undone: %1, on the screen “%2”", what, screenName(where))
                : i18nContext.i18nc("@info %1 is what was done, e.g. Added a transaction", "Undone: %1", what);
            showPassiveNotification(message, 10000, i18nContext.i18nc("@action:button", "Redo"), () => root.redoLast());
        }
    }

    // What every undo or redo step does besides its notice: the files it
    // left, the rows it touched and the chat.
    function stepEffects(result: var, redone: bool) {
        if ((result.leftInArchive ?? []).length > 0) {
            showPassiveNotification(i18nContext.i18nc("@info %1 is a list of files", "The link is gone. The bills stay in your archive: %1", Array.from(result.leftInArchive).join(", ")), "long");
        }
        if ((result.copiesLeft ?? []).length > 0) {
            showPassiveNotification(i18nContext.i18nc("@info %1 is a list of files", "The bills moved, but KassenSturz couldn't remove their old copies: %1", Array.from(result.copiesLeft).join(", ")), "long");
        }
        // The rows it touched light up, where they are shown (B-384).
        ChangedRows.light(result.change.summary?.transactions);
        // The chat hears of an Undo of the changes it prepared, whichever
        // way the user took them back (B-354).
        if (!redone && result.change.action === "apply-ai-changes") {
            aiChat.changesUndone();
            chatPanel.markUndone();
        }
    }

    // Undoes the newest `count` changes for the history page's "Undo up to
    // here" (B-395, D-870), one by one, stopping at the first that can't be
    // undone. One notice says how many were undone.
    function undoSteps(count: int) {
        if (count <= 1) {
            undoLast();
            return;
        }
        let done = 0;
        let last = null;
        for (let i = 0; i < count; ++i) {
            const result = changeHistory.undo();
            if (result.code !== undefined || result.change === undefined) {
                if (done > 0) {
                    leaveStalePages();
                }
                afterStep(result, false);
                return;
            }
            stepEffects(result, false);
            done += 1;
            last = result.change;
        }
        leaveStalePages();
        showPassiveNotification(i18nContext.i18ncp("@info %2 is the oldest change taken back", "Undone: %1 change, back to before “%2”", "Undone: %1 changes, back to before “%2”", done, changeNames.describe(last)), 10000);
    }

    // After undo or redo, a page for something that may be gone (a form for
    // a transaction, an account's page) is closed. The first-run steps show
    // again if the book has no account anymore.
    function leaveStalePages() {
        if (!firstStartState.hasAccount) {
            showBook();
            return;
        }
        while (pageStack.depth > 1) {
            const page = pageStack.currentItem;
            if (page && page.survivesUndo !== undefined && page.survivesUndo()) {
                break;
            }
            pageStack.pop();
        }
    }

    // Says why a book didn't open. A book that was open stays open, and the
    // page offers to go back to it.
    function showProblem() {
        if (pageStack.currentItem && pageStack.currentItem.showsBookProblem) {
            return;
        }
        if (!bookSession.open) {
            pageStack.clear();
        }
        pushPage(problemPage);
    }

    function showScreen(name: string) {
        currentScreen = name;
        pageStack.clear();
        pushPage(screens[name]);
    }

    // Shows a new page made from `component` on top of the current one.
    function pushPage(component: Component, properties: var): Item {
        return pageStack.push(makePage(component, properties));
    }

    // Shows step `index` of `guidedSteps` (counted from 0) on top of the
    // current page, or the last page after the last one. The accounts page
    // before them is step 1, so this is step `index + 2` of `guidedCount`.
    function showGuidedStep(index: int) {
        if (index >= guidedSteps.length) {
            // The last page: where the steps are found again (D-902, D-931).
            pushPage(guidedTryPage, { which: "done" });
            return;
        }
        pushGuidedStep(guidedSteps[index], index + 2, guidedCount);
    }

    // Shows the page of the guided setup's step `name` as step `step` of
    // `count`; 0 for a step opened from Help, which stands alone.
    function pushGuidedStep(name: string, step: int, count: int) {
        if (name === "balance") {
            pushPage(guidedBalancePage, { step: step, count: count });
        } else if (name === "sort") {
            pushPage(guidedSortPage, { step: step, count: count });
        } else if (name === "transactions") {
            pushPage(guidedTransactionsPage, { step: step, count: count });
        } else if (name === "ai") {
            if (aiSwitch.available) {
                pushPage(guidedAiPage, { step: step, count: count });
            }
        } else {
            pushPage(guidedTryPage, { which: name, step: step, count: count });
        }
    }

    // Opens the real function a guided page offers to try, on top of that
    // page, so closing it leads back there.
    function guidedTry(what: string) {
        if (what === "chart") {
            pushPage(statisticsPage, { initialDataset: "spending_by_category", guided: true });
        } else if (what === "budget") {
            pushPage(budgetPage, { categoryId: "" });
        } else if (what === "plan") {
            overviewPlanForm.create("");
        } else if (what === "arrange") {
            const arranged = pushPage(overviewPage);
            dashboardLayout.edit();
            // "Done" or "Cancel" of the arranging leads back to the step,
            // which promises that (B-426).
            const leave = () => {
                if (arranged.layoutEditing) {
                    return;
                }
                arranged.layoutEditingChanged.disconnect(leave);
                if (pageStack.currentItem === arranged) {
                    pageStack.pop();
                }
            };
            arranged.layoutEditingChanged.connect(leave);
        } else if (what === "wiki") {
            Qt.openUrlExternally("https://github.com/Vondor/KassenSturz/wiki");
        }
    }

    // What a guided page does after its step `step` (as the step count
    // numbers it): the next step, or, opened from Help (step 0), back to Help.
    function guidedStepDone(step: int) {
        if (step === 0) {
            pageStack.pop();
        } else {
            // Step 1 is the accounts page, so step `step` is entry
            // `step - 1` of `guidedSteps` and the next one is entry `step`.
            showGuidedStep(step - 1);
        }
    }

    // Shows a new page made from `component` in place of the current one.
    function replacePage(component: Component, properties: var): Item {
        return pageStack.replace(makePage(component, properties));
    }

    // The review page of the AI's changes `setId`, if it is in the stack.
    function changeReviewPageOf(setId: string): Item {
        for (let i = pageStack.depth - 1; i >= 0; --i) {
            const page = pageStack.get(i);
            if (page && page.shows !== undefined && page.setId === setId) {
                return page;
            }
        }
        return null;
    }

    // Opens the review of the AI's changes `setId`. A review that is open
    // already is shown again instead of a second one being stacked on it, so
    // that closing it leads back to where the user came from (#199).
    function showChangeReview(setId: string) {
        const open = changeReviewPageOf(setId);
        if (open) {
            pageStack.pop(open);
            // After Back the review stays on the stack while an earlier page
            // is the current one, and pop() then changes nothing: bring the
            // review itself into view (B-483).
            for (let i = pageStack.depth - 1; i >= 0; --i) {
                if (pageStack.get(i) === open) {
                    pageStack.currentIndex = i;
                    break;
                }
            }
        } else {
            pushPage(aiChangeReviewPage, { setId: setId });
        }
    }

    // Closes the review of `setId`, and any other review of the same changes
    // under it, which would ask for a confirmation that was given (#199).
    function closeChangeReview(setId: string) {
        pageStack.pop();
        while (pageStack.depth > 1 && changeReviewPageOf(setId) === pageStack.currentItem) {
            pageStack.pop();
        }
    }

    // Makes a page for the page stack (#77). Given the component, Kirigami
    // makes the page under an object that isn't drawn, and Qt warns that the
    // page "was not placed in the graphics scene" until the stack takes it.
    // Made under the window instead, it is taken out of the window again at
    // once. The window, as its owner, keeps it from being collected as
    // garbage while it is in the stack; `onPageRemoved` below deletes it
    // when it leaves, which the stack does not always do (D-161).
    function makePage(component: Component, properties: var): Item {
        // The developer mode times how long a screen takes from here.
        developerMode.screenRequested();
        const page = component.createObject(root, properties ?? {});
        if (!page) {
            throw new Error("Error while making a page: " + component.errorString());
        }
        page.parent = null;
        return page;
    }

    // In the Flatpak a file dialog hands over one file only, which can't
    // hold a book, so the folder is chosen first (D-730, D-733).
    function chooseBookToOpen() {
        if (bookSession.useFolders) {
            openFolderChooser.open();
        } else {
            openDialog.open();
        }
    }

    function chooseNewBook() {
        if (bookSession.useFolders) {
            newBookFolderChooser.open();
        } else {
            newBookDialog.open();
        }
    }

    // Opens the book in `folder`: the only one there, or the one picked.
    function openBookFromFolder(folder: string) {
        const names = bookSession.booksIn(folder);
        if (names.length === 0) {
            showPassiveNotification(i18nContext.i18nc("@info", "There is no book in this folder. Choose another folder, or start a new book."), 10000);
        } else if (names.length === 1) {
            bookSession.openIn(folder, names[0]);
        } else {
            bookPick.folder = folder;
            bookPick.ask(names);
        }
    }

    function chooseFileForNewBook() {
        fromFileDialog.open();
    }

    // Shows the example books to try (M7a.2).
    function chooseExampleBook() {
        pushPage(exampleBooksPage);
    }

    // Reads `file` and shows what it holds, or says why a book can't be
    // started from it (M3.12).
    function startBookFromFile(file: url) {
        const result = bookFromFileState.start(file);
        if (result.code !== undefined) {
            // The file was meant as a book, so its messages say so, e.g. a
            // KMyMoney file too large is no "statement" (B-366).
            const forBook = errorTexts.messageForNewBook(result);
            showPassiveNotification(forBook !== "" ? forBook : errorTexts.messageFor(result), 12000);
            return;
        }
        pushPage(bookFromFilePage);
    }

    function addAccount() {
        pushPage(newAccountPage, {});
    }

    // Adds a transaction to the account with `accountId`, or lets the user
    // choose one if it is empty.
    function addTransaction(accountId: string) {
        pushPage(transactionPage, { accountId: accountId });
    }

    // Shows the page the AI asked to open (D-265): on top of the page that is
    // open, so Back leads to where the user was and nothing they have typed
    // is thrown away. `name` is one of the fixed names of the `open_page`
    // function, `id` the account or Rule it is about. A Rule that is gone,
    // or a name that isn't one of these, shows nothing.
    function showPageForAi(name: string, id: string) {
        if (name === "account") {
            showRegister(id);
        } else if (screens[name] !== undefined && name !== "settings") {
            const page = pushPage(screens[name]);
            if (name === "rules" && id !== "") {
                page.selectedId = id;
            }
        }
    }

    // Puts a chart the AI made and the user kept on the Overview, as a copy
    // the way a saved view is added (D-326, D-428). When the layout is not
    // being arranged, it is one session: arrange, add, Done, so Undo takes it
    // back as one change; when it is, the chart joins that session.
    // A chart of the Overview changed in the Statistic Builder (M6-B164):
    // one change of the layout, which Undo takes back. The layout is
    // normally still being arranged; if not, the change is kept at once.
    function changeOverviewChart(id: string, json: string) {
        const wasEditing = dashboardLayout.view.editing ?? false;
        if (!wasEditing) {
            dashboardLayout.edit();
        }
        let result = dashboardLayout.setComponent(id, json);
        if (result.code === undefined && !wasEditing) {
            result = dashboardLayout.done();
        }
        if (result.code !== undefined) {
            if (!wasEditing) {
                dashboardLayout.cancel();
            }
            showPassiveNotification(errorTexts.messageFor(result), 12000);
        }
    }

    function addChartToOverview(component: string, period: string) {
        const wasEditing = dashboardLayout.view.editing ?? false;
        if (!wasEditing) {
            dashboardLayout.edit();
        }
        let result = dashboardLayout.addView(component, period);
        if (result.code === undefined && !wasEditing) {
            result = dashboardLayout.done();
        }
        if (result.code !== undefined) {
            if (!wasEditing) {
                dashboardLayout.cancel();
            }
            showPassiveNotification(errorTexts.messageFor(result), 12000);
            return;
        }
        showPageForAi("overview", "");
    }

    function showRegister(accountId: string) {
        pushPage(registerPage, { accountId: accountId });
    }

    // Imports a file from the bank into the account with `accountId`
    // (M3.10): the file dialog first, then the screen the file needs.
    function importStatement(accountId: string) {
        importDialog.accountId = accountId;
        importDialog.pluginPatterns = statementImporter.pluginPatterns();
        importDialog.open();
    }

    function startImport(accountId: string, file: url) {
        const result = statementImporter.start(accountId, file);
        if (result.code === "input.whole-book") {
            // A book from another program: a new book can be started from it.
            showPassiveNotification(errorTexts.messageFor(result), 15000, i18nContext.i18nc("@action:button", "Start a book from it"), () => root.startBookFromFile(file));
            return;
        }
        if (result.code !== undefined) {
            showPassiveNotification(errorTexts.messageFor(result), 12000);
            return;
        }
        if (result.working === true) {
            afterImportStart = root.showImportStart;
            return;
        }
        pushPage(importStep());
    }

    // Shows the screen a new import is at once its preview is ready, or
    // why it can't go on (B-362). A cancelled one just ends.
    function showImportStart(result: var) {
        if (result.cancelled === true) {
            statementImporter.cancel();
            return;
        }
        if (result.code !== undefined) {
            showPassiveNotification(errorTexts.messageFor(result), 12000);
            return;
        }
        pushPage(importStep());
    }

    // Looks at the statement just fetched from the bank for the account with
    // `accountId` (M4.7): the preview comes next, as for a file.
    function startBankImport(accountId: string) {
        const result = statementImporter.startFromBank(accountId);
        if (result.code !== undefined) {
            showPassiveNotification(errorTexts.messageFor(result), 12000);
            return;
        }
        if (result.working === true) {
            afterImportStart = root.showImportStart;
            return;
        }
        pushPage(importStep());
    }

    // Whether bank connections can be used, asked once: the bank connection
    // starts its own thread the first time it is asked.
    property var bankUsableCache: undefined

    function bankUsable(): bool {
        if (bankUsableCache === undefined) {
            bankUsableCache = bankConnection.status().ready === true;
        }
        return bankUsableCache;
    }

    // The screen for the step the import is at.
    function importStep(): Component {
        switch (statementImporter.step) {
        case "statements":
            return importStatementsPage;
        case "csv":
            return csvSettingsPage;
        default:
            return importPreviewPage;
        }
    }

    // Opens a transaction to change or remove it: one broken down into Parts
    // on the Parts page (M3.6), every other on the transaction page.
    function openTransaction(accountId: string, transactionId: string) {
        const kind = accountRegister.details(accountId, transactionId).kind ?? "simple";
        pushPage(kind === "parts" ? partsPage : transactionPage, { accountId: accountId, transactionId: transactionId });
    }

    // One page at a time, also in a wide window.
    pageStack.columnView.columnResizeMode: Kirigami.ColumnView.SingleColumn

    header: Item {
        id: headerBox

        // The header is not stretched by the window, so without this a long
        // banner is wider than the window and wraps nowhere.
        width: root.width
        implicitHeight: headerColumn.implicitHeight

        ColumnLayout {
            id: headerColumn

            // Kirigami moves the header left by the width of the open menu, and
            // the banners with it. This puts them back at the window's edge (#198).
            x: -headerBox.x
            width: root.width
            spacing: 0

            // The developer mode shows this on every screen for as long as it
            // runs, and it can't be closed (D-227).
            Kirigami.InlineMessage {
                Layout.fillWidth: true
                position: Kirigami.InlineMessage.Position.Header
                type: Kirigami.MessageType.Error
                visible: developerMode.on
                text: root.i18nContext.i18nc("@info", "Developer mode: KassenSturz is writing a log of what it does on this computer, such as which screens open and which errors happen, and a full record of the chat: your questions, everything sent to the model and its replies, including data from your book. Your privacy can't be guaranteed while this mode runs. To end it, close KassenSturz and start it the usual way.")
                actions: [
                    Kirigami.Action {
                        icon.name: "folder-open"
                        text: root.i18nContext.i18nc("@action:button opens the folder of the developer mode's log", "Show the log")
                        onTriggered: {
                            ActionLog.taken("Main_showLog")
                            Qt.openUrlExternally(developerMode.folderUrl())
                        }
                    },
                    Kirigami.Action {
                        icon.name: "edit-delete"
                        text: root.i18nContext.i18nc("@action:button deletes the developer mode's log", "Delete the log")
                        onTriggered: {
                            ActionLog.taken("Main_deleteLog")
                            developerMode.clearLog()
                        }
                    }
                ]
            }

            // The bank log shows this on every screen for as long as it runs
            // (D-603), also while the full developer mode runs: that banner
            // doesn't say a second log is written (#828).
            Kirigami.InlineMessage {
                Layout.fillWidth: true
                position: Kirigami.InlineMessage.Position.Header
                type: Kirigami.MessageType.Warning
                visible: developerMode.bankLogOn
                text: developerMode.bankLogDetailed
                    ? root.i18nContext.i18nc("@info", "Developer mode for bank connections, detailed: KassenSturz is writing a log of how far each bank connection gets, which errors happen and the texts your bank sends with them. The texts are cut down to words, but a name written in words can remain: look through the log before you pass it on. It leaves out your account numbers, amounts, PIN, TANs and the registration number. To end it, close KassenSturz and start it the usual way.")
                    : root.i18nContext.i18nc("@info", "Developer mode for bank connections: KassenSturz is writing a short log of how far each bank connection gets and which errors happen. It leaves out your login name, account numbers, amounts, PIN, TANs and the registration number. To end it, close KassenSturz and start it the usual way.")
                actions: [
                    Kirigami.Action {
                        icon.name: "folder-open"
                        text: root.i18nContext.i18nc("@action:button opens the folder of the developer mode's log", "Show the log")
                        onTriggered: {
                            ActionLog.taken("Main_showBankLog")
                            // The folder is made if no bank connection wrote
                            // to it yet; if it still can't be opened, the
                            // user is told instead of nothing happening
                            // (M6-B243).
                            const url = developerMode.bankLogFolderUrl();
                            if (url === "" || !Qt.openUrlExternally(url)) {
                                root.showPassiveNotification(root.i18nContext.i18nc("@info", "KassenSturz couldn't open the folder of the bank log. It writes the log when you connect to a bank or fetch from one; try again after that."), 10000);
                            }
                        }
                    },
                    Kirigami.Action {
                        icon.name: "edit-delete"
                        text: root.i18nContext.i18nc("@action:button deletes the developer mode's log", "Delete the log")
                        onTriggered: {
                            ActionLog.taken("Main_deleteBankLog")
                            developerMode.clearBankLog()
                        }
                    }
                ]
            }

            // The test profile shows this on every screen, and it can't be
            // closed (Q-399).
            Kirigami.InlineMessage {
                Layout.fillWidth: true
                position: Kirigami.InlineMessage.Position.Header
                type: Kirigami.MessageType.Information
                visible: testProfile.on
                text: Plain.plain(root.i18nContext.i18nc("@info %1 is a folder", "Test mode: KassenSturz keeps its books and settings for this test in %1. Your own books and settings are not used or changed. To end the test mode, close KassenSturz and start it the usual way.", testProfile.folder))
                actions: [
                    Kirigami.Action {
                        icon.name: "folder-open"
                        text: root.i18nContext.i18nc("@action:button opens the test mode's folder", "Show the folder")
                        onTriggered: {
                            ActionLog.taken("Main_showTestFolder")
                            Qt.openUrlExternally(testProfile.folderUrl)
                        }
                    }
                ]
            }

            // A book in a folder where the system refuses file locks opens
            // with weaker protection: only the book's own lock file keeps
            // two programs from writing at once (Q-570, D-776).
            Kirigami.InlineMessage {
                Layout.fillWidth: true
                position: Kirigami.InlineMessage.Position.Header
                type: Kirigami.MessageType.Information
                visible: bookSession.open && bookSession.withoutFileLocks
                text: root.i18nContext.i18nc("@info", "The system doesn't let KassenSturz lock files in this folder, so this book has less protection here: open it in only one program at a time. Your automatic backups are not affected.")
            }

            // A book on a network drive opens, with this warning on every
            // screen (D-038), until the user hides it for that book
            // (B-321, D-802).
            Kirigami.InlineMessage {
                Layout.fillWidth: true
                position: Kirigami.InlineMessage.Position.Header
                type: Kirigami.MessageType.Warning
                visible: bookSession.open && bookSession.networkNoteShown
                actions: [
                    Kirigami.Action {
                        text: root.i18nContext.i18nc("@action:button hides a note for this book", "Don't show again for this book")
                        onTriggered: {
                            ActionLog.taken("Main_hideNetworkNote")
                            bookSession.hideNetworkNote()
                        }
                    }
                ]
                text: root.i18nContext.i18nc("@info", "This book is on a network drive. Network drives can damage a book, because they don't save changes as reliably as this computer's own drive. Keep the book on this computer; a sync folder, such as Nextcloud's, is fine.")
            }

            // Opening the book took back a save that was cut short, e.g. by
            // a forced quit or a power cut (B-364): its changes are missing.
            Kirigami.InlineMessage {
                Layout.fillWidth: true
                position: Kirigami.InlineMessage.Position.Header
                type: Kirigami.MessageType.Warning
                visible: bookSession.open && bookSession.cutShortNoteShown
                actions: [
                    Kirigami.Action {
                        text: root.i18nContext.i18nc("@action:button hides a note", "Got it")
                        onTriggered: {
                            ActionLog.taken("Main_hideCutShortNote")
                            bookSession.hideCutShortNote()
                        }
                    }
                ]
                text: {
                    const taken = root.i18nContext.i18nc("@info", "KassenSturz was closed while it saved to this book last time, for example by force or by a power cut, so that save was taken back: the book is as it was before it. Check your latest changes and enter again what is missing.");
                    if (bookSession.cutShortKept === "") {
                        return Plain.plain(taken);
                    }
                    return Plain.plain(taken + " " + root.i18nContext.i18nc("@info %1 is a file name", "The book as that save left it is kept next to it as %1. Once you have checked the book, you can delete that file and the one next to it whose name begins the same.", bookSession.cutShortKept));
                }
            }
        }
    }

    globalDrawer: Kirigami.GlobalDrawer {
        enabled: root.started
        modal: root.width < Kirigami.Units.gridUnit * root.menuBesideMinWidth || !root.started
        width: Math.max(root.menuMinWidth, Math.min(root.menuWidth, root.menuMaxWidth))
        drawerOpen: !modal
        // Also visible in a wide window: if the drawer was closed there (see
        // onModalChanged), the handle is the way back to the menu (M5-B19).
        handleVisible: root.started
        // Kirigami's own words for the handle are English only, and the
        // button showed no name to a screen reader (B-376).
        handleOpenToolTip: root.i18nContext.i18nc("@info:tooltip the button that hides the menu on the left", "Hide the menu")
        handleClosedToolTip: root.i18nContext.i18nc("@info:tooltip the button that shows the menu on the left", "Show the menu")
        // Opening a narrow window closes the drawer by hand, which ends the
        // binding above; without this the menu stayed hidden after maximizing.
        onModalChanged: drawerOpen = !modal

        actions: [
            Kirigami.Action {
                icon.name: "go-home"
                text: root.i18nContext.i18nc("@action:inmenu a screen", "Overview")
                onTriggered: {
                    ActionLog.taken("Main_overview")
                    root.showScreen("overview")
                }
            },
            Kirigami.Action {
                icon.name: "view-financial-account"
                text: root.i18nContext.i18nc("@action:inmenu a screen", "Accounts")
                onTriggered: {
                    ActionLog.taken("Main_accounts")
                    root.showScreen("accounts")
                }
            },
            Kirigami.Action {
                icon.name: "view-financial-categories"
                text: root.i18nContext.i18nc("@action:inmenu a screen", "Categories")
                onTriggered: {
                    ActionLog.taken("Main_categories")
                    root.showScreen("categories")
                }
            },
            Kirigami.Action {
                icon.name: "wallet-open"
                text: root.i18nContext.i18nc("@action:inmenu a screen", "Budgets")
                onTriggered: {
                    ActionLog.taken("Main_budgets")
                    root.showScreen("budgets")
                }
            },
            // The payments that come again and again (B-388, D-863), right
            // under Budgets; the accounts page's button stays as a shortcut.
            Kirigami.Action {
                icon.name: "view-calendar-upcoming-events"
                text: root.i18nContext.i18nc("@action:inmenu a screen", "Plans")
                onTriggered: {
                    ActionLog.taken("Main_plans")
                    root.showScreen("plans")
                }
            },
            Kirigami.Action {
                icon.name: "view-filter"
                text: root.i18nContext.i18nc("@action:inmenu a screen", "Rules")
                onTriggered: {
                    ActionLog.taken("Main_rules")
                    root.showScreen("rules")
                }
            },
            Kirigami.Action {
                icon.name: "office-chart-bar"
                text: root.i18nContext.i18nc("@action:inmenu a screen", "Statistic Builder")
                onTriggered: {
                    ActionLog.taken("Main_statisticBuilder")
                    root.showScreen("statistics")
                }
            },
            Kirigami.Action {
                icon.name: "settings-configure"
                text: root.i18nContext.i18nc("@action:inmenu a screen", "Settings")
                onTriggered: {
                    ActionLog.taken("Main_settings")
                    root.showScreen("settings")
                }
            },
            Kirigami.Action {
                separator: true
            },
            Kirigami.Action {
                icon.name: "edit-undo"
                enabled: root.started && (root.arrangingPage ? root.arrangingPage.canUndoLayout : changeHistory.undoChange?.action !== undefined)
                text: enabled
                    ? root.i18nContext.i18nc("@action:inmenu %1 is what was done, e.g. Added a transaction", "Undo: %1", root.arrangingPage ? layoutNames.editName(root.arrangingPage.undoLayoutWord) : changeNames.describe(changeHistory.undoChange))
                    : root.i18nContext.i18nc("@action:inmenu there is nothing to undo", "Undo")
                // The menu cuts a long text, so the tooltip has all of it (#205).
                tooltip: text
                shortcut: StandardKey.Undo
                onTriggered: {
                    ActionLog.taken("Main_undoLast")
                    root.undoFromMenu()
                }
            },
            Kirigami.Action {
                icon.name: "edit-redo"
                enabled: root.started && (root.arrangingPage ? root.arrangingPage.canRedoLayout : changeHistory.redoChange?.action !== undefined)
                text: enabled
                    ? root.i18nContext.i18nc("@action:inmenu %1 is what was done, e.g. Added a transaction", "Redo: %1", root.arrangingPage ? layoutNames.editName(root.arrangingPage.redoLayoutWord) : changeNames.describe(changeHistory.redoChange))
                    : root.i18nContext.i18nc("@action:inmenu there is nothing to redo", "Redo")
                tooltip: text
                shortcut: StandardKey.Redo
                onTriggered: {
                    ActionLog.taken("Main_redoLast")
                    root.redoLast()
                }
            },
            // The whole list of changes, one step away (B-395, D-870).
            Kirigami.Action {
                icon.name: "view-history"
                enabled: root.started
                text: root.i18nContext.i18nc("@action:inmenu opens the list of changes", "History…")
                onTriggered: {
                    ActionLog.taken("Main_history")
                    root.pushPage(historyPage)
                }
            }
        ]
    }

    // The buttons of the drawers' handles say what they do to a screen
    // reader (B-376).
    DrawerHandleName {
        drawer: root.globalDrawer
    }

    DrawerHandleName {
        drawer: chatDrawer
        highlighted: true
    }

    // In a wide window the drawers' buttons sit in the pages' headers.
    HeaderHandleNames {
        pages: root.pageStack
        scope: root.contentItem.parent ?? root.contentItem
        // The chat's button shows its words and stands out (B-385, D-861).
        labelled: chatDrawer
    }

    // Opens and closes the chat sidebar from the keyboard. The menu has no entry
    // for it any more: the sidebar's handle is the way to it (#207). Dead while
    // the switch is off (D-013).
    Shortcut {
        id: chatShortcut

        sequence: "Ctrl+Shift+A"
        enabled: aiSwitch.enabled && root.started
        onActivated: {
            ActionLog.taken("Main_drawerOpen")
            chatDrawer.drawerOpen = !chatDrawer.drawerOpen
        }
    }

    // The edge of the open menu, which the user drags to change its width
    // (#205). Over the page below the banners; the width is kept when the
    // button is let go.
    Item {
        id: menuGrip

        parent: Controls.Overlay.overlay
        visible: !root.globalDrawer.modal && root.globalDrawer.drawerOpen
        x: root.globalDrawer.width * root.globalDrawer.position - width / 2
        y: root.header ? root.header.height : 0
        width: Kirigami.Units.smallSpacing * 2
        height: parent ? parent.height - y : 0
        z: 1000

        Accessible.ignored: true

        MouseArea {
            anchors.fill: parent
            cursorShape: Qt.SizeHorCursor
            preventStealing: true
            onPositionChanged: mouse => {
                if (pressed) {
                    root.menuWidth = Math.max(root.menuMinWidth, Math.min(mapToItem(null, mouse.x, 0).x, root.menuMaxWidth));
                }
            }
            onReleased: windowState.saveMenuWidth(root.menuWidth)
        }
    }

    // The strip on the chat sidebar's left edge that the user drags to change
    // its width (#218), like the menu's.
    Item {
        id: chatGrip

        parent: Controls.Overlay.overlay
        visible: root.started && !root.chatDetached && chatDrawer.drawerOpen && aiSwitch.enabled
        x: root.width - chatDrawer.width * chatDrawer.position - width / 2
        y: root.header ? root.header.height : 0
        width: Kirigami.Units.smallSpacing * 2
        height: parent ? parent.height - y : 0
        z: 1000

        Accessible.ignored: true

        MouseArea {
            anchors.fill: parent
            cursorShape: Qt.SizeHorCursor
            preventStealing: true
            onPositionChanged: mouse => {
                if (pressed) {
                    root.chatWidth = Math.max(root.chatMinWidth, Math.min(root.width - mapToItem(null, mouse.x, 0).x, root.chatMaxWidth));
                }
            }
            onReleased: windowState.saveChatWidth(root.chatWidth)
        }
    }

    // True while the chat is in its own window (#209).
    property bool chatDetached: false

    function detachChat() {
        // The window exists only while the chat is detached and AI is on, so
        // with AI off no chat window is created at all (B-286): setting the
        // flag makes the loader create it, at once.
        chatDetached = true;
        if (!chatWindowLoader.item) {
            chatDetached = false;
            return;
        }
        chatPanel.parent = chatWindowLoader.item.holder;
        chatDrawer.close();
        showChatWindow();
    }

    // Puts the chat back into the sidebar. With `reopen` the sidebar opens
    // and the main window comes to the front, which is what the button
    // "Move back to the sidebar" is for; closing the chat window, or the AI
    // switch going off, leaves the sidebar closed.
    function attachChat(reopen) {
        // The panel leaves the window first; then the loader drops the window.
        chatPanel.parent = chatHolder;
        chatDetached = false;
        if (reopen) {
            chatDrawer.open();
            root.raise();
            root.requestActivate();
        }
    }

    function showChatWindow() {
        if (!chatWindowLoader.item) {
            return;
        }
        chatWindowLoader.item.show();
        chatWindowLoader.item.raise();
        chatWindowLoader.item.requestActivate();
    }

    function raiseMainWindow() {
        if (chatDetached) {
            root.raise();
            root.requestActivate();
        }
    }

    // The chat sidebar on the right (M5.8, D-047, D-210): opened and closed
    // with its handle or the menu entry. While the switch is off neither is
    // shown (D-013). Side by side with the page in a window wide enough for
    // both (`chatBesideMinWidth`), over it in a narrower one. It doesn't use
    // `wideScreen`, which also counts the width of the menu: that width
    // changes with the menu's texts, and when `wideScreen` flipped, both
    // sidebars closed by themselves while the user reviewed AI changes
    // (M5-B36).
    contextDrawer: Kirigami.OverlayDrawer {
        id: chatDrawer

        edge: Qt.RightEdge
        enabled: aiSwitch.enabled && root.started
        modal: root.width < Kirigami.Units.gridUnit * root.chatBesideMinWidth
        handleVisible: aiSwitch.enabled && root.started
        // By name: Kirigami's header button shows the icon's name before its
        // source, and the name's default is a panel icon (B-401).
        handleClosedIcon.name: "dialog-messages"
        handleClosedIcon.source: "dialog-messages"
        handleOpenIcon.name: "go-next"
        handleOpenIcon.source: "go-next"
        handleOpenToolTip: root.i18nContext.i18nc("@action:button close the chat sidebar", "Close the chat")
        // The closed handle is the way into the chat, so it says so in words
        // in the header (B-385, D-861): "Ask AI" beside a speech bubble,
        // highlighted (HeaderHandleNames.qml). The same words are its name.
        // The words live in AiChatPanel.qml, with the chat they open.
        handleClosedToolTip: chatPanel.entryName
        width: Math.max(root.chatMinWidth, Math.min(root.chatWidth, root.chatMaxWidth))
        drawerOpen: false
        topPadding: 0
        bottomPadding: 0
        leftPadding: 0
        rightPadding: 0
        onDrawerOpenChanged: {
            if (drawerOpen && root.chatDetached) {
                // The chat lives in its window: bring that to the front.
                close();
                root.showChatWindow();
            } else if (drawerOpen) {
                chatPanel.refresh();
            }
        }

        contentItem: Item {
            id: chatHolder

            AiChatPanel {
                id: chatPanel

                anchors.fill: parent
                ai: aiSwitch
                chat: aiChat
                settings: aiSettings
                detached: root.chatDetached
                dashboardName: dashboardLayout.view.name ?? ""
                onSettingsClicked: {
                    if (chatDrawer.modal) {
                        chatDrawer.close();
                    }
                    root.pushPage(aiSettingsPage);
                    root.raiseMainWindow();
                }
                onReviewChangesClicked: setId => {
                    if (chatDrawer.modal) {
                        chatDrawer.close();
                    }
                    root.showChangeReview(setId);
                    root.raiseMainWindow();
                }
                onAddToOverviewRequested: (component, period) => {
                    if (chatDrawer.modal) {
                        chatDrawer.close();
                    }
                    root.addChartToOverview(component, period);
                    root.raiseMainWindow();
                }
                onStatisticBuilderRequested: (title, component, period, dataset) => {
                    if (chatDrawer.modal) {
                        chatDrawer.close();
                    }
                    root.pushPage(statisticsPage, {
                        initialName: title,
                        initialComponent: component,
                        initialPeriod: period,
                        initialDataset: dataset
                    });
                    root.raiseMainWindow();
                }
                onCloseClicked: chatDrawer.close()
                onDetachClicked: root.chatDetached ? root.attachChat(true) : root.detachChat()
                onChangesArrived: chatDrawer.open()
                onOpenPageRequested: (name, id) => {
                    if (chatDrawer.modal) {
                        chatDrawer.close();
                    }
                    root.showPageForAi(name, id);
                    root.raiseMainWindow();
                }
            }
        }
    }

    // The chat in a window of its own (#209, D-250). The same panel moves
    // between the sidebar and this window, so the conversation, the
    // unsent text and the open tab stay as they are. Closing the window puts
    // the panel back into the sidebar, which stays closed. The window opens
    // where it was left (not remembered between sessions).
    Loader {
        id: chatWindowLoader

        // Not even an empty window object while AI is off (B-286, §8): it
        // would show in the accessibility tree.
        active: aiSwitch.enabled && root.chatDetached

        sourceComponent: Controls.ApplicationWindow {
            id: chatWindow

            property alias holder: chatWindowHolder

            width: Kirigami.Units.gridUnit * 26
            height: Kirigami.Units.gridUnit * 36
            minimumWidth: Kirigami.Units.gridUnit * 18
            minimumHeight: Kirigami.Units.gridUnit * 20
            visible: false
            title: chatPanel.windowTitle
            onClosing: close => {
                // The loader drops this window, which must not happen inside
                // its own closing handler.
                close.accepted = false;
                Qt.callLater(() => root.attachChat(false));
            }

            Item {
                id: chatWindowHolder

                anchors.fill: parent
            }
        }
    }

    // "Open another book…" in the Flatpak: the folder, then the book in it.
    FolderChooser {
        id: openFolderChooser

        forBook: true
        // The system asks for a folder here, not a file, so the title says
        // what to pick (issue #1510).
        title: root.i18nContext.i18nc("@title:window", "Open another book: choose the folder it is in")
        onGranted: grant => root.openBookFromFolder(grant.path)
        onRefused: (code, reason) => root.showPassiveNotification(reason, 10000)
    }

    BookPickDialog {
        id: bookPick

        // The folder the books are in.
        property string folder: ""

        onPicked: name => bookSession.openIn(folder, name)
    }

    // "Start a new book…" in the Flatpak: the folder, then the name.
    FolderChooser {
        id: newBookFolderChooser

        forBook: true
        title: root.i18nContext.i18nc("@title:window", "Where to keep the new book")
        onGranted: grant => {
            newBookName.folder = grant.path;
            newBookName.ask(grant.shownAs, root.i18nContext.i18nc("@label:textbox suggested name of a new book", "My book"));
        }
        onRefused: (code, reason) => root.showPassiveNotification(reason, 10000)
    }

    BookNameDialog {
        id: newBookName

        // The folder the book goes into.
        property string folder: ""

        onNamed: name => {
            const result = bookSession.createIn(folder, name);
            if (!result.ok) {
                root.showPassiveNotification(root.i18nContext.i18nc("@info", "That name can't be used for a book. Use letters and numbers, without / or \\."), 10000);
            }
        }
    }

    // "Choose the folder again…" when the Flatpak can't reach the book's
    // folder anymore (D-732).
    FolderChooser {
        id: noAccessChooser

        forBook: true
        title: root.i18nContext.i18nc("@title:window", "Choose the folder of your book again")
        onGranted: grant => bookSession.openIn(grant.path, bookSession.problem.file ?? "")
        onRefused: (code, reason) => root.showPassiveNotification(reason, 10000)
    }

    // A drive that stops taking writes while the book is open: the book
    // closes and says so (D-732).
    Timer {
        interval: 2000
        repeat: true
        running: bookSession.open
        onTriggered: bookSession.checkWriteHealth()
    }

    // The book may have been opened "anyway" on another computer while this
    // window was in the background: ask as soon as it is back (B-306).
    Connections {
        target: Qt.application
        function onStateChanged() {
            if (Qt.application.state === Qt.ApplicationActive && bookSession.open) {
                bookSession.checkWriteHealth()
            }
        }
    }

    Dialogs.FileDialog {
        id: openDialog

        title: root.i18nContext.i18nc("@title:window", "Open another book")
        fileMode: Dialogs.FileDialog.OpenFile
        currentFolder: bookSession.folderUrl
        nameFilters: [root.i18nContext.i18nc("@item:inlistbox a file type", "KassenSturz books (*.ksz)")]
        onAccepted: {
            ActionLog.taken("Main_openFile")
            bookSession.openFile(selectedFile)
        }
    }

    Dialogs.FileDialog {
        id: newBookDialog

        title: root.i18nContext.i18nc("@title:window", "Start a new book")
        fileMode: Dialogs.FileDialog.SaveFile
        currentFolder: bookSession.folderUrl
        defaultSuffix: "ksz"
        nameFilters: [root.i18nContext.i18nc("@item:inlistbox a file type", "KassenSturz books (*.ksz)")]
        onAccepted: {
            ActionLog.taken("Main_createFile")
            bookSession.createFile(selectedFile)
        }
    }

    Dialogs.FileDialog {
        id: fromFileDialog

        title: root.i18nContext.i18nc("@title:window", "Start a book from a file")
        fileMode: Dialogs.FileDialog.OpenFile
        nameFilters: [
            // First, because a KMyMoney database may have no ending at all
            // (it can be called just "KMyMoney"); KassenSturz tells the
            // kind of file by what is in it.
            root.i18nContext.i18nc("@item:inlistbox a file type", "All files (*)"),
            root.i18nContext.i18nc("@item:inlistbox a file type", "Books (*.kmy *.sqlite *.db *.json)")
        ]
        onAccepted: {
            ActionLog.taken("Main_startBookFromFile")
            root.startBookFromFile(selectedFile)
        }
    }

    Dialogs.FileDialog {
        id: importDialog

        // The account the file goes into.
        property string accountId: ""
        // What the plugin importers read, such as "*.bank" (#791).
        property string pluginPatterns: ""

        title: root.i18nContext.i18nc("@title:window", "Import a file from your bank")
        fileMode: Dialogs.FileDialog.OpenFile
        nameFilters: [
            root.i18nContext.i18nc("@item:inlistbox a file type", "Bank files (*.xml *.sta *.ofx *.csv *.txt)"),
        ].concat(pluginPatterns === "" ? [] : [
            root.i18nContext.i18nc("@item:inlistbox a file type, %1 are patterns such as *.bank", "Files your plugins read (%1)", pluginPatterns),
        ]).concat([
            root.i18nContext.i18nc("@item:inlistbox a file type", "All files (*)")
        ])
        onAccepted: {
            ActionLog.taken("Main_startImport")
            root.startImport(accountId, selectedFile)
        }
    }

    Component {
        id: importStatementsPage

        ImportStatementsPage {
            statementImport: statementImporter
            onChosen: {
                ActionLog.taken("Main_replacePage")
                root.replacePage(root.importStep())
            }
        }
    }

    Component {
        id: csvSettingsPage

        CsvSettingsPage {
            statementImport: statementImporter
            onRead: root.replacePage(root.importStep())
            onCancelled: root.pageStack.pop()
        }
    }

    Component {
        id: importPreviewPage

        ImportPreviewPage {
            statementImport: statementImporter
            onImported: root.replacePage(importDonePage)
            onCancelled: root.pageStack.pop()
        }
    }

    Component {
        id: importDonePage

        ImportDonePage {
            statementImport: statementImporter
            register: accountRegister
            onDone: {
                statementImporter.cancel();
                root.pageStack.pop();
            }
            onCheckAgainstBankClicked: (accountId, bank, date) => root.pushPage(bankCheckPage, { accountId: accountId, initialBank: bank, initialDate: date })
        }
    }

    Component {
        id: welcomePage

        WelcomePage {
            firstStart: firstStartState
            language: languageSettings
            onOpenFound: name => bookSession.openIn(found.folder, name)
            // The app's own book is made only now, by the user's choice.
            onStartNew: bookSession.openLast(root.ownBookName())
            onContinued: currency => {
                root.wizardCurrency = currency;
                // A test uses a made-up book only, so it goes straight to the
                // examples (Q-399).
                if (testProfile.on) {
                    root.chooseExampleBook();
                } else {
                    root.pushPage(wizardStartPage, {});
                }
            }
        }
    }

    // The setup wizard's page 2 (M7a.9): how the user wants to start.
    Component {
        id: wizardStartPage

        WizardStartPage {
            // The optional guided setup starts with the accounts, without
            // amounts (D-895, D-899).
            onGuidedClicked: root.pushPage(wizardAccountsPage, { currency: root.wizardCurrency, guided: true, guidedStep: 1, guidedCount: root.guidedCount })
            onOwnAccountsClicked: root.pushPage(wizardAccountsPage, { currency: root.wizardCurrency })
            onExampleClicked: root.chooseExampleBook()
            onFromProgramClicked: root.chooseFileForNewBook()
            onOpenBookClicked: root.chooseBookToOpen()
        }
    }

    // The setup wizard's page 3b: the user's accounts, written all at once.
    Component {
        id: wizardAccountsPage

        WizardAccountsPage {
            firstStart: firstStartState
            accounts: accountList
            onExampleClicked: root.chooseExampleBook()
            // Nothing is written yet, so there is no overview to show: back
            // to the choices.
            onGuidedEnded: root.pageStack.pop()
            onFinished: {
                // Read before the page leaves the stack.
                const wasGuided = guided;
                root.bookChanged();
                root.freshBook = true;
                root.showScreen("overview");
                // The next page on top of the overview: going back from it
                // is the overview, never the finished wizard pages.
                if (wasGuided) {
                    root.showGuidedStep(0);
                } else {
                    // Page 4.
                    root.pushPage(wizardEntriesPage, {});
                }
            }
        }
    }

    // The guided setup's step 1: get the transactions, from the bank or a
    // file, through the existing pages.
    Component {
        id: guidedTransactionsPage

        GuidedTransactionsPage {
            accounts: accountList
            // In the first setup the build decides whether the wizard offers
            // the bank (Q-398); from Help it is offered as in Settings.
            bankOffered: (step === 0 || firstStartState.bankOffered) && root.bankUsable()
            onConnectBankClicked: root.pushPage(bankSetupPage, {})
            onImportClicked: accountId => root.importStatement(accountId)
            onNextClicked: root.guidedStepDone(step)
            onSkipClicked: root.guidedStepDone(step)
            onEndClicked: root.showScreen("overview")
        }
    }

    // The guided setup's step 2: is this balance right? The comparison and
    // the correction are the existing check page's.
    Component {
        id: guidedBalancePage

        GuidedBalancePage {
            accounts: accountList
            onCompareClicked: (accountId, bank) => root.pushPage(bankCheckPage, { accountId: accountId, initialBank: bank, initialDate: "" })
            onNextClicked: root.guidedStepDone(step)
            onSkipClicked: root.guidedStepDone(step)
            onEndClicked: root.showScreen("overview")
        }
    }

    // The guided setup's step 3: sort the transactions by name, with the
    // offer of a Rule, which the Rule page shows and the user confirms.
    Component {
        id: guidedSortPage

        GuidedSortPage {
            id: sortPage

            sorter: guidedSort
            register: accountRegister
            onCreateRuleClicked: (accountId, transactionId) => root.pushPage(rulePage, { initialForm: ruleBook.formFromTransaction(accountId, transactionId) })

            // Undo, or a Rule made from here, changes what is left to sort.
            Connections {
                target: root

                function onBookWasChanged() {
                    sortPage.reload();
                }
            }
            onNextClicked: root.guidedStepDone(step)
            onSkipClicked: root.guidedStepDone(step)
            onEndClicked: root.showScreen("overview")
        }
    }

    // The guided setup's steps 4 to 6 and its last page: each opens the
    // real function. The last page leads to the overview.
    Component {
        id: guidedTryPage

        GuidedTryPage {
            onTryClicked: what => root.guidedTry(what)
            onNextClicked: which === "done" ? root.showScreen("overview") : root.guidedStepDone(step)
            onSkipClicked: root.guidedStepDone(step)
            onEndClicked: root.showScreen("overview")
        }
    }

    // The guided setup's step 7: a local AI or not (D-911, D-923). "Yes"
    // turned the one switch on; the provider page opens on top, so closing
    // it leads back here.
    Component {
        id: guidedAiPage

        GuidedAiPage {
            ai: aiSwitch
            onProviderClicked: root.pushPage(aiSettingsPage)
            onNextClicked: root.guidedStepDone(step)
            onSkipClicked: root.guidedStepDone(step)
            onEndClicked: root.showScreen("overview")
        }
    }

    // Help: every step of the guided setup again (D-902).
    Component {
        id: guidedHelpPage

        GuidedHelpPage {
            ai: aiSwitch
            onStepClicked: name => root.pushGuidedStep(name, 0, 0)
        }
    }

    // The setup wizard's page 4: how new entries get in, once the book is
    // made. The bank is offered only in a build that allows it (Q-398) and
    // where bank connections work; asking starts the bank's thread, so it is
    // asked only then.
    Component {
        id: wizardEntriesPage

        WizardEntriesPage {
            accounts: accountList
            bankOffered: firstStartState.bankOffered && root.bankUsable()
            onTypeMyselfClicked: root.pageStack.pop()
            onImportClicked: accountId => {
                root.pageStack.pop();
                root.importStatement(accountId);
            }
            onConnectBankClicked: root.replacePage(bankSetupPage, {})
        }
    }

    Component {
        id: exampleBooksPage

        ExampleBooksPage {
            examples: exampleBooksState
        }
    }

    Component {
        id: problemPage

        BookProblemPage {
            session: bookSession
            onOpenAnotherClicked: root.chooseBookToOpen()
            onChooseFolderAgainClicked: noAccessChooser.open()
            onNewBookClicked: root.chooseNewBook()
            onStartFromFileClicked: root.chooseFileForNewBook()
            onExampleBookClicked: root.chooseExampleBook()
            onBackClicked: {
                bookSession.dismissProblem();
                root.pageStack.pop();
            }
        }
    }

    Component {
        id: transactionPage

        TransactionPage {
            register: accountRegister
            ai: aiSwitch
            plans: plannedPayments
            onDone: root.pageStack.pop()
            onCheckAgainstBankClicked: accountId => root.pushPage(bankCheckPage, { accountId: accountId, initialBank: "", initialDate: "" })
            // The Parts page takes this page's place, so saving goes back
            // to the list.
            onBreakDownClicked: (accountId, transactionId) => root.replacePage(partsPage, { accountId: accountId, transactionId: transactionId })
            // "Create a Rule from this transaction" (D-088): the Rule's
            // page replaces this one, which has nothing left to do.
            onCreateRuleClicked: (accountId, transactionId) => root.replacePage(rulePage, { initialForm: ruleBook.formFromTransaction(accountId, transactionId) })
        }
    }

    Component {
        id: partsPage

        PartsPage {
            register: accountRegister
            plans: plannedPayments
            onDone: root.pageStack.pop()
        }
    }

    Component {
        id: overviewPage

        OverviewPage {
            overview: bookOverview
            dashboard: dashboardLayout
            savedSource: savedViews
            groupsSource: categoryGroups
            bank: bankConnection
            plans: plannedPayments
            folderUrl: bookSession.folderUrl
            justSetUp: root.freshBook
            onFirstLookClosed: root.freshBook = false
            onTransactionClicked: (accountId, transactionId) => root.openTransaction(accountId, transactionId)
            onAddAccountClicked: root.addAccount()
            onAddTransactionClicked: root.addTransaction("")
            onGetTransactionsClicked: accountId => root.pushPage(bankFetchPage, { initialAccountId: accountId })
            onSetBudgetClicked: root.pushPage(budgetPage, { categoryId: "" })
            onPlanPaymentClicked: overviewPlanForm.create("")
            onPlannedPaymentsClicked: overviewPlans.show()
            onDashboardFileChosen: file => root.pushPage(dashboardFilePage, { file: file })
            onConnectBankClicked: root.pushPage(bankSetupPage)
            onStatisticBuilderRequested: (id, component, period) => root.pushPage(statisticsPage, {
                overviewComponentId: id,
                initialComponent: component,
                initialPeriod: period
            })
            // Set once, not bound: bankUsable() writes its own cache, so a
            // binding read and wrote the same property (M6-B99).
            Component.onCompleted: bankReady = root.bankUsable()
        }
    }

    // Adding a dashboard from a file (M6d.4): the summary first; after
    // "Add dashboard" the Overview shows the new one.
    Component {
        id: dashboardFilePage

        DashboardFilePage {
            onBookChanged: root.screenChangedBook()
            onAdded: id => {
                root.pageStack.pop();
                dashboardLayout.showDashboard(id);
            }
            onCancelled: root.pageStack.pop()
        }
    }

    Component {
        id: statisticsPage

        StatisticsPage {
            saved: savedViews
            groupsSource: categoryGroups
            draft: root.statisticDraft
            onKmyReportsFileChosen: file => root.pushPage(kmyReportsImportPage, { file: file })
            onPluginReportChosen: report => root.pushPage(pluginReportPage, { file: report.file, reportId: report.id, reportName: report.name, pluginName: report.plugin })
            onDraftLeft: left => root.statisticDraft = left
            onAddToOverviewRequested: (component, period) => root.addChartToOverview(component, period)
            onOverviewChangeFinished: (id, json) => {
                root.pageStack.pop();
                root.changeOverviewChart(id, json);
            }
            onOverviewChangeCancelled: root.pageStack.pop()
            // A statistic made in a step of the guided setup leads back to it
            // (B-426).
            onGuidedFinished: root.pageStack.pop()
        }
    }

    // Adding reports from a KMyMoney file to the open book (M6d.6b): the
    // preview first; after "Add reports" the Statistics page lists them.
    // A report from a plugin (D-926).
    Component {
        id: pluginReportPage

        PluginReportPage {}
    }

    Component {
        id: kmyReportsImportPage

        KmyReportsImportPage {
            onBookChanged: root.screenChangedBook()
            onAdded: root.pageStack.pop()
            onCancelled: root.pageStack.pop()
        }
    }

    Component {
        id: registerPage

        RegisterPage {
            register: accountRegister
            ai: aiSwitch
            rules: ruleBook
            suggestionsShown: aiSwitch.enabled && aiChat.available && aiSettings.allows("AllowSortTransactions") && !aiSettings.locked("LockCategory")
            onSuggestCategoriesClicked: accountId => {
                chatDrawer.open();
                chatPanel.askFeature("categories", accountId);
            }
            onAddTransactionClicked: accountId => root.addTransaction(accountId)
            onDetailsClicked: accountId => root.pushPage(accountDetailsPage, { accountId: accountId })
            onCreateRuleFromSuggestion: (payee, category) => root.pushPage(rulePage, { initialForm: ruleBook.formFromSuggestion(payee, category) })
            onImportClicked: accountId => root.importStatement(accountId)
            onGetTransactionsClicked: accountId => root.pushPage(bankFetchPage, { initialAccountId: accountId })
            onTransactionClicked: (accountId, transactionId) => root.openTransaction(accountId, transactionId)
            onReady: developerMode.screenReady("RegisterPage")
            Component.onCompleted: bankReady = root.bankUsable()
        }
    }

    Component {
        id: accountsPage

        AccountsPage {
            accounts: accountList
            register: accountRegister
            plans: plannedPayments
            onAddAccountClicked: root.addAccount()
            onAccountClicked: accountId => root.showRegister(accountId)
            onCheckClicked: (accountId, bank, date) => root.pushPage(bankCheckPage, { accountId: accountId, initialBank: bank, initialDate: date })
            onGetTransactionsClicked: root.pushPage(bankFetchPage, { initialAccountId: "" })
            Component.onCompleted: bankReady = root.bankUsable()
        }
    }

    Component {
        id: newAccountPage

        NewAccountPage {
            accounts: accountList
            onAdded: root.pageStack.pop()
        }
    }

    Component {
        id: accountDetailsPage

        AccountDetailsPage {
            accounts: accountList
            onCheckClicked: (bank, date) => root.pushPage(bankCheckPage, { accountId: accountId, initialBank: bank, initialDate: date })
            // Closed or opened again: back to the list, past the account's
            // transactions, which the details were opened from.
            onAccountClosedOrOpened: root.pageStack.pop(root.pageStack.get(Math.max(root.pageStack.depth - 3, 0)))
        }
    }

    Component {
        id: bankCheckPage

        BankCheckPage {
            accounts: accountList
        }
    }

    Component {
        id: categoriesPage

        CategoriesPage {
            categories: categoryTree
            onAddCategoryClicked: root.pushPage(categoryPage)
            onGroupsClicked: root.pushPage(categoryGroupsPage)
            onCategoryClicked: categoryId => {
                const row = categoryTree.view.rows.find(row => row.id === categoryId);
                root.pushPage(categoryPage, {
                    categoryId: row.id,
                    categoryName: row.name,
                    income: row.income,
                    parentId: row.parent,
                });
            }
        }
    }

    Component {
        id: categoryGroupsPage

        CategoryGroupsPage {
            groups: categoryGroups
            onAddGroupClicked: root.pushPage(categoryGroupPage)
            onGroupClicked: groupId => {
                const group = categoryGroups.view.groups.find(group => group.id === groupId);
                root.pushPage(categoryGroupPage, {
                    groupId: group.id,
                    groupName: group.name,
                    income: group.income,
                    memberIds: group.members.map(member => member.id),
                });
            }
        }
    }

    Component {
        id: categoryGroupPage

        CategoryGroupPage {
            groups: categoryGroups
            onDone: root.pageStack.pop()
        }
    }

    Component {
        id: categoryPage

        CategoryPage {
            categories: categoryTree
            onDone: root.pageStack.pop()
            onSetBudgetClicked: categoryId => root.pushPage(budgetPage, { categoryId: categoryId })
        }
    }

    Component {
        id: budgetsPage

        BudgetsPage {
            budgets: budgetBook
            onAddBudgetClicked: root.pushPage(budgetPage)
            onChangeBudgetClicked: budgetId => root.pushPage(budgetPage, { budgetId: budgetId })
        }
    }

    Component {
        id: plansPage

        PlansPage {
            plans: plannedPayments
            register: accountRegister
        }
    }

    Component {
        id: budgetPage

        BudgetPage {
            budgets: budgetBook
            onDone: root.pageStack.pop()
        }
    }

    Component {
        id: rulesPage

        RulesPage {
            rules: ruleBook
            ai: aiSwitch
            onAddRuleClicked: root.pushPage(rulePage)
            onRuleClicked: ruleId => root.pushPage(rulePage, { ruleId: ruleId })
            onTransactionClicked: (accountId, transactionId) => root.openTransaction(accountId, transactionId)
            onCreateFromSuggestion: (payee, category) => root.pushPage(rulePage, { initialForm: ruleBook.formFromSuggestion(payee, category) })
        }
    }

    Component {
        id: rulePage

        RulePage {
            rules: ruleBook
            onDone: root.pageStack.pop()
            onAddSubRuleClicked: ruleId => root.replacePage(rulePage, { parentId: ruleId })
            onHelpClicked: root.pushPage(helpPage)
        }
    }

    // A page that leaves the stack is deleted (D-161). The stack leaves a
    // page that was popped in a one-page window alive, hidden away to the
    // right of the visible page; it shows again as soon as the window is
    // made wider, over the page that is open (M4 Phase 2: "Done" on the bank
    // setup seemed not to close it). The delay lets the stack's own slide
    // out finish; if the stack deletes the page first, there is nothing left
    // to delete.
    Connections {
        target: root.pageStack

        function onPageRemoved(page: Item) {
            page.destroy(1000);
        }
    }

    Component {
        id: settingsPage

        SettingsPage {
            session: bookSession
            ai: aiSwitch
            onSaveCopyClicked: root.pushPage(exportPage)
            onGroupClicked: group => root.pushPage({
                book: settingsBookPage,
                bank: settingsBankPage,
                look: settingsLookPage,
                backups: settingsBackupPage,
                plugins: settingsPluginsPage,
                advanced: settingsAdvancedPage,
            }[group])
            onAiSettingsClicked: root.pushPage(aiSettingsPage)
            onHelpClicked: root.pushPage(helpPage)
            onGuidedHelpClicked: root.pushPage(guidedHelpPage)
            onTestingGuideClicked: root.pushPage(testingGuidePage)
        }
    }

    // The groups of the settings, each a page of its own (D-795).
    Component {
        id: settingsBookPage

        SettingsBookPage {
            session: bookSession
            onOpenAnotherClicked: root.chooseBookToOpen()
            onExampleBookClicked: root.chooseExampleBook()
            onNewBookClicked: root.chooseNewBook()
            onBookFromFileClicked: root.chooseFileForNewBook()
            onTagsClicked: root.pushPage(tagsPage)
        }
    }

    Component {
        id: settingsBankPage

        SettingsBankPage {
            bank: bankConnection
            fetchGap: fetchGapSettings
            onConnectBankClicked: root.pushPage(bankSetupPage)
            onChangeBankClicked: login => root.pushPage(bankLoginPage, { login: login })
            onLinkAccountClicked: login => root.pushPage(bankSetupPage, { refreshLogin: login.id })
        }
    }

    Component {
        id: settingsLookPage

        SettingsLookPage {
            numberFormat: numberFormatSettings
            chartPalette: chartPaletteSettings
            language: languageSettings
            theme: themeSettings
            density: densitySettings
        }
    }

    Component {
        id: settingsPluginsPage

        SettingsPluginsPage {
            ai: aiSwitch
        }
    }

    Component {
        id: settingsBackupPage

        SettingsBackupPage {
            session: bookSession
            history: changeHistory
            onShowHistoryClicked: root.pushPage(historyPage)
            onRestoreBackupClicked: root.pushPage(restoreBackupPage)
        }
    }

    Component {
        id: settingsAdvancedPage

        SettingsAdvancedPage {
            bank: bankConnection
            bookMove: bookMover
            onBookPlaceClicked: root.pushPage(bookMovePage)
            onGrantedFoldersClicked: root.pushPage(grantedFoldersPage)
        }
    }

    Component {
        id: bookMovePage

        BookMovePage {
            bookMove: bookMover
            // Shows the book where it is now, on the page that stays open.
            onMoved: bookSession.showMovedBook()
            onDone: root.pageStack.pop()
        }
    }

    Component {
        id: grantedFoldersPage

        GrantedFoldersPage {
            bookMove: bookMover
        }
    }

    Component {
        id: helpPage

        HelpPage {}
    }

    // The testing guide for testers (#1030, D-792), from Settings › About.
    Component {
        id: testingGuidePage

        TestingGuidePage {
            version: bookSession.version
            fromPullRequest: bookSession.fromPullRequest
            installKind: installKind.kind
            developerOn: developerMode.on
            onExampleBookClicked: root.chooseExampleBook()
            onShowLogClicked: Qt.openUrlExternally(developerMode.folderUrl())
            onDoneClicked: root.pageStack.pop()
        }
    }

    Component {
        id: aiSettingsPage

        AiSettingsPage {
            ai: aiSwitch
            settings: aiSettings
        }
    }

    // Reading the changes the AI prepared, and confirming them (M5.8).
    Component {
        id: aiChangeReviewPage

        AiChangeReviewPage {
            ai: aiSwitch
            chat: aiChat
            onApplied: setId => chatPanel.markHandled(setId, true)
            onNothingMade: setId => chatPanel.markHandled(setId, false)
            onDiscarded: setId => {
                chatPanel.markHandled(setId, false);
                pageStack.pop();
            }
            onUndoClicked: {
                root.afterStep(changeHistory.undo(), false);
            }
            onDoneClicked: root.closeChangeReview(setId)
        }
    }

    // Getting the accounts' new transactions from the bank (M4.7, D-153):
    // the statement of an account is looked at like a file's.
    Component {
        id: bankFetchPage

        BankFetchPage {
            bank: bankConnection
            onLinked: root.screenChangedBook()
            onConnectBankClicked: root.pushPage(bankSetupPage)
            onLookAtClicked: accountId => root.startBankImport(accountId)
        }
    }

    Component {
        id: bankSetupPage

        BankSetupPage {
            bank: bankConnection
            onLinked: root.screenChangedBook()
            onFetchNowClicked: {
                // Back to where the setup was opened from, then the fetch
                // page: the user agreed to fetching (D-906).
                root.pageStack.pop();
                const back = root.pageStack.currentItem;
                if (back && back.fetchOnOpen !== undefined) {
                    // The fetch page opened the setup: it fetches again.
                    back.refresh();
                    back.tickToBegin();
                    back.fetchTicked();
                    return;
                }
                root.pushPage(bankFetchPage, { initialAccountId: "", fetchOnOpen: true });
            }
            onDone: {
                root.pageStack.pop();
                const settings = root.pageStack.currentItem;
                if (settings && settings.refreshBanks !== undefined) {
                    settings.refreshBanks();
                }
            }
        }
    }

    Component {
        id: bankLoginPage

        BankLoginPage {
            bank: bankConnection
            onDone: {
                root.pageStack.pop();
                const settings = root.pageStack.currentItem;
                if (settings && settings.refreshBanks !== undefined) {
                    settings.refreshBanks();
                }
            }
            // The login is set up again: the old one is replaced, as before
            // (D-609), starting from what it has now.
            onSetUpAgainClicked: login => root.replacePage(bankSetupPage, { replacesLogin: login.id, startIban: login.iban, startUrl: login.url, startVersion: login.fintsVersion, startLoginName: details.loginName ?? "" })
        }
    }

    Component {
        id: exportPage

        ExportPage {
            dataExport: dataExporter
            folderUrl: bookSession.folderUrl
        }
    }

    Component {
        id: bookFromFilePage

        BookFromFilePage {
            bookFromFile: bookFromFileState
            folderUrl: bookSession.folderUrl
            onCancelled: {
                bookFromFileState.cancel();
                root.pageStack.pop();
            }
        }
    }

    Component {
        id: bookFromFileDonePage

        BookFromFileDonePage {
            bookFromFile: bookFromFileState
            register: accountRegister
            onDoneClicked: {
                root.showBook();
                bookFromFileState.cancel();
            }
        }
    }

    Component {
        id: restoreBackupPage

        RestoreBackupPage {
            session: bookSession
        }
    }

    Component {
        id: historyPage

        HistoryPage {
            history: changeHistory
            onUndoSteps: count => root.undoSteps(count)
        }
    }

    Component {
        id: tagsPage

        TagsPage {
            tags: bookTags
        }
    }
}
