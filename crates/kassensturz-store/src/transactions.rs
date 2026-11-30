// SPDX-FileCopyrightText: 2026 KassenSturz contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Transactions and their parts in a book: adding, changing, removing and
//! reading them, an account's register and balance, and converting amounts
//! for parts in another currency (D-017, D-043, D-067, D-083).

use std::collections::{HashMap, HashSet};

use kassensturz_core::{
    Account, AccountId, Attachment, CurrencyCode, Date, DatedRate, DatedRateId, ForeignAmount,
    ImportedDetails, MAX_TAGS_ON_PART, MAX_TAGS_ON_TRANSACTION, Money, OriginalAmount, PartStatus,
    RuleId, Split, SplitId, TagId, Transaction, TransactionId,
};
use rusqlite::{Connection, OptionalExtension, params};

use crate::cached::Cached;
use crate::error::{Corruption, StoreError};
use crate::originals::{keeping_originals, unlocked};
use crate::{
    Action, Book, RateRow, currency_from_text, date_from_text, date_to_text, source_to_text,
};

/// One line of an account's register: a transaction as seen from that
/// account.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RegisterEntry {
    /// The transaction.
    pub transaction: TransactionId,
    /// The date the account shows it with: its part's own date, e.g. the
    /// day this account's bank booked one side of a Transfer, otherwise the
    /// transaction's booking date (D-108).
    pub booking_date: Date,
    /// Who the money came from or went to: its part's own payee, otherwise
    /// the transaction's (D-108).
    pub payee: Option<String>,
    /// What it did to this account, in the account's currency: positive
    /// amounts came in, negative ones went out.
    pub amount: Money,
}

/// The note of a transaction and an outline of each of its parts: what an
/// account's register shows besides [`RegisterEntry`], read without making
/// whole transactions (D-387).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TransactionOutline {
    /// The transaction's note, if it has one that isn't empty.
    pub note: Option<String>,
    /// Its parts, in their order.
    pub parts: Vec<PartOutline>,
    /// Every tag it carries, on the whole or on a part: the whole
    /// transaction's first, in the user's order, then each part's own in
    /// the parts' order, each tag once (D-712, D-713). A register line is
    /// found by any of them (Q-493).
    pub tags: Vec<TagId>,
}

/// One part of a [`TransactionOutline`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PartOutline {
    /// The account or category it is booked to, if any.
    pub account: Option<AccountId>,
    /// Whether it is in another currency than its transaction (D-043).
    pub foreign: bool,
    /// The part's own note, as stored.
    pub note: Option<String>,
}

/// One part booked to an account, with what a bank or file delivered for
/// it, e.g. for comparing a statement's entries with what the account
/// already holds (D-030, D-092).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AccountPart {
    /// The transaction it belongs to.
    pub transaction: TransactionId,
    /// The part.
    pub split: SplitId,
    /// The date the account shows it with: the part's own date, otherwise
    /// the transaction's booking date (D-108).
    pub booking_date: Date,
    /// What it does to the account, in the account's currency: positive
    /// amounts came in, negative ones went out.
    pub amount: Money,
    /// The amount it had in a withdrawn currency before it was converted
    /// into `amount`'s, if it was (D-104), e.g. as an entry of a statement
    /// in German marks.
    pub original: Option<Money>,
    /// What a bank or file delivered for it, if it came from one (D-067).
    pub imported: Option<ImportedDetails>,
}

impl AccountPart {
    /// The day the bank booked it, as the bank delivered it, or for a part
    /// typed in by hand, its [`AccountPart::booking_date`]. This is the day
    /// a bank's balance counts it from (D-029).
    pub fn bank_date(&self) -> Date {
        self.imported
            .as_ref()
            .and_then(|imported| imported.booking_date)
            .unwrap_or(self.booking_date)
    }
}

impl Book {
    /// Adds a transaction.
    ///
    /// Its currency must be in use in this book. Every part with an account
    /// must be booked to an existing account in the part's currency: the
    /// transaction's, or for a part in another currency, that of its foreign
    /// amount (D-043). A part's original amount, from before it was
    /// converted out of a withdrawn currency, must be in a currency in use in
    /// this book too (D-104). A closed account takes no new transactions
    /// (D-081). Neither the transaction's ID nor its parts' may be in use
    /// already. Not every part may be booked to one and the same account
    /// or category, since then no money moves ([`StoreError::NothingMoves`],
    /// B-270), and not every part may be zero unless a bank delivered it
    /// ([`StoreError::ZeroAmount`]), except while a new book is filled
    /// ([`Book::fill_new`]).
    pub fn add_transaction(&mut self, transaction: &Transaction) -> Result<(), StoreError> {
        let accounts = self.check_transaction(transaction)?;
        self.check_typed_payees(transaction, None)?;
        let exists: Option<i64> = self
            .conn
            .query_row_cached(
                "SELECT 1 FROM transactions WHERE id = ?1",
                [transaction.id().to_bytes()],
                |row| row.get(0),
            )
            .optional()?;
        if exists.is_some() {
            return Err(StoreError::TransactionIdInUse(transaction.id()));
        }
        for split in transaction.splits() {
            if let Some(account) = split.account.and_then(|id| accounts.get(&id))
                && account.closed
            {
                return Err(StoreError::AccountClosed(account.id));
            }
        }
        self.as_one_action(Action::AddTransaction, |book| {
            book.conn.execute_cached(
                "INSERT INTO transactions (id, booking_date, payee, currency, note, entered_on)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    transaction.id().to_bytes(),
                    date_to_text(transaction.booking_date())?,
                    transaction.payee(),
                    transaction.currency().as_str(),
                    transaction.note(),
                    transaction.entered_on().map(date_to_text).transpose()?,
                ],
            )?;
            insert_splits(&book.conn, transaction)?;
            insert_transaction_tags(&book.conn, transaction)?;
            insert_attachments(&book.conn, transaction)
        })
    }

    /// Replaces the transaction with `transaction`'s ID by `transaction`:
    /// its date, payee and parts, which can be added, removed, resized or
    /// given other categories, after the fact (D-017). The changed
    /// transaction is checked as in [`Book::add_transaction`].
    ///
    /// Three things can't change. A part delivered by a bank or file keeps
    /// its account, its amount in that account's currency and what was
    /// delivered with it (D-067), so the transaction keeps adding up to what
    /// the bank said; otherwise the change fails with
    /// [`StoreError::ImportedSplitChanged`]. A part converted from a
    /// withdrawn currency keeps its original amount, its rate and the amount
    /// it was converted into (D-104), so the original amount is never lost
    /// (AGENTS.md §5); only its account may change, and no other part can
    /// get one ([`StoreError::OriginalChanged`]). And the total booked to a
    /// closed account stays the same ([`StoreError::AccountClosed`]), so no
    /// money appears in or vanishes from it.
    ///
    /// A part a Rule booked stays marked as booked by that Rule (D-088) as
    /// long as the transaction keeps what a Rule decides: its parts, their
    /// categories and its payee. A new note, date or amount doesn't make it
    /// sorted by hand; another category or payee, or a part added or
    /// removed, takes the mark away (D-031, D-707).
    pub fn update_transaction(&mut self, transaction: &Transaction) -> Result<(), StoreError> {
        let stored = self.transaction(transaction.id())?;
        let kept_marks = self.kept_rule_marks(&stored, transaction)?;
        let accounts = self.check_transaction(transaction)?;
        self.check_typed_payees(transaction, Some(&stored))?;
        check_imported_unchanged(&stored, transaction)?;
        check_originals_unchanged(&stored, transaction)?;
        let before = account_totals(&stored)?;
        let after = account_totals(transaction)?;
        let touched = stored
            .splits()
            .iter()
            .chain(transaction.splits())
            .filter_map(|split| split.account);
        for id in touched {
            let closed = match accounts.get(&id) {
                Some(account) => account.closed,
                None => self.account(id)?.closed,
            };
            let total = |totals: &HashMap<AccountId, Money>| {
                totals.get(&id).map_or(0, |amount| amount.minor_units())
            };
            if closed && total(&before) != total(&after) {
                return Err(StoreError::AccountClosed(id));
            }
        }
        let id = transaction.id().to_bytes();
        // The parts are deleted and written again, so the guard of the
        // originals is opened, and every original is checked to be back as
        // it was (D-375).
        self.as_one_action(Action::EditTransaction, |book| {
            keeping_originals(&book.conn, &[transaction.id()], || {
                book.conn.execute_cached(
                    "UPDATE transactions
                     SET booking_date = ?2, payee = ?3, currency = ?4, note = ?5, entered_on = ?6
                     WHERE id = ?1",
                    params![
                        id,
                        date_to_text(transaction.booking_date())?,
                        transaction.payee(),
                        transaction.currency().as_str(),
                        transaction.note(),
                        transaction.entered_on().map(date_to_text).transpose()?,
                    ],
                )?;
                // Their rates and imported details go with them, and come
                // back with the new parts. The history records only the
                // parts that really changed.
                book.conn
                    .execute_cached("DELETE FROM splits WHERE transaction_id = ?1", [id])?;
                insert_splits(&book.conn, transaction)?;
                for (split, rule) in &kept_marks {
                    book.conn.execute_cached(
                        "INSERT INTO split_rules (split_id, rule_id) VALUES (?1, ?2)",
                        params![split.to_bytes(), rule.map(RuleId::to_bytes)],
                    )?;
                }
                rewrite_transaction_tags(&book.conn, transaction)?;
                book.conn
                    .execute_cached("DELETE FROM attachments WHERE transaction_id = ?1", [id])?;
                insert_attachments(&book.conn, transaction)
            })
        })
    }

    /// The Rule marks of `stored`'s parts, each with its Rule's ID as stored
    /// (none if the Rule was removed since), if `changed` keeps what a Rule
    /// decides: the same parts with the same categories and accounts, and
    /// the same payee. None otherwise, so a transaction the user gave
    /// another category, another payee or other Parts is theirs (D-031,
    /// D-707).
    fn kept_rule_marks(
        &self,
        stored: &Transaction,
        changed: &Transaction,
    ) -> Result<Vec<(SplitId, Option<RuleId>)>, StoreError> {
        let same_parts = stored.payee() == changed.payee()
            && stored.splits().len() == changed.splits().len()
            && stored.splits().iter().all(|part| {
                changed
                    .splits()
                    .iter()
                    .any(|other| other.id == part.id && other.account == part.account)
            });
        if !same_parts {
            return Ok(Vec::new());
        }
        let mut statement = self.conn.prepare_cached(
            "SELECT m.split_id, m.rule_id
             FROM split_rules AS m JOIN splits AS s ON s.id = m.split_id
             WHERE s.transaction_id = ?1",
        )?;
        let marks = statement
            .query_map([stored.id().to_bytes()], |row| {
                Ok((
                    SplitId::from_bytes(row.get(0)?),
                    row.get::<_, Option<[u8; 16]>>(1)?.map(RuleId::from_bytes),
                ))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(marks)
    }

    /// Removes a transaction with all its parts, also one delivered by a
    /// bank or file. The total of a closed account can't change, so a
    /// transaction that books money to one stays ([`StoreError::AccountClosed`]).
    ///
    /// It reads only what this needs, so a damaged transaction can be
    /// removed too.
    pub fn remove_transaction(&mut self, id: TransactionId) -> Result<(), StoreError> {
        // What the transaction books to each closed account, in the
        // account's currency, added up in 128 bits.
        let mut statement = self.conn.prepare_cached(
            "SELECT s.account_id, coalesce(s.foreign_amount, s.amount)
             FROM splits AS s JOIN accounts AS a ON a.id = s.account_id
             WHERE s.transaction_id = ?1 AND a.closed = 1
             ORDER BY s.position",
        )?;
        let rows = statement
            .query_map([id.to_bytes()], |row| {
                Ok((AccountId::from_bytes(row.get(0)?), row.get::<_, i64>(1)?))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        drop(statement);
        let mut totals: Vec<(AccountId, i128)> = Vec::new();
        for (account, amount) in rows {
            match totals.iter_mut().find(|(id, _)| *id == account) {
                Some((_, total)) => *total += i128::from(amount),
                None => totals.push((account, i128::from(amount))),
            }
        }
        if let Some(&(account, _)) = totals.iter().find(|(_, total)| *total != 0) {
            return Err(StoreError::AccountClosed(account));
        }
        // Its parts, their rates and imported details go with it, and come
        // back with it when the removal is undone.
        // The user removes it, so what its bank or file delivered may go
        // too (D-375); the UI said so first.
        self.as_one_action(Action::RemoveTransaction, |book| {
            let removed = unlocked(&book.conn, || {
                Ok(book
                    .conn
                    .execute_cached("DELETE FROM transactions WHERE id = ?1", [id.to_bytes()])?)
            })?;
            if removed == 1 {
                Ok(())
            } else {
                Err(StoreError::UnknownTransaction(id))
            }
        })
    }

    /// Whether the user locked the transaction with this ID (D-1018).
    pub fn transaction_locked(&self, id: TransactionId) -> Result<bool, StoreError> {
        let locked: Option<i64> = self
            .conn
            .query_row_cached(
                "SELECT locked FROM transactions WHERE id = ?1",
                [id.to_bytes()],
                |row| row.get(0),
            )
            .optional()?;
        match locked {
            Some(locked) => Ok(locked == 1),
            None => Err(StoreError::UnknownTransaction(id)),
        }
    }

    /// The transactions the user locked (D-1018): no Rule and no change the
    /// AI prepares changes them.
    pub fn locked_transactions(&self) -> Result<HashSet<TransactionId>, StoreError> {
        let mut statement = self
            .conn
            .prepare_cached("SELECT id FROM transactions WHERE locked = 1")?;
        let ids = statement
            .query_map([], |row| Ok(TransactionId::from_bytes(row.get(0)?)))?
            .collect::<Result<_, _>>()?;
        Ok(ids)
    }

    /// Locks the transaction with this ID, or unlocks it, as one user action
    /// that one undo takes back (D-1018). A locked transaction is left alone
    /// by every Rule run and refused in every change the AI prepares; the
    /// user can still change or remove it by hand. Returns whether anything
    /// changed: locking a locked transaction again adds nothing to the
    /// history.
    pub fn set_transaction_locked(
        &mut self,
        id: TransactionId,
        locked: bool,
    ) -> Result<bool, StoreError> {
        if self.transaction_locked(id)? == locked {
            return Ok(false);
        }
        let action = if locked {
            Action::LockTransaction
        } else {
            Action::UnlockTransaction
        };
        self.as_one_action(action, |book| {
            book.conn.execute_cached(
                "UPDATE transactions SET locked = ?2 WHERE id = ?1",
                params![id.to_bytes(), i64::from(locked)],
            )?;
            Ok::<_, StoreError>(())
        })?;
        Ok(true)
    }

    /// The transaction with this ID. It's checked again on the way out, so a
    /// transaction that doesn't balance, or a part that isn't in its
    /// account's currency, is reported, never returned.
    pub fn transaction(&self, id: TransactionId) -> Result<Transaction, StoreError> {
        let row: Option<TransactionRow> = self
            .conn
            .query_row_cached(
                "SELECT booking_date, payee, currency, note, entered_on FROM transactions
                 WHERE id = ?1",
                [id.to_bytes()],
                |row| TransactionRow::read(row, 0),
            )
            .optional()?;
        let header = row.ok_or(StoreError::UnknownTransaction(id))?;

        let mut statement = self.conn.prepare_cached(&format!(
            "SELECT {SPLIT_COLUMNS}, {IMPORTED_COLUMNS} {SPLIT_TABLES}
             WHERE s.transaction_id = ?1 ORDER BY s.position"
        ))?;
        let mut rows = statement
            .query_map([id.to_bytes()], SplitRow::read)?
            .collect::<Result<Vec<_>, _>>()?;
        let mut tags = self.split_tags("WHERE s.transaction_id = ?1", params![id.to_bytes()])?;
        for row in &mut rows {
            row.tags = tags.remove(&row.id).unwrap_or_default();
        }
        let attachments = self
            .attachments("WHERE a.transaction_id = ?1", params![id.to_bytes()])?
            .remove(&id.to_bytes())
            .unwrap_or_default();
        let entry_tags = self
            .transaction_tags("WHERE g.transaction_id = ?1", params![id.to_bytes()])?
            .remove(&id.to_bytes())
            .unwrap_or_default();
        assemble(id, header, attachments, rows, |account| {
            let currency: Option<String> = self
                .conn
                .query_row_cached(
                    "SELECT currency FROM accounts WHERE id = ?1",
                    [account.to_bytes()],
                    |row| row.get(0),
                )
                .optional()?;
            currency.as_deref().map(currency_from_text).transpose()
        })
        .map(|transaction| transaction.with_tags(entry_tags))
    }

    /// Every transaction in the book, sorted by booking date and then by ID,
    /// each checked as [`Book::transaction`] checks it. Reads the book once,
    /// e.g. for the complete export (D-029).
    pub fn transactions(&self) -> Result<Vec<Transaction>, StoreError> {
        self.transactions_where("", params![])
    }

    /// The transactions booked from `first` to `last`, both days included,
    /// sorted and checked as [`Book::transactions`] does, e.g. for one
    /// month's overview. A Transfer counts by its booking date, not by the
    /// days its sides show (D-108).
    pub fn transactions_between(
        &self,
        first: Date,
        last: Date,
    ) -> Result<Vec<Transaction>, StoreError> {
        self.transactions_where(
            "WHERE t.booking_date BETWEEN ?1 AND ?2",
            params![date_to_text(first)?, date_to_text(last)?],
        )
    }

    /// The transactions booked from `first` to `last`, plus those with a
    /// part that shows a date of its own in that range, sorted and checked
    /// as [`Book::transactions`] does. A Transfer whose sides show other
    /// days than its booking date is read when any side falls in the range,
    /// for a list that shows each account's own date (D-108, B-348).
    pub fn transactions_with_a_date_between(
        &self,
        first: Date,
        last: Date,
    ) -> Result<Vec<Transaction>, StoreError> {
        self.transactions_where(
            "WHERE t.booking_date BETWEEN ?1 AND ?2 OR t.id IN \
             (SELECT transaction_id FROM splits WHERE own_date BETWEEN ?1 AND ?2)",
            params![date_to_text(first)?, date_to_text(last)?],
        )
    }

    /// The transactions with a part booked to `account`, sorted and checked
    /// as [`Book::transactions`] does. They are read in a few queries instead
    /// of one by one, so a register with thousands of lines opens quickly.
    pub fn transactions_of(&self, account: AccountId) -> Result<Vec<Transaction>, StoreError> {
        self.transactions_where(
            "WHERE t.id IN (SELECT transaction_id FROM splits WHERE account_id = ?1)",
            params![account.to_bytes()],
        )
    }

    /// The earliest and the latest booking date in the book, or `None` in a
    /// book without transactions.
    pub fn booking_date_range(&self) -> Result<Option<(Date, Date)>, StoreError> {
        let range: (Option<String>, Option<String>) = self.conn.query_row_cached(
            "SELECT min(booking_date), max(booking_date) FROM transactions",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?;
        match range {
            (Some(first), Some(last)) => {
                Ok(Some((date_from_text(&first)?, date_from_text(&last)?)))
            }
            _ => Ok(None),
        }
    }

    /// The transactions `filter` (a `WHERE` clause over `transactions AS t`)
    /// keeps, with its `params`, sorted by booking date and then by ID.
    pub(crate) fn transactions_where(
        &self,
        filter: &str,
        params: &[&dyn rusqlite::ToSql],
    ) -> Result<Vec<Transaction>, StoreError> {
        let accounts: HashMap<AccountId, CurrencyCode> = self
            .all_accounts()?
            .into_iter()
            .map(|account| (account.id, account.currency))
            .collect();
        let mut statement = self.conn.prepare_cached(&format!(
            "SELECT {SPLIT_COLUMNS}, {IMPORTED_COLUMNS}, s.transaction_id {SPLIT_TABLES}
             JOIN transactions AS t ON t.id = s.transaction_id
             {filter}
             ORDER BY s.transaction_id, s.position"
        ))?;
        let mut parts: HashMap<[u8; 16], Vec<SplitRow>> = HashMap::new();
        let mut tags = self.split_tags(
            &format!("JOIN transactions AS t ON t.id = s.transaction_id {filter}"),
            params,
        )?;
        let mut attachments = self.attachments(
            &format!("JOIN transactions AS t ON t.id = a.transaction_id {filter}"),
            params,
        )?;
        let mut entry_tags = self.transaction_tags(
            &format!("JOIN transactions AS t ON t.id = g.transaction_id {filter}"),
            params,
        )?;
        let mut rows = statement.query(params)?;
        while let Some(row) = rows.next()? {
            let transaction: [u8; 16] = row.get(SPLIT_ROW_COLUMNS)?;
            let mut split = SplitRow::read(row)?;
            split.tags = tags.remove(&split.id).unwrap_or_default();
            parts.entry(transaction).or_default().push(split);
        }
        drop(rows);
        let mut statement = self.conn.prepare_cached(&format!(
            "SELECT t.id, t.booking_date, t.payee, t.currency, t.note, t.entered_on
             FROM transactions AS t
             {filter}
             ORDER BY t.booking_date, t.id"
        ))?;
        let rows = statement
            .query_map(params, |row| {
                Ok((row.get::<_, [u8; 16]>(0)?, TransactionRow::read(row, 1)?))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        rows.into_iter()
            .map(|(id, header)| {
                let own = parts.remove(&id).unwrap_or_default();
                let linked = attachments.remove(&id).unwrap_or_default();
                let tagged = entry_tags.remove(&id).unwrap_or_default();
                assemble(
                    TransactionId::from_bytes(id),
                    header,
                    linked,
                    own,
                    |account| Ok(accounts.get(&account).copied()),
                )
                .map(|transaction| transaction.with_tags(tagged))
            })
            .collect()
    }

    /// The transactions that keep a link to `link` among their attachments
    /// (D-132), such as a bill the receipt inbox filed (US7, #333): the
    /// receipt inbox checks with it that a bill isn't filed twice, and
    /// settles a move a crash left open by whether the book links it.
    pub fn transactions_linking(&self, link: &str) -> Result<Vec<TransactionId>, StoreError> {
        let mut statement = self.conn.prepare_cached(
            "SELECT DISTINCT transaction_id FROM attachments WHERE link = ?1
             ORDER BY transaction_id",
        )?;
        let ids = statement
            .query_map([link], |row| row.get::<_, [u8; 16]>(0))?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(ids.into_iter().map(TransactionId::from_bytes).collect())
    }

    /// Every link the book's transactions keep, once each (D-132): the
    /// receipt inbox tells by it which filed bills an Undo unlinked on a
    /// computer that has no journal of their moves (US7, #333).
    pub fn attachment_links(&self) -> Result<std::collections::BTreeSet<String>, StoreError> {
        let mut statement = self
            .conn
            .prepare_cached("SELECT DISTINCT link FROM attachments")?;
        let links = statement
            .query_map([], |row| row.get::<_, String>(0))?
            .collect::<Result<_, _>>()?;
        Ok(links)
    }

    /// The attachments of the transactions `filter` (a clause over
    /// `attachments AS a`) keeps, with its `params`, by transaction ID, each
    /// transaction's in the user's order.
    fn attachments(
        &self,
        filter: &str,
        params: &[&dyn rusqlite::ToSql],
    ) -> Result<HashMap<[u8; 16], Vec<Attachment>>, StoreError> {
        let mut statement = self.conn.prepare_cached(&format!(
            "SELECT a.transaction_id, a.link, a.title FROM attachments AS a
             {filter}
             ORDER BY a.transaction_id, a.position"
        ))?;
        let mut attachments: HashMap<[u8; 16], Vec<Attachment>> = HashMap::new();
        let mut rows = statement.query(params)?;
        while let Some(row) = rows.next()? {
            let transaction: [u8; 16] = row.get(0)?;
            attachments
                .entry(transaction)
                .or_default()
                .push(Attachment {
                    link: row.get(1)?,
                    title: row.get(2)?,
                });
        }
        Ok(attachments)
    }

    /// The tags on the whole of the transactions `filter` (a clause over
    /// `transaction_tags AS g`) keeps, with its `params`, by transaction ID,
    /// each transaction's in the user's order (D-712).
    fn transaction_tags(
        &self,
        filter: &str,
        params: &[&dyn rusqlite::ToSql],
    ) -> Result<HashMap<[u8; 16], Vec<TagId>>, StoreError> {
        let mut statement = self.conn.prepare_cached(&format!(
            "SELECT g.transaction_id, g.tag_id FROM transaction_tags AS g
             {filter}
             ORDER BY g.transaction_id, g.position"
        ))?;
        let mut tags: HashMap<[u8; 16], Vec<TagId>> = HashMap::new();
        let mut rows = statement.query(params)?;
        while let Some(row) = rows.next()? {
            let transaction: [u8; 16] = row.get(0)?;
            tags.entry(transaction)
                .or_default()
                .push(TagId::from_bytes(row.get(1)?));
        }
        Ok(tags)
    }

    /// The tags of the parts `filter` (a clause over `splits AS s`) keeps,
    /// with its `params`: each part's tags in the user's order.
    fn split_tags(
        &self,
        filter: &str,
        params: &[&dyn rusqlite::ToSql],
    ) -> Result<HashMap<SplitId, Vec<TagId>>, StoreError> {
        let mut statement = self.conn.prepare_cached(&format!(
            "SELECT s.id, g.tag_id FROM split_tags AS g
             JOIN splits AS s ON s.id = g.split_id
             {filter}
             ORDER BY g.split_id, g.position"
        ))?;
        let mut tags: HashMap<SplitId, Vec<TagId>> = HashMap::new();
        let mut rows = statement.query(params)?;
        while let Some(row) = rows.next()? {
            let split = SplitId::from_bytes(row.get(0)?);
            let tag = TagId::from_bytes(row.get(1)?);
            tags.entry(split).or_default().push(tag);
        }
        Ok(tags)
    }

    /// The note and an outline of every part of each transaction with a part
    /// booked to `account`, by transaction. One query reads them, without
    /// making and checking whole transactions as [`Book::transactions_of`]
    /// does, so an account's register with thousands of lines opens quickly
    /// (M6-B8, D-387). Unknown accounts have no transactions.
    pub fn transaction_outlines(
        &self,
        account: AccountId,
    ) -> Result<HashMap<TransactionId, TransactionOutline>, StoreError> {
        let mut statement = self.conn.prepare_cached(
            "SELECT s.transaction_id, t.note, s.account_id, s.foreign_amount IS NOT NULL, s.note
             FROM splits AS s JOIN transactions AS t ON t.id = s.transaction_id
             WHERE s.transaction_id IN (SELECT transaction_id FROM splits WHERE account_id = ?1)
             ORDER BY s.transaction_id, s.position",
        )?;
        let mut outlines: HashMap<TransactionId, TransactionOutline> = HashMap::new();
        let mut rows = statement.query([account.to_bytes()])?;
        while let Some(row) = rows.next()? {
            let transaction = TransactionId::from_bytes(row.get(0)?);
            let outline = outlines.entry(transaction).or_default();
            if outline.parts.is_empty() {
                // An empty note counts as none, as in a whole transaction.
                outline.note = row
                    .get::<_, Option<String>>(1)?
                    .filter(|note| !note.is_empty());
            }
            outline.parts.push(PartOutline {
                account: row
                    .get::<_, Option<[u8; 16]>>(2)?
                    .map(AccountId::from_bytes),
                foreign: row.get(3)?,
                note: row.get(4)?,
            });
        }
        drop(rows);
        // The tags on the whole, then those of the parts, each once.
        let mut statement = self.conn.prepare_cached(
            "SELECT transaction_id, tag_id, 0, 0, position FROM transaction_tags
             WHERE transaction_id IN (SELECT transaction_id FROM splits WHERE account_id = ?1)
             UNION ALL
             SELECT s.transaction_id, g.tag_id, 1, s.position, g.position
             FROM split_tags AS g JOIN splits AS s ON s.id = g.split_id
             WHERE s.transaction_id IN (SELECT transaction_id FROM splits WHERE account_id = ?1)
             ORDER BY 1, 3, 4, 5",
        )?;
        let mut rows = statement.query([account.to_bytes()])?;
        while let Some(row) = rows.next()? {
            let transaction = TransactionId::from_bytes(row.get(0)?);
            let tag = TagId::from_bytes(row.get(1)?);
            if let Some(outline) = outlines.get_mut(&transaction)
                && !outline.tags.contains(&tag)
            {
                outline.tags.push(tag);
            }
        }
        Ok(outlines)
    }

    /// The transactions that touch `account`, oldest first, each as seen from
    /// that account, in its currency, with the date and payee it shows them
    /// with (D-108).
    pub fn register(&self, account: AccountId) -> Result<Vec<RegisterEntry>, StoreError> {
        let account = self.account(account)?;
        let mut statement = self.conn.prepare_cached(
            "SELECT t.id, coalesce(s.own_date, t.booking_date), coalesce(s.own_payee, t.payee),
                    t.currency, s.id, s.amount, s.foreign_amount, s.foreign_currency
             FROM splits AS s JOIN transactions AS t ON t.id = s.transaction_id
             WHERE s.account_id = ?1
             ORDER BY coalesce(s.own_date, t.booking_date), t.id, s.position",
        )?;
        let mut rows = statement.query([account.id.to_bytes()])?;
        let mut entries: Vec<RegisterEntry> = Vec::new();
        while let Some(row) = rows.next()? {
            let transaction = TransactionId::from_bytes(row.get(0)?);
            let booking_date = date_from_text(&row.get::<_, String>(1)?)?;
            let amount = account_amount(&account, transaction, row, 3)?;
            match entries.last_mut() {
                // One account can appear in several parts of a transaction,
                // shown as one line if on the same day.
                Some(last)
                    if last.transaction == transaction && last.booking_date == booking_date =>
                {
                    last.amount = last
                        .amount
                        .checked_add(amount)
                        .map_err(|_| StoreError::AmountOverflow)?;
                }
                _ => entries.push(RegisterEntry {
                    transaction,
                    booking_date,
                    payee: row.get(2)?,
                    amount,
                }),
            }
        }
        Ok(entries)
    }

    /// The parts booked to `account`, oldest first, each with its amount in
    /// the account's currency and what a bank or file delivered for it.
    /// Unlike [`Book::register`], a transaction with several parts in the
    /// account gives one entry per part.
    pub fn account_parts(&self, account: AccountId) -> Result<Vec<AccountPart>, StoreError> {
        let account = self.account(account)?;
        let mut statement = self.conn.prepare_cached(&format!(
            "SELECT t.id, coalesce(s.own_date, t.booking_date), t.currency,
                    s.id, s.amount, s.foreign_amount, s.foreign_currency,
                    s.original_amount, s.original_currency, {IMPORTED_COLUMNS}
             FROM splits AS s JOIN transactions AS t ON t.id = s.transaction_id
             LEFT JOIN split_imports AS i ON i.split_id = s.id
             WHERE s.account_id = ?1
             ORDER BY coalesce(s.own_date, t.booking_date), t.id, s.position"
        ))?;
        let mut rows = statement.query([account.id.to_bytes()])?;
        let mut parts = Vec::new();
        while let Some(row) = rows.next()? {
            let transaction = TransactionId::from_bytes(row.get(0)?);
            let split = SplitId::from_bytes(row.get(3)?);
            parts.push(AccountPart {
                transaction,
                split,
                booking_date: date_from_text(&row.get::<_, String>(1)?)?,
                amount: account_amount(&account, transaction, row, 2)?,
                original: foreign_columns(split, row.get(7)?, row.get(8)?)?,
                imported: ImportedRow::read(row, 9)?
                    .map(ImportedRow::into_details)
                    .transpose()?,
            });
        }
        Ok(parts)
    }

    /// The balance of `account`, in its currency: everything booked to it,
    /// added up exactly. For a part in another currency than its
    /// transaction's, that's its foreign amount (D-043).
    pub fn balance(&self, account: AccountId) -> Result<Money, StoreError> {
        let account = self.account(account)?;
        let mut statement = self.conn.prepare_cached(
            "SELECT t.id, t.currency, s.id, s.amount, s.foreign_amount, s.foreign_currency
             FROM splits AS s JOIN transactions AS t ON t.id = s.transaction_id
             WHERE s.account_id = ?1",
        )?;
        let mut rows = statement.query([account.id.to_bytes()])?;
        let mut amounts = Vec::new();
        while let Some(row) = rows.next()? {
            let transaction = TransactionId::from_bytes(row.get(0)?);
            amounts.push(account_amount(&account, transaction, row, 1)?);
        }
        Money::checked_sum(account.currency, amounts).map_err(|_| StoreError::AmountOverflow)
    }

    /// The balance of `account` at the end of `date`, in its currency:
    /// everything booked to it on or before that day, by the day the bank
    /// booked it where it says so, otherwise by the transaction's booking
    /// date ([`AccountPart::bank_date`]), added up exactly. This is the
    /// figure to hold against a bank's balance for that day (D-029).
    pub fn balance_on(&self, account: AccountId, date: Date) -> Result<Money, StoreError> {
        let currency = self.account(account)?.currency;
        let parts = self.account_parts(account)?;
        Money::checked_sum(
            currency,
            parts
                .iter()
                .filter(|part| part.bank_date() <= date)
                .map(|part| part.amount),
        )
        .map_err(|_| StoreError::AmountOverflow)
    }

    /// Converts `amount` into the currency `to` with the exchange rate that
    /// applies on `date`, and returns the result with the rate used, which a
    /// part in another currency records ([`ForeignAmount::rate`], D-043).
    ///
    /// The rate is the newest one on or before `date` in either direction: a
    /// rate from `amount`'s currency into `to` is multiplied by, one the
    /// other way divided by (D-079). If both directions have one on that
    /// newest day, the one from `amount`'s currency into `to` counts. The
    /// result is rounded once to whole minor units, in the book's rounding
    /// mode (D-027). Fails with [`StoreError::NoRate`] if there's no rate
    /// between the two currencies on or before `date`, so the user can enter
    /// one.
    pub fn convert(
        &self,
        amount: Money,
        to: CurrencyCode,
        date: Date,
    ) -> Result<(Money, DatedRate), StoreError> {
        let from = amount.currency();
        if from == to {
            return Err(StoreError::RateWithinOneCurrency(from));
        }
        let forward = self.rate_on(from, to, date)?;
        let backward = self.rate_on(to, from, date)?;
        let (rate, multiply) = match (forward, backward) {
            (Some(forward), Some(backward)) if backward.date > forward.date => (backward, false),
            (Some(forward), _) => (forward, true),
            (None, Some(backward)) => (backward, false),
            (None, None) => return Err(StoreError::NoRate { from, to, date }),
        };
        let rounding = self.rounding_mode()?;
        let (from, to) = (self.currency(from)?, self.currency(to)?);
        let converted = if multiply {
            amount.checked_mul_rate(from, rate.rate, to, rounding)
        } else {
            amount.checked_div_rate(from, rate.rate, to, rounding)
        };
        let converted = converted.map_err(|_| StoreError::AmountOverflow)?;
        Ok((converted, rate))
    }

    /// The checks `add_transaction` and `update_transaction` share. Returns
    /// the accounts the transaction's parts are booked to.
    /// Refuses a payee typed in that could look like another, with a line
    /// break or a character that shows as nothing or turns the text around
    /// ([`StoreError::HiddenText`], B-272). A transaction a bank delivered
    /// keeps the payee as the bank wrote it, another program's book is
    /// filled as it is, and on a change only a payee that changed is looked
    /// at, so one kept from before can still be edited otherwise.
    fn check_typed_payees(
        &self,
        transaction: &Transaction,
        stored: Option<&Transaction>,
    ) -> Result<(), StoreError> {
        if self.filling
            || transaction
                .splits()
                .iter()
                .any(|split| split.imported.is_some())
        {
            return Ok(());
        }
        if let Some(payee) = transaction.payee()
            && stored.and_then(Transaction::payee) != Some(payee)
        {
            crate::names::check_hidden_text(payee, "payee")?;
        }
        for split in transaction.splits() {
            let Some(payee) = split.own_payee.as_deref() else {
                continue;
            };
            let before = stored
                .and_then(|stored| stored.splits().iter().find(|old| old.id == split.id))
                .and_then(|old| old.own_payee.as_deref());
            if before != Some(payee) {
                crate::names::check_hidden_text(payee, "payee")?;
            }
        }
        Ok(())
    }

    fn check_transaction(
        &self,
        transaction: &Transaction,
    ) -> Result<HashMap<AccountId, Account>, StoreError> {
        date_to_text(transaction.booking_date())?;
        self.currency_minor_digits(transaction.currency())?;
        let mut accounts = HashMap::new();
        if transaction.tags().len() > MAX_TAGS_ON_TRANSACTION {
            return Err(StoreError::TooManyTags {
                limit: "transaction",
                max: MAX_TAGS_ON_TRANSACTION,
            });
        }
        for &tag in transaction.tags() {
            self.check_tag_known(tag)?;
        }
        for split in transaction.splits() {
            if split.tags.len() > MAX_TAGS_ON_PART {
                return Err(StoreError::TooManyTags {
                    limit: "part",
                    max: MAX_TAGS_ON_PART,
                });
            }
            let dates = split.imported.iter().flat_map(|imported| {
                [imported.booking_date, imported.value_date]
                    .into_iter()
                    .flatten()
            });
            let rate_date = split
                .foreign
                .and_then(|foreign| foreign.rate)
                .or(split.original.map(|original| original.rate))
                .map(|rate| rate.date);
            for date in dates.chain(rate_date).chain(split.own_date) {
                date_to_text(date)?;
            }
            if let Some(original) = split.original {
                self.currency_minor_digits(original.amount.currency())?;
            }
            for (index, &tag) in split.tags.iter().enumerate() {
                if split.tags[..index].contains(&tag) {
                    return Err(StoreError::Corrupt(Corruption::BadSplit(split.id)));
                }
                self.check_tag_known(tag)?;
            }
            let used_by: Option<[u8; 16]> = self
                .conn
                .query_row_cached(
                    "SELECT transaction_id FROM splits WHERE id = ?1",
                    [split.id.to_bytes()],
                    |row| row.get(0),
                )
                .optional()?;
            if used_by.is_some_and(|other| other != transaction.id().to_bytes()) {
                return Err(StoreError::SplitIdInUse(split.id));
            }
            let Some(id) = split.account else {
                continue;
            };
            let account = self.account(id)?;
            let split_currency = split.account_amount().currency();
            if account.currency != split_currency {
                return Err(StoreError::SplitCurrencyMismatch {
                    account: id,
                    account_currency: account.currency,
                    split_currency,
                });
            }
            accounts.insert(id, account);
        }
        // Every part in one account or category moves nothing (B-270), e.g.
        // a Transfer from an account to itself. A book another program kept
        // may hold such a transaction, so filling a new book still takes it.
        if !self.filling
            && let [first, rest @ ..] = transaction.splits()
            && let Some(id) = first.account
            && rest.iter().all(|split| split.account == Some(id))
        {
            return Err(StoreError::NothingMoves(id));
        }
        // A transaction of 0.00 moves nothing either. A bank may deliver
        // one, e.g. a notice that a statement period closed, and such an
        // entry stays as the bank delivered it, so only one typed in or
        // prepared by hand or by the AI is refused.
        if !self.filling
            && transaction.splits().iter().all(|split| {
                split.amount.is_zero()
                    && split.account_amount().is_zero()
                    && split.imported.is_none()
            })
        {
            return Err(StoreError::ZeroAmount);
        }
        Ok(accounts)
    }
}

/// A transaction from its row and its parts' rows, checked: it balances,
/// and every part is in its account's currency, which `account_currency`
/// looks up (`None` for an account that isn't in the book).
fn assemble(
    id: TransactionId,
    header: TransactionRow,
    attachments: Vec<Attachment>,
    rows: Vec<SplitRow>,
    account_currency: impl Fn(AccountId) -> Result<Option<CurrencyCode>, StoreError>,
) -> Result<Transaction, StoreError> {
    let booking_date = date_from_text(&header.booking_date)?;
    let currency = currency_from_text(&header.currency)?;
    let entered_on = header
        .entered_on
        .as_deref()
        .map(date_from_text)
        .transpose()?;
    let splits = rows
        .into_iter()
        .map(|row| row.into_split(currency))
        .collect::<Result<Vec<_>, _>>()?;
    let transaction = Transaction::new(id, booking_date, header.payee, splits)
        .map_err(|error| {
            StoreError::Corrupt(Corruption::InvalidTransaction {
                transaction: id,
                error,
            })
        })?
        .with_note(header.note)
        .with_entry_date(entered_on)
        .with_attachments(attachments);
    for split in transaction.splits() {
        let Some(account) = split.account else {
            continue;
        };
        let account_currency =
            account_currency(account)?.ok_or(StoreError::Corrupt(Corruption::BrokenReferences))?;
        if account_currency != split.account_amount().currency() {
            return Err(StoreError::Corrupt(Corruption::CurrencyMismatch {
                transaction: id,
            }));
        }
    }
    Ok(transaction)
}

/// Fails if `changed` changes a part of `stored` that a bank or file
/// delivered, or claims that a part was delivered that wasn't (D-067).
fn check_imported_unchanged(stored: &Transaction, changed: &Transaction) -> Result<(), StoreError> {
    for old in stored.splits().iter().filter(|old| old.imported.is_some()) {
        let kept = changed.splits().iter().any(|new| {
            new.id == old.id
                && new.account == old.account
                && new.account_amount() == old.account_amount()
                && new.imported == old.imported
        });
        if !kept {
            return Err(StoreError::ImportedSplitChanged(old.id));
        }
    }
    for new in changed.splits().iter().filter(|new| new.imported.is_some()) {
        let delivered = stored
            .splits()
            .iter()
            .any(|old| old.id == new.id && old.imported.is_some());
        if !delivered {
            return Err(StoreError::ImportedSplitChanged(new.id));
        }
    }
    Ok(())
}

/// Fails if `changed` changes the original amount of a part of `stored`, its
/// rate or the amount it was converted into, or gives a part an original
/// amount it didn't have (D-104).
fn check_originals_unchanged(
    stored: &Transaction,
    changed: &Transaction,
) -> Result<(), StoreError> {
    let converted = |split: &Split| {
        split.original.map(|original| {
            if original.rate.from == split.amount.currency() {
                split.amount
            } else {
                split.account_amount()
            }
        })
    };
    for old in stored.splits().iter().filter(|old| old.original.is_some()) {
        let kept = changed.splits().iter().any(|new| {
            new.id == old.id && new.original == old.original && converted(new) == converted(old)
        });
        if !kept {
            return Err(StoreError::OriginalChanged(old.id));
        }
    }
    for new in changed.splits().iter().filter(|new| new.original.is_some()) {
        let had = stored
            .splits()
            .iter()
            .any(|old| old.id == new.id && old.original == new.original);
        if !had {
            return Err(StoreError::OriginalChanged(new.id));
        }
    }
    Ok(())
}

/// What `transaction` books to each account, in the account's currency.
fn account_totals(transaction: &Transaction) -> Result<HashMap<AccountId, Money>, StoreError> {
    let mut totals: HashMap<AccountId, Money> = HashMap::new();
    for split in transaction.splits() {
        let Some(account) = split.account else {
            continue;
        };
        let amount = split.account_amount();
        let total = match totals.get(&account) {
            Some(total) => total
                .checked_add(amount)
                .map_err(|_| StoreError::AmountOverflow)?,
            None => amount,
        };
        totals.insert(account, total);
    }
    Ok(totals)
}

/// Writes the tags on the whole of `transaction` (D-712).
pub(crate) fn insert_transaction_tags(
    conn: &Connection,
    transaction: &Transaction,
) -> Result<(), StoreError> {
    // Most transactions have none (#84).
    if transaction.tags().is_empty() {
        return Ok(());
    }
    let mut insert = conn.prepare_cached(
        "INSERT INTO transaction_tags (id, transaction_id, tag_id, position)
         VALUES (?1, ?2, ?3, ?4)",
    )?;
    for (position, tag) in (0_i64..).zip(transaction.tags()) {
        insert.execute(params![
            uuid::Uuid::now_v7().as_bytes(),
            transaction.id().to_bytes(),
            tag.to_bytes(),
            position,
        ])?;
    }
    Ok(())
}

/// Writes the tags on the whole of `transaction` again after the user
/// changed it (D-712, D-827). A tag it keeps keeps its row, and with it who
/// added it, a Rule or the user. A tag it lost is remembered as taken off
/// by the user, so no Rule puts it back; a tag the user put back is no
/// longer remembered so.
pub(crate) fn rewrite_transaction_tags(
    conn: &Connection,
    transaction: &Transaction,
) -> Result<(), StoreError> {
    let id = transaction.id().to_bytes();
    type Kept = ([u8; 16], i64, Option<[u8; 16]>);
    let mut statement = conn.prepare_cached(
        "SELECT tag_id, id, by_rule, rule_id FROM transaction_tags WHERE transaction_id = ?1",
    )?;
    let old: HashMap<[u8; 16], Kept> = statement
        .query_map([id], |row| {
            Ok((row.get(0)?, (row.get(1)?, row.get(2)?, row.get(3)?)))
        })?
        .collect::<Result<_, _>>()?;
    drop(statement);
    conn.execute_cached(
        "DELETE FROM transaction_tags WHERE transaction_id = ?1",
        [id],
    )?;
    let mut insert = conn.prepare_cached(
        "INSERT INTO transaction_tags (id, transaction_id, tag_id, position, by_rule, rule_id)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
    )?;
    for (position, tag) in (0_i64..).zip(transaction.tags()) {
        let tag = tag.to_bytes();
        let (row, by_rule, rule) = old
            .get(&tag)
            .copied()
            .unwrap_or_else(|| (uuid::Uuid::now_v7().into_bytes(), 0, None));
        insert.execute(params![row, id, tag, position, by_rule, rule])?;
        conn.execute_cached(
            "DELETE FROM removed_transaction_tags WHERE transaction_id = ?1 AND tag_id = ?2",
            params![id, tag],
        )?;
    }
    let kept: Vec<[u8; 16]> = transaction
        .tags()
        .iter()
        .map(|tag| tag.to_bytes())
        .collect();
    for tag in old.keys().filter(|tag| !kept.contains(tag)) {
        conn.execute_cached(
            "INSERT OR IGNORE INTO removed_transaction_tags (id, transaction_id, tag_id)
             VALUES (?1, ?2, ?3)",
            params![uuid::Uuid::now_v7().into_bytes(), id, tag],
        )?;
    }
    Ok(())
}

/// Writes the parts of `transaction`, with their rates and imported details.
/// Writes the links to `transaction`'s documents (D-132).
pub(crate) fn insert_attachments(
    conn: &Connection,
    transaction: &Transaction,
) -> Result<(), StoreError> {
    // Most transactions have none, and reading a statement's text costs more
    // than running it (#84).
    if transaction.attachments().is_empty() {
        return Ok(());
    }
    let mut insert = conn.prepare_cached(
        "INSERT INTO attachments (id, transaction_id, position, link, title)
         VALUES (?1, ?2, ?3, ?4, ?5)",
    )?;
    for (position, attachment) in (0_i64..).zip(transaction.attachments()) {
        insert.execute(params![
            uuid::Uuid::now_v7().as_bytes(),
            transaction.id().to_bytes(),
            position,
            attachment.link,
            attachment.title,
        ])?;
    }
    Ok(())
}

pub(crate) fn insert_splits(
    conn: &Connection,
    transaction: &Transaction,
) -> Result<(), StoreError> {
    let mut insert = conn.prepare_cached(
        "INSERT INTO splits
             (id, transaction_id, position, account_id, amount, foreign_amount, foreign_currency,
              original_amount, original_currency, own_date, own_payee, note, number, status)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
    )?;
    let optional_date = |date: Option<Date>| date.map(date_to_text).transpose();
    for (position, split) in (0_i64..).zip(transaction.splits()) {
        let id = split.id.to_bytes();
        insert.execute(params![
            id,
            transaction.id().to_bytes(),
            position,
            split.account.map(AccountId::to_bytes),
            split.amount.minor_units(),
            split.foreign.map(|foreign| foreign.amount.minor_units()),
            split
                .foreign
                .map(|foreign| foreign.amount.currency().as_str().to_owned()),
            split.original.map(|original| original.amount.minor_units()),
            split
                .original
                .map(|original| original.amount.currency().as_str().to_owned()),
            optional_date(split.own_date)?,
            split.own_payee,
            split.note,
            split.number,
            split.status.map(status_to_text),
        ])?;
        // Prepared only for the parts that have them, which are few: reading
        // a statement's text costs more than running it (#84).
        let mut insert_tag = None;
        for (position, tag) in (0_i64..).zip(&split.tags) {
            let statement = match &mut insert_tag {
                Some(statement) => statement,
                None => insert_tag.insert(conn.prepare_cached(
                    "INSERT INTO split_tags (id, split_id, tag_id, position)
                     VALUES (?1, ?2, ?3, ?4)",
                )?),
            };
            statement.execute(params![
                uuid::Uuid::now_v7().as_bytes(),
                id,
                tag.to_bytes(),
                position
            ])?;
        }
        if let Some(rate) = split_rate(split) {
            insert_split_rate(conn, split.id, &rate)?;
        }
        if let Some(imported) = &split.imported {
            conn.prepare_cached(
                "INSERT INTO split_imports
                     (split_id, bank_id, booking_date, value_date,
                      other_party_name, other_party_iban, remittance_information)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            )?
            .execute(params![
                id,
                imported.bank_id,
                optional_date(imported.booking_date)?,
                optional_date(imported.value_date)?,
                imported.other_party_name,
                imported.other_party_iban,
                imported.remittance_information,
            ])?;
        }
    }
    Ok(())
}

/// The one rate a part keeps: the fixed one its original amount was
/// converted with, or else the one its foreign amount was (D-104).
pub(crate) fn split_rate(split: &Split) -> Option<DatedRate> {
    split
        .original
        .map(|original| original.rate)
        .or(split.foreign.and_then(|foreign| foreign.rate))
}

/// Writes the copy of the rate the part `split` was converted with.
pub(crate) fn insert_split_rate(
    conn: &Connection,
    split: SplitId,
    rate: &DatedRate,
) -> Result<(), StoreError> {
    conn.prepare_cached(
        "INSERT INTO split_rates
             (split_id, rate_id, date, from_currency, to_currency,
              rate_digits, rate_decimal_places, source)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
    )?
    .execute(params![
        split.to_bytes(),
        rate.id.to_bytes(),
        date_to_text(rate.date)?,
        rate.from.as_str(),
        rate.to.as_str(),
        rate.rate.digits(),
        rate.rate.decimal_places(),
        source_to_text(rate.source),
    ])?;
    Ok(())
}

/// The amount a row of `splits` books to `account`, in its currency, read
/// from five columns starting at `first`: the transaction's currency, the
/// part's ID, its amount, its foreign amount and its foreign currency.
fn account_amount(
    account: &Account,
    transaction: TransactionId,
    row: &rusqlite::Row<'_>,
    first: usize,
) -> Result<Money, StoreError> {
    let split = SplitId::from_bytes(row.get(first + 1)?);
    let foreign = foreign_columns(split, row.get(first + 3)?, row.get(first + 4)?)?;
    let amount = match foreign {
        Some(foreign) => foreign,
        None => Money::from_minor_units(
            row.get(first + 2)?,
            currency_from_text(&row.get::<_, String>(first)?)?,
        ),
    };
    if amount.currency() != account.currency {
        return Err(StoreError::Corrupt(Corruption::CurrencyMismatch {
            transaction,
        }));
    }
    Ok(amount)
}

/// A part's foreign or original amount from its two columns, which are both
/// set or both empty.
fn foreign_columns(
    split: SplitId,
    amount: Option<i64>,
    currency: Option<String>,
) -> Result<Option<Money>, StoreError> {
    match (amount, currency) {
        (Some(amount), Some(currency)) => Ok(Some(Money::from_minor_units(
            amount,
            currency_from_text(&currency)?,
        ))),
        (None, None) => Ok(None),
        _ => Err(StoreError::Corrupt(Corruption::BadSplit(split))),
    }
}

/// The columns [`SplitRow::read`] expects, in its order, followed by
/// [`IMPORTED_COLUMNS`]: [`SPLIT_ROW_COLUMNS`] together.
const SPLIT_COLUMNS: &str = "
    s.id, s.account_id, s.amount, s.foreign_amount, s.foreign_currency,
    s.original_amount, s.original_currency, r.rate_id, r.date, r.from_currency, r.to_currency, r.rate_digits,
    r.rate_decimal_places, r.source, s.own_date, s.own_payee, s.note, s.number, s.status";

/// The columns of `split_imports` (as `i`) [`ImportedRow::read`] expects, in
/// its order.
const IMPORTED_COLUMNS: &str = "
    i.split_id, i.bank_id, i.booking_date, i.value_date,
    i.other_party_name, i.other_party_iban, i.remittance_information";

/// How many columns [`SplitRow::read`] reads.
const SPLIT_ROW_COLUMNS: usize = 26;

/// The tables behind [`SPLIT_COLUMNS`].
const SPLIT_TABLES: &str = "
    FROM splits AS s
    LEFT JOIN split_rates AS r ON r.split_id = s.id
    LEFT JOIN split_imports AS i ON i.split_id = s.id";

/// A part as SQLite returns it, before KassenSturz's checks.
struct SplitRow {
    id: SplitId,
    account: Option<[u8; 16]>,
    amount: i64,
    foreign_amount: Option<i64>,
    foreign_currency: Option<String>,
    original_amount: Option<i64>,
    original_currency: Option<String>,
    rate: Option<RateRow>,
    own_date: Option<String>,
    own_payee: Option<String>,
    note: Option<String>,
    number: Option<String>,
    status: Option<String>,
    imported: Option<ImportedRow>,
    /// Filled in by the caller from `split_tags`.
    tags: Vec<TagId>,
}

/// A transaction's own row as SQLite returns it, before KassenSturz's
/// checks.
struct TransactionRow {
    booking_date: String,
    payee: Option<String>,
    currency: String,
    note: Option<String>,
    entered_on: Option<String>,
}

impl TransactionRow {
    /// The columns `booking_date, payee, currency, note, entered_on`,
    /// starting at `first`.
    fn read(row: &rusqlite::Row<'_>, first: usize) -> rusqlite::Result<Self> {
        Ok(Self {
            booking_date: row.get(first)?,
            payee: row.get(first + 1)?,
            currency: row.get(first + 2)?,
            note: row.get(first + 3)?,
            entered_on: row.get(first + 4)?,
        })
    }
}

/// What a bank or file delivered for a part, as SQLite returns it.
struct ImportedRow {
    bank_id: Option<String>,
    booking_date: Option<String>,
    value_date: Option<String>,
    other_party_name: Option<String>,
    other_party_iban: Option<String>,
    remittance_information: Option<String>,
}

impl SplitRow {
    fn read(row: &rusqlite::Row<'_>) -> rusqlite::Result<Self> {
        let rate = match row.get::<_, Option<[u8; 16]>>(7)? {
            Some(id) => Some(RateRow {
                id: DatedRateId::from_bytes(id),
                date: row.get(8)?,
                from: row.get(9)?,
                to: row.get(10)?,
                digits: row.get(11)?,
                decimal_places: row.get(12)?,
                source: row.get(13)?,
            }),
            None => None,
        };
        let imported = ImportedRow::read(row, 19)?;
        Ok(Self {
            id: SplitId::from_bytes(row.get(0)?),
            account: row.get(1)?,
            amount: row.get(2)?,
            foreign_amount: row.get(3)?,
            foreign_currency: row.get(4)?,
            original_amount: row.get(5)?,
            original_currency: row.get(6)?,
            rate,
            own_date: row.get(14)?,
            own_payee: row.get(15)?,
            note: row.get(16)?,
            number: row.get(17)?,
            status: row.get(18)?,
            imported,
            tags: Vec::new(),
        })
    }

    /// The part, in a transaction in `currency`.
    fn into_split(self, currency: CurrencyCode) -> Result<Split, StoreError> {
        let bad = || StoreError::Corrupt(Corruption::BadSplit(self.id));
        let foreign_amount = foreign_columns(self.id, self.foreign_amount, self.foreign_currency)?;
        let original_amount =
            foreign_columns(self.id, self.original_amount, self.original_currency)?;
        let mut rate = self.rate.map(RateRow::into_rate).transpose()?;
        // The part's one rate is its original amount's, if it has one: the
        // fixed rate it was converted with, which it can't be without.
        let original = match original_amount {
            Some(amount) => Some(OriginalAmount {
                amount,
                rate: rate.take().ok_or_else(bad)?,
            }),
            None => None,
        };
        let foreign = match (foreign_amount, rate) {
            (Some(amount), rate) => Some(ForeignAmount { amount, rate }),
            (None, None) => None,
            // A rate belongs to a part in another currency.
            (None, Some(_)) => return Err(bad()),
        };
        let imported = self.imported.map(ImportedRow::into_details).transpose()?;
        Ok(Split {
            id: self.id,
            account: self.account.map(AccountId::from_bytes),
            amount: Money::from_minor_units(self.amount, currency),
            foreign,
            imported,
            original,
            own_date: self.own_date.as_deref().map(date_from_text).transpose()?,
            own_payee: self.own_payee,
            note: self.note,
            number: self.number,
            status: self.status.as_deref().map(status_from_text).transpose()?,
            tags: self.tags,
        })
    }
}

fn status_to_text(status: PartStatus) -> &'static str {
    match status {
        PartStatus::Cleared => "cleared",
        PartStatus::Reconciled => "reconciled",
    }
}

fn status_from_text(text: &str) -> Result<PartStatus, StoreError> {
    match text {
        "cleared" => Ok(PartStatus::Cleared),
        "reconciled" => Ok(PartStatus::Reconciled),
        _ => Err(StoreError::Corrupt(Corruption::BadPartStatus(text.into()))),
    }
}

impl ImportedRow {
    /// What was delivered for a part, from the columns of
    /// [`IMPORTED_COLUMNS`] starting at `first`, or `None` if nothing was.
    fn read(row: &rusqlite::Row<'_>, first: usize) -> rusqlite::Result<Option<Self>> {
        if row.get::<_, Option<[u8; 16]>>(first)?.is_none() {
            return Ok(None);
        }
        Ok(Some(Self {
            bank_id: row.get(first + 1)?,
            booking_date: row.get(first + 2)?,
            value_date: row.get(first + 3)?,
            other_party_name: row.get(first + 4)?,
            other_party_iban: row.get(first + 5)?,
            remittance_information: row.get(first + 6)?,
        }))
    }

    fn into_details(self) -> Result<ImportedDetails, StoreError> {
        let optional_date = |text: Option<String>| text.as_deref().map(date_from_text).transpose();
        Ok(ImportedDetails {
            bank_id: self.bank_id,
            booking_date: optional_date(self.booking_date)?,
            value_date: optional_date(self.value_date)?,
            other_party_name: self.other_party_name,
            other_party_iban: self.other_party_iban,
            remittance_information: self.remittance_information,
        })
    }
}

#[cfg(test)]
mod tests;
