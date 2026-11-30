// SPDX-FileCopyrightText: 2026 KassenSturz contributors
// SPDX-License-Identifier: GPL-3.0-or-later

// What the changes in the history are called (M3.8, D-034). The Rust side
// names every change with a key (history::action_key); the words are here,
// where KI18n's tools extract them. Each name says what was done, in plain
// language, so the same words serve the history, "Undo: …", "Redo: …" and
// the notice after a change (AGENTS.md §6).

import QtQuick
import org.kde.ki18n

QtObject {
    id: names

    // How a set of changes the AI prepared is called while AI is on; empty
    // while it is off, when the history never says that (D-013, D-198).
    property string appliedName: ""

    readonly property KI18nContext i18nContext: KI18nContext {
        translationDomain: "kassensturz"
    }

    // What was done, by the key of its action.
    function name(action: string): string {
        switch (action) {
        case "set-rounding-mode":
            return i18nContext.i18nc("@info a change you made", "Changed how amounts are rounded");
        case "use-currency":
            return i18nContext.i18nc("@info a change you made", "Started using a currency");
        case "add-account":
            return i18nContext.i18nc("@info a change you made", "Added an account");
        case "rename-account":
            return i18nContext.i18nc("@info a change you made", "Renamed an account");
        case "close-account":
            return i18nContext.i18nc("@info a change you made", "Closed an account");
        case "reopen-account":
            return i18nContext.i18nc("@info a change you made", "Opened an account again");
        case "change-account-type":
            return i18nContext.i18nc("@info a change you made", "Changed the type of an account");
        case "add-category":
            return i18nContext.i18nc("@info a change you made", "Added a category");
        case "rename-category":
            return i18nContext.i18nc("@info a change you made", "Renamed a category");
        case "move-category":
            return i18nContext.i18nc("@info a change you made", "Moved a category");
        case "add-rate":
            return i18nContext.i18nc("@info a change you made", "Added an exchange rate");
        case "remove-rate":
            return i18nContext.i18nc("@info a change you made", "Removed an exchange rate");
        case "add-transaction":
            return i18nContext.i18nc("@info a change you made", "Added a transaction");
        case "edit-transaction":
            return i18nContext.i18nc("@info a change you made", "Changed a transaction");
        case "remove-transaction":
            return i18nContext.i18nc("@info a change you made", "Removed a transaction");
        case "join-transfer":
            return i18nContext.i18nc("@info a change you made", "Joined two transactions into one move of your own money");
        case "add-rule":
            return i18nContext.i18nc("@info a change you made", "Added a rule");
        case "edit-rule":
            return i18nContext.i18nc("@info a change you made", "Changed a rule");
        case "move-rule":
            return i18nContext.i18nc("@info a change you made", "Moved a rule");
        case "add-view":
            return i18nContext.i18nc("@info a change you made", "Saved a view or dashboard");
        case "edit-view":
            return i18nContext.i18nc("@info a change you made", "Changed a view or dashboard");
        case "rename-view":
            return i18nContext.i18nc("@info a change you made", "Renamed a view or dashboard");
        case "move-view":
            return i18nContext.i18nc("@info a change you made", "Moved a view or dashboard");
        case "remove-view":
            return i18nContext.i18nc("@info a change you made", "Deleted a view or dashboard");
        case "add-group":
            return i18nContext.i18nc("@info a change you made", "Made a category group");
        case "edit-group":
            return i18nContext.i18nc("@info a change you made", "Changed a category group");
        case "move-group":
            return i18nContext.i18nc("@info a change you made", "Moved a category group");
        case "remove-group":
            return i18nContext.i18nc("@info a change you made", "Removed a category group");
        case "set-hidden-categories":
            return i18nContext.i18nc("@info a change you made", "Changed which categories charts hide");
        case "add-budget":
            return i18nContext.i18nc("@info a change you made", "Set a budget");
        case "edit-budget":
            return i18nContext.i18nc("@info a change you made", "Changed a budget");
        case "remove-budget":
            return i18nContext.i18nc("@info a change you made", "Deleted a budget");
        case "remove-category":
            return i18nContext.i18nc("@info a change you made", "Removed a category");
        case "remove-rule":
            return i18nContext.i18nc("@info a change you made", "Removed a rule");
        case "run-rules":
            return i18nContext.i18nc("@info a change you made", "Sorted transactions with your rules");
        case "import-statement":
            return i18nContext.i18nc("@info a change you made", "Imported a bank statement");
        case "correct-starting-balance":
            return i18nContext.i18nc("@info a change you made", "Corrected a starting balance");
        case "add-institution":
            return i18nContext.i18nc("@info a change you made", "Added a bank");
        case "add-payee":
            return i18nContext.i18nc("@info a change you made", "Added someone you pay or get money from");
        case "add-tag":
            return i18nContext.i18nc("@info a change you made", "Added a tag");
        case "rename-tag":
            return i18nContext.i18nc("@info a change you made", "Renamed a tag");
        case "remove-tag":
            return i18nContext.i18nc("@info a change you made", "Removed a tag");
        case "merge-tags":
            return i18nContext.i18nc("@info a change you made", "Merged two tags");
        case "add-recurring-move":
            return i18nContext.i18nc("@info a change you made", "Chose to join a monthly move by itself");
        case "remove-recurring-move":
            return i18nContext.i18nc("@info a change you made", "Stopped joining a monthly move by itself");
        case "join-recurring-moves":
            return i18nContext.i18nc("@info a change you made", "Joined monthly moves of your own money by themselves");
        case "join-transfers":
            return i18nContext.i18nc("@info a change you made", "Joined several moves of your own money at once");
        case "add-schedule":
            return i18nContext.i18nc("@info a change you made", "Planned a payment");
        case "edit-schedule":
            return i18nContext.i18nc("@info a change you made", "Changed a planned payment");
        case "remove-schedule":
            return i18nContext.i18nc("@info a change you made", "Removed a planned payment");
        case "pause-schedule":
            return i18nContext.i18nc("@info a change you made", "Paused or resumed a planned payment");
        case "match-schedules":
            return i18nContext.i18nc("@info a change you made", "Found planned payments in new entries");
        case "match-schedule-occurrence":
            return i18nContext.i18nc("@info a change you made", "Matched an entry to a planned payment");
        case "skip-schedule-occurrence":
            return i18nContext.i18nc("@info a change you made", "Skipped a planned payment this time");
        case "unskip-schedule-occurrence":
            return i18nContext.i18nc("@info a change you made", "Expected a skipped payment again");
        case "book-schedule-occurrence":
            return i18nContext.i18nc("@info a change you made", "Booked a planned payment");
        case "lock-transaction":
            return i18nContext.i18nc("@info a change you made", "Locked a transaction");
        case "unlock-transaction":
            return i18nContext.i18nc("@info a change you made", "Unlocked a transaction");
        case "link-bank-account":
            return i18nContext.i18nc("@info a change you made", "Linked an account to your bank");
        case "unlink-bank-account":
            return i18nContext.i18nc("@info a change you made", "Removed an account's link to your bank");
        case "fetch-statement":
            return i18nContext.i18nc("@info a change you made", "Fetched new transactions from your bank");
        case "apply-ai-changes":
            // Without the word for AI, which shows only while AI is on
            // (D-013, D-198): `appliedName` is the chat panel's wording,
            // given only while the switch is on (M5.8).
            return appliedName !== "" ? appliedName : i18nContext.i18nc("@info a change you made", "Applied suggested changes");
        default:
            // A newer version of KassenSturz knows more changes than this
            // one; the book still opens, and its history says so.
            return i18nContext.i18nc("@info a change you made that this version doesn't know", "Made a change");
        }
    }

    // The screen of the menu a change belongs to, as a key of Main's
    // `screens`, so Undo can ask first when the change isn't on the screen
    // shown (B-395, D-870). Empty when it belongs to none in particular.
    function place(action: string): string {
        switch (action) {
        case "add-category":
        case "rename-category":
        case "move-category":
        case "remove-category":
        case "set-hidden-categories":
        case "add-group":
        case "edit-group":
        case "move-group":
        case "remove-group":
            return "categories";
        case "add-budget":
        case "edit-budget":
        case "remove-budget":
            return "budgets";
        case "add-rule":
        case "edit-rule":
        case "move-rule":
        case "remove-rule":
        case "run-rules":
            return "rules";
        case "add-view":
        case "edit-view":
        case "rename-view":
        case "move-view":
        case "remove-view":
            return "statistics";
        case "set-rounding-mode":
        case "use-currency":
        case "add-rate":
        case "remove-rate":
        case "add-tag":
        case "rename-tag":
        case "remove-tag":
        case "merge-tags":
            return "settings";
        case "apply-ai-changes":
            return "";
        default:
            // Accounts, transactions, imports, plans and bank links.
            return "accounts";
        }
    }

    // The screen a change belongs to (`change` is an object of
    // history_model.rs): `place` of its action, except that a change of a
    // dashboard belongs to the Overview, though it shares its action with the
    // Statistic Builder's saved views (B-419).
    function placeOf(change: var): string {
        const screen = place(change?.action ?? "");
        return screen === "statistics" && change?.dashboard === true ? "overview" : screen;
    }

    // A change as one line: what was done, for an import the file it read,
    // and for a change of one transaction which one it was. `change` is an
    // object of history_model.rs.
    function describe(change: var): string {
        const what = name(change.action);
        if (change.filedBills > 0) {
            // The bills it filed from the receipt inbox (US7, #333), so
            // the user sees that Undo moves them back.
            return i18nContext.i18ncp("@info %1 is a number of bills, %2 what was done", "%2, and %1 bill filed from the inbox", "%2, and %1 bills filed from the inbox", change.filedBills, what);
        }
        if (change.fileName) {
            return i18nContext.i18nc("@info %1 is what was done, %2 the name of a file", "%1 (%2)", what, change.fileName);
        }
        // A change of several transactions at once, such as sorting a group
        // of the guided setup, says how many, not "a transaction" (B-425).
        const touched = change.summary?.transactions?.length ?? 0;
        if (touched > 1) {
            switch (change.action) {
            case "add-transaction":
                return i18nContext.i18ncp("@info a change you made; %1 is a number of transactions, at least 2", "Added %1 transaction", "Added %1 transactions", touched);
            case "edit-transaction":
                return i18nContext.i18ncp("@info a change you made; %1 is a number of transactions, at least 2", "Changed %1 transaction", "Changed %1 transactions", touched);
            case "remove-transaction":
                return i18nContext.i18ncp("@info a change you made; %1 is a number of transactions, at least 2", "Removed %1 transaction", "Removed %1 transactions", touched);
            }
        }
        // The one transaction it touched, so "Undone: …" says which
        // (B-384, D-857). The amount is written by Rust (D-065).
        const booking = change.summary?.booking ?? ({});
        if (booking.amount) {
            return booking.name
                ? i18nContext.i18nc("@info %1 is what was done, e.g. Added a transaction; %2 whom it was with or its category; %3 its amount", "%1 (%2, %3)", what, booking.name, booking.amount)
                : i18nContext.i18nc("@info %1 is what was done, e.g. Added a transaction; %2 its amount", "%1 (%2)", what, booking.amount);
        }
        return what;
    }

    // What the change touched, in a line: how many transactions, in which
    // accounts, on which days. Empty for a change without transactions.
    function summary(change: var): string {
        const summary = change.summary ?? ({});
        const parts = [];
        if (summary.added > 0) {
            parts.push(i18nContext.i18ncp("@info", "%1 transaction added", "%1 transactions added", summary.added));
        }
        if (summary.removed > 0) {
            parts.push(i18nContext.i18ncp("@info", "%1 transaction removed", "%1 transactions removed", summary.removed));
        }
        if (summary.changed > 0) {
            parts.push(i18nContext.i18ncp("@info", "%1 transaction changed", "%1 transactions changed", summary.changed));
        }
        if (parts.length === 0) {
            return "";
        }
        if (summary.accounts.length > 0) {
            parts.push(Array.from(summary.accounts).join(", "));
        }
        if (summary.firstDate) {
            parts.push(summary.firstDate === summary.lastDate
                ? summary.firstDate
                : i18nContext.i18nc("@info %1 and %2 are dates", "%1 to %2", summary.firstDate, summary.lastDate));
        }
        return parts.join(" · ");
    }
}
