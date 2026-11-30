// SPDX-FileCopyrightText: 2026 KassenSturz contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The change history: every change to a book, one entry per user action,
//! with the values before and after of every row the action touched, so it
//! can be undone and redone, also after a restart (D-032, D-066, D-086).
//!
//! KassenSturz records it itself, with temporary triggers on its own
//! connection to the book, which aren't stored in the book. While a user
//! action is under way, they copy every row it touches into a staging
//! table: its values before, the first time it is touched, and its values
//! after. When the action ends, what it changed becomes one entry of the
//! history. A change to the book outside a user action is refused, so no
//! change can escape the history.
//!
//! The history is kept in the book, or only in memory if the user keeps it
//! for 0 days (D-066). Its layout is documented in `docs/BOOK_FORMAT.md`.

use std::collections::HashSet;
use std::path::Path;

use kassensturz_core::{AccountId, Date, Money, RuleId, Timestamp, TransactionId};
use rusqlite::{Connection, OptionalExtension, ToSql, params};

use crate::cached::Cached;
use crate::error::{Corruption, StoreError};
use crate::originals::unlocked;
use crate::{Book, currency_from_text, date_from_text};

/// What the user did in one change to the book, e.g. adding an account. The
/// UI uses it to say what undo and redo would do, in the user's language
/// (D-034).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Action {
    /// Changed how the book's calculations round (D-027).
    SetRoundingMode,
    /// Started using a currency in the book.
    UseCurrency,
    /// Added an account, or the internal account for starting balances.
    AddAccount,
    /// Renamed an account.
    RenameAccount,
    /// Closed an account (D-081).
    CloseAccount,
    /// Opened a closed account again.
    ReopenAccount,
    /// Added a category.
    AddCategory,
    /// Renamed a category.
    RenameCategory,
    /// Moved a category inside another one, or to the top level (D-082).
    MoveCategory,
    /// Added an exchange rate to the price table (D-028).
    AddRate,
    /// Removed an exchange rate from the price table.
    RemoveRate,
    /// Added a transaction.
    AddTransaction,
    /// Changed a transaction: its date, payee or Parts (D-017).
    EditTransaction,
    /// Removed a transaction.
    RemoveTransaction,
    /// Joined the two sides of a Transfer between the user's own accounts
    /// into one transaction (D-021, D-087).
    JoinTransfer,
    /// Added a Rule or a sub-Rule (D-014).
    AddRule,
    /// Changed a Rule: its name, conditions or actions.
    EditRule,
    /// Moved a Rule to another place in the list, or inside another Rule.
    MoveRule,
    /// Removed a Rule, with its sub-Rules.
    RemoveRule,
    /// Ran the Rules on the book's transactions (D-031, D-088).
    RunRules,
    /// Imported a bank statement, or the statements of one file, into one
    /// account (D-030, D-092).
    ImportStatement,
    /// Corrected an account's starting balance so that it holds on a day
    /// what the bank said, and noted that balance and its day on the
    /// account (D-111, D-116, D-117).
    CorrectStartingBalance,
    /// Added a bank or other institution (D-132).
    AddInstitution,
    /// Added a payee: someone the user pays or receives money from, with
    /// what the user keeps about them (D-132).
    AddPayee,
    /// Added a tag (D-132).
    AddTag,
    /// Linked an account to the bank account it is filled from, or changed
    /// that link (Q-086, D-148).
    LinkBankAccount,
    /// Removed an account's bank link.
    UnlinkBankAccount,
    /// Fetched an account's statement from its bank, imported it, and noted
    /// the day on the bank link (D-148).
    FetchStatement,
    /// Applied changes an AI prepared, after the user confirmed them: a
    /// change set (D-171, D-198). Whatever it changed is one change, so the
    /// history says the AI's changes came together, and one undo takes them
    /// back.
    ApplyAiChanges,
    /// Removed a category that nothing used (D-253).
    RemoveCategory,
    /// Saved a new view or dashboard (D-278).
    AddView,
    /// Changed the document of a view or dashboard (D-278, D-279).
    EditView,
    /// Gave a view or dashboard another name.
    RenameView,
    /// Moved a view or dashboard to another place in its list.
    MoveView,
    /// Deleted a view or dashboard.
    RemoveView,
    /// Made a new category group (D-290).
    AddGroup,
    /// Changed a category group's name or members.
    EditGroup,
    /// Moved a category group to another place in the list.
    MoveGroup,
    /// Removed a category group.
    RemoveGroup,
    /// Changed which categories are hidden from charts (D-290, D-291).
    SetHiddenCategories,
    /// Made a new budget (D-344).
    AddBudget,
    /// Changed a budget's amount, its carry over, its last day (D-345) or
    /// its name (D-664).
    EditBudget,
    /// Deleted a budget with its past results.
    RemoveBudget,
    /// Made an account an account of another type, e.g. savings instead
    /// of checking (D-625).
    ChangeAccountType,
    /// Gave a tag another name (D-712).
    RenameTag,
    /// Removed a tag from every transaction and part that carried it, and
    /// from the book (D-712).
    RemoveTag,
    /// Gave every transaction and part with one tag another one instead,
    /// and removed the first (D-712).
    MergeTags,
    /// Remembered a monthly move between two of the user's accounts, to be
    /// joined by itself from then on (D-749).
    AddRecurringMove,
    /// Stopped joining a remembered monthly move by itself (D-749). The
    /// moves joined before stay joined.
    RemoveRecurringMove,
    /// Joined, after an import, the pairs that fit remembered monthly moves
    /// (D-749). Undo takes back the joins and leaves the imported entries.
    JoinRecurringMoves,
    /// Joined several suggested Transfers at once (D-749, "Join all").
    JoinTransfers,
    /// Made a new planned payment (D-769).
    AddSchedule,
    /// Changed a planned payment.
    EditSchedule,
    /// Removed a planned payment. The entries matched to it stay as they
    /// are.
    RemoveSchedule,
    /// Paused a planned payment, or let it go on again.
    PauseSchedule,
    /// Matched, after an import, the new entries that fit planned payments
    /// (D-769). Undo takes back the matches and leaves the entries.
    MatchSchedules,
    /// Matched an entry the user picked to a planned payment's occurrence.
    MatchScheduleOccurrence,
    /// Skipped one occurrence of a planned payment.
    SkipScheduleOccurrence,
    /// Took back the skip of an occurrence.
    UnskipScheduleOccurrence,
    /// Booked an occurrence of a planned payment as a new entry, on the
    /// user's click.
    BookScheduleOccurrence,
    /// Locked a transaction, so no Rule and no change the AI prepares
    /// changes it (D-1018).
    LockTransaction,
    /// Unlocked a transaction again (D-1018).
    UnlockTransaction,
}

impl Action {
    /// Every action, in the order of the list above.
    pub const ALL: [Self; 62] = [
        Self::SetRoundingMode,
        Self::UseCurrency,
        Self::AddAccount,
        Self::RenameAccount,
        Self::CloseAccount,
        Self::ReopenAccount,
        Self::AddCategory,
        Self::RenameCategory,
        Self::MoveCategory,
        Self::AddRate,
        Self::RemoveRate,
        Self::AddTransaction,
        Self::EditTransaction,
        Self::RemoveTransaction,
        Self::JoinTransfer,
        Self::AddRule,
        Self::EditRule,
        Self::MoveRule,
        Self::RemoveRule,
        Self::RunRules,
        Self::ImportStatement,
        Self::CorrectStartingBalance,
        Self::AddInstitution,
        Self::AddPayee,
        Self::AddTag,
        Self::LinkBankAccount,
        Self::UnlinkBankAccount,
        Self::FetchStatement,
        Self::ApplyAiChanges,
        Self::RemoveCategory,
        Self::AddView,
        Self::EditView,
        Self::RenameView,
        Self::MoveView,
        Self::RemoveView,
        Self::AddGroup,
        Self::EditGroup,
        Self::MoveGroup,
        Self::RemoveGroup,
        Self::SetHiddenCategories,
        Self::AddBudget,
        Self::EditBudget,
        Self::RemoveBudget,
        Self::ChangeAccountType,
        Self::RenameTag,
        Self::RemoveTag,
        Self::MergeTags,
        Self::AddRecurringMove,
        Self::RemoveRecurringMove,
        Self::JoinRecurringMoves,
        Self::JoinTransfers,
        Self::AddSchedule,
        Self::EditSchedule,
        Self::RemoveSchedule,
        Self::PauseSchedule,
        Self::MatchSchedules,
        Self::MatchScheduleOccurrence,
        Self::SkipScheduleOccurrence,
        Self::UnskipScheduleOccurrence,
        Self::BookScheduleOccurrence,
        Self::LockTransaction,
        Self::UnlockTransaction,
    ];
}

/// Identifies one change in a book's change history: a UUID, version 7, like
/// everything in a book (D-067).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ChangeId(uuid::Uuid);

impl ChangeId {
    fn generate() -> Self {
        Self(uuid::Uuid::now_v7())
    }

    fn from_bytes(bytes: [u8; 16]) -> Self {
        Self(uuid::Uuid::from_bytes(bytes))
    }

    fn to_bytes(self) -> [u8; 16] {
        self.0.into_bytes()
    }
}

impl core::fmt::Display for ChangeId {
    /// The usual hyphenated form, e.g. for log messages.
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        self.0.hyphenated().fmt(f)
    }
}

/// One entry of the change history: one user action.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    /// Its ID.
    pub id: ChangeId,
    /// What the user did.
    pub action: Action,
    /// When, in whole seconds. The UI shows it in the user's time zone.
    pub made_at: Timestamp,
    /// Whether it is undone, so that redo can make it again.
    pub undone: bool,
    /// The name of the file it read, such as the statement file of an
    /// import, without its folder ([`Book::note_file`], D-109).
    pub file_name: Option<String>,
}

/// What one change did to the book's transactions, so a front end can say
/// which change undo or redo takes back, e.g. which of two imports (#51,
/// D-109). A change that touched no transaction, such as adding an account,
/// has an empty summary.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChangeSummary {
    /// How many transactions it added.
    pub added: usize,
    /// How many it removed.
    pub removed: usize,
    /// How many it changed: their date, payee or parts.
    pub changed: usize,
    /// The accounts and categories the parts of these transactions are
    /// booked to, before or after the change, sorted by ID.
    pub accounts: Vec<AccountId>,
    /// The earliest and the latest booking date of these transactions,
    /// before or after the change.
    pub dates: Option<(Date, Date)>,
    /// The transactions it touched, sorted by ID, so a front end can show
    /// which rows changed (B-384, D-857).
    pub transactions: Vec<TransactionId>,
}

/// A transaction as a change found it before the step: enough to name it
/// after the step removed it (B-399).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BookingBefore {
    /// Its payee as stored, if it had one.
    pub payee: Option<String>,
    /// Its parts in order: the account and the amount in that account's
    /// currency.
    pub parts: Vec<(AccountId, Money)>,
}

/// How long a book keeps its change history (D-066). The user chooses it,
/// and it is stored in the book, so every computer keeps the same history.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HistoryRetention {
    /// For this many days. With 0, nothing is stored in the book: the
    /// history is kept in memory until the book is closed.
    Days(u32),
    /// For as long as the book exists.
    Forever,
}

impl Default for HistoryRetention {
    /// 30 days (D-066).
    fn default() -> Self {
        Self::Days(30)
    }
}

/// A table whose changes the history records: the name, the column that
/// identifies a row (its primary key) and every column with its type, in
/// the table's order.
///
/// The history keeps the rows of `name` in a table `changed_<name>` with the
/// same columns (`docs/BOOK_FORMAT.md`). A migration that changes a recorded
/// table changes its `changed_` table and this list the same way, and
/// converts the rows kept there (D-066); a test checks that they match.
pub(crate) struct Recorded {
    pub(crate) name: &'static str,
    pub(crate) key: &'static str,
    pub(crate) columns: &'static [(&'static str, &'static str)],
}

/// Every table that holds the book's data. Only the history's own tables
/// aren't recorded: `changes`, the `changed_` tables and `history_settings`.
pub(crate) const RECORDED: [Recorded; 31] = [
    Recorded {
        name: "settings",
        key: "id",
        columns: &[("id", "INTEGER"), ("rounding_mode", "TEXT")],
    },
    Recorded {
        name: "currencies",
        key: "code",
        columns: &[("code", "TEXT"), ("minor_digits", "INTEGER")],
    },
    Recorded {
        name: "accounts",
        key: "id",
        columns: &[
            ("id", "BLOB"),
            ("name", "TEXT"),
            ("kind", "TEXT"),
            ("currency", "TEXT"),
            ("account_type", "TEXT"),
            ("closed", "INTEGER"),
            ("parent_id", "BLOB"),
            ("stated_balance", "INTEGER"),
            ("stated_on", "TEXT"),
            ("number", "TEXT"),
            ("notes", "TEXT"),
            ("institution_id", "BLOB"),
        ],
    },
    Recorded {
        name: "transactions",
        key: "id",
        columns: &[
            ("id", "BLOB"),
            ("booking_date", "TEXT"),
            ("payee", "TEXT"),
            ("currency", "TEXT"),
            ("note", "TEXT"),
            ("entered_on", "TEXT"),
            ("locked", "INTEGER"),
        ],
    },
    Recorded {
        name: "splits",
        key: "id",
        columns: &[
            ("id", "BLOB"),
            ("transaction_id", "BLOB"),
            ("position", "INTEGER"),
            ("account_id", "BLOB"),
            ("amount", "INTEGER"),
            ("foreign_amount", "INTEGER"),
            ("foreign_currency", "TEXT"),
            ("original_amount", "INTEGER"),
            ("original_currency", "TEXT"),
            ("own_date", "TEXT"),
            ("own_payee", "TEXT"),
            ("note", "TEXT"),
            ("number", "TEXT"),
            ("status", "TEXT"),
        ],
    },
    Recorded {
        name: "split_rates",
        key: "split_id",
        columns: &[
            ("split_id", "BLOB"),
            ("rate_id", "BLOB"),
            ("date", "TEXT"),
            ("from_currency", "TEXT"),
            ("to_currency", "TEXT"),
            ("rate_digits", "INTEGER"),
            ("rate_decimal_places", "INTEGER"),
            ("source", "TEXT"),
        ],
    },
    Recorded {
        name: "split_imports",
        key: "split_id",
        columns: &[
            ("split_id", "BLOB"),
            ("bank_id", "TEXT"),
            ("booking_date", "TEXT"),
            ("value_date", "TEXT"),
            ("other_party_name", "TEXT"),
            ("other_party_iban", "TEXT"),
            ("remittance_information", "TEXT"),
        ],
    },
    Recorded {
        name: "prices",
        key: "id",
        columns: &[
            ("id", "BLOB"),
            ("date", "TEXT"),
            ("from_currency", "TEXT"),
            ("to_currency", "TEXT"),
            ("rate_digits", "INTEGER"),
            ("rate_decimal_places", "INTEGER"),
            ("source", "TEXT"),
        ],
    },
    Recorded {
        name: "rules",
        key: "id",
        columns: &[
            ("id", "BLOB"),
            ("parent_id", "BLOB"),
            ("position", "INTEGER"),
            ("name", "TEXT"),
            ("match_mode", "TEXT"),
            ("category_id", "BLOB"),
            ("transfer_account_id", "BLOB"),
            ("payee", "TEXT"),
        ],
    },
    Recorded {
        name: "rule_conditions",
        key: "id",
        columns: &[
            ("id", "BLOB"),
            ("rule_id", "BLOB"),
            ("position", "INTEGER"),
            ("field", "TEXT"),
            ("operator", "TEXT"),
            ("text_value", "TEXT"),
            ("case_sensitive", "INTEGER"),
            ("amount_min", "INTEGER"),
            ("amount_max", "INTEGER"),
            ("currency", "TEXT"),
            ("date_first", "TEXT"),
            ("date_last", "TEXT"),
            ("account_id", "BLOB"),
        ],
    },
    Recorded {
        name: "split_rules",
        key: "split_id",
        columns: &[("split_id", "BLOB"), ("rule_id", "BLOB")],
    },
    Recorded {
        name: "institutions",
        key: "id",
        columns: &[
            ("id", "BLOB"),
            ("name", "TEXT"),
            ("bank_code", "TEXT"),
            ("contact", "TEXT"),
            ("address", "TEXT"),
            ("phone", "TEXT"),
        ],
    },
    Recorded {
        name: "payees",
        key: "id",
        columns: &[
            ("id", "BLOB"),
            ("name", "TEXT"),
            ("address", "TEXT"),
            ("email", "TEXT"),
            ("phone", "TEXT"),
            ("reference", "TEXT"),
            ("recognition", "TEXT"),
            ("key_words", "TEXT"),
            ("recognition_ignores_case", "INTEGER"),
        ],
    },
    Recorded {
        name: "tags",
        key: "id",
        columns: &[("id", "BLOB"), ("name", "TEXT")],
    },
    Recorded {
        name: "split_tags",
        key: "id",
        columns: &[
            ("id", "BLOB"),
            ("split_id", "BLOB"),
            ("tag_id", "BLOB"),
            ("position", "INTEGER"),
        ],
    },
    Recorded {
        name: "transaction_tags",
        key: "id",
        columns: &[
            ("id", "BLOB"),
            ("transaction_id", "BLOB"),
            ("tag_id", "BLOB"),
            ("position", "INTEGER"),
            ("by_rule", "INTEGER"),
            ("rule_id", "BLOB"),
        ],
    },
    Recorded {
        name: "removed_transaction_tags",
        key: "id",
        columns: &[
            ("id", "BLOB"),
            ("transaction_id", "BLOB"),
            ("tag_id", "BLOB"),
        ],
    },
    Recorded {
        name: "rule_tags",
        key: "id",
        columns: &[
            ("id", "BLOB"),
            ("rule_id", "BLOB"),
            ("tag_id", "BLOB"),
            ("position", "INTEGER"),
        ],
    },
    Recorded {
        name: "attachments",
        key: "id",
        columns: &[
            ("id", "BLOB"),
            ("transaction_id", "BLOB"),
            ("position", "INTEGER"),
            ("link", "TEXT"),
            ("title", "TEXT"),
        ],
    },
    Recorded {
        name: "bank_links",
        key: "account_id",
        columns: &[
            ("account_id", "BLOB"),
            ("iban", "TEXT"),
            ("bank_code", "TEXT"),
            ("number", "TEXT"),
            ("last_fetched_on", "TEXT"),
        ],
    },
    Recorded {
        name: "views",
        key: "id",
        columns: &[
            ("id", "BLOB"),
            ("kind", "TEXT"),
            ("name", "TEXT"),
            ("position", "INTEGER"),
            ("format_version", "INTEGER"),
            ("document", "TEXT"),
        ],
    },
    Recorded {
        name: "report_groups",
        key: "id",
        columns: &[
            ("id", "BLOB"),
            ("name", "TEXT"),
            ("kind", "TEXT"),
            ("position", "INTEGER"),
        ],
    },
    Recorded {
        name: "report_group_members",
        key: "id",
        columns: &[
            ("id", "BLOB"),
            ("group_id", "BLOB"),
            ("category_id", "BLOB"),
            ("member_group_id", "BLOB"),
            ("position", "INTEGER"),
        ],
    },
    Recorded {
        name: "report_hidden",
        key: "category_id",
        columns: &[("category_id", "BLOB")],
    },
    Recorded {
        name: "budgets",
        key: "id",
        columns: &[
            ("id", "BLOB"),
            ("every", "TEXT"),
            ("first_day", "TEXT"),
            ("last_day", "TEXT"),
            ("salary_day", "INTEGER"),
            ("name", "TEXT"),
        ],
    },
    Recorded {
        name: "budget_categories",
        key: "id",
        columns: &[
            ("id", "BLOB"),
            ("budget_id", "BLOB"),
            ("category_id", "BLOB"),
            ("position", "INTEGER"),
            ("from_day", "TEXT"),
        ],
    },
    Recorded {
        name: "budget_accounts",
        key: "id",
        columns: &[
            ("id", "BLOB"),
            ("budget_id", "BLOB"),
            ("account_id", "BLOB"),
            ("position", "INTEGER"),
            ("from_day", "TEXT"),
        ],
    },
    Recorded {
        name: "budget_amounts",
        key: "id",
        columns: &[
            ("id", "BLOB"),
            ("budget_id", "BLOB"),
            ("from_day", "TEXT"),
            ("amount", "INTEGER"),
            ("carry_over", "INTEGER"),
        ],
    },
    Recorded {
        name: "recurring_moves",
        key: "id",
        columns: &[
            ("id", "BLOB"),
            ("from_account_id", "BLOB"),
            ("to_account_id", "BLOB"),
            ("amount", "INTEGER"),
            ("currency", "TEXT"),
            ("day_of_month", "INTEGER"),
            ("from_party_iban", "TEXT"),
            ("from_party_name", "TEXT"),
            ("created_on", "TEXT"),
        ],
    },
    Recorded {
        name: "schedules",
        key: "id",
        columns: &[
            ("id", "BLOB"),
            ("name", "TEXT"),
            ("account_id", "BLOB"),
            ("amount", "INTEGER"),
            ("currency", "TEXT"),
            ("tolerance", "INTEGER"),
            ("category_id", "BLOB"),
            ("party_iban", "TEXT"),
            ("party_name", "TEXT"),
            ("unit", "TEXT"),
            ("every", "INTEGER"),
            ("anchor", "TEXT"),
            ("track_from", "TEXT"),
            ("ends_on", "TEXT"),
            ("paused", "INTEGER"),
        ],
    },
    Recorded {
        name: "schedule_occurrences",
        key: "id",
        columns: &[
            ("id", "BLOB"),
            ("schedule_id", "BLOB"),
            ("due_on", "TEXT"),
            ("status", "TEXT"),
            ("transaction_id", "BLOB"),
        ],
    },
];

impl Recorded {
    /// The column names, separated by commas, each after `prefix`, e.g.
    /// `NEW.`.
    fn names(&self, prefix: &str) -> String {
        self.columns
            .iter()
            .map(|(name, _)| format!("{prefix}{name}"))
            .collect::<Vec<_>>()
            .join(", ")
    }

    /// SQL that is true if the rows `a` and `b` hold the same values, or are
    /// both missing.
    fn same(&self, a: &str, b: &str) -> String {
        self.columns
            .iter()
            .map(|(name, _)| format!("{a}.{name} IS {b}.{name}"))
            .collect::<Vec<_>>()
            .join(" AND ")
    }

    /// The columns with their types, for a table that holds copies of rows.
    fn definitions(&self) -> String {
        self.columns
            .iter()
            .map(|&(name, kind)| {
                let not_null = if name == self.key { " NOT NULL" } else { "" };
                format!("{name} {kind}{not_null},")
            })
            .collect::<Vec<_>>()
            .join("\n    ")
    }

    /// The temporary staging table, the history's table in memory, and the
    /// triggers that record each change to this table (see [`prepare`]).
    fn temporary_sql(&self) -> String {
        let Self { name, key, .. } = self;
        let definitions = self.definitions();
        let columns = self.names("");
        let old = self.names("OLD.");
        let new = self.names("NEW.");
        // Inside a trigger, SQLite doesn't allow a database name in front of
        // the table an INSERT or DELETE writes to; `staged_<name>` exists
        // only in `temp`, so it can't be mistaken for another table.
        let refuse = "SELECT RAISE(ABORT, 'KassenSturz changed a book outside a user action') \
                      WHERE NOT EXISTS (SELECT 1 FROM temp.history_state);";
        let recording = "(SELECT recording FROM temp.history_state)";
        // The values before are those of the first time the action touches
        // the row; a row it added has none.
        let before = format!(
            "INSERT INTO staged_{name} (side, {columns}) SELECT 'before', {old}
                 WHERE {recording}
                 AND NOT EXISTS (SELECT 1 FROM temp.staged_{name} WHERE {key} = OLD.{key});
             DELETE FROM staged_{name} WHERE {key} = OLD.{key} AND side = 'after';"
        );
        let after = format!(
            "INSERT INTO staged_{name} (side, {columns}) SELECT 'after', {new} WHERE {recording};"
        );
        format!(
            "
CREATE TEMP TABLE staged_{name} (
    side TEXT NOT NULL CHECK (side IN ('before', 'after')),
    {definitions}
    PRIMARY KEY ({key}, side)
) STRICT;

CREATE TEMP TABLE changed_{name} (
    change_id BLOB NOT NULL REFERENCES changes (id) ON DELETE CASCADE,
    side TEXT NOT NULL CHECK (side IN ('before', 'after')),
    {definitions}
    PRIMARY KEY (change_id, {key}, side)
) STRICT;

CREATE TEMP TRIGGER history_insert_{name} AFTER INSERT ON main.{name}
BEGIN
    {refuse}
    {after}
END;

CREATE TEMP TRIGGER history_update_{name} AFTER UPDATE ON main.{name}
BEGIN
    {refuse}
    {before}
    {after}
END;

CREATE TEMP TRIGGER history_delete_{name} AFTER DELETE ON main.{name}
BEGIN
    {refuse}
    {before}
END;
"
        )
    }
}

/// Sets up the recording on a new connection to a book: the staging tables,
/// the history's tables in memory and the triggers. They live in SQLite's
/// temporary database, so they are made again for every connection and are
/// never stored in the book.
///
/// The history's tables in memory, for a book that keeps its history for 0
/// days, have the same names as those in the book, so every statement names
/// the database it means (`main` or `temp`). `history_state` holds the state
/// of the user action under way: no row while there is none, so every change
/// is refused; `recording` 1 while one is recorded, 0 while undo or redo
/// write rows back, which isn't recorded again; `file_name` the file the
/// action reads, if [`Book::note_file`] named one.
pub(crate) fn prepare(conn: &Connection) -> Result<(), StoreError> {
    let actions = Action::ALL
        .map(|action| format!("'{}'", action_to_text(action)))
        .join(", ");
    let mut sql = format!(
        "
CREATE TEMP TABLE history_state (
    recording INTEGER NOT NULL CHECK (recording IN (0, 1)),
    file_name TEXT
) STRICT;

CREATE TEMP TABLE changes (
    id BLOB PRIMARY KEY NOT NULL CHECK (length(id) = 16),
    sequence INTEGER NOT NULL UNIQUE CHECK (sequence > 0),
    action TEXT NOT NULL CHECK (action IN ({actions})),
    made_at TEXT NOT NULL
        CHECK (made_at GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]T[0-9][0-9]:[0-9][0-9]:[0-9][0-9]Z'),
    undone INTEGER NOT NULL CHECK (undone IN (0, 1)),
    file_name TEXT
) STRICT;
"
    );
    for table in &RECORDED {
        sql.push_str(&table.temporary_sql());
    }
    conn.execute_batch(&sql)?;
    Ok(())
}

/// Which values of a row the history writes back: undo the ones before a
/// change, redo the ones after it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Side {
    Before,
    After,
}

impl Side {
    fn as_str(self) -> &'static str {
        match self {
            Self::Before => "before",
            Self::After => "after",
        }
    }

    fn other(self) -> Self {
        match self {
            Self::Before => Self::After,
            Self::After => Self::Before,
        }
    }
}

impl Book {
    /// Runs `change` as one user action: the history records everything it
    /// changes in the book as one entry, which undo takes back as a whole
    /// (D-066). A front end uses it when one thing the user does takes
    /// several calls, e.g. adding an account in a currency the book doesn't
    /// use yet.
    ///
    /// If `change` fails, everything it changed is taken back and nothing is
    /// recorded. If it changes nothing, nothing is recorded either. Inside a
    /// user action, every change to the book becomes part of it, including
    /// other calls of this function; their `action` is then not used.
    ///
    /// # Panics
    ///
    /// If `change` calls [`Book::undo`], [`Book::redo`],
    /// [`Book::set_history_retention`] or [`Book::clean_up_history`]: they
    /// can't be part of a user action.
    pub fn as_one_action<T, E>(
        &mut self,
        action: Action,
        change: impl FnOnce(&mut Self) -> Result<T, E>,
    ) -> Result<T, E>
    where
        E: From<StoreError>,
    {
        if self.recording {
            // Part of the action under way. Its own savepoint makes sure a
            // failure takes back only this part.
            return self.in_savepoint(change);
        }
        self.in_savepoint(|book| {
            book.conn
                .execute_cached("INSERT INTO temp.history_state (recording) VALUES (1)", [])
                .map_err(StoreError::from)?;
            book.recording = true;
            let changed = change(book);
            book.recording = false;
            let value = changed?;
            // No change may leave a currency's amounts too large to add up
            // (B-269), whichever way they came in.
            if crate::totals::splits_changed(&book.conn)? {
                crate::totals::check_totals(&book.conn)?;
            }
            book.record(action)?;
            Ok(value)
        })
    }

    /// Runs `change` as [`Book::as_one_action`] would, then takes back
    /// everything it changed: the book stays exactly as it was, and nothing
    /// is recorded. Returns what `change` returned, e.g. what an import
    /// would do, so the user can check it first (D-092).
    ///
    /// Inside a user action, only what `change` did is taken back. IDs that
    /// `change` gave new rows don't exist in the book afterwards.
    ///
    /// # Panics
    ///
    /// If `change` calls [`Book::undo`], [`Book::redo`],
    /// [`Book::set_history_retention`] or [`Book::clean_up_history`], as in
    /// [`Book::as_one_action`].
    pub fn dry_run<T, E>(&mut self, change: impl FnOnce(&mut Self) -> Result<T, E>) -> Result<T, E>
    where
        E: From<StoreError>,
    {
        self.check_lock_is_ours()?;
        self.conn
            .execute_batch("SAVEPOINT book")
            .map_err(StoreError::from)?;
        let outer = self.recording;
        let started = if outer {
            Ok(())
        } else {
            // Recorded like a real action, so it fails where that would.
            self.conn
                .execute_cached("INSERT INTO temp.history_state (recording) VALUES (1)", [])
                .map(|_| ())
        };
        let result = match started {
            Ok(()) => {
                self.recording = true;
                let result = change(self);
                self.recording = outer;
                // Refused where the real action would be (B-269).
                match result {
                    Ok(value) if !outer => {
                        match crate::totals::splits_changed(&self.conn).and_then(|changed| {
                            if changed {
                                crate::totals::check_totals(&self.conn)
                            } else {
                                Ok(())
                            }
                        }) {
                            Ok(()) => Ok(value),
                            Err(error) => Err(error.into()),
                        }
                    }
                    other => other,
                }
            }
            Err(error) => Err(StoreError::from(error).into()),
        };
        // Also takes back the staged rows and the state of the action.
        self.roll_back();
        result
    }

    /// Notes the file the user action under way reads, such as the statement
    /// file of an import, so the history can say which file a change came
    /// from (D-109). Only the file's name is kept, never its folder, which
    /// tells more about the user than the history needs; a path without a
    /// name, such as `/`, notes nothing. If the action changes nothing, the
    /// name isn't kept either.
    ///
    /// # Panics
    ///
    /// Outside [`Book::as_one_action`] and [`Book::dry_run`].
    pub fn note_file(&mut self, path: &Path) -> Result<(), StoreError> {
        assert!(
            self.recording,
            "only a user action can note the file it reads"
        );
        if let Some(name) = path.file_name() {
            self.conn.execute_cached(
                "UPDATE temp.history_state SET file_name = ?1",
                [name.to_string_lossy()],
            )?;
        }
        Ok(())
    }

    /// Ends the user action under way: what it changed becomes one entry of
    /// the history, unless it changed nothing.
    fn record(&mut self, action: Action) -> Result<(), StoreError> {
        let mut changed = false;
        for table in &RECORDED {
            let name = table.name;
            let key = table.key;
            // A row the action changed and then changed back isn't a change.
            self.conn.execute_cached(
                &format!(
                    "DELETE FROM temp.staged_{name} WHERE {key} IN (
                         SELECT b.{key} FROM temp.staged_{name} AS b
                         JOIN temp.staged_{name} AS a ON a.{key} = b.{key} AND a.side = 'after'
                         WHERE b.side = 'before' AND {same})",
                    same = table.same("b", "a")
                ),
                [],
            )?;
            changed |= self.conn.query_row_cached(
                &format!("SELECT EXISTS (SELECT 1 FROM temp.staged_{name})"),
                [],
                |row| row.get::<_, bool>(0),
            )?;
        }
        if changed {
            let schema = self.history_schema()?;
            // What was undone can't be redone after a new change. Changes are
            // undone newest first, so the undone ones are the newest ones: if
            // the newest isn't undone, none is. Without this look, every
            // change would scan the whole history, and a book filled one
            // action at a time would slow down with every action (#84).
            let undone: bool = self.conn.query_row_cached(
                &format!(
                    "SELECT EXISTS (SELECT 1 FROM {schema}.changes
                     WHERE sequence = (SELECT max(sequence) FROM {schema}.changes) AND undone = 1)"
                ),
                [],
                |row| row.get(0),
            )?;
            if undone {
                delete_changes(&self.conn, schema, "undone = 1", &[])?;
            }
            let id = ChangeId::generate();
            let made_at = whole_seconds(Timestamp::now());
            self.conn.execute_cached(
                &format!(
                    "INSERT INTO {schema}.changes (id, sequence, action, made_at, undone, file_name)
                     SELECT ?1, coalesce(max(sequence), 0) + 1, ?2, ?3, 0,
                            (SELECT file_name FROM temp.history_state)
                     FROM {schema}.changes"
                ),
                params![id.to_bytes(), action_to_text(action), made_at.to_string()],
            )?;
            for table in &RECORDED {
                let name = table.name;
                let columns = table.names("");
                self.conn.execute_cached(
                    &format!(
                        "INSERT INTO {schema}.changed_{name} (change_id, side, {columns})
                         SELECT ?1, side, {columns} FROM temp.staged_{name}"
                    ),
                    [id.to_bytes()],
                )?;
            }
            prune_after_change(&self.conn, self.history_retention()?, made_at)?;
        }
        for table in &RECORDED {
            self.conn
                .execute_cached(&format!("DELETE FROM temp.staged_{}", table.name), [])?;
        }
        self.conn
            .execute_cached("DELETE FROM temp.history_state", [])?;
        Ok(())
    }

    /// Undoes the newest change that isn't undone yet, also one made before
    /// the book was last opened, and returns it. `None` if there is none.
    ///
    /// Every row the change touched gets its values from before the change
    /// back (D-066). Changes are undone newest first, so the book is always
    /// as it was at some earlier moment. If the book doesn't hold what the
    /// change left in it, e.g. because another program changed it, nothing
    /// is changed and it fails with [`Corruption::HistoryMismatch`].
    ///
    /// # Panics
    ///
    /// Inside [`Book::as_one_action`].
    pub fn undo(&mut self) -> Result<Option<Change>, StoreError> {
        let Some(change) = self.change_to_undo()? else {
            return Ok(None);
        };
        self.restore(change.id, Side::Before)?;
        Ok(Some(Change {
            undone: true,
            ..change
        }))
    }

    /// Makes the change that was undone last again and returns it. `None` if
    /// nothing was undone since the last change.
    ///
    /// Every row the change touched gets its values from after the change
    /// back (D-066). Like [`Book::undo`], it fails with
    /// [`Corruption::HistoryMismatch`] if the book doesn't hold what it held
    /// before the change.
    ///
    /// # Panics
    ///
    /// Inside [`Book::as_one_action`].
    pub fn redo(&mut self) -> Result<Option<Change>, StoreError> {
        let Some(change) = self.change_to_redo()? else {
            return Ok(None);
        };
        self.restore(change.id, Side::After)?;
        Ok(Some(Change {
            undone: false,
            ..change
        }))
    }

    /// The change [`Book::undo`] would undo, so the UI can say what it is.
    pub fn change_to_undo(&self) -> Result<Option<Change>, StoreError> {
        self.changes("WHERE undone = 0 ORDER BY sequence DESC LIMIT 1")
            .map(|changes| changes.into_iter().next())
    }

    /// The change [`Book::redo`] would make again.
    pub fn change_to_redo(&self) -> Result<Option<Change>, StoreError> {
        self.changes("WHERE undone = 1 ORDER BY sequence LIMIT 1")
            .map(|changes| changes.into_iter().next())
    }

    /// Every change in the history, newest first. The undone ones, which
    /// redo can make again, come first.
    pub fn history(&self) -> Result<Vec<Change>, StoreError> {
        self.changes("ORDER BY sequence DESC")
    }

    /// The changes in the history that `rest`, the end of a query, selects,
    /// in its order.
    fn changes(&self, rest: &str) -> Result<Vec<Change>, StoreError> {
        let schema = self.history_schema()?;
        let mut statement = self.conn.prepare_cached(&format!(
            "SELECT id, action, made_at, undone, file_name FROM {schema}.changes {rest}"
        ))?;
        let rows = statement
            .query_map([], |row| {
                Ok((
                    ChangeId::from_bytes(row.get(0)?),
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, bool>(3)?,
                    row.get::<_, Option<String>>(4)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        rows.into_iter()
            .map(|(id, action, made_at, undone, file_name)| {
                Ok(Change {
                    id,
                    action: action_from_text(&action)?,
                    made_at: made_at
                        .parse()
                        .map_err(|_| StoreError::Corrupt(Corruption::BadTimestamp(made_at)))?,
                    undone,
                    file_name,
                })
            })
            .collect()
    }

    /// What `change`, an entry of the history, did to the book's
    /// transactions ([`ChangeSummary`]). It is read from the rows the change
    /// recorded, and from the book for the parts and dates of a transaction
    /// it changed only in part. So it says the same whether the change is
    /// done or undone, as long as the changes before it are done, as they are
    /// for the change undo would take back and the one redo would make
    /// again.
    pub fn change_summary(&self, change: ChangeId) -> Result<ChangeSummary, StoreError> {
        let schema = self.history_schema()?;
        let id = change.to_bytes();
        // The transactions it touched, itself or through one of their
        // parts, and on which sides the history has them.
        let touched = format!(
            "SELECT id FROM {schema}.changed_transactions WHERE change_id = ?1
             UNION SELECT transaction_id FROM {schema}.changed_splits WHERE change_id = ?1"
        );
        let mut summary = ChangeSummary::default();
        let mut statement = self.conn.prepare_cached(&format!(
            "SELECT
                 EXISTS (SELECT 1 FROM {schema}.changed_transactions
                         WHERE change_id = ?1 AND id = touched.id AND side = 'before'),
                 EXISTS (SELECT 1 FROM {schema}.changed_transactions
                         WHERE change_id = ?1 AND id = touched.id AND side = 'after'),
                 touched.id
             FROM ({touched}) AS touched
             ORDER BY touched.id"
        ))?;
        let mut rows = statement.query([id])?;
        while let Some(row) = rows.next()? {
            summary
                .transactions
                .push(TransactionId::from_bytes(row.get(2)?));
            match (row.get::<_, bool>(0)?, row.get::<_, bool>(1)?) {
                (false, true) => summary.added += 1,
                (true, false) => summary.removed += 1,
                _ => summary.changed += 1,
            }
        }
        drop(rows);
        drop(statement);
        let mut statement = self.conn.prepare_cached(&format!(
            "SELECT DISTINCT account_id FROM (
                 SELECT account_id FROM {schema}.changed_splits WHERE change_id = ?1
                 UNION ALL
                 SELECT account_id FROM main.splits WHERE transaction_id IN ({touched}))
             WHERE account_id IS NOT NULL
             ORDER BY account_id"
        ))?;
        summary.accounts = statement
            .query_map([id], |row| Ok(AccountId::from_bytes(row.get(0)?)))?
            .collect::<Result<_, _>>()?;
        let (first, last): (Option<String>, Option<String>) = self.conn.query_row_cached(
            &format!(
                "SELECT min(booking_date), max(booking_date) FROM (
                     SELECT booking_date FROM {schema}.changed_transactions WHERE change_id = ?1
                     UNION ALL
                     SELECT booking_date FROM main.transactions WHERE id IN ({touched}))"
            ),
            [id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?;
        if let (Some(first), Some(last)) = (first, last) {
            summary.dates = Some((date_from_text(&first)?, date_from_text(&last)?));
        }
        Ok(summary)
    }

    /// Whether `change` touched a saved dashboard, the Overview or another
    /// one, as opposed to a saved view of the Statistic Builder. Both are
    /// kept in the same table and changed by the same actions, so only the
    /// rows the change recorded tell them apart (B-419).
    pub fn change_touched_dashboard(&self, change: ChangeId) -> Result<bool, StoreError> {
        let schema = self.history_schema()?;
        Ok(self.conn.query_row_cached(
            &format!(
                "SELECT EXISTS (SELECT 1 FROM {schema}.changed_views
                                WHERE change_id = ?1 AND kind = 'dashboard')"
            ),
            [change.to_bytes()],
            |row| row.get(0),
        )?)
    }

    /// The transaction `transaction` as `change` found it, from the history
    /// kept for undo: the only copy once the change removed it. `None` if
    /// the change didn't touch it or kept no earlier state of it (B-399).
    pub fn booking_before(
        &self,
        change: ChangeId,
        transaction: TransactionId,
    ) -> Result<Option<BookingBefore>, StoreError> {
        let schema = self.history_schema()?;
        let payee: Option<Option<String>> = self
            .conn
            .query_row_cached(
                &format!(
                    "SELECT payee FROM {schema}.changed_transactions
                     WHERE change_id = ?1 AND id = ?2 AND side = 'before'"
                ),
                params![change.to_bytes(), transaction.to_bytes()],
                |row| row.get(0),
            )
            .optional()?;
        let Some(payee) = payee else {
            return Ok(None);
        };
        let mut statement = self.conn.prepare_cached(&format!(
            "SELECT s.account_id, s.amount, a.currency
             FROM {schema}.changed_splits AS s
             LEFT JOIN main.accounts AS a ON a.id = s.account_id
             WHERE s.change_id = ?1 AND s.transaction_id = ?2 AND s.side = 'before'
             ORDER BY s.position"
        ))?;
        let rows = statement
            .query_map(params![change.to_bytes(), transaction.to_bytes()], |row| {
                Ok((
                    row.get::<_, Option<[u8; 16]>>(0)?,
                    row.get::<_, Option<i64>>(1)?,
                    row.get::<_, Option<String>>(2)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        let mut parts = Vec::new();
        for (account, amount, currency) in rows {
            if let (Some(account), Some(amount), Some(currency)) = (account, amount, currency) {
                parts.push((
                    AccountId::from_bytes(account),
                    Money::from_minor_units(amount, currency_from_text(&currency)?),
                ));
            }
        }
        Ok(Some(BookingBefore { payee, parts }))
    }

    /// Writes the values of `side` back into every row that `change`
    /// touched.
    fn restore(&mut self, change: ChangeId, side: Side) -> Result<(), StoreError> {
        assert!(
            !self.recording && self.conn.is_autocommit(),
            "undo and redo can't be part of a user action"
        );
        let schema = self.history_schema()?;
        // Without foreign keys, so writing a row back never deletes the rows
        // that refer to it (ON DELETE CASCADE): rows the change didn't touch
        // stay as they are. Every reference is checked before the end, as in
        // a migration. SQLite only switches them outside a transaction.
        self.conn.pragma_update(None, "foreign_keys", false)?;
        let restored = self.in_savepoint(|book| book.write_back(schema, change, side));
        let switched_on = self.conn.pragma_update(None, "foreign_keys", true);
        restored?;
        switched_on?;
        Ok(())
    }

    /// Whether the book has the Rule `rule`.
    fn rule_exists(&self, rule: RuleId) -> Result<bool, StoreError> {
        Ok(self.conn.query_row_cached(
            "SELECT EXISTS (SELECT 1 FROM main.rules WHERE id = ?1)",
            [rule.to_bytes()],
            |row| row.get(0),
        )?)
    }

    fn write_back(&mut self, schema: &str, change: ChangeId, side: Side) -> Result<(), StoreError> {
        self.conn
            .execute_cached("INSERT INTO temp.history_state (recording) VALUES (0)", [])?;
        // The AI's Rules that an earlier undo or redo took away with their
        // mark: those this change brings back get it again (B-370). They are
        // kept in the book (layout 35, D-815), so this holds also after the
        // book was closed and opened again.
        let away: Vec<RuleId> = {
            let mut statement = self.conn.prepare_cached(
                "SELECT rule_id FROM main.parked_ai_rule_marks
                 WHERE rule_id NOT IN (SELECT id FROM main.rules)",
            )?;
            statement
                .query_map([], |row| row.get::<_, [u8; 16]>(0))?
                .map(|id| id.map(RuleId::from_bytes))
                .collect::<Result<_, _>>()?
        };
        let id = change.to_bytes();
        // The book must hold what the other side says, or the values written
        // back wouldn't fit what is around them.
        for table in &RECORDED {
            let Recorded { name, key, .. } = table;
            let differs: bool = self.conn.query_row_cached(
                &format!(
                    "SELECT EXISTS (
                         SELECT 1 FROM (
                             SELECT DISTINCT {key} FROM {schema}.changed_{name} WHERE change_id = ?1
                         ) AS touched
                         LEFT JOIN main.{name} AS b ON b.{key} = touched.{key}
                         LEFT JOIN {schema}.changed_{name} AS h
                             ON h.change_id = ?1 AND h.side = ?2 AND h.{key} = touched.{key}
                         WHERE NOT ({same}))",
                    same = table.same("b", "h")
                ),
                params![id, side.other().as_str()],
                |row| row.get(0),
            )?;
            if differs {
                return Err(StoreError::Corrupt(Corruption::HistoryMismatch));
            }
        }
        // Writing back can take away or bring back what a bank or file
        // delivered, which the history kept (D-375).
        let conn = &self.conn;
        unlocked(conn, || {
            for table in &RECORDED {
                let Recorded { name, key, .. } = table;
                let columns = table.names("");
                conn.execute_cached(
                    &format!(
                        "DELETE FROM main.{name} WHERE {key} IN (
                                 SELECT {key} FROM {schema}.changed_{name} WHERE change_id = ?1)"
                    ),
                    [id],
                )
                .map_err(mismatch_if_refused)?;
                conn.execute_cached(
                    &format!(
                        "INSERT INTO main.{name} ({columns})
                             SELECT {columns} FROM {schema}.changed_{name}
                             WHERE change_id = ?1 AND side = ?2"
                    ),
                    params![id, side.as_str()],
                )
                .map_err(mismatch_if_refused)?;
            }
            Ok(())
        })?;
        // The marks of Rules the AI made aren't recorded (layout 32): with
        // the foreign keys off nothing removes the mark of a Rule that was
        // taken away, so it goes here, and is kept aside in the book for a
        // redo that brings the Rule back (B-370, layout 35).
        let taken_away: Vec<[u8; 16]> = {
            let mut statement = self.conn.prepare_cached(
                "SELECT rule_id FROM main.unchecked_ai_rules
                 WHERE rule_id NOT IN (SELECT id FROM main.rules)",
            )?;
            statement
                .query_map([], |row| row.get(0))?
                .collect::<Result<_, _>>()?
        };
        self.conn.execute_cached(
            "DELETE FROM main.unchecked_ai_rules
             WHERE rule_id NOT IN (SELECT id FROM main.rules)",
            [],
        )?;
        for rule in away {
            if self.rule_exists(rule)? {
                self.conn.execute_cached(
                    "INSERT OR IGNORE INTO main.unchecked_ai_rules (rule_id) VALUES (?1)",
                    [rule.to_bytes()],
                )?;
                self.conn.execute_cached(
                    "DELETE FROM main.parked_ai_rule_marks WHERE rule_id = ?1",
                    [rule.to_bytes()],
                )?;
            }
        }
        for rule in taken_away {
            self.conn.execute_cached(
                "INSERT OR IGNORE INTO main.parked_ai_rule_marks (rule_id) VALUES (?1)",
                [rule],
            )?;
        }
        let broken_references: i64 = self.conn.query_row_cached(
            "SELECT count(*) FROM pragma_foreign_key_check",
            [],
            |row| row.get(0),
        )?;
        if broken_references > 0 {
            return Err(StoreError::Corrupt(Corruption::HistoryMismatch));
        }
        // Every transaction the change touched must still be one KassenSturz
        // would write itself: its parts add up and fit their accounts. A
        // history another program planted or damaged could otherwise write
        // back money that comes from nowhere (B-246, attack B5).
        let touched: Vec<[u8; 16]> = {
            let mut statement = self.conn.prepare_cached(&format!(
                "SELECT id FROM main.transactions WHERE id IN (
                     SELECT id FROM {schema}.changed_transactions WHERE change_id = ?1
                     UNION SELECT transaction_id FROM {schema}.changed_splits
                           WHERE change_id = ?1)"
            ))?;
            statement
                .query_map([id], |row| row.get(0))?
                .collect::<Result<_, _>>()?
        };
        for transaction in touched {
            self.transaction(TransactionId::from_bytes(transaction))
                .map_err(|_| StoreError::Corrupt(Corruption::HistoryMismatch))?;
        }
        self.conn.execute_cached(
            &format!("UPDATE {schema}.changes SET undone = ?2 WHERE id = ?1"),
            params![id, side == Side::Before],
        )?;
        self.conn
            .execute_cached("DELETE FROM temp.history_state", [])?;
        Ok(())
    }

    /// How long this book keeps its change history (D-066). New books keep
    /// it for 30 days.
    pub fn history_retention(&self) -> Result<HistoryRetention, StoreError> {
        let days: Option<Option<i64>> = self
            .conn
            .query_row_cached(
                "SELECT keep_days FROM main.history_settings WHERE id = 1",
                [],
                |row| row.get(0),
            )
            .optional()?;
        match days.ok_or(StoreError::Corrupt(Corruption::MissingSettings))? {
            None => Ok(HistoryRetention::Forever),
            Some(days) => u32::try_from(days)
                .map(HistoryRetention::Days)
                .map_err(|_| StoreError::Corrupt(Corruption::BadHistoryRetention(days))),
        }
    }

    /// Sets how long this book keeps its change history (D-066). Older
    /// changes are deleted right away and can't be undone anymore.
    ///
    /// With 0 days nothing is stored in the book: the history moves into
    /// memory, so what was done while the book is open can still be undone,
    /// until it is closed. With more days it moves back into the book.
    /// Setting it is no change to the book's data, so it isn't recorded.
    ///
    /// # Panics
    ///
    /// Inside [`Book::as_one_action`].
    pub fn set_history_retention(&mut self, keep: HistoryRetention) -> Result<(), StoreError> {
        assert!(
            !self.recording,
            "the history's settings can't be part of a user action"
        );
        self.in_savepoint(|book| {
            let from = book.history_schema()?;
            let days = match keep {
                HistoryRetention::Days(days) => Some(i64::from(days)),
                HistoryRetention::Forever => None,
            };
            let changed = book.conn.execute_cached(
                "UPDATE main.history_settings SET keep_days = ?1 WHERE id = 1",
                [days],
            )?;
            if changed != 1 {
                return Err(StoreError::Corrupt(Corruption::MissingSettings));
            }
            let to = book.history_schema()?;
            if from != to {
                move_history(&book.conn, from, to)?;
            }
            prune(&book.conn, keep, Timestamp::now())
        })
    }

    /// Deletes the whole change history, in the book and in memory, for good
    /// (D-066): nothing done so far can be undone or redone anymore. The book
    /// overwrites what it deletes (`docs/BOOK_FORMAT.md`), so the history is
    /// gone from its file too, though not from copies of it, such as
    /// backups.
    ///
    /// # Panics
    ///
    /// Inside [`Book::as_one_action`].
    pub fn clean_up_history(&mut self) -> Result<(), StoreError> {
        assert!(
            !self.recording,
            "cleaning up the history can't be part of a user action"
        );
        self.in_savepoint(|book| {
            for schema in ["main", "temp"] {
                delete_changes(&book.conn, schema, "1", &[])?;
            }
            Ok(())
        })
    }

    /// How many changes the book would delete at `now` if it kept its
    /// history as `keep`, by the same rule as when it deletes them (B-274),
    /// so the user can be asked before a shorter setting. With 0 days none:
    /// the history moves into memory and is lost when the book closes.
    pub fn history_expiring(
        &self,
        keep: HistoryRetention,
        now: Timestamp,
    ) -> Result<usize, StoreError> {
        if keep == HistoryRetention::Days(0) {
            return Ok(0);
        }
        let Some(last) = last_to_delete(&self.conn, keep, now)? else {
            return Ok(0);
        };
        let count: i64 = self.conn.query_row_cached(
            "SELECT count(*) FROM main.changes WHERE sequence <= ?1",
            [last],
            |row| row.get(0),
        )?;
        Ok(usize::try_from(count).unwrap_or(0))
    }

    /// Deletes the changes older than the book keeps them, when it is
    /// opened.
    pub(crate) fn prune_history(&mut self) -> Result<(), StoreError> {
        let keep = self.history_retention()?;
        self.in_savepoint(|book| prune(&book.conn, keep, Timestamp::now()))
    }

    /// Where the history is kept: in the book (`main`), or in memory
    /// (`temp`) if the book keeps it for 0 days.
    pub(crate) fn history_schema(&self) -> Result<&'static str, StoreError> {
        Ok(match self.history_retention()? {
            HistoryRetention::Days(0) => "temp",
            _ => "main",
        })
    }

    /// Checks the lock file is still ours before a change starts (outside a
    /// bigger change, which checked already). Without file locks it is the
    /// only guard against a second writer (D-776). With them it catches a
    /// book another computer took over with "open anyway" (D-038): SQLite's
    /// locks don't reach across a network share, so both would save
    /// (B-306, D-798). The outermost savepoint asks again just before it
    /// saves (B-353), so only a take-over during the save itself, which
    /// takes milliseconds, can still slip in.
    pub(crate) fn check_lock_is_ours(&self) -> Result<(), StoreError> {
        if self.conn.is_autocommit() && self.lock_taken_over() {
            return Err(StoreError::LockLost);
        }
        Ok(())
    }

    /// Whether another program or computer took this book's lock over, so
    /// the next change would be refused with [`StoreError::LockLost`]. The
    /// UI asks every few seconds and when its window gets the focus, so the
    /// user hears of it before typing something that can't be saved
    /// (B-306, D-798). A lock file that can't be read is not a take-over.
    #[must_use]
    pub fn lock_taken_over(&self) -> bool {
        self._lock
            .as_ref()
            .is_some_and(crate::lock::HeldLock::is_taken_over)
    }

    /// Runs `change` in a savepoint: if it fails, everything it changed is
    /// taken back. Outside a transaction, the savepoint starts one, which
    /// ends with it.
    pub(crate) fn in_savepoint<T, E>(
        &mut self,
        change: impl FnOnce(&mut Self) -> Result<T, E>,
    ) -> Result<T, E>
    where
        E: From<StoreError>,
    {
        if self.write_failed() {
            return Err(StoreError::WriteFailed.into());
        }
        self.check_lock_is_ours()?;
        // Whether this savepoint is the outermost one, whose release saves
        // the change to the file.
        let saves = self.conn.is_autocommit();
        if let Err(error) = self.conn.execute_batch("SAVEPOINT book") {
            self.note_write_failure(&error);
            return Err(StoreError::from(error).into());
        }
        match change(self) {
            // Asked again just before the save: another computer may have
            // taken the book over while the change was being made, and its
            // save must not land in a book that is now that computer's
            // (B-353). What is left is the save itself.
            Ok(_) if saves && self.lock_taken_over() => {
                // The whole transaction, so not even an empty save reaches
                // the file.
                if self.conn.execute_batch("ROLLBACK").is_err() {
                    self.roll_back();
                }
                Err(StoreError::LockLost.into())
            }
            Ok(value) => match self.conn.execute_batch("RELEASE book") {
                Ok(()) => Ok(value),
                Err(error) => {
                    self.roll_back();
                    self.note_write_failure(&error);
                    Err(StoreError::from(error).into())
                }
            },
            Err(error) => {
                self.roll_back();
                self.probe_writing();
                Err(error)
            }
        }
    }

    /// Whether writing to the book's file failed because of the drive, so
    /// no change is written anymore (D-732). The change that failed was taken
    /// back; the book is as it was before it. Open the book again to go on.
    ///
    /// A book open without file locks whose file another program replaced
    /// counts too, before anything was written ([`Book::file_replaced`]).
    #[must_use]
    pub fn write_failed(&self) -> bool {
        self.write_failed || self.replaced_without_file_locks()
    }

    /// Whether writing failed because another program replaced the book's
    /// file while it was open, e.g. a sync program putting another
    /// computer's copy over it (B-289). The change that failed was not
    /// written to the file now at the book's path. For a book open without
    /// file locks (D-776), where SQLite can't notice it, the book looks
    /// itself: a file at the book's path that isn't the one it opened means
    /// it was replaced, and no change is written from then on (#1011). The UI
    /// asks every two seconds, so the user hears of it before the next
    /// change.
    #[must_use]
    pub fn file_replaced(&self) -> bool {
        self.file_replaced || self.replaced_without_file_locks()
    }

    /// Whether the book, opened without file locks, is no longer the file at
    /// its path, while some file is there. A path with nothing at it is the
    /// drive's matter (D-732), as for [`Book::file_replaced`]. One look at
    /// the file's numbers, only in that mode.
    fn replaced_without_file_locks(&self) -> bool {
        let Some(opened) = self.opened_file else {
            return false;
        };
        self.conn
            .path()
            .and_then(|path| crate::lockless::file_id(std::path::Path::new(path)))
            .is_some_and(|now| now != opened)
    }

    /// Remembers that `error` is the drive's, not the change's.
    fn note_write_failure(&mut self, error: &rusqlite::Error) {
        use rusqlite::ErrorCode;
        // SQLite's own check that the file it has open is still the one at
        // its path (`SQLITE_READONLY_DBMOVED`). It says the same for a file
        // that is gone, so it is another file's replacing this one only if
        // something is at the path now.
        if let rusqlite::Error::SqliteFailure(failure, _) = error
            && failure.extended_code == rusqlite::ffi::SQLITE_READONLY_DBMOVED
            && self
                .conn
                .path()
                .is_some_and(|path| std::path::Path::new(path).is_file())
        {
            self.file_replaced = true;
        }
        if matches!(
            error.sqlite_error_code(),
            Some(
                ErrorCode::DiskFull
                    | ErrorCode::ReadOnly
                    | ErrorCode::PermissionDenied
                    | ErrorCode::CannotOpen
                    | ErrorCode::SystemIoFailure
                    | ErrorCode::NotFound
                    | ErrorCode::NoLargeFileSupport
            )
        ) {
            self.write_failed = true;
        }
    }

    /// After a change failed for a reason that doesn't say whether the
    /// drive is fine, writes the book's own version number back to the
    /// file: if the drive can't take even that, no further change is
    /// written. Does nothing inside a bigger change, which writes nothing
    /// yet, and costs one small write for a failed change (a rare event).
    fn probe_writing(&mut self) {
        if !self.conn.is_autocommit() {
            return;
        }
        let probe = self
            .conn
            .query_row("PRAGMA user_version", [], |row| row.get::<_, i64>(0))
            .and_then(|version| {
                self.conn
                    .execute_batch(&format!("PRAGMA user_version = {version}"))
            });
        if let Err(error) = probe {
            self.note_write_failure(&error);
        }
    }

    /// Takes back everything since the last savepoint. If even that fails,
    /// the whole transaction is rolled back, so the book is never left half
    /// changed.
    fn roll_back(&self) {
        if self
            .conn
            .execute_batch("ROLLBACK TO book; RELEASE book")
            .is_err()
            && !self.conn.is_autocommit()
        {
            let _ = self.conn.execute_batch("ROLLBACK");
        }
    }
}

/// Deletes the changes in `schema` that `which`, an SQL condition on
/// `changes`, selects, with the rows they kept.
fn delete_changes(
    conn: &Connection,
    schema: &str,
    which: &str,
    params: &[&dyn ToSql],
) -> Result<(), StoreError> {
    for table in &RECORDED {
        conn.execute_cached(
            &format!(
                "DELETE FROM {schema}.changed_{name}
                 WHERE change_id IN (SELECT id FROM {schema}.changes WHERE {which})",
                name = table.name
            ),
            params,
        )?;
    }
    conn.execute_cached(
        &format!("DELETE FROM {schema}.changes WHERE {which}"),
        params,
    )?;
    Ok(())
}

/// Moves the whole history from the database `from` into `to`, which holds
/// none, e.g. into memory when the user keeps it for 0 days.
fn move_history(conn: &Connection, from: &str, to: &str) -> Result<(), StoreError> {
    conn.execute_cached(
        &format!(
            "INSERT INTO {to}.changes (id, sequence, action, made_at, undone, file_name)
             SELECT id, sequence, action, made_at, undone, file_name FROM {from}.changes"
        ),
        [],
    )?;
    for table in &RECORDED {
        let name = table.name;
        let columns = table.names("");
        conn.execute_cached(
            &format!(
                "INSERT INTO {to}.changed_{name} (change_id, side, {columns})
                 SELECT change_id, side, {columns} FROM {from}.changed_{name}"
            ),
            [],
        )?;
    }
    delete_changes(conn, from, "1", &[])
}

/// [`prune`] after a change, which only has to look further if the oldest
/// change is too old. Changes are made in the order of time, so the oldest
/// is the first to be too old, and looking at it is cheap, where [`prune`]
/// reads the whole history: done after every change, that made every change
/// slower than the one before (#84). Changes made with a wrong clock are
/// cleaned up when the book is opened, which does the whole look.
fn prune_after_change(
    conn: &Connection,
    keep: HistoryRetention,
    now: Timestamp,
) -> Result<(), StoreError> {
    if let HistoryRetention::Days(days @ 1..) = keep {
        let oldest: Option<String> = conn
            .query_row_cached(
                "SELECT made_at FROM main.changes ORDER BY sequence LIMIT 1",
                [],
                |row| row.get(0),
            )
            .optional()?;
        let expired = |made_at: &str| {
            let limit = now.as_second().saturating_sub(86_400 * i64::from(days));
            made_at
                .parse::<Timestamp>()
                .is_ok_and(|made_at| made_at.as_second() < limit)
        };
        if !oldest.as_deref().is_some_and(expired) {
            return Ok(());
        }
    }
    prune(conn, keep, now)
}

/// Deletes the changes the book no longer keeps at `now`: with 0 days every
/// change stored in the book, otherwise those made more than the days
/// before **and** followed by changes on at least as many other days
/// ([`used_days_after`], D-780), so a clock far ahead deletes nothing a
/// day of use doesn't. It deletes from the oldest change up to the newest
/// one that is too old, so the history has no gaps even if a computer's
/// clock was wrong when a change was made, and the history in memory isn't
/// touched.
fn prune(conn: &Connection, keep: HistoryRetention, now: Timestamp) -> Result<(), StoreError> {
    match last_to_delete(conn, keep, now)? {
        Some(last) => delete_changes(conn, "main", "sequence <= ?1", &[&last]),
        None => Ok(()),
    }
}

/// The newest change [`prune`] deletes at `now` with the history kept as
/// `keep`, together with every older one.
fn last_to_delete(
    conn: &Connection,
    keep: HistoryRetention,
    now: Timestamp,
) -> Result<Option<i64>, StoreError> {
    Ok(match keep {
        HistoryRetention::Forever => None,
        HistoryRetention::Days(0) => {
            conn.query_row_cached("SELECT max(sequence) FROM main.changes", [], |row| {
                row.get(0)
            })?
        }
        HistoryRetention::Days(days) => {
            let limit = now
                .as_second()
                .checked_sub(86_400 * i64::from(days))
                .and_then(|second| Timestamp::from_second(second).ok());
            let by_clock: Option<i64> = match limit {
                Some(limit) => conn.query_row_cached(
                    "SELECT max(sequence) FROM main.changes WHERE made_at < ?1",
                    [limit.to_string()],
                    |row| row.get(0),
                )?,
                // Further back than any time, so nothing is that old.
                None => None,
            };
            match by_clock {
                Some(by_clock) => used_days_after(conn, days)?.map(|by_use| by_clock.min(by_use)),
                None => None,
            }
        }
    })
}

/// The newest change after which the book was changed on at least `days`
/// other days, by the dates the changes were made on (D-780, B-274): only a
/// change up to it may be deleted, whatever the clock says now. A clock
/// that jumps years ahead then can't delete the whole history at the next
/// change, since that change adds one day of use, not `days`; a book left
/// alone for months keeps its last days of use too. It reads the changes
/// from the newest one back only until it has seen that many days.
fn used_days_after(conn: &Connection, days: u32) -> Result<Option<i64>, StoreError> {
    let wanted = usize::try_from(days).unwrap_or(usize::MAX);
    let mut statement =
        conn.prepare_cached("SELECT sequence, made_at FROM main.changes ORDER BY sequence DESC")?;
    let mut rows = statement.query([])?;
    let mut seen: HashSet<String> = HashSet::new();
    while let Some(row) = rows.next()? {
        let sequence: i64 = row.get(0)?;
        let made_at: String = row.get(1)?;
        // The day of a time written as RFC 3339, e.g. `2026-11-14`; a time
        // that can't be read counts as a day of its own.
        let day = made_at.get(..10).unwrap_or(&made_at);
        let other_days = seen.len() - usize::from(seen.contains(day));
        if other_days >= wanted {
            return Ok(Some(sequence));
        }
        seen.insert(day.to_owned());
    }
    Ok(None)
}

/// `time` without the fraction of a second, which the history doesn't keep.
fn whole_seconds(time: Timestamp) -> Timestamp {
    Timestamp::from_second(time.as_second()).unwrap_or(time)
}

/// Turns a refusal by one of SQLite's checks while rows are written back into
/// a history that doesn't fit the book.
fn mismatch_if_refused(error: rusqlite::Error) -> StoreError {
    match error.sqlite_error_code() {
        Some(rusqlite::ErrorCode::ConstraintViolation) => {
            StoreError::Corrupt(Corruption::HistoryMismatch)
        }
        _ => error.into(),
    }
}

fn action_to_text(action: Action) -> &'static str {
    match action {
        Action::SetRoundingMode => "set_rounding_mode",
        Action::UseCurrency => "use_currency",
        Action::AddAccount => "add_account",
        Action::RenameAccount => "rename_account",
        Action::CloseAccount => "close_account",
        Action::ReopenAccount => "reopen_account",
        Action::AddCategory => "add_category",
        Action::RenameCategory => "rename_category",
        Action::MoveCategory => "move_category",
        Action::AddRate => "add_rate",
        Action::RemoveRate => "remove_rate",
        Action::AddTransaction => "add_transaction",
        Action::EditTransaction => "edit_transaction",
        Action::RemoveTransaction => "remove_transaction",
        Action::JoinTransfer => "join_transfer",
        Action::AddRule => "add_rule",
        Action::EditRule => "edit_rule",
        Action::MoveRule => "move_rule",
        Action::RemoveRule => "remove_rule",
        Action::RunRules => "run_rules",
        Action::ImportStatement => "import_statement",
        Action::CorrectStartingBalance => "correct_starting_balance",
        Action::AddInstitution => "add_institution",
        Action::AddPayee => "add_payee",
        Action::AddTag => "add_tag",
        Action::LinkBankAccount => "link_bank_account",
        Action::UnlinkBankAccount => "unlink_bank_account",
        Action::FetchStatement => "fetch_statement",
        Action::ApplyAiChanges => "apply_ai_changes",
        Action::RemoveCategory => "remove_category",
        Action::AddView => "add_view",
        Action::EditView => "edit_view",
        Action::RenameView => "rename_view",
        Action::MoveView => "move_view",
        Action::RemoveView => "remove_view",
        Action::AddGroup => "add_group",
        Action::EditGroup => "edit_group",
        Action::MoveGroup => "move_group",
        Action::RemoveGroup => "remove_group",
        Action::SetHiddenCategories => "set_hidden_categories",
        Action::AddBudget => "add_budget",
        Action::EditBudget => "edit_budget",
        Action::RemoveBudget => "remove_budget",
        Action::ChangeAccountType => "change_account_type",
        Action::RenameTag => "rename_tag",
        Action::RemoveTag => "remove_tag",
        Action::MergeTags => "merge_tags",
        Action::AddRecurringMove => "add_recurring_move",
        Action::RemoveRecurringMove => "remove_recurring_move",
        Action::JoinRecurringMoves => "join_recurring_moves",
        Action::JoinTransfers => "join_transfers",
        Action::AddSchedule => "add_schedule",
        Action::EditSchedule => "edit_schedule",
        Action::RemoveSchedule => "remove_schedule",
        Action::PauseSchedule => "pause_schedule",
        Action::MatchSchedules => "match_schedules",
        Action::MatchScheduleOccurrence => "match_schedule_occurrence",
        Action::SkipScheduleOccurrence => "skip_schedule_occurrence",
        Action::UnskipScheduleOccurrence => "unskip_schedule_occurrence",
        Action::BookScheduleOccurrence => "book_schedule_occurrence",
        Action::LockTransaction => "lock_transaction",
        Action::UnlockTransaction => "unlock_transaction",
    }
}

fn action_from_text(text: &str) -> Result<Action, StoreError> {
    Action::ALL
        .into_iter()
        .find(|&action| action_to_text(action) == text)
        .ok_or_else(|| StoreError::Corrupt(Corruption::BadAction(text.into())))
}

#[cfg(test)]
mod tests;
