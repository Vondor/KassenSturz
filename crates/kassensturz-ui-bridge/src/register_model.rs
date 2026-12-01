// SPDX-FileCopyrightText: 2026 KassenSturz contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The register as a QML list model (M3.5, D-118), on the book the app has
//! open (`session.rs`).
//!
//! Unlike the screens before it, the register can hold thousands of rows, so
//! it is a `QAbstractListModel` whose rows live in Rust, and QML's list view
//! asks for what it shows. Every row is text and flags (D-065): the sorting
//! and the balance after each entry are worked out in `register.rs`. The
//! writes behind the register's pages (`transaction_entry.rs`, and
//! `parts_entry.rs` for breaking a transaction down into Parts, and
//! `transfer_prompt.rs` for the Transfers to confirm) are on the same
//! object, so one page can add, change and remove transactions; every
//! change asks the other screens to read the book again through `changed`.

use core::pin::Pin;

use cxx_qt::CxxQtType;
use cxx_qt_lib::{
    QByteArray, QHash, QHashPair_i32_QByteArray, QList, QMap, QMapPair_QString_QVariant,
    QModelIndex, QString, QVariant,
};
use kassensturz_store::{Book, NewRecurringMove};

use crate::errors::ErrorText;
use crate::format::Locale;
use crate::locale::QtLocale;
use crate::monthly_moves::{self, LooksMonthly, MoveText, OfferText};
use crate::number_format::app_locale;
use crate::parts_entry::{self, PartInput, PartsError, PartsForm, PartsInput};
use crate::register::{RegisterRow, Sort, SortKey, register_view_searching};
use crate::register_columns::{Column, Columns};
use crate::session;
use crate::settings::Settings;
use crate::tags::{self, TagChoice, TagInput, TagText};
use crate::transaction_entry::{self, BillText, EntryError, EntryForm, NewEntry, RemovalNotice};
use crate::transfer_prompt::{self, PartnerText, SideText, SuggestionText};
use crate::variant::{error_object, list, map, text};

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!(<QtCore/QAbstractListModel>);
        /// Qt's base class for list models.
        type QAbstractListModel;

        include!("cxx-qt-lib/qhash.h");
        /// Role numbers to role names, for `roleNames`.
        type QHash_i32_QByteArray = cxx_qt_lib::QHash<cxx_qt_lib::QHashPair_i32_QByteArray>;

        include!("cxx-qt-lib/qmodelindex.h");
        /// A row in a model.
        type QModelIndex = cxx_qt_lib::QModelIndex;

        include!("cxx-qt-lib/qstring.h");
        /// Qt's string type.
        type QString = cxx_qt_lib::QString;

        include!("cxx-qt-lib/qvariant.h");
        /// A value of any Qt type.
        type QVariant = cxx_qt_lib::QVariant;
    }

    extern "RustQt" {
        /// One account's transactions, and the pages that change them.
        #[qobject]
        #[base = QAbstractListModel]
        #[qml_element]
        #[qproperty(QString, account_id, cxx_name = "accountId", READ, NOTIFY)]
        #[qproperty(QString, account_name, cxx_name = "accountName", READ, NOTIFY)]
        #[qproperty(QString, balance, READ, NOTIFY)]
        #[qproperty(QString, exact_balance, cxx_name = "exactBalance", READ, NOTIFY)]
        #[qproperty(bool, owes, READ, NOTIFY)]
        #[qproperty(QString, sort_key, cxx_name = "sortKey", READ, NOTIFY)]
        #[qproperty(bool, descending, READ, NOTIFY)]
        #[qproperty(bool, balance_shown, cxx_name = "balanceShown", READ, NOTIFY)]
        #[qproperty(QString, columns, READ, NOTIFY)]
        #[qproperty(i32, count, READ, NOTIFY)]
        #[qproperty(i32, unfiltered, READ, NOTIFY)]
        #[qproperty(QString, filter, READ, NOTIFY)]
        #[qproperty(QString, tag_filter, cxx_name = "tagFilter", READ, NOTIFY)]
        #[qproperty(QString, today, READ, CONSTANT)]
        type AccountRegister = super::AccountRegisterRust;
    }

    extern "RustQt" {
        /// Shows the account with this ID (as text); an empty ID shows
        /// nothing.
        #[qinvokable]
        fn show(self: Pin<&mut AccountRegister>, account_id: &QString);

        /// Reads the open book again, e.g. after another screen changed it
        /// or the number format did.
        #[qinvokable]
        fn refresh(self: Pin<&mut AccountRegister>);

        /// Sorts the rows by `key` (a `SortKey::key`: `date`, `amount`,
        /// `other-party`, `category`, `other-party-iban`, `purpose` or
        /// `value-date`), largest or latest first with `descending`.
        #[qinvokable]
        #[cxx_name = "sortBy"]
        fn sort_by(self: Pin<&mut AccountRegister>, key: &QString, descending: bool);

        /// The columns the register of the account with `account_id` can
        /// show, as a list of `key`, `shown` and `fixed`: a fixed column is
        /// always shown (US1.19). The page owns every title.
        #[qinvokable]
        #[cxx_name = "columnChoices"]
        fn column_choices(self: &AccountRegister, account_id: &QString) -> QVariant;

        /// Shows or hides the column `key` in that account's register, from
        /// now on and at the next start, and reads the register again.
        /// Returns whether the choice was saved.
        #[qinvokable]
        #[cxx_name = "setColumn"]
        fn set_column(
            self: Pin<&mut AccountRegister>,
            account_id: &QString,
            key: &QString,
            shown: bool,
        ) -> bool;

        /// Shows only the transactions that fit `text`, the words typed in
        /// the quick filter (`RegisterRow::fits`). Empty text shows all.
        #[qinvokable]
        #[cxx_name = "setFilter"]
        fn set_filter(self: Pin<&mut AccountRegister>, text: &QString);

        /// Shows only the transactions that carry the tag with `id`, on the
        /// whole or on a part (D-713, Q-493). An empty `id` shows all.
        #[qinvokable]
        #[cxx_name = "setTagFilter"]
        fn set_tag_filter(self: Pin<&mut AccountRegister>, id: &QString);

        /// Every tag of the book, as a list of `id`, `name`,
        /// `transactions` and `parts` (how many carry it), sorted by name
        /// (D-712).
        #[qinvokable]
        #[cxx_name = "tagChoices"]
        fn tag_choices(self: &AccountRegister) -> QVariant;

        /// The open accounts a transaction can be added to, as a list of
        /// `id` and `name`.
        #[qinvokable]
        #[cxx_name = "accountChoices"]
        fn account_choices(self: &AccountRegister) -> QVariant;

        /// The categories a transaction in the account with `account_id`
        /// can be booked to, as a list of `id`, `path` and `depth`: those
        /// for money in or for money out, and `current` (an ID) even if it
        /// is of the other kind. An error's `code` if the account isn't
        /// there.
        #[qinvokable]
        #[cxx_name = "categoryChoices"]
        fn category_choices(
            self: &AccountRegister,
            account_id: &QString,
            money_in: bool,
            current: &QString,
        ) -> QVariant;

        /// The transaction with `transaction_id` as the page shows it, seen
        /// from the account with `account_id`, or an error's `code`.
        #[qinvokable]
        fn details(
            self: &AccountRegister,
            account_id: &QString,
            transaction_id: &QString,
        ) -> QVariant;

        /// Adds a transaction to the account with `account_id`, from the
        /// page's form: an object with `moneyIn`, `amount`, `otherParty`,
        /// `category` (an ID, empty for none yet) and `date`, all as typed.
        /// Returns an empty map, or the error's `code` and its parameters.
        #[qinvokable]
        #[cxx_name = "addTransaction"]
        fn add_transaction(
            self: Pin<&mut AccountRegister>,
            account_id: &QString,
            form: &QVariant,
        ) -> QVariant;

        /// Changes a simple transaction from the page's form, as for
        /// `addTransaction`. Returns an empty map, or the error's `code` and
        /// its parameters.
        #[qinvokable]
        #[cxx_name = "editTransaction"]
        fn edit_transaction(
            self: Pin<&mut AccountRegister>,
            account_id: &QString,
            transaction_id: &QString,
            form: &QVariant,
        ) -> QVariant;

        /// Gives a Transfer the tags in `form`'s `tags` (Q-535), as for
        /// `editTransaction`; a form without `tags` takes them all off.
        /// Returns an empty map, or the error's `code`.
        #[qinvokable]
        #[cxx_name = "setTransferTags"]
        fn set_transfer_tags(
            self: Pin<&mut AccountRegister>,
            account_id: &QString,
            transaction_id: &QString,
            form: &QVariant,
        ) -> QVariant;

        /// What removing a transaction takes with it, for the warning before
        /// it (D-375): `holdsOriginal` (a bank or file delivered a part of
        /// it), `undo` (`days`, `forever` or `until-closed`) and `undoDays`,
        /// or an error's `code`.
        #[qinvokable]
        #[cxx_name = "removalNotice"]
        fn removal_notice(
            self: &AccountRegister,
            account_id: &QString,
            transaction_id: &QString,
        ) -> QVariant;

        /// The position of the transaction `transaction_id` in the list as
        /// it is now, counted from 0, or -1 when the list doesn't show it:
        /// for going to the row a change just added (B-394, D-869).
        #[qinvokable]
        #[cxx_name = "rowOf"]
        fn row_of(self: &AccountRegister, transaction_id: &QString) -> i32;

        /// Removes a transaction. Returns an empty map, or the error.
        #[qinvokable]
        #[cxx_name = "removeTransaction"]
        fn remove_transaction(
            self: Pin<&mut AccountRegister>,
            account_id: &QString,
            transaction_id: &QString,
        ) -> QVariant;

        /// Locks the transaction, so no Rule and no change the AI prepares
        /// changes it, or unlocks it with `locked` false (#1518, D-1018),
        /// as one step Undo takes back. Returns an empty map, or the error.
        #[qinvokable]
        #[cxx_name = "setLocked"]
        fn set_locked(
            self: Pin<&mut AccountRegister>,
            account_id: &QString,
            transaction_id: &QString,
            locked: bool,
        ) -> QVariant;

        /// Takes the link `link` off the transaction (D-739), as one step
        /// Undo takes back; the file itself is never touched. Returns an
        /// empty map, or the error's `code`.
        #[qinvokable]
        #[cxx_name = "removeBill"]
        fn remove_bill(
            self: Pin<&mut AccountRegister>,
            account_id: &QString,
            transaction_id: &QString,
            link: &QString,
        ) -> QVariant;

        /// An amount in the account's currency written the way the user
        /// should type it.
        #[qinvokable]
        #[cxx_name = "amountExample"]
        fn amount_example(self: &AccountRegister, account_id: &QString) -> QString;

        /// How long the note `typed` is, counted the way a save counts it,
        /// for the page's counter (B-226).
        #[qinvokable]
        #[cxx_name = "noteLength"]
        fn note_length(self: &AccountRegister, typed: &QString) -> i32;

        /// The longest note that may replace `stored` (empty for a new
        /// transaction): 512, or the stored note's length if longer (D-703).
        #[qinvokable]
        #[cxx_name = "noteLimit"]
        fn note_limit(self: &AccountRegister, stored: &QString) -> i32;

        /// The transaction with `transaction_id` as the Parts page shows it
        /// (M3.6, D-119): `total`, `totalFixed`, `otherParty`, `date`,
        /// `currency`, `moneyIn`, its `parts` (each with `id`, `category`,
        /// `amount`, `currency`, `foreignAmount`) and the `fixed` parts
        /// booked to other accounts (`name`, `amount`, `incoming`); or an
        /// error's `code`.
        #[qinvokable]
        #[cxx_name = "partsDetails"]
        fn parts_details(
            self: &AccountRegister,
            account_id: &QString,
            transaction_id: &QString,
        ) -> QVariant;

        /// The categories a Part of the transaction can be booked to, as a
        /// list of `id`, `path`, `depth` and `currency` (empty for the
        /// account's): those for money in or for money out, in any
        /// currency, and the ones the transaction's Parts have already.
        #[qinvokable]
        #[cxx_name = "partCategoryChoices"]
        fn part_category_choices(
            self: &AccountRegister,
            account_id: &QString,
            transaction_id: &QString,
            money_in: bool,
        ) -> QVariant;

        /// What the Parts page shows for its form, an object with `moneyIn`,
        /// `total`, `otherParty`, `date` and `parts` (each with `id`,
        /// `category`, `amount` and `foreignAmount`), all as typed: the
        /// Part worked out from the rest, the amounts in other currencies
        /// with their rate, what the Parts add up to and what is `missing`
        /// or `over`; or an error's `code`. Nothing is written.
        #[qinvokable]
        #[cxx_name = "partsPreview"]
        fn parts_preview(
            self: &AccountRegister,
            account_id: &QString,
            transaction_id: &QString,
            form: &QVariant,
        ) -> QVariant;

        /// Replaces the transaction's Parts, total, other party and date
        /// from the same form. Returns an empty map, or the error's `code`
        /// and its parameters.
        #[qinvokable]
        #[cxx_name = "saveParts"]
        fn save_parts(
            self: Pin<&mut AccountRegister>,
            account_id: &QString,
            transaction_id: &QString,
            form: &QVariant,
        ) -> QVariant;

        /// The Transfers to ask the user about (M3.7, D-120): pairs of
        /// transactions that look like one move of money between two of the
        /// user's accounts, as a list of objects with `outgoing` and
        /// `incoming` (each with `id`, `account`, `date`, `otherParty`, and
        /// `category`, `sortedBy`, `rule` and `movesNote` for a side that is
        /// in a category, D-692),
        /// `amount`, `exactAmount` and `businessDays`. Only those that
        /// involve the transaction with this ID, or all of them if it is
        /// empty. An error comes back as an object with its `code`. Nothing
        /// is written.
        #[qinvokable]
        #[cxx_name = "transferSuggestions"]
        fn transfer_suggestions(self: &AccountRegister, involving: &QString) -> QVariant;

        /// Joins the two transactions of a suggested Transfer, after the
        /// user confirmed it. Returns an empty map, or the error's `code`
        /// and its parameters.
        #[qinvokable]
        #[cxx_name = "joinTransfer"]
        fn join_transfer(
            self: Pin<&mut AccountRegister>,
            outgoing: &QString,
            incoming: &QString,
        ) -> QVariant;

        /// The transactions the user may pick as the other side of a
        /// Transfer with the transaction with this ID (D-692), the closest
        /// first: each like a suggestion, with `partnerIsIncoming` and
        /// `likely`. An error comes back as an object with its `code`.
        #[qinvokable]
        #[cxx_name = "transferPartners"]
        fn transfer_partners(self: &AccountRegister, chosen: &QString) -> QVariant;

        /// Joins the transaction `chosen` with `picked`, one of its
        /// `transferPartners`, after the user confirmed the preview.
        /// Returns an empty map, or the error's `code` and its parameters.
        #[qinvokable]
        #[cxx_name = "joinPicked"]
        fn join_picked(
            self: Pin<&mut AccountRegister>,
            chosen: &QString,
            picked: &QString,
        ) -> QVariant;

        /// The monthly move the user may ask to be joined by itself when
        /// joining the pair `outgoing` and `incoming` (D-749), for the box
        /// in the preview: an object with `amount`, `exactAmount`, `from`,
        /// `to`, `day` and `party`; an empty object when there is none to
        /// offer (a currency apart, or the book remembers it already); an
        /// error object with its `code` on failure.
        #[qinvokable]
        #[cxx_name = "moveOffer"]
        fn move_offer(self: &AccountRegister, outgoing: &QString, incoming: &QString) -> QVariant;

        /// Joins a suggested pair as `joinTransfer` does and remembers its
        /// monthly move in the same action, one Undo for both.
        #[qinvokable]
        #[cxx_name = "joinRemembering"]
        fn join_remembering(
            self: Pin<&mut AccountRegister>,
            outgoing: &QString,
            incoming: &QString,
        ) -> QVariant;

        /// The same for a pair the user picked, as `joinPicked`.
        #[qinvokable]
        #[cxx_name = "joinPickedRemembering"]
        fn join_picked_remembering(
            self: Pin<&mut AccountRegister>,
            chosen: &QString,
            picked: &QString,
        ) -> QVariant;

        /// The remembered monthly moves, as a list of objects with `id`,
        /// `from`, `to`, `amount`, `exactAmount`, `day` and `party`.
        #[qinvokable]
        #[cxx_name = "monthlyMoves"]
        fn monthly_moves(self: &AccountRegister) -> QVariant;

        /// Stops joining the monthly move with this ID by itself. What it
        /// joined stays joined. Returns an empty map, or the error.
        #[qinvokable]
        #[cxx_name = "removeMove"]
        fn remove_move(self: Pin<&mut AccountRegister>, id: &QString) -> QVariant;

        /// Joins every suggested pair at once ("Join all"), one action, if
        /// there are still `expected` of them, the number the user saw.
        /// Returns an object with `joined`, `left` and `looksMonthly` (a
        /// list like `monthlyMoves`' with `months`), or the error.
        #[qinvokable]
        #[cxx_name = "joinAll"]
        fn join_all(self: Pin<&mut AccountRegister>, expected: i32) -> QVariant;

        /// Remembers the moves of the last `joinAll`'s `looksMonthly` the
        /// user ticked: their positions counted from 0, joined by commas
        /// (empty for none), one action.
        #[qinvokable]
        #[cxx_name = "rememberLooksMonthly"]
        fn remember_looks_monthly(self: Pin<&mut AccountRegister>, ticked: &QString) -> QVariant;
    }

    extern "RustQt" {
        /// How many rows the list has.
        #[cxx_override]
        #[cxx_name = "rowCount"]
        fn row_count(self: &AccountRegister, parent: &QModelIndex) -> i32;

        /// What a row shows for a role.
        #[cxx_override]
        fn data(self: &AccountRegister, index: &QModelIndex, role: i32) -> QVariant;

        /// The names QML knows the roles by.
        #[cxx_override]
        #[cxx_name = "roleNames"]
        fn role_names(self: &AccountRegister) -> QHash_i32_QByteArray;
    }

    unsafe extern "RustQt" {
        #[inherit]
        #[cxx_name = "beginResetModel"]
        fn begin_reset_model(self: Pin<&mut AccountRegister>);

        #[inherit]
        #[cxx_name = "endResetModel"]
        fn end_reset_model(self: Pin<&mut AccountRegister>);
    }

    extern "RustQt" {
        /// The book changed through this object: the other screens read it
        /// again.
        #[qsignal]
        fn changed(self: Pin<&mut AccountRegister>);
    }

    impl cxx_qt::Initialize for AccountRegister {}
}

/// The roles a row has, numbered from Qt's first user role.
const ROLES: [(&str, i32); 18] = [
    ("transactionId", 0x0100),
    ("date", 0x0101),
    ("otherParty", 0x0102),
    ("category", 0x0103),
    ("amount", 0x0104),
    ("exactAmount", 0x0105),
    ("incoming", 0x0106),
    ("startingBalance", 0x0107),
    ("kind", 0x0108),
    ("balance", 0x0109),
    ("exactBalance", 0x010A),
    ("note", 0x010B),
    ("otherPartyIban", 0x010C),
    ("purpose", 0x010D),
    ("valueDate", 0x010E),
    ("tags", 0x010F),
    ("waitsFor", 0x0110),
    ("locked", 0x0111),
];

/// The Rust side of [`qobject::AccountRegister`].
#[derive(Default)]
pub struct AccountRegisterRust {
    account_id: QString,
    account_name: QString,
    balance: QString,
    exact_balance: QString,
    owes: bool,
    sort_key: QString,
    descending: bool,
    balance_shown: bool,
    columns: QString,
    count: i32,
    unfiltered: i32,
    filter: QString,
    tag_filter: QString,
    /// The account the rows were last read for.
    read_for: QString,
    today: QString,
    sort: Sort,
    rows: Vec<RegisterRow>,
    /// The moves that looked monthly after the last "Join all", which the
    /// user may tick (`rememberLooksMonthly`).
    candidates: Vec<NewRecurringMove>,
}

impl cxx_qt::Initialize for qobject::AccountRegister {
    fn initialize(mut self: Pin<&mut Self>) {
        let today = QtLocale.short_date(QtLocale.today());
        let sort = Sort::default();
        let mut model = self.as_mut().rust_mut();
        model.today = QString::from(today.as_str());
        model.sort = sort;
        model.sort_key = QString::from(sort.key.key());
        model.descending = sort.descending;
        model.balance_shown = true;
        model.columns = QString::from(Columns::default().text().as_str());
    }
}

impl qobject::AccountRegister {
    fn show(mut self: Pin<&mut Self>, account_id: &QString) {
        // Another account starts unfiltered, the same one keeps its filter.
        let same = self.rust().account_id == *account_id;
        // Already read: every change to the book makes the screens read it
        // again (`Main.bookChanged`), so reading it a second time on the way
        // in only costs time.
        if same && self.rust().read_for == *account_id {
            return;
        }
        self.as_mut().rust_mut().account_id = account_id.clone();
        self.as_mut().account_id_changed();
        if !same {
            self.as_mut().rust_mut().filter = QString::default();
            self.as_mut().filter_changed();
            self.as_mut().rust_mut().tag_filter = QString::default();
            self.as_mut().tag_filter_changed();
        }
        self.refresh();
    }

    fn refresh(mut self: Pin<&mut Self>) {
        let account_id = self.rust().account_id.to_string();
        let sort = self.rust().sort;
        let columns = columns_of(&account_id);
        // The quick filter also looks at what the bank delivered, shown or
        // not (M6-B244).
        let searching = !self.rust().filter.to_string().trim().is_empty();
        let locale = app_locale();
        let view = session::with_book(|book| {
            let account = transaction_entry::account_choices(book)?
                .into_iter()
                .find(|choice| choice.id == account_id);
            let Some(choice) = account else {
                return Ok(None);
            };
            let found = book
                .all_accounts()?
                .into_iter()
                .find(|account| account.id.to_string() == choice.id)
                .map(|account| account.id);
            found
                .map(|id| register_view_searching(book, id, sort, columns, searching, &locale))
                .transpose()
        });
        let view = match view {
            Some(Ok(Some(view))) => Some(view),
            Some(Ok(None)) | None => None,
            Some(Err(error)) => {
                eprintln!("kassensturz: couldn't read the register: {error:?}");
                None
            }
        };
        self.as_mut().begin_reset_model();
        {
            let mut model = self.as_mut().rust_mut();
            match view {
                Some(view) => {
                    model.account_name = QString::from(view.account_name.as_str());
                    model.balance = QString::from(view.balance.text.as_str());
                    model.exact_balance = QString::from(view.balance.exact.as_str());
                    model.owes = view.owes;
                    model.balance_shown = view.balance_shown;
                    model.rows = view.rows;
                }
                None => {
                    model.account_name = QString::default();
                    model.balance = QString::default();
                    model.exact_balance = QString::default();
                    model.owes = false;
                    model.balance_shown = false;
                    model.rows = Vec::new();
                }
            }
            model.columns = QString::from(columns.text().as_str());
            model.unfiltered = i32::try_from(model.rows.len()).unwrap_or(i32::MAX);
            let query = model.filter.to_string();
            let tag = model.tag_filter.to_string();
            model
                .rows
                .retain(|row| row.fits(&query) && row.has_tag(&tag));
            model.count = i32::try_from(model.rows.len()).unwrap_or(i32::MAX);
        }
        self.as_mut().end_reset_model();
        let read_for = self.rust().account_id.clone();
        self.as_mut().rust_mut().read_for = read_for;
        self.as_mut().unfiltered_changed();
        self.as_mut().account_name_changed();
        self.as_mut().balance_changed();
        self.as_mut().exact_balance_changed();
        self.as_mut().owes_changed();
        self.as_mut().balance_shown_changed();
        self.as_mut().columns_changed();
        self.as_mut().count_changed();
    }

    fn set_filter(mut self: Pin<&mut Self>, text: &QString) {
        if self.rust().filter == *text {
            return;
        }
        self.as_mut().rust_mut().filter = text.clone();
        self.as_mut().filter_changed();
        self.refresh();
    }

    fn set_tag_filter(mut self: Pin<&mut Self>, id: &QString) {
        if self.rust().tag_filter == *id {
            return;
        }
        self.as_mut().rust_mut().tag_filter = id.clone();
        self.as_mut().tag_filter_changed();
        self.refresh();
    }

    fn tag_choices(&self) -> QVariant {
        match session::with_book(tags::tag_choices) {
            Some(Ok(choices)) => tag_choices_object(&choices),
            Some(Err(error)) => {
                eprintln!("kassensturz: couldn't read the tags: {error:?}");
                list(Vec::new())
            }
            None => list(Vec::new()),
        }
    }

    fn sort_by(mut self: Pin<&mut Self>, key: &QString, descending: bool) {
        let Some(key) = SortKey::from_key(&key.to_string()) else {
            return;
        };
        let sort = Sort { key, descending };
        {
            let mut model = self.as_mut().rust_mut();
            model.sort = sort;
            model.sort_key = QString::from(key.key());
            model.descending = descending;
        }
        self.as_mut().sort_key_changed();
        self.as_mut().descending_changed();
        self.refresh();
    }

    fn column_choices(&self, account_id: &QString) -> QVariant {
        column_choices_object(columns_of(&account_id.to_string()))
    }

    fn set_column(
        mut self: Pin<&mut Self>,
        account_id: &QString,
        key: &QString,
        shown: bool,
    ) -> bool {
        let Some(column) = Column::from_key(&key.to_string()) else {
            return false;
        };
        let account = account_id.to_string();
        let chosen = columns_of(&account).with(column, shown);
        let saved = Settings::user().set_register_columns(&account, &chosen.text());
        if saved && self.rust().account_id == *account_id {
            self.as_mut().refresh();
        }
        saved
    }

    fn account_choices(&self) -> QVariant {
        let found = session::with_book(transaction_entry::account_choices);
        match found {
            Some(Ok(choices)) => list(
                choices
                    .iter()
                    .map(|choice| map([("id", text(&choice.id)), ("name", text(&choice.name))])),
            ),
            _ => list([]),
        }
    }

    fn category_choices(
        &self,
        account_id: &QString,
        money_in: bool,
        current: &QString,
    ) -> QVariant {
        let (account_id, current) = (account_id.to_string(), current.to_string());
        let found = session::with_book(|book| {
            transaction_entry::category_choices(book, &account_id, money_in, &current)
                .map_err(|error| error_text(book, &account_id, &error))
        });
        match found {
            Some(Ok(choices)) => list(choices.iter().map(|choice| {
                map([
                    ("id", text(&choice.id)),
                    ("path", text(&choice.path)),
                    (
                        "depth",
                        QVariant::from(&i32::try_from(choice.depth).unwrap_or(0)),
                    ),
                ])
            })),
            Some(Err(error)) => error_object(&error),
            None => error_object(&ErrorText::plain("input.no-such-entry")),
        }
    }

    fn details(&self, account_id: &QString, transaction_id: &QString) -> QVariant {
        let (account_id, transaction_id) = (account_id.to_string(), transaction_id.to_string());
        let found = session::with_book(|book| {
            transaction_entry::details(book, &account_id, &transaction_id, &app_locale())
                .map_err(|error| error_text(book, &account_id, &error))
        });
        match found {
            Some(Ok(form)) => form_object(&form),
            Some(Err(error)) => error_object(&error),
            None => error_object(&ErrorText::plain("input.no-such-entry")),
        }
    }

    fn removal_notice(&self, account_id: &QString, transaction_id: &QString) -> QVariant {
        let (account_id, transaction_id) = (account_id.to_string(), transaction_id.to_string());
        let found = session::with_book(|book| {
            transaction_entry::removal_notice(book, &account_id, &transaction_id)
                .map_err(|error| error_text(book, &account_id, &error))
        });
        match found {
            Some(Ok(notice)) => notice_object(&notice),
            Some(Err(error)) => error_object(&error),
            None => error_object(&ErrorText::plain("input.no-such-entry")),
        }
    }

    fn add_transaction(self: Pin<&mut Self>, account_id: &QString, form: &QVariant) -> QVariant {
        let account_id = account_id.to_string();
        let form = Form::read(form);
        let tags = form.tag_inputs();
        let entered = form.entry(&account_id, tags.as_deref());
        let added = session::with_book_mut(|book| {
            transaction_entry::add(book, &entered, &app_locale())
                .map_err(|error| error_text(book, &account_id, &error))
        })
        .unwrap_or_else(|| Err(ErrorText::plain("input.no-such-entry")));
        let id = added.as_ref().map(ToString::to_string).unwrap_or_default();
        let shown = self.finish(added.map(|_| ()));
        // The new transaction's ID, to ask whether it is a Transfer.
        if id.is_empty() {
            shown
        } else {
            map([("id", text(&id))])
        }
    }

    fn edit_transaction(
        self: Pin<&mut Self>,
        account_id: &QString,
        transaction_id: &QString,
        form: &QVariant,
    ) -> QVariant {
        let (account_id, transaction_id) = (account_id.to_string(), transaction_id.to_string());
        let form = Form::read(form);
        let tags = form.tag_inputs();
        let entered = form.entry(&account_id, tags.as_deref());
        let result = change(&account_id, |book| {
            transaction_entry::edit(book, &transaction_id, &entered, &app_locale())
        });
        self.finish(result)
    }

    fn set_transfer_tags(
        self: Pin<&mut Self>,
        account_id: &QString,
        transaction_id: &QString,
        form: &QVariant,
    ) -> QVariant {
        let (account_id, transaction_id) = (account_id.to_string(), transaction_id.to_string());
        let form = Form::read(form);
        let tags = form.tag_inputs().unwrap_or_default();
        let result = change(&account_id, |book| {
            transaction_entry::set_transfer_tags(book, &account_id, &transaction_id, &tags)
        });
        self.finish(result)
    }

    fn row_of(&self, transaction_id: &QString) -> i32 {
        position_of(
            self.rust().rows.iter().map(|row| row.id.as_str()),
            &transaction_id.to_string(),
        )
    }

    fn remove_transaction(
        self: Pin<&mut Self>,
        account_id: &QString,
        transaction_id: &QString,
    ) -> QVariant {
        let (account_id, transaction_id) = (account_id.to_string(), transaction_id.to_string());
        let result = change(&account_id, |book| {
            transaction_entry::remove(book, &account_id, &transaction_id)
        });
        self.finish(result)
    }

    fn set_locked(
        self: Pin<&mut Self>,
        account_id: &QString,
        transaction_id: &QString,
        locked: bool,
    ) -> QVariant {
        let (account_id, transaction_id) = (account_id.to_string(), transaction_id.to_string());
        let result = change(&account_id, |book| {
            transaction_entry::set_locked(book, &account_id, &transaction_id, locked)
        });
        self.finish(result)
    }

    fn remove_bill(
        self: Pin<&mut Self>,
        account_id: &QString,
        transaction_id: &QString,
        link: &QString,
    ) -> QVariant {
        let (account_id, transaction_id, link) = (
            account_id.to_string(),
            transaction_id.to_string(),
            link.to_string(),
        );
        let result = change(&account_id, |book| {
            transaction_entry::remove_bill(book, &account_id, &transaction_id, &link)
        });
        self.finish(result)
    }

    fn amount_example(&self, account_id: &QString) -> QString {
        let account_id = account_id.to_string();
        let example = session::with_book(|book| {
            transaction_entry::example(book, &account_id, &app_locale()).unwrap_or_default()
        });
        QString::from(example.unwrap_or_default().as_str())
    }

    fn note_length(&self, typed: &QString) -> i32 {
        i32::try_from(transaction_entry::note_length(&typed.to_string())).unwrap_or(i32::MAX)
    }

    fn note_limit(&self, stored: &QString) -> i32 {
        i32::try_from(transaction_entry::note_limit(&stored.to_string())).unwrap_or(i32::MAX)
    }

    fn parts_details(&self, account_id: &QString, transaction_id: &QString) -> QVariant {
        let (account_id, transaction_id) = (account_id.to_string(), transaction_id.to_string());
        let found = session::with_book(|book| {
            parts_entry::details(book, &account_id, &transaction_id, &app_locale())
                .map_err(|error| parts_error_text(book, &error))
        });
        match found {
            Some(Ok(form)) => parts_form_object(&form),
            Some(Err(error)) => error_object(&error),
            None => error_object(&ErrorText::plain("input.no-such-entry")),
        }
    }

    fn part_category_choices(
        &self,
        account_id: &QString,
        transaction_id: &QString,
        money_in: bool,
    ) -> QVariant {
        let (account_id, transaction_id) = (account_id.to_string(), transaction_id.to_string());
        let found = session::with_book(|book| {
            parts_entry::category_choices(book, &account_id, &transaction_id, money_in)
                .map_err(|error| parts_error_text(book, &error))
        });
        match found {
            Some(Ok(choices)) => list(choices.iter().map(|choice| {
                map([
                    ("id", text(&choice.id)),
                    ("path", text(&choice.path)),
                    (
                        "depth",
                        QVariant::from(&i32::try_from(choice.depth).unwrap_or(0)),
                    ),
                    ("currency", text(&choice.currency)),
                ])
            })),
            Some(Err(error)) => error_object(&error),
            None => error_object(&ErrorText::plain("input.no-such-entry")),
        }
    }

    fn parts_preview(
        &self,
        account_id: &QString,
        transaction_id: &QString,
        form: &QVariant,
    ) -> QVariant {
        let (account_id, transaction_id) = (account_id.to_string(), transaction_id.to_string());
        let form = PartsFormData::read(form);
        let parts = form.parts();
        let tags = form.tag_inputs();
        let entered = form.input(&parts, tags.as_deref());
        let found = session::with_book(|book| {
            parts_entry::preview(book, &account_id, &transaction_id, &entered, &app_locale())
                .map_err(|error| parts_error_text(book, &error))
        });
        match found {
            Some(Ok(preview)) => map([
                (
                    "parts",
                    list(preview.parts.iter().map(|part| {
                        map([
                            ("amount", text(&part.amount)),
                            ("open", QVariant::from(&part.open)),
                            ("currency", text(&part.currency)),
                            ("foreignAmount", text(&part.foreign_amount)),
                            ("suggested", QVariant::from(&part.suggested)),
                            ("rate", text(&part.rate)),
                            ("rateFrom", text(&part.rate_from)),
                            ("rateTo", text(&part.rate_to)),
                            ("rateDate", text(&part.rate_date)),
                        ])
                    })),
                ),
                ("sum", text(&preview.sum)),
                ("missing", text(&preview.missing)),
                ("over", text(&preview.over)),
            ]),
            Some(Err(error)) => error_object(&error),
            None => error_object(&ErrorText::plain("input.no-such-entry")),
        }
    }

    fn save_parts(
        self: Pin<&mut Self>,
        account_id: &QString,
        transaction_id: &QString,
        form: &QVariant,
    ) -> QVariant {
        let (account_id, transaction_id) = (account_id.to_string(), transaction_id.to_string());
        let form = PartsFormData::read(form);
        let parts = form.parts();
        let tags = form.tag_inputs();
        let entered = form.input(&parts, tags.as_deref());
        let result = session::with_book_mut(|book| {
            parts_entry::save(book, &account_id, &transaction_id, &entered, &app_locale())
                .map_err(|error| parts_error_text(book, &error))
        })
        .unwrap_or_else(|| Err(ErrorText::plain("input.no-such-entry")));
        self.finish(result)
    }

    fn transfer_suggestions(&self, involving: &QString) -> QVariant {
        let involving = involving.to_string();
        let found = session::with_book(|book| {
            transfer_prompt::suggestions(book, &involving, &app_locale())
                .map_err(|error| transfer_prompt::error_text(book, &error, &app_locale()))
        });
        match found {
            Some(Ok(suggestions)) => list(suggestions.iter().map(suggestion_object)),
            Some(Err(error)) => error_object(&error),
            None => error_object(&ErrorText::plain("input.no-such-entry")),
        }
    }

    fn join_transfer(self: Pin<&mut Self>, outgoing: &QString, incoming: &QString) -> QVariant {
        let (outgoing, incoming) = (outgoing.to_string(), incoming.to_string());
        let result = session::with_book_mut(|book| {
            transfer_prompt::join(book, &outgoing, &incoming)
                .map_err(|error| transfer_prompt::error_text(book, &error, &app_locale()))
        })
        .unwrap_or_else(|| Err(ErrorText::plain("input.no-such-entry")));
        self.finish(result)
    }

    fn transfer_partners(&self, chosen: &QString) -> QVariant {
        let chosen = chosen.to_string();
        let found = session::with_book(|book| {
            transfer_prompt::partners(book, &chosen, &app_locale())
                .map_err(|error| transfer_prompt::error_text(book, &error, &app_locale()))
        });
        match found {
            Some(Ok(partners)) => list(partners.iter().map(partner_object)),
            Some(Err(error)) => error_object(&error),
            None => error_object(&ErrorText::plain("input.no-such-entry")),
        }
    }

    fn join_picked(self: Pin<&mut Self>, chosen: &QString, picked: &QString) -> QVariant {
        let (chosen, picked) = (chosen.to_string(), picked.to_string());
        let result = session::with_book_mut(|book| {
            transfer_prompt::join_picked(book, &chosen, &picked)
                .map_err(|error| transfer_prompt::error_text(book, &error, &app_locale()))
        })
        .unwrap_or_else(|| Err(ErrorText::plain("input.no-such-entry")));
        self.finish(result)
    }

    fn move_offer(&self, outgoing: &QString, incoming: &QString) -> QVariant {
        let (outgoing, incoming) = (outgoing.to_string(), incoming.to_string());
        let found = session::with_book(|book| {
            monthly_moves::offer(book, &outgoing, &incoming, &app_locale())
                .map_err(|error| monthly_moves::error_text(book, &error, &app_locale()))
        });
        match found {
            Some(Ok(Some(offer))) => offer_object(&offer),
            Some(Ok(None)) => map([]),
            Some(Err(error)) => error_object(&error),
            None => error_object(&ErrorText::plain("input.no-such-entry")),
        }
    }

    fn join_remembering(self: Pin<&mut Self>, outgoing: &QString, incoming: &QString) -> QVariant {
        let (outgoing, incoming) = (outgoing.to_string(), incoming.to_string());
        let result = session::with_book_mut(|book| {
            monthly_moves::join_remembering(book, &outgoing, &incoming, &app_locale())
                .map_err(|error| monthly_moves::error_text(book, &error, &app_locale()))
        })
        .unwrap_or_else(|| Err(ErrorText::plain("input.no-such-entry")));
        self.finish(result)
    }

    fn join_picked_remembering(
        self: Pin<&mut Self>,
        chosen: &QString,
        picked: &QString,
    ) -> QVariant {
        let (chosen, picked) = (chosen.to_string(), picked.to_string());
        let result = session::with_book_mut(|book| {
            monthly_moves::join_picked_remembering(book, &chosen, &picked, &app_locale())
                .map_err(|error| monthly_moves::error_text(book, &error, &app_locale()))
        })
        .unwrap_or_else(|| Err(ErrorText::plain("input.no-such-entry")));
        self.finish(result)
    }

    fn monthly_moves(&self) -> QVariant {
        let found = session::with_book(|book| {
            monthly_moves::list(book, &app_locale())
                .map_err(|error| monthly_moves::error_text(book, &error, &app_locale()))
        });
        match found {
            Some(Ok(moves)) => list(moves.iter().map(move_object)),
            Some(Err(error)) => error_object(&error),
            None => error_object(&ErrorText::plain("input.no-such-entry")),
        }
    }

    fn remove_move(self: Pin<&mut Self>, id: &QString) -> QVariant {
        let id = id.to_string();
        let result = session::with_book_mut(|book| {
            monthly_moves::remove(book, &id)
                .map_err(|error| monthly_moves::error_text(book, &error, &app_locale()))
        })
        .unwrap_or_else(|| Err(ErrorText::plain("input.no-such-entry")));
        self.finish(result)
    }

    fn join_all(mut self: Pin<&mut Self>, expected: i32) -> QVariant {
        let expected = usize::try_from(expected).unwrap_or(usize::MAX);
        let result = session::with_book_mut(|book| {
            monthly_moves::join_all(book, expected, &app_locale())
                .map_err(|error| monthly_moves::error_text(book, &error, &app_locale()))
        })
        .unwrap_or_else(|| Err(ErrorText::plain("input.no-such-entry")));
        match result {
            Ok((done, candidates)) => {
                self.as_mut().rust_mut().candidates = candidates;
                self.as_mut().refresh();
                self.as_mut().changed();
                let count =
                    |value: usize| QVariant::from(&i32::try_from(value).unwrap_or(i32::MAX));
                map([
                    ("joined", count(done.joined)),
                    ("left", count(done.left)),
                    (
                        "looksMonthly",
                        list(done.looks_monthly.iter().map(looks_monthly_object)),
                    ),
                ])
            }
            Err(error) => error_object(&error),
        }
    }

    fn remember_looks_monthly(mut self: Pin<&mut Self>, ticked: &QString) -> QVariant {
        let ticked: Vec<usize> = ticked
            .to_string()
            .split(',')
            .filter_map(|index| index.trim().parse().ok())
            .collect();
        let candidates = std::mem::take(&mut self.as_mut().rust_mut().candidates);
        let result = session::with_book_mut(|book| {
            monthly_moves::remember_looks_monthly(book, &candidates, &ticked)
                .map_err(|error| monthly_moves::error_text(book, &error, &app_locale()))
        })
        .unwrap_or_else(|| Err(ErrorText::plain("input.no-such-entry")));
        self.finish(result)
    }

    fn row_count(&self, _parent: &QModelIndex) -> i32 {
        self.rust().count
    }

    fn data(&self, index: &QModelIndex, role: i32) -> QVariant {
        let Some(row) = usize::try_from(index.row())
            .ok()
            .and_then(|row| self.rust().rows.get(row))
        else {
            return QVariant::default();
        };
        match ROLES.iter().find(|(_, number)| *number == role) {
            Some(("transactionId", _)) => text(&row.id),
            Some(("date", _)) => text(&row.date),
            Some(("otherParty", _)) => text(&row.other_party),
            Some(("category", _)) => text(&row.category),
            Some(("amount", _)) => text(&row.amount.text),
            Some(("exactAmount", _)) => text(&row.amount.exact),
            Some(("incoming", _)) => QVariant::from(&row.incoming),
            Some(("startingBalance", _)) => QVariant::from(&row.starting_balance),
            Some(("kind", _)) => text(row.kind),
            Some(("balance", _)) => text(&row.balance.text),
            Some(("exactBalance", _)) => text(&row.balance.exact),
            Some(("note", _)) => text(&row.note),
            Some(("otherPartyIban", _)) => text(&row.other_party_iban),
            Some(("purpose", _)) => text(&row.purpose),
            Some(("valueDate", _)) => text(&row.value_date),
            Some(("tags", _)) => text(&row.tag_line()),
            Some(("waitsFor", _)) => text(&row.waits_for),
            Some(("locked", _)) => QVariant::from(&row.locked),
            _ => QVariant::default(),
        }
    }

    fn role_names(&self) -> QHash<QHashPair_i32_QByteArray> {
        let mut names = QHash::<QHashPair_i32_QByteArray>::default();
        for (name, number) in ROLES {
            names.insert(number, QByteArray::from(name));
        }
        names
    }

    /// Shows the new state after a change, or returns why it failed.
    fn finish(mut self: Pin<&mut Self>, result: Result<(), ErrorText>) -> QVariant {
        match result {
            Ok(()) => {
                self.as_mut().refresh();
                self.as_mut().changed();
                map([])
            }
            Err(error) => error_object(&error),
        }
    }
}

/// A suggested Transfer as `TransferPrompt.qml` takes it.
pub(crate) fn suggestion_object(found: &SuggestionText) -> QVariant {
    map(suggestion_fields(found))
}

/// The fields of [`suggestion_object`].
pub(crate) fn suggestion_fields(found: &SuggestionText) -> [(&'static str, QVariant); 5] {
    [
        ("outgoing", side_object(&found.outgoing)),
        ("incoming", side_object(&found.incoming)),
        ("amount", text(&found.amount.text)),
        ("exactAmount", text(&found.amount.exact)),
        (
            "businessDays",
            QVariant::from(&i32::try_from(found.business_days).unwrap_or(0)),
        ),
    ]
}

/// The offer in the Transfer preview as `TransferPrompt.qml` takes it.
fn offer_object(offer: &OfferText) -> QVariant {
    map([
        ("amount", text(&offer.amount.text)),
        ("exactAmount", text(&offer.amount.exact)),
        ("from", text(&offer.from)),
        ("to", text(&offer.to)),
        ("day", QVariant::from(&offer.day)),
        ("party", text(&offer.party)),
    ])
}

/// A remembered move as `MonthlyMovesDialog.qml` lists it.
fn move_object(moved: &MoveText) -> QVariant {
    map([
        ("id", text(&moved.id)),
        ("from", text(&moved.from)),
        ("to", text(&moved.to)),
        ("amount", text(&moved.amount.text)),
        ("exactAmount", text(&moved.amount.exact)),
        ("day", QVariant::from(&moved.day)),
        ("party", text(&moved.party)),
        ("lastJoined", text(&moved.last_joined)),
    ])
}

/// A move that looks monthly after "Join all", as `JoinAllDialog.qml` asks
/// about it.
fn looks_monthly_object(moved: &LooksMonthly) -> QVariant {
    map([
        ("from", text(&moved.from)),
        ("to", text(&moved.to)),
        ("amount", text(&moved.amount.text)),
        ("exactAmount", text(&moved.amount.exact)),
        ("day", QVariant::from(&moved.day)),
        ("party", text(&moved.party)),
        (
            "months",
            QVariant::from(&i32::try_from(moved.months).unwrap_or(i32::MAX)),
        ),
    ])
}

/// A transaction the user may pick for a Transfer, as
/// `TransferPartnerDialog.qml` lists it and `TransferPrompt.qml` asks about
/// it: a suggestion, and which side is the picked one.
fn partner_object(partner: &PartnerText) -> QVariant {
    let [a, b, c, d, e] = suggestion_fields(&partner.transfer);
    map([
        a,
        b,
        c,
        d,
        e,
        (
            "partnerIsIncoming",
            QVariant::from(&partner.partner_is_incoming),
        ),
        ("likely", QVariant::from(&partner.likely)),
    ])
}

/// One side of a suggested Transfer as QML gets it.
fn side_object(side: &SideText) -> QVariant {
    map([
        ("id", text(&side.id)),
        ("account", text(&side.account)),
        ("date", text(&side.date)),
        ("otherParty", text(&side.other_party)),
        ("category", text(&side.category)),
        ("sortedBy", text(side.sorted_by)),
        ("rule", text(&side.rule)),
        ("movesNote", QVariant::from(&side.moves_note)),
    ])
}

/// What the page's form holds, as typed; a missing field counts as empty.
struct Form {
    money_in: bool,
    amount: String,
    other_party: String,
    category: String,
    date: String,
    /// The note; `None` when the form has none, e.g. an older page, so a
    /// saved transaction keeps the one it has.
    note: Option<String>,
    /// The tags on the whole, as `{id, name}` (an empty `id` for a new
    /// tag); `None` when the form has none, so a saved transaction keeps
    /// the ones it has.
    tags: Option<Vec<(String, String)>>,
}

impl Form {
    fn read(form: &QVariant) -> Self {
        let map = form
            .value::<QMap<QMapPair_QString_QVariant>>()
            .unwrap_or_default();
        Self {
            money_in: flag(&map, "moneyIn"),
            amount: field(&map, "amount"),
            other_party: field(&map, "otherParty"),
            category: field(&map, "category"),
            date: field(&map, "date"),
            note: map
                .get(&QString::from("note"))
                .is_some()
                .then(|| field(&map, "note")),
            tags: map
                .get(&QString::from("tags"))
                .map(|value| read_tags(&value)),
        }
    }

    fn tag_inputs(&self) -> Option<Vec<TagInput<'_>>> {
        self.tags.as_ref().map(|tags| {
            tags.iter()
                .map(|(id, name)| TagInput { id, name })
                .collect()
        })
    }

    fn entry<'a>(&'a self, account: &'a str, tags: Option<&'a [TagInput<'a>]>) -> NewEntry<'a> {
        NewEntry {
            account,
            money_in: self.money_in,
            amount: &self.amount,
            other_party: &self.other_party,
            category: &self.category,
            date: &self.date,
            note: self.note.as_deref(),
            tags,
        }
    }
}

/// A list of `{id, name}` tags as QML gives it.
pub(crate) fn read_tags(value: &QVariant) -> Vec<(String, String)> {
    value
        .value::<QList<QVariant>>()
        .unwrap_or_default()
        .iter()
        .map(|tag| {
            let tag = tag
                .value::<QMap<QMapPair_QString_QVariant>>()
                .unwrap_or_default();
            (field(&tag, "id"), field(&tag, "name"))
        })
        .collect()
}

/// Tags as QML reads them: a list of `{id, name}`.
pub(crate) fn tags_object(tags: &[TagText]) -> QVariant {
    list(
        tags.iter()
            .map(|tag| {
                map([
                    ("id", text(&tag.id)),
                    ("name", text(&tag.name)),
                    ("byRule", QVariant::from(&tag.rule.is_some())),
                    ("rule", text(tag.rule.as_deref().unwrap_or_default())),
                ])
            })
            .collect::<Vec<_>>(),
    )
}

/// The book's tags as `tagChoices` gives them.
pub(crate) fn tag_choices_object(choices: &[TagChoice]) -> QVariant {
    list(
        choices
            .iter()
            .map(|choice| {
                map([
                    ("id", text(&choice.tag.id)),
                    ("name", text(&choice.tag.name)),
                    (
                        "transactions",
                        QVariant::from(&i32::try_from(choice.transactions).unwrap_or(i32::MAX)),
                    ),
                    (
                        "parts",
                        QVariant::from(&i32::try_from(choice.parts).unwrap_or(i32::MAX)),
                    ),
                ])
            })
            .collect::<Vec<_>>(),
    )
}

/// What the Parts page's form holds, as typed; a missing field counts as
/// empty.
struct PartsFormData {
    money_in: bool,
    total: String,
    other_party: String,
    date: String,
    note: Option<String>,
    tags: Option<Vec<(String, String)>>,
    parts: Vec<PartData>,
}

/// One Part of that form.
struct PartData {
    id: String,
    category: String,
    amount: String,
    foreign_amount: String,
    note: Option<String>,
    tags: Option<Vec<(String, String)>>,
}

impl PartsFormData {
    fn read(form: &QVariant) -> Self {
        let map = form
            .value::<QMap<QMapPair_QString_QVariant>>()
            .unwrap_or_default();
        let parts = map
            .get(&QString::from("parts"))
            .and_then(|value| value.value::<QList<QVariant>>())
            .unwrap_or_default();
        Self {
            money_in: flag(&map, "moneyIn"),
            total: field(&map, "total"),
            other_party: field(&map, "otherParty"),
            date: field(&map, "date"),
            note: map
                .get(&QString::from("note"))
                .is_some()
                .then(|| field(&map, "note")),
            tags: map
                .get(&QString::from("tags"))
                .map(|value| read_tags(&value)),
            parts: parts
                .iter()
                .map(|part| {
                    let part = part
                        .value::<QMap<QMapPair_QString_QVariant>>()
                        .unwrap_or_default();
                    PartData {
                        id: field(&part, "id"),
                        category: field(&part, "category"),
                        amount: field(&part, "amount"),
                        foreign_amount: field(&part, "foreignAmount"),
                        note: part
                            .get(&QString::from("note"))
                            .is_some()
                            .then(|| field(&part, "note")),
                        tags: part
                            .get(&QString::from("tags"))
                            .map(|value| read_tags(&value)),
                    }
                })
                .collect(),
        }
    }

    fn tag_inputs(&self) -> Option<Vec<TagInput<'_>>> {
        self.tags.as_ref().map(|tags| {
            tags.iter()
                .map(|(id, name)| TagInput { id, name })
                .collect()
        })
    }

    fn parts(&self) -> Vec<PartInput<'_>> {
        self.parts
            .iter()
            .map(|part| PartInput {
                id: &part.id,
                category: &part.category,
                amount: &part.amount,
                foreign_amount: &part.foreign_amount,
                note: part.note.as_deref(),
                tags: part.tags.as_ref().map(|tags| {
                    tags.iter()
                        .map(|(id, name)| TagInput { id, name })
                        .collect()
                }),
            })
            .collect()
    }

    fn input<'a>(
        &'a self,
        parts: &'a [PartInput<'a>],
        tags: Option<&'a [TagInput<'a>]>,
    ) -> PartsInput<'a> {
        PartsInput {
            money_in: self.money_in,
            total: &self.total,
            other_party: &self.other_party,
            date: &self.date,
            note: self.note.as_deref(),
            tags,
            parts,
        }
    }
}

/// Bills linked to a transaction, as both `TransactionPage.qml` and
/// `PartsPage.qml` read them (D-739, D-1015).
fn bills_object(bills: &[BillText]) -> QVariant {
    list(bills.iter().map(|bill| {
        map([
            ("link", text(&bill.link)),
            ("name", text(&bill.name)),
            ("url", text(&bill.url)),
            ("missing", QVariant::from(&bill.missing)),
            ("folderUrl", text(&bill.folder_url)),
            // Where it is as the user knows it, not the sandbox's
            // path (B-267).
            ("shownLink", text(&shown_link(&bill.link))),
        ])
    }))
}

/// A transaction as the Parts page reads it (`partsDetails`).
fn parts_form_object(form: &PartsForm) -> QVariant {
    map([
        ("id", text(&form.id)),
        ("account", text(&form.account)),
        ("currency", text(&form.currency)),
        ("moneyIn", QVariant::from(&form.money_in)),
        ("total", text(&form.total)),
        ("totalFixed", QVariant::from(&form.total_fixed)),
        ("otherParty", text(&form.other_party)),
        ("deliveredName", text(&form.delivered_name)),
        ("purpose", text(&form.purpose)),
        ("date", text(&form.date)),
        ("note", text(&form.note)),
        ("tags", tags_object(&form.tags)),
        ("bills", bills_object(&form.bills)),
        (
            "parts",
            list(form.parts.iter().map(|part| {
                map([
                    ("id", text(&part.id)),
                    ("category", text(&part.category)),
                    ("amount", text(&part.amount)),
                    ("currency", text(&part.currency)),
                    ("foreignAmount", text(&part.foreign_amount)),
                    ("note", text(&part.note)),
                    ("tags", tags_object(&part.tags)),
                ])
            })),
        ),
        (
            "fixed",
            list(form.fixed.iter().map(|part| {
                map([
                    ("name", text(&part.name)),
                    ("amount", text(&part.amount)),
                    ("incoming", QVariant::from(&part.incoming)),
                ])
            })),
        ),
    ])
}

/// A transaction as the page reads it (`details`).
fn form_object(form: &EntryForm) -> QVariant {
    map([
        ("id", text(&form.id)),
        ("kind", text(form.kind)),
        ("account", text(&form.account)),
        ("moneyIn", QVariant::from(&form.money_in)),
        ("amount", text(&form.amount)),
        ("otherParty", text(&form.other_party)),
        ("category", text(&form.category)),
        ("otherAccount", text(&form.other_account)),
        ("date", text(&form.date)),
        ("note", text(&form.note)),
        ("tags", tags_object(&form.tags)),
        ("partTags", tags_object(&form.part_tags)),
        ("imported", QVariant::from(&form.imported)),
        ("deliveredName", text(&form.delivered_name)),
        ("purpose", text(&form.purpose)),
        ("bills", bills_object(&form.bills)),
        ("locked", QVariant::from(&form.locked)),
    ])
}

/// A bill's link as the user knows it (B-267); in the tests, as stored,
/// so they never read the user's own settings.
fn shown_link(link: &str) -> String {
    if cfg!(test) {
        link.to_owned()
    } else {
        crate::receipt_moves::shown(std::path::Path::new(link))
    }
}

/// What removing a transaction takes with it, as the page reads it
/// (`removalNotice`).
fn notice_object(notice: &RemovalNotice) -> QVariant {
    map([
        ("holdsOriginal", QVariant::from(&notice.holds_original)),
        ("undo", text(notice.undo)),
        (
            "undoDays",
            QVariant::from(&i32::try_from(notice.undo_days).unwrap_or(i32::MAX)),
        ),
    ])
}

/// The columns the user chose for the register of the account with
/// `account_id`; the default ones if none were.
fn columns_of(account_id: &str) -> Columns {
    Columns::read(&Settings::user().register_columns(account_id))
}

/// Every column with whether `columns` shows it and whether it is always
/// shown, as the page reads them by name.
fn column_choices_object(columns: Columns) -> QVariant {
    list(Column::ALL.into_iter().map(|column| {
        map([
            ("key", text(column.key())),
            ("shown", QVariant::from(&columns.shows(column))),
            ("fixed", QVariant::from(&column.fixed())),
        ])
    }))
}

/// A text field of a form, empty if missing.
pub(crate) fn field(map: &QMap<QMapPair_QString_QVariant>, key: &str) -> String {
    map.get(&QString::from(key))
        .and_then(|value| value.value::<QString>())
        .map(|value| value.to_string())
        .unwrap_or_default()
}

/// A yes-or-no field of a form, no if missing.
pub(crate) fn flag(map: &QMap<QMapPair_QString_QVariant>, key: &str) -> bool {
    map.get(&QString::from(key))
        .and_then(|value| value.value::<bool>())
        .unwrap_or(false)
}

fn parts_error_text(book: &Book, error: &PartsError) -> ErrorText {
    parts_entry::error_text(book, error, &app_locale())
}

/// Changes the open book, turning an error into what the UI shows.
fn change(
    account_id: &str,
    f: impl FnOnce(&mut Book) -> Result<(), EntryError>,
) -> Result<(), ErrorText> {
    session::with_book_mut(|book| f(book).map_err(|error| error_text(book, account_id, &error)))
        .unwrap_or_else(|| Err(ErrorText::plain("input.no-such-entry")))
}

fn error_text(book: &Book, account_id: &str, error: &EntryError) -> ErrorText {
    transaction_entry::error_text(book, account_id, error, &app_locale())
}

/// Where `id` is among `ids`, counted from 0, or -1 when it isn't (or the
/// list is longer than QML can count).
fn position_of<'a>(mut ids: impl Iterator<Item = &'a str>, id: &str) -> i32 {
    ids.position(|candidate| !id.is_empty() && candidate == id)
        .and_then(|row| i32::try_from(row).ok())
        .unwrap_or(-1)
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_row_is_found_by_its_transaction() {
        let ids = ["t-1", "t-2", "t-3"];
        assert_eq!(super::position_of(ids.into_iter(), "t-2"), 1);
        assert_eq!(super::position_of(ids.into_iter(), "t-9"), -1);
        assert_eq!(super::position_of(ids.into_iter(), ""), -1);
    }

    use super::{
        column_choices_object, form_object, looks_monthly_object, move_object, notice_object,
        offer_object, partner_object, parts_form_object, read_tags, suggestion_object,
        tag_choices_object,
    };
    use crate::monthly_moves::{LooksMonthly, MoveText, OfferText};
    use crate::parts_entry::{PartForm, PartsForm};
    use crate::register::Shown;
    use crate::register_columns::{Column, Columns};
    use crate::tags::{TagChoice, TagText};
    use crate::transaction_entry::{BillText, EntryForm, RemovalNotice};
    use crate::transfer_prompt::{PartnerText, SideText, SuggestionText};
    use crate::variant::read_back::{elements, flag_of, keys, number_of, text_of};

    fn exactly(text: &str) -> Shown {
        Shown {
            text: text.into(),
            exact: text.into(),
        }
    }

    /// The box in `TransferPrompt.qml`, `MonthlyMovesDialog.qml` and
    /// `JoinAllDialog.qml` read these by name (AGENTS.md §9.4, US6.3).
    #[test]
    fn the_monthly_move_screens_read_back_every_field() {
        let offer = offer_object(&OfferText {
            amount: exactly("100,00 €"),
            from: "Checking account".into(),
            to: "Savings".into(),
            day: 1,
            party: "Standing order".into(),
        });
        assert_eq!(
            keys(&offer),
            ["amount", "day", "exactAmount", "from", "party", "to"]
        );
        assert_eq!(text_of(&offer, "exactAmount"), "100,00 €");
        assert_eq!(text_of(&offer, "from"), "Checking account");
        assert_eq!(number_of(&offer, "day"), 1);

        let moved = move_object(&MoveText {
            id: "m1".into(),
            from: "Checking account".into(),
            to: "Savings".into(),
            amount: exactly("100,00 €"),
            day: 31,
            party: String::new(),
            last_joined: "01.10.2026".into(),
        });
        assert_eq!(
            keys(&moved),
            [
                "amount",
                "day",
                "exactAmount",
                "from",
                "id",
                "lastJoined",
                "party",
                "to"
            ]
        );
        assert_eq!(text_of(&moved, "id"), "m1");
        assert_eq!(text_of(&moved, "lastJoined"), "01.10.2026");
        assert_eq!(text_of(&moved, "party"), "");
        assert_eq!(number_of(&moved, "day"), 31);

        let looks = looks_monthly_object(&LooksMonthly {
            amount: exactly("100,00 €"),
            from: "Checking account".into(),
            to: "Savings".into(),
            day: 1,
            party: "Standing order".into(),
            months: 3,
        });
        assert_eq!(
            keys(&looks),
            [
                "amount",
                "day",
                "exactAmount",
                "from",
                "months",
                "party",
                "to"
            ]
        );
        assert_eq!(number_of(&looks, "months"), 3);
        assert_eq!(text_of(&looks, "to"), "Savings");
    }

    /// The Columns menu reads these by name: the key, whether the column is
    /// shown and whether it is always shown (US1.19).
    #[test]
    fn the_columns_menu_reads_back_every_column_with_its_state() {
        let chosen = Columns::default()
            .with(Column::Purpose, true)
            .with(Column::Category, false);
        let choices = elements(&column_choices_object(chosen)).expect("an array");
        let keys_in_order: Vec<String> = choices
            .iter()
            .map(|choice| text_of(choice, "key"))
            .collect();
        let expected: Vec<&str> = Column::ALL.into_iter().map(Column::key).collect();
        assert_eq!(keys_in_order, expected);
        for (choice, column) in choices.iter().zip(Column::ALL) {
            assert_eq!(keys(choice), ["fixed", "key", "shown"]);
            assert_eq!(flag_of(choice, "fixed"), column.fixed());
            assert_eq!(
                flag_of(choice, "shown"),
                chosen.shows(column),
                "{}",
                column.key()
            );
        }
    }

    /// The pages read these by name (AGENTS.md §9.4): `deliveredName` next
    /// to the payee (D-375), and the notice before a removal.
    #[test]
    fn the_transaction_page_reads_back_what_was_delivered_and_the_removal_notice() {
        let form = form_object(&EntryForm {
            id: "id".into(),
            kind: "simple",
            account: "account".into(),
            money_in: false,
            amount: "53,20".into(),
            other_party: "Corner Grocery".into(),
            category: String::new(),
            other_account: String::new(),
            date: "2026-10-08".into(),
            note: "Bought for the picnic".into(),
            tags: vec![
                TagText {
                    id: "tag-1".into(),
                    name: "Holiday".into(),
                    rule: None,
                },
                TagText {
                    id: "tag-3".into(),
                    name: "Monthly".into(),
                    rule: Some("Rent".into()),
                },
            ],
            part_tags: vec![TagText {
                id: "tag-2".into(),
                name: "Tax".into(),
                rule: None,
            }],
            imported: true,
            delivered_name: "CORNER GROCERY".into(),
            purpose: "Card payment 07.10.2026\nThank you".into(),
            bills: vec![BillText {
                link: "/home/sam/Bills/RE 0042#1.pdf".into(),
                name: "Invoice RE-0042".into(),
                url: "file:///home/sam/Bills/RE%200042%231.pdf".into(),
                missing: true,
                folder_url: "file:///home/sam/Bills".into(),
            }],
            locked: true,
        });
        assert_eq!(text_of(&form, "otherParty"), "Corner Grocery");
        assert!(flag_of(&form, "locked"));
        assert_eq!(text_of(&form, "deliveredName"), "CORNER GROCERY");
        // The bank's purpose, read-only under the name (#1524, D-1019).
        assert_eq!(
            text_of(&form, "purpose"),
            "Card payment 07.10.2026\nThank you"
        );
        assert_eq!(text_of(&form, "note"), "Bought for the picnic");
        assert!(flag_of(&form, "imported"));
        assert_eq!(keys(&form).len(), 17);
        // The bills as TransactionPage.qml reads them (D-739).
        let bills =
            elements(&crate::variant::read_back::object_of(&form, "bills")).expect("a list");
        assert_eq!(
            keys(&bills[0]),
            ["folderUrl", "link", "missing", "name", "shownLink", "url"]
        );
        assert_eq!(text_of(&bills[0], "folderUrl"), "file:///home/sam/Bills");
        assert_eq!(
            text_of(&bills[0], "shownLink"),
            "/home/sam/Bills/RE 0042#1.pdf"
        );
        assert_eq!(text_of(&bills[0], "name"), "Invoice RE-0042");
        assert_eq!(
            text_of(&bills[0], "url"),
            "file:///home/sam/Bills/RE%200042%231.pdf"
        );
        assert!(flag_of(&bills[0], "missing"));
        // The tags as TagField.qml reads them (D-712), and back as the form
        // gives them.
        let tags = elements(&crate::variant::read_back::object_of(&form, "tags")).expect("a list");
        assert_eq!(keys(&tags[0]), ["byRule", "id", "name", "rule"]);
        assert_eq!(text_of(&tags[0], "name"), "Holiday");
        assert!(!flag_of(&tags[0], "byRule"));
        // Which Rule added a tag (D-827).
        assert!(flag_of(&tags[1], "byRule"));
        assert_eq!(text_of(&tags[1], "rule"), "Rent");
        let part_tags =
            elements(&crate::variant::read_back::object_of(&form, "partTags")).expect("a list");
        assert_eq!(text_of(&part_tags[0], "id"), "tag-2");
        assert_eq!(
            read_tags(&crate::variant::read_back::object_of(&form, "tags")),
            [
                ("tag-1".to_owned(), "Holiday".to_owned()),
                ("tag-3".to_owned(), "Monthly".to_owned())
            ]
        );
        let choices = elements(&tag_choices_object(&[TagChoice {
            tag: TagText {
                id: "tag-1".into(),
                name: "Holiday".into(),
                rule: None,
            },
            transactions: 2,
            parts: 3,
        }]))
        .expect("a list");
        assert_eq!(keys(&choices[0]), ["id", "name", "parts", "transactions"]);
        assert_eq!(number_of(&choices[0], "parts"), 3);
        let notice = notice_object(&RemovalNotice {
            holds_original: true,
            undo: "days",
            undo_days: 30,
        });
        assert!(flag_of(&notice, "holdsOriginal"));
        assert_eq!(text_of(&notice, "undo"), "days");
        assert_eq!(number_of(&notice, "undoDays"), 30);
        assert_eq!(keys(&notice), ["holdsOriginal", "undo", "undoDays"]);

        // PartsPage.qml reads back deliveredName, purpose, note, tags, bills,
        // and each part's note (D-1015).
        let parts_form = parts_form_object(&PartsForm {
            id: "id".into(),
            account: "account".into(),
            currency: "EUR".into(),
            money_in: false,
            total: "53,20".into(),
            total_fixed: true,
            other_party: "Corner Grocery".into(),
            delivered_name: "CORNER GROCERY".into(),
            purpose: "Card payment 42".into(),
            date: "2026-10-08".into(),
            note: "Weekly shopping".into(),
            tags: vec![TagText {
                id: "tag-1".into(),
                name: "Holiday".into(),
                rule: None,
            }],
            bills: vec![BillText {
                link: "/home/sam/Bills/RE 0042#1.pdf".into(),
                name: "Invoice RE-0042".into(),
                url: "file:///home/sam/Bills/RE%200042%231.pdf".into(),
                missing: false,
                folder_url: "file:///home/sam/Bills".into(),
            }],
            parts: vec![PartForm {
                id: "s1".into(),
                category: "c1".into(),
                amount: "40,00".into(),
                currency: String::new(),
                foreign_amount: String::new(),
                note: "Produce".into(),
                tags: vec![],
            }],
            fixed: vec![],
        });
        assert_eq!(text_of(&parts_form, "deliveredName"), "CORNER GROCERY");
        assert_eq!(text_of(&parts_form, "purpose"), "Card payment 42");
        assert_eq!(text_of(&parts_form, "note"), "Weekly shopping");
        let part_list =
            elements(&crate::variant::read_back::object_of(&parts_form, "parts")).expect("parts");
        assert_eq!(text_of(&part_list[0], "note"), "Produce");
        let parts_bills =
            elements(&crate::variant::read_back::object_of(&parts_form, "bills")).expect("bills");
        assert_eq!(text_of(&parts_bills[0], "name"), "Invoice RE-0042");
    }

    fn side(id: &str, category: &str, sorted_by: &'static str) -> SideText {
        SideText {
            id: id.into(),
            account: "Checking account".into(),
            date: "2026-10-05".into(),
            other_party: "My savings".into(),
            category: category.into(),
            sorted_by,
            rule: if sorted_by == "rule" {
                "Standing order".into()
            } else {
                String::new()
            },
            moves_note: sorted_by == "hand",
        }
    }

    fn transfer() -> SuggestionText {
        SuggestionText {
            outgoing: side("out", "Savings plan", "rule"),
            incoming: side("in", "", ""),
            amount: Shown {
                text: "100,00 €".into(),
                exact: "100,00 €".into(),
            },
            business_days: 1,
        }
    }

    /// `TransferPrompt.qml` reads these by name (AGENTS.md §9.4), and since
    /// US3.3 the category that goes and who sorted it (D-692).
    #[test]
    fn the_transfer_prompt_reads_back_both_sides_and_their_categories() {
        let found = suggestion_object(&transfer());
        assert_eq!(
            keys(&found),
            [
                "amount",
                "businessDays",
                "exactAmount",
                "incoming",
                "outgoing"
            ]
        );
        assert_eq!(text_of(&found, "amount"), "100,00 €");
        assert_eq!(number_of(&found, "businessDays"), 1);
        let outgoing = crate::variant::read_back::object_of(&found, "outgoing");
        assert_eq!(
            keys(&outgoing),
            [
                "account",
                "category",
                "date",
                "id",
                "movesNote",
                "otherParty",
                "rule",
                "sortedBy"
            ]
        );
        assert_eq!(text_of(&outgoing, "id"), "out");
        assert_eq!(text_of(&outgoing, "category"), "Savings plan");
        assert_eq!(text_of(&outgoing, "sortedBy"), "rule");
        assert_eq!(text_of(&outgoing, "rule"), "Standing order");
        assert!(!flag_of(&outgoing, "movesNote"));
        let incoming = crate::variant::read_back::object_of(&found, "incoming");
        assert_eq!(text_of(&incoming, "sortedBy"), "");
        assert_eq!(text_of(&incoming, "category"), "");
    }

    /// The picker lists these, and hands each to the prompt (D-692).
    #[test]
    fn the_transfer_picker_reads_back_each_partner() {
        let partner = partner_object(&PartnerText {
            transfer: SuggestionText {
                incoming: side("in", "Other income", "hand"),
                ..transfer()
            },
            partner_is_incoming: true,
            likely: false,
        });
        assert_eq!(
            keys(&partner),
            [
                "amount",
                "businessDays",
                "exactAmount",
                "incoming",
                "likely",
                "outgoing",
                "partnerIsIncoming"
            ]
        );
        assert!(flag_of(&partner, "partnerIsIncoming"));
        assert!(!flag_of(&partner, "likely"));
        let incoming = crate::variant::read_back::object_of(&partner, "incoming");
        assert_eq!(text_of(&incoming, "sortedBy"), "hand");
        assert!(flag_of(&incoming, "movesNote"));
    }

    /// The account page must not read the account while it is still being
    /// made: a list filled before it has a size makes a row for every
    /// transaction (D-156). The test reads the QML as text, like
    /// `plain_text_audit.rs`.
    #[test]
    fn the_register_page_reads_the_account_only_when_its_list_has_a_size() {
        let page = include_str!("../qml/RegisterPage.qml");
        let reads: Vec<&str> = page
            .lines()
            .map(str::trim)
            .filter(|line| line.contains("register.show("))
            .collect();
        assert_eq!(
            reads,
            [
                "register.show(accountId);",
                "onVisibleChanged: if (visible && page.loaded) { page.register.show(page.accountId); }",
            ],
            "the account is read in `load()`, or again once it was loaded"
        );
        // `load()` is what the list's size, and a timer, call; the size
        // only once the page is made (`Qt.callLater`), when the list is
        // inside the page's scroll view: before, the scroll view took the
        // height of every line and the list made them all (M6-B227).
        assert!(page.contains("model: page.loaded ? page.register : null"));
        assert!(page.contains(
            "onHeightChanged: {\n            if (height > 0) {\n                Qt.callLater(page.load);"
        ));
        assert!(!page.contains("\n            load();"));
        assert!(page.contains("onTriggered: page.load()"));
    }
}
