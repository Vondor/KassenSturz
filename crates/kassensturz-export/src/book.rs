// SPDX-FileCopyrightText: 2026 KassenSturz contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The complete export: a whole book as one JSON file, documented in
//! `docs/EXPORT_FORMAT.md`, and reading it back (D-029, D-046, Q-049).
//!
//! It is the stable way to move a book's data: to a new book, to another
//! program, or from a development build of the Alpha to the
//! Beta (D-045). Everything the book
//! holds is in it, with its IDs, exactly as stored, except the change
//! history, which belongs to the book file and not to its data (D-066).

mod json;
mod read;

use std::collections::{HashMap, HashSet};
use std::io::Write;

use kassensturz_core::{
    Account, AccountId, AccountKind, AccountType, AmountTest, BankLink, Budget, BudgetEvery,
    CategoryGroup, Condition, Currency, CurrencyCode, Date, DatedRate, Decided, GroupKind,
    GroupMember, Institution, MatchMode, Money, PartStatus, Payee, PayeeRecognition, RateSource,
    RecurringMove, RoundingMode, RuleId, RuleNode, Schedule, ScheduleUnit, SplitId, Tag, TagId,
    TextField, TextOperator, Transaction, TransactionId, ViewId,
};

use crate::data::ExportData;
use crate::decimal_text;
use crate::error::ExportError;
use crate::exporter::{ExportKind, Exporter, ExporterInfo};

use json::Json;

pub use read::{MAX_FILE_BYTES, read_book, read_book_file};

/// The value of the file's `format` key: it marks a complete export of a
/// KassenSturz book.
pub const FORMAT: &str = "kassensturz-book";

/// The version of the format this KassenSturz writes, the file's `version`.
/// Every change to the format gets a new one; KassenSturz reads every
/// version up to its own and refuses newer ones (`docs/EXPORT_FORMAT.md`).
/// Version 2 added a part's original amount, from before it was converted
/// out of a withdrawn currency (D-104), version 3 a part's own date and
/// payee, which its account shows instead of the transaction's (D-108),
/// version 4 institutions, payees and tags, and the notes, numbers and
/// status that came over from another program's book with them (D-132),
/// version 5 the bank links (M4.4a, D-148), version 6 the saved views and
/// dashboards (M6a.L, D-278), version 7 the category groups and the hidden
/// categories (M6b.L, D-290), version 8 the budgets (M6c.L, D-344,
/// D-345), version 9 a budget's several categories and its accounts
/// (US1.10, D-640), version 10 a monthly budget's salary day (D-651),
/// version 11 a budget's name (M6-B203, D-664), version 12 what a budget
/// counts from which day on (US3.2, D-690), version 13 the tags on a whole
/// transaction (US4.8, D-712), version 14 the planned payments and what was
/// decided about their occurrences (US7, D-769), version 15 the remembered
/// monthly moves (US7, B-263), version 16 the tags Rules add, which Rule
/// added a tag to a transaction, and the tags the user took off one
/// (D-827, D-828), version 17 which transactions the user locked (D-1018,
/// B-490, D-1025).
pub const VERSION: u64 = 17;

/// How deep Rules can sit inside each other in the file: a top-level Rule is
/// at depth 1. Deeper trees are refused when writing and reading, so a file
/// KassenSturz writes can always be read back, and a file can't nest
/// without end.
pub const MAX_RULE_DEPTH: usize = 32;

/// A whole book, for the complete export: everything it holds except its
/// change history (D-029, D-066).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BookData {
    /// How the book's calculations round (D-027).
    pub rounding_mode: RoundingMode,
    /// For how many days the book keeps its change history, `None` for
    /// forever (D-066).
    pub history_keep_days: Option<u32>,
    /// The currencies the book uses, with the decimal places it stores for
    /// each (D-027). Every amount below is in one of them.
    pub currencies: Vec<Currency>,
    /// The accounts and categories, and the internal account for starting
    /// balances.
    pub accounts: Vec<Account>,
    /// The price table (D-028).
    pub rates: Vec<DatedRate>,
    /// The Rules, as a tree in the user's order (D-014).
    pub rules: Vec<RuleNode>,
    /// The transactions with their parts.
    pub transactions: Vec<Transaction>,
    /// The parts a Rule booked that the Rules may change again (D-088).
    pub rule_marks: Vec<BookedByRule>,
    /// The tags on a whole transaction that a Rule added (D-827); every
    /// other tag there the user added.
    pub tags_by_rule: Vec<TagByRule>,
    /// The tags the user took off a transaction, which no Rule puts back
    /// (D-827).
    pub tags_taken_off: Vec<(TransactionId, TagId)>,
    /// The transactions the user locked, which no Rule and no change the AI
    /// prepares touches (D-1018). Version 17 and later; an older file has
    /// none (B-490, D-1025).
    pub locked_transactions: Vec<TransactionId>,
    /// The banks and other institutions the accounts are at (D-132).
    pub institutions: Vec<Institution>,
    /// The payees, with what the user keeps about them (D-132).
    pub payees: Vec<Payee>,
    /// The tags (D-132).
    pub tags: Vec<Tag>,
    /// Which bank account an account is filled from, and the day it was
    /// last fetched; no login data (D-148).
    pub bank_links: Vec<BankLink>,
    /// The saved views and dashboards, dashboards first, each kind in the
    /// order of its list (D-278).
    pub views: Vec<ViewData>,
    /// The category groups in the order of their list, each with its
    /// members in their order (D-290). A group's `position` is its place in
    /// this list; the file doesn't repeat it.
    pub groups: Vec<CategoryGroup>,
    /// The categories hidden from charts (D-291).
    pub hidden_categories: Vec<AccountId>,
    /// The budgets in the order the book lists them, each with its amounts,
    /// oldest first (D-344, D-345).
    pub budgets: Vec<Budget>,
    /// The planned payments in the order the book lists them, each with
    /// what was decided about its occurrences (D-769).
    pub schedules: Vec<ScheduleData>,
    /// The monthly moves between the user's own accounts that the book
    /// remembers to join by themselves, in the order of their IDs (D-749).
    pub recurring_moves: Vec<RecurringMove>,
}

/// A planned payment in a complete export, with the occurrences that were
/// matched or skipped (D-769). Open occurrences are computed, never stored.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScheduleData {
    /// The plan.
    pub schedule: Schedule,
    /// Its decided occurrences, each by its counted date, oldest first.
    pub decided: Vec<(Date, Decided)>,
}

/// A saved view or dashboard in a complete export: its ID and its document
/// as the JSON text the book keeps, so a round trip changes nothing. The
/// document says its own kind and name (D-278); reading it, checking it
/// against the property schema and the limits of D-281 is the reporting
/// layer's job, and the book checks what it relies on when it is filled.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ViewData {
    /// The document's ID.
    pub id: ViewId,
    /// The JSON document.
    pub document: String,
}

/// A part a Rule booked, which the Rules may book again when the user
/// changes that Rule (D-088).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BookedByRule {
    /// The part.
    pub split: SplitId,
    /// The Rule that booked it, or `None` if it was removed since.
    pub rule: Option<RuleId>,
}

/// A tag on a whole transaction that a Rule added (D-827).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TagByRule {
    /// The transaction.
    pub transaction: TransactionId,
    /// The tag, one the transaction carries.
    pub tag: TagId,
    /// The Rule that added it, or `None` if it was removed since.
    pub rule: Option<RuleId>,
}

/// The complete export of a book (D-029): one JSON file in the format of
/// `docs/EXPORT_FORMAT.md`. ID `book`, extension `json`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BookExport;

impl Exporter for BookExport {
    fn info(&self) -> ExporterInfo {
        ExporterInfo {
            id: "book",
            kind: ExportKind::Book,
            extension: "json",
        }
    }

    fn write(&self, data: &ExportData, out: &mut dyn Write) -> Result<(), ExportError> {
        data.check()?;
        let ExportData::Book(book) = data else {
            return Err(ExportError::WrongKind);
        };
        let writer = BookWriter::new(book);
        let file = Json::Object(vec![
            ("format", Json::text(FORMAT)),
            ("version", Json::Number(VERSION)),
            (
                "settings",
                Json::Object(vec![
                    (
                        "rounding_mode",
                        Json::text(rounding_name(book.rounding_mode)),
                    ),
                    (
                        "history_keep_days",
                        book.history_keep_days
                            .map_or(Json::Null, |days| Json::Number(days.into())),
                    ),
                ]),
            ),
            (
                "currencies",
                Json::List(
                    book.currencies
                        .iter()
                        .map(|currency| {
                            Json::Object(vec![
                                ("code", Json::text(currency.code().as_str())),
                                ("minor_digits", Json::Number(currency.minor_digits().into())),
                            ])
                        })
                        .collect(),
                ),
            ),
            (
                "institutions",
                Json::List(book.institutions.iter().map(institution).collect()),
            ),
            (
                "accounts",
                Json::List(book.accounts.iter().map(account).collect()),
            ),
            (
                "bank_links",
                Json::List(book.bank_links.iter().map(bank_link).collect()),
            ),
            ("views", Json::List(book.views.iter().map(view).collect())),
            (
                "groups",
                Json::List(book.groups.iter().map(category_group).collect()),
            ),
            (
                "hidden_categories",
                Json::List(
                    book.hidden_categories
                        .iter()
                        .map(|&category| Json::id(category))
                        .collect(),
                ),
            ),
            (
                "budgets",
                Json::List(
                    book.budgets
                        .iter()
                        .map(|budget| writer.budget(budget))
                        .collect::<Result<_, _>>()?,
                ),
            ),
            (
                "schedules",
                Json::List(
                    book.schedules
                        .iter()
                        .map(|data| writer.schedule(data))
                        .collect::<Result<_, _>>()?,
                ),
            ),
            (
                "recurring_moves",
                Json::List(
                    book.recurring_moves
                        .iter()
                        .map(|moved| writer.recurring_move(moved))
                        .collect::<Result<_, _>>()?,
                ),
            ),
            (
                "payees",
                Json::List(book.payees.iter().map(payee).collect()),
            ),
            ("tags", Json::List(book.tags.iter().map(tag).collect())),
            ("rates", Json::List(book.rates.iter().map(rate).collect())),
            (
                "rules",
                Json::List(
                    book.rules
                        .iter()
                        .map(|node| writer.rule(node))
                        .collect::<Result<_, _>>()?,
                ),
            ),
            (
                "transactions",
                Json::List(
                    book.transactions
                        .iter()
                        .map(|transaction| writer.transaction(transaction))
                        .collect::<Result<_, _>>()?,
                ),
            ),
        ]);
        file.write(out)?;
        out.write_all(b"\n")?;
        Ok(())
    }
}

impl BookData {
    /// Fails if the data can't be written so that it reads back the same:
    /// an amount in a currency the book doesn't list, a mark for a part no
    /// transaction has, a tag on a part that the book doesn't list, or
    /// Rules nested deeper than [`MAX_RULE_DEPTH`].
    pub(crate) fn check(&self) -> Result<(), ExportError> {
        let listed: HashSet<CurrencyCode> = self
            .currencies
            .iter()
            .map(|currency| currency.code())
            .collect();
        let is_listed = |amount: Money| {
            if listed.contains(&amount.currency()) {
                Ok(())
            } else {
                Err(ExportError::UnlistedCurrency {
                    currency: amount.currency(),
                    path: None,
                })
            }
        };
        for budget in &self.budgets {
            for row in &budget.amounts {
                is_listed(row.amount)?;
            }
        }
        for data in &self.schedules {
            is_listed(data.schedule.amount)?;
            is_listed(data.schedule.tolerance)?;
        }
        for moved in &self.recurring_moves {
            is_listed(moved.amount)?;
        }
        let mut parts = HashSet::new();
        for transaction in &self.transactions {
            for split in transaction.splits() {
                is_listed(split.amount)?;
                if let Some(foreign) = split.foreign {
                    is_listed(foreign.amount)?;
                }
                if let Some(original) = split.original {
                    is_listed(original.amount)?;
                }
                parts.insert(split.id);
            }
        }
        if let Some(mark) = self
            .rule_marks
            .iter()
            .find(|mark| !parts.contains(&mark.split))
        {
            return Err(ExportError::MarkWithoutPart(mark.split));
        }
        let tags: HashSet<_> = self.tags.iter().map(|tag| tag.id).collect();
        // A Rule's mark names a tag its transaction carries, and a tag
        // taken off is one the book lists, so both read back (D-827).
        let carried: HashSet<(TransactionId, TagId)> = self
            .transactions
            .iter()
            .flat_map(|transaction| {
                transaction
                    .tags()
                    .iter()
                    .map(move |&tag| (transaction.id(), tag))
            })
            .collect();
        if let Some(mark) = self
            .tags_by_rule
            .iter()
            .find(|mark| !carried.contains(&(mark.transaction, mark.tag)))
        {
            return Err(ExportError::TagMarkWithoutTag {
                transaction: mark.transaction,
                tag: mark.tag,
            });
        }
        let known: HashSet<TransactionId> = self.transactions.iter().map(Transaction::id).collect();
        if let Some(&(transaction, tag)) = self.tags_taken_off.iter().find(|(transaction, tag)| {
            !tags.contains(tag)
                || !known.contains(transaction)
                || carried.contains(&(*transaction, *tag))
        }) {
            return Err(ExportError::TagMarkWithoutTag { transaction, tag });
        }
        for split in self.transactions.iter().flat_map(Transaction::splits) {
            if let Some(&tag) = split.tags.iter().find(|tag| !tags.contains(tag)) {
                return Err(ExportError::UnlistedTag {
                    split: split.id,
                    tag,
                });
            }
        }
        let mut level: Vec<&RuleNode> = self.rules.iter().collect();
        let mut depth = 0;
        while !level.is_empty() {
            depth += 1;
            if depth > MAX_RULE_DEPTH {
                return Err(ExportError::RulesTooDeep {
                    max: MAX_RULE_DEPTH,
                });
            }
            for node in &level {
                for condition in &node.rule.conditions {
                    if let Condition::Amount(test) = condition {
                        let (min, max) = amount_range(*test);
                        for amount in min.into_iter().chain(max) {
                            is_listed(amount)?;
                        }
                    }
                }
            }
            level = level.iter().flat_map(|node| &node.sub_rules).collect();
        }
        Ok(())
    }
}

/// Writes the parts of the file that need the book's decimal places or its
/// marks.
struct BookWriter {
    digits: HashMap<CurrencyCode, u8>,
    marks: HashMap<SplitId, Option<RuleId>>,
    by_rule: HashMap<(TransactionId, TagId), Option<RuleId>>,
    taken_off: HashMap<TransactionId, Vec<TagId>>,
    locked: HashSet<TransactionId>,
}

impl BookWriter {
    fn new(book: &BookData) -> Self {
        Self {
            digits: book
                .currencies
                .iter()
                .map(|currency| (currency.code(), currency.minor_digits()))
                .collect(),
            marks: book
                .rule_marks
                .iter()
                .map(|mark| (mark.split, mark.rule))
                .collect(),
            by_rule: book
                .tags_by_rule
                .iter()
                .map(|mark| ((mark.transaction, mark.tag), mark.rule))
                .collect(),
            taken_off: book.tags_taken_off.iter().fold(
                HashMap::new(),
                |mut taken_off: HashMap<TransactionId, Vec<TagId>>, &(transaction, tag)| {
                    taken_off.entry(transaction).or_default().push(tag);
                    taken_off
                },
            ),
            locked: book.locked_transactions.iter().copied().collect(),
        }
    }

    /// `amount` as text with its currency's decimal places, e.g. `-12.50`.
    fn amount(&self, amount: Money) -> Result<Json, ExportError> {
        let currency = amount.currency();
        let digits = *self
            .digits
            .get(&currency)
            .ok_or(ExportError::UnlistedCurrency {
                currency,
                path: None,
            })?;
        decimal_text(amount.minor_units(), digits, '.')
            .map(Json::Text)
            .ok_or(ExportError::BadDecimalPlaces { currency, digits })
    }

    /// A budget with its amounts, each with its currency, as a Rule's
    /// amount test has it.
    fn budget(&self, budget: &Budget) -> Result<Json, ExportError> {
        let amounts = budget
            .amounts
            .iter()
            .map(|row| {
                Ok(Json::Object(vec![
                    ("from_day", Json::date(row.from_day)),
                    ("amount", self.amount(row.amount)?),
                    ("currency", Json::text(row.amount.currency().as_str())),
                    ("carry_over", Json::Bool(row.carry_over)),
                ]))
            })
            .collect::<Result<_, ExportError>>()?;
        Ok(Json::Object(vec![
            ("id", Json::id(budget.id)),
            // The name the user gave it, or `null` (D-664).
            (
                "name",
                budget.name.as_deref().map_or(Json::Null, Json::text),
            ),
            // What it counts, from which day on, oldest first (D-690).
            (
                "counts",
                Json::List(
                    budget
                        .counts
                        .iter()
                        .map(|set| {
                            Json::Object(vec![
                                ("from_day", Json::date(set.from_day)),
                                (
                                    "categories",
                                    Json::List(
                                        set.categories.iter().copied().map(Json::id).collect(),
                                    ),
                                ),
                                (
                                    "accounts",
                                    Json::List(
                                        set.accounts.iter().copied().map(Json::id).collect(),
                                    ),
                                ),
                            ])
                        })
                        .collect(),
                ),
            ),
            (
                "every",
                Json::text(name_of(
                    &BUDGET_EVERY,
                    match budget.every {
                        BudgetEvery::SalaryMonth { .. } => BudgetEvery::Month,
                        every => every,
                    },
                )),
            ),
            // A salary month is a month that starts on this day (D-651).
            (
                "salary_day",
                budget
                    .every
                    .salary_day()
                    .map_or(Json::Null, |day| Json::Number(day.unsigned_abs().into())),
            ),
            ("first_day", Json::date(budget.first_day)),
            ("last_day", budget.last_day.map_or(Json::Null, Json::date)),
            ("amounts", Json::List(amounts)),
        ]))
    }

    /// A planned payment with its amounts as text in its currency, and
    /// its decided occurrences (D-769).
    fn schedule(&self, data: &ScheduleData) -> Result<Json, ExportError> {
        let plan = &data.schedule;
        let occurrences = data
            .decided
            .iter()
            .map(|&(due_on, decided)| {
                let (status, transaction) = match decided {
                    Decided::Matched(transaction) => ("matched", Json::id(transaction)),
                    Decided::Skipped => ("skipped", Json::Null),
                };
                Json::Object(vec![
                    ("due_on", Json::date(due_on)),
                    ("status", Json::text(status)),
                    ("transaction", transaction),
                ])
            })
            .collect();
        Ok(Json::Object(vec![
            ("id", Json::id(plan.id)),
            ("name", Json::text(&plan.name)),
            ("account", Json::id(plan.account)),
            ("amount", self.amount(plan.amount)?),
            ("currency", Json::text(plan.amount.currency().as_str())),
            ("tolerance", self.amount(plan.tolerance)?),
            ("category", Json::optional_id(plan.category)),
            (
                "party_iban",
                Json::optional_text(plan.party_iban.as_deref()),
            ),
            (
                "party_name",
                Json::optional_text(plan.party_name.as_deref()),
            ),
            ("unit", Json::text(name_of(&SCHEDULE_UNITS, plan.unit))),
            ("every", Json::Number(plan.every.into())),
            ("anchor", Json::date(plan.anchor)),
            ("track_from", Json::date(plan.track_from)),
            ("ends_on", Json::optional_date(plan.ends_on)),
            ("paused", Json::Bool(plan.paused)),
            ("occurrences", Json::List(occurrences)),
        ]))
    }

    /// A remembered monthly move with its amount as text (D-749).
    fn recurring_move(&self, moved: &RecurringMove) -> Result<Json, ExportError> {
        Ok(Json::Object(vec![
            ("id", Json::id(moved.id)),
            ("from_account", Json::id(moved.from_account)),
            ("to_account", Json::id(moved.to_account)),
            ("amount", self.amount(moved.amount)?),
            ("currency", Json::text(moved.amount.currency().as_str())),
            ("day_of_month", Json::Number(moved.day_of_month.into())),
            (
                "from_party_iban",
                Json::optional_text(moved.from_party_iban.as_deref()),
            ),
            (
                "from_party_name",
                Json::optional_text(moved.from_party_name.as_deref()),
            ),
            ("created_on", Json::date(moved.created_on)),
        ]))
    }

    fn transaction(&self, transaction: &Transaction) -> Result<Json, ExportError> {
        let parts = transaction
            .splits()
            .iter()
            .map(|split| {
                let foreign = match split.foreign {
                    Some(foreign) => Json::Object(vec![
                        ("amount", self.amount(foreign.amount)?),
                        ("currency", Json::text(foreign.amount.currency().as_str())),
                        ("rate", foreign.rate.as_ref().map_or(Json::Null, rate)),
                    ]),
                    None => Json::Null,
                };
                let original = match split.original {
                    Some(original) => Json::Object(vec![
                        ("amount", self.amount(original.amount)?),
                        ("currency", Json::text(original.amount.currency().as_str())),
                        ("rate", rate(&original.rate)),
                    ]),
                    None => Json::Null,
                };
                let delivered = match &split.imported {
                    Some(imported) => Json::Object(vec![
                        ("bank_id", Json::optional_text(imported.bank_id.as_deref())),
                        ("booking_date", Json::optional_date(imported.booking_date)),
                        ("value_date", Json::optional_date(imported.value_date)),
                        (
                            "other_party_name",
                            Json::optional_text(imported.other_party_name.as_deref()),
                        ),
                        (
                            "other_party_iban",
                            Json::optional_text(imported.other_party_iban.as_deref()),
                        ),
                        (
                            "remittance_information",
                            Json::optional_text(imported.remittance_information.as_deref()),
                        ),
                    ]),
                    None => Json::Null,
                };
                let booked_by_rule = match self.marks.get(&split.id) {
                    Some(rule) => Json::Object(vec![("rule", Json::optional_id(*rule))]),
                    None => Json::Null,
                };
                Ok(Json::Object(vec![
                    ("id", Json::id(split.id)),
                    ("account", Json::optional_id(split.account)),
                    ("amount", self.amount(split.amount)?),
                    ("foreign", foreign),
                    ("original", original),
                    ("date", Json::optional_date(split.own_date)),
                    ("payee", Json::optional_text(split.own_payee.as_deref())),
                    ("note", Json::optional_text(split.note.as_deref())),
                    ("number", Json::optional_text(split.number.as_deref())),
                    (
                        "status",
                        split
                            .status
                            .map_or(Json::Null, |status| Json::text(status_name(status))),
                    ),
                    (
                        "tags",
                        Json::List(split.tags.iter().map(|&tag| Json::id(tag)).collect()),
                    ),
                    ("delivered", delivered),
                    ("booked_by_rule", booked_by_rule),
                ]))
            })
            .collect::<Result<_, ExportError>>()?;
        Ok(Json::Object(vec![
            ("id", Json::id(transaction.id())),
            ("date", Json::date(transaction.booking_date())),
            ("payee", Json::optional_text(transaction.payee())),
            ("currency", Json::text(transaction.currency().as_str())),
            ("note", Json::optional_text(transaction.note())),
            ("entered", Json::optional_date(transaction.entered_on())),
            (
                "locked",
                Json::Bool(self.locked.contains(&transaction.id())),
            ),
            (
                "tags",
                Json::List(
                    transaction
                        .tags()
                        .iter()
                        .map(|&tag| Json::id(tag))
                        .collect(),
                ),
            ),
            (
                "tags_by_rule",
                Json::List(
                    transaction
                        .tags()
                        .iter()
                        .filter_map(|&tag| {
                            self.by_rule.get(&(transaction.id(), tag)).map(|&rule| {
                                Json::Object(vec![
                                    ("tag", Json::id(tag)),
                                    ("rule", Json::optional_id(rule)),
                                ])
                            })
                        })
                        .collect(),
                ),
            ),
            (
                "tags_taken_off",
                Json::List(
                    self.taken_off
                        .get(&transaction.id())
                        .into_iter()
                        .flatten()
                        .map(|&tag| Json::id(tag))
                        .collect(),
                ),
            ),
            (
                "attachments",
                Json::List(
                    transaction
                        .attachments()
                        .iter()
                        .map(|attachment| {
                            Json::Object(vec![
                                ("link", Json::text(&attachment.link)),
                                ("title", Json::optional_text(attachment.title.as_deref())),
                            ])
                        })
                        .collect(),
                ),
            ),
            ("parts", Json::List(parts)),
        ]))
    }

    fn rule(&self, node: &RuleNode) -> Result<Json, ExportError> {
        let rule = &node.rule;
        let (category, transfer) = match rule.actions.book_to {
            Some(kassensturz_core::BookTo::Category(id)) => (Some(id), None),
            Some(kassensturz_core::BookTo::Transfer(id)) => (None, Some(id)),
            None => (None, None),
        };
        Ok(Json::Object(vec![
            ("id", Json::id(rule.id)),
            ("name", Json::text(&rule.name)),
            ("match", Json::text(match_name(rule.match_mode))),
            (
                "conditions",
                Json::List(
                    rule.conditions
                        .iter()
                        .map(|condition| self.condition(condition))
                        .collect::<Result<_, _>>()?,
                ),
            ),
            ("category", Json::optional_id(category)),
            ("transfer_account", Json::optional_id(transfer)),
            ("payee", Json::optional_text(rule.actions.payee.as_deref())),
            (
                "tags",
                Json::List(rule.actions.tags.iter().map(|&tag| Json::id(tag)).collect()),
            ),
            (
                "sub_rules",
                Json::List(
                    node.sub_rules
                        .iter()
                        .map(|sub| self.rule(sub))
                        .collect::<Result<_, _>>()?,
                ),
            ),
        ]))
    }

    fn condition(&self, condition: &Condition) -> Result<Json, ExportError> {
        let fields = match condition {
            Condition::Text {
                field,
                operator,
                value,
                case_sensitive,
            } => vec![
                ("field", Json::text(text_field_name(*field))),
                ("operator", Json::text(text_operator_name(*operator))),
                ("text", Json::text(value)),
                ("case_sensitive", Json::Bool(*case_sensitive)),
            ],
            Condition::Amount(test) => {
                let mut fields = vec![("field", Json::text("amount"))];
                match test {
                    AmountTest::Equals(amount) => fields.extend([
                        ("operator", Json::text("equals")),
                        ("amount", self.amount(*amount)?),
                        ("currency", Json::text(amount.currency().as_str())),
                    ]),
                    AmountTest::Between { min, max } => fields.extend([
                        ("operator", Json::text("between")),
                        ("min", self.amount(*min)?),
                        ("max", self.amount(*max)?),
                        ("currency", Json::text(min.currency().as_str())),
                    ]),
                    AmountTest::MoneyIn => fields.push(("operator", Json::text("money_in"))),
                    AmountTest::MoneyOut => fields.push(("operator", Json::text("money_out"))),
                }
                fields
            }
            Condition::BookingDate { first, last } => vec![
                ("field", Json::text("booking_date")),
                ("operator", Json::text("between")),
                ("first", Json::date(*first)),
                ("last", Json::date(*last)),
            ],
            Condition::Currency(currency) => vec![
                ("field", Json::text("currency")),
                ("operator", Json::text("is")),
                ("currency", Json::text(currency.as_str())),
            ],
            Condition::Account(account) => vec![
                ("field", Json::text("account")),
                ("operator", Json::text("is")),
                ("account", Json::id(*account)),
            ],
        };
        Ok(Json::Object(fields))
    }
}

fn account(account: &Account) -> Json {
    Json::Object(vec![
        ("id", Json::id(account.id)),
        ("name", Json::text(&account.name)),
        ("kind", Json::text(kind_name(account.kind))),
        ("currency", Json::text(account.currency.as_str())),
        (
            "type",
            account.account_type.map_or(Json::Null, |account_type| {
                Json::text(type_name(account_type))
            }),
        ),
        ("closed", Json::Bool(account.closed)),
        ("parent", Json::optional_id(account.parent)),
        ("number", Json::optional_text(account.number.as_deref())),
        ("notes", Json::optional_text(account.notes.as_deref())),
        ("institution", Json::optional_id(account.institution)),
    ])
}

fn bank_link(link: &BankLink) -> Json {
    Json::Object(vec![
        ("account", Json::id(link.account)),
        ("iban", Json::optional_text(link.iban.as_deref())),
        ("bank_code", Json::optional_text(link.bank_code.as_deref())),
        ("number", Json::optional_text(link.number.as_deref())),
        (
            "last_fetched",
            link.last_fetched_on.map_or(Json::Null, Json::date),
        ),
    ])
}

fn view(view: &ViewData) -> Json {
    Json::Object(vec![
        ("id", Json::id(view.id)),
        ("document", Json::text(&view.document)),
    ])
}

fn category_group(group: &CategoryGroup) -> Json {
    let members = group
        .members
        .iter()
        .map(|member| match *member {
            GroupMember::Category(category) => Json::Object(vec![("category", Json::id(category))]),
            GroupMember::Group(inner) => Json::Object(vec![("group", Json::id(inner))]),
        })
        .collect();
    Json::Object(vec![
        ("id", Json::id(group.id)),
        ("name", Json::text(&group.name)),
        ("kind", Json::text(name_of(&GROUP_KINDS, group.kind))),
        ("members", Json::List(members)),
    ])
}

fn institution(institution: &Institution) -> Json {
    Json::Object(vec![
        ("id", Json::id(institution.id)),
        ("name", Json::text(&institution.name)),
        (
            "bank_code",
            Json::optional_text(institution.bank_code.as_deref()),
        ),
        (
            "contact",
            Json::optional_text(institution.contact.as_deref()),
        ),
        (
            "address",
            Json::optional_text(institution.address.as_deref()),
        ),
        ("phone", Json::optional_text(institution.phone.as_deref())),
    ])
}

fn payee(payee: &Payee) -> Json {
    let (recognition, key_words) = match &payee.recognition {
        PayeeRecognition::Never => ("never", Json::Null),
        PayeeRecognition::ByName => ("name", Json::Null),
        PayeeRecognition::ByKeyWords(words) => (
            "key_words",
            Json::List(words.iter().map(|word| Json::text(word)).collect()),
        ),
    };
    Json::Object(vec![
        ("id", Json::id(payee.id)),
        ("name", Json::text(&payee.name)),
        ("address", Json::optional_text(payee.address.as_deref())),
        ("email", Json::optional_text(payee.email.as_deref())),
        ("phone", Json::optional_text(payee.phone.as_deref())),
        ("reference", Json::optional_text(payee.reference.as_deref())),
        ("recognition", Json::text(recognition)),
        ("key_words", key_words),
        ("ignore_case", Json::Bool(payee.recognition_ignores_case)),
    ])
}

fn tag(tag: &Tag) -> Json {
    Json::Object(vec![
        ("id", Json::id(tag.id)),
        ("name", Json::text(&tag.name)),
    ])
}

fn rate(rate: &DatedRate) -> Json {
    Json::Object(vec![
        ("id", Json::id(rate.id)),
        ("date", Json::date(rate.date)),
        ("from", Json::text(rate.from.as_str())),
        ("to", Json::text(rate.to.as_str())),
        ("rate", Json::Text(rate.rate.to_string())),
        ("source", Json::text(source_name(rate.source))),
    ])
}

/// The amounts an amount condition names, lowest first.
fn amount_range(test: AmountTest) -> (Option<Money>, Option<Money>) {
    match test {
        AmountTest::Equals(amount) => (Some(amount), None),
        AmountTest::Between { min, max } => (Some(min), Some(max)),
        AmountTest::MoneyIn | AmountTest::MoneyOut => (None, None),
    }
}

// The words of the format. They are keys of the file, not text for users:
// the same in every language, and never changed within a version
// (`docs/EXPORT_FORMAT.md`). Most are the words the book itself stores
// (`docs/BOOK_FORMAT.md`).

const ROUNDING_MODES: [(RoundingMode, &str); 7] = [
    (RoundingMode::HalfAwayFromZero, "half_away_from_zero"),
    (RoundingMode::HalfEven, "half_even"),
    (RoundingMode::HalfTowardZero, "half_toward_zero"),
    (RoundingMode::TowardZero, "toward_zero"),
    (RoundingMode::AwayFromZero, "away_from_zero"),
    (RoundingMode::Floor, "floor"),
    (RoundingMode::Ceiling, "ceiling"),
];

const KINDS: [(AccountKind, &str); 5] = [
    (AccountKind::Asset, "asset"),
    (AccountKind::Liability, "liability"),
    (AccountKind::Income, "income"),
    (AccountKind::Expense, "expense"),
    (AccountKind::Equity, "equity"),
];

const BUDGET_EVERY: [(BudgetEvery, &str); 4] = [
    (BudgetEvery::Month, "month"),
    (BudgetEvery::Quarter, "quarter"),
    (BudgetEvery::Year, "year"),
    (BudgetEvery::Range, "range"),
];

const SCHEDULE_UNITS: [(ScheduleUnit, &str); 3] = [
    (ScheduleUnit::Week, "week"),
    (ScheduleUnit::Month, "month"),
    (ScheduleUnit::Year, "year"),
];
const OCCURRENCE_STATUSES: [(bool, &str); 2] = [(true, "matched"), (false, "skipped")];
const GROUP_KINDS: [(GroupKind, &str); 2] = [
    (GroupKind::Expense, "expense"),
    (GroupKind::Income, "income"),
];

const TYPES: [(AccountType, &str); 4] = [
    (AccountType::Checking, "checking"),
    (AccountType::Savings, "savings"),
    (AccountType::Cash, "cash"),
    (AccountType::CreditCard, "credit_card"),
];

/// Version 1 has only the first one.
const SOURCES: [(RateSource, &str); 2] = [
    (RateSource::Manual, "manual"),
    (RateSource::Changeover, "changeover"),
];

const MATCH_MODES: [(MatchMode, &str); 2] = [(MatchMode::All, "all"), (MatchMode::Any, "any")];

/// Version 4 and later.
const STATUSES: [(PartStatus, &str); 2] = [
    (PartStatus::Cleared, "cleared"),
    (PartStatus::Reconciled, "reconciled"),
];

/// The words for how a payee is recognized, version 4 and later: `never`,
/// `name`, or `key_words` with the words listed.
const RECOGNITIONS: [&str; 3] = ["never", "name", "key_words"];

const TEXT_FIELDS: [(TextField, &str); 4] = [
    (TextField::OtherPartyName, "other_party_name"),
    (TextField::OtherPartyIban, "other_party_iban"),
    (TextField::RemittanceInformation, "remittance_information"),
    (TextField::Payee, "payee"),
];

const TEXT_OPERATORS: [(TextOperator, &str); 5] = [
    (TextOperator::Contains, "contains"),
    (TextOperator::Equals, "equals"),
    (TextOperator::StartsWith, "starts_with"),
    (TextOperator::EndsWith, "ends_with"),
    (TextOperator::Matches, "matches"),
];

/// The word for `value` in `table`. Every table above lists every value.
fn name_of<T: PartialEq + Copy>(table: &[(T, &'static str)], value: T) -> &'static str {
    table
        .iter()
        .find(|(listed, _)| *listed == value)
        .map(|(_, name)| *name)
        .expect("every value has a word in the format")
}

fn rounding_name(mode: RoundingMode) -> &'static str {
    name_of(&ROUNDING_MODES, mode)
}

fn kind_name(kind: AccountKind) -> &'static str {
    name_of(&KINDS, kind)
}

fn type_name(account_type: AccountType) -> &'static str {
    name_of(&TYPES, account_type)
}

fn source_name(source: RateSource) -> &'static str {
    name_of(&SOURCES, source)
}

fn match_name(mode: MatchMode) -> &'static str {
    name_of(&MATCH_MODES, mode)
}

fn status_name(status: PartStatus) -> &'static str {
    name_of(&STATUSES, status)
}

fn text_field_name(field: TextField) -> &'static str {
    name_of(&TEXT_FIELDS, field)
}

fn text_operator_name(operator: TextOperator) -> &'static str {
    name_of(&TEXT_OPERATORS, operator)
}

#[cfg(test)]
mod tests;
