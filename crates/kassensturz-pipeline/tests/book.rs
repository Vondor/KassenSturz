// SPDX-FileCopyrightText: 2026 KassenSturz contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The complete export: a whole book exported, read back into a new book
//! and compared (D-029, D-046). All data is made up (AGENTS.md §3.1 rule 2);
//! the IBAN is the example for Germany in SWIFT's IBAN Registry (D-055).

use kassensturz_core::{
    Account, AccountId, AccountKind, AccountType, Actions, AmountTest, BankLink, BookTo, Condition,
    CurrencyCode, Date, DatedRate, DatedRateId, ExchangeRate, ForeignAmount, ImportedDetails,
    MatchMode, Money, RateSource, RoundingMode, Rule, RuleId, Split, TextField, TextOperator,
    Transaction, TransactionId, ViewKind,
};
use kassensturz_core::{BudgetEvery, GroupKind, GroupMember};
use kassensturz_core::{Decided, ScheduleError, ScheduleUnit};
use kassensturz_export::{BookData, BookExport, ExportData, export, read_book};
use kassensturz_pipeline::{export_book, fill_book};
use kassensturz_store::{
    Book, HistoryRetention, MAX_CURRENCY_TOTAL, NewRecurringMove, NewSchedule, StoreError,
};

const EUR: CurrencyCode = match CurrencyCode::new("EUR") {
    Ok(code) => code,
    Err(_) => panic!("EUR is a valid code"),
};
const USD: CurrencyCode = match CurrencyCode::new("USD") {
    Ok(code) => code,
    Err(_) => panic!("USD is a valid code"),
};
const JPY: CurrencyCode = match CurrencyCode::new("JPY") {
    Ok(code) => code,
    Err(_) => panic!("JPY is a valid code"),
};

fn eur(minor_units: i64) -> Money {
    Money::from_minor_units(minor_units, EUR)
}

fn usd(minor_units: i64) -> Money {
    Money::from_minor_units(minor_units, USD)
}

fn day(day: i8) -> Date {
    Date::new(2026, 10, day).expect("a valid date")
}

fn add(
    book: &mut Book,
    name: &str,
    kind: AccountKind,
    account_type: Option<AccountType>,
    currency: CurrencyCode,
    parent: Option<AccountId>,
) -> AccountId {
    let id = AccountId::generate();
    book.add_account(&Account {
        id,
        name: name.into(),
        kind,
        currency,
        account_type,
        parent,
        closed: false,
        number: None,
        notes: None,
        institution: None,
    })
    .expect("account added");
    id
}

fn add_transaction(
    book: &mut Book,
    date: Date,
    payee: Option<&str>,
    splits: Vec<Split>,
) -> Transaction {
    let transaction = Transaction::new(
        TransactionId::generate(),
        date,
        payee.map(str::to_owned),
        splits,
    )
    .expect("balanced");
    book.add_transaction(&transaction).expect("added");
    transaction
}

/// A purchase as an import adds it: the account's part with what the bank
/// delivered, and a part without a category yet (D-083).
fn imported(book: &mut Book, account: AccountId, minor_units: i64, date: Date, other_party: &str) {
    let mut own = Split::new(account, eur(minor_units));
    own.imported = Some(ImportedDetails {
        bank_id: Some(format!("{date}-{minor_units}")),
        booking_date: Some(date),
        value_date: date.tomorrow().ok(),
        other_party_name: Some(other_party.into()),
        other_party_iban: Some("DE89 3704 0044 0532 0130 00".into()),
        remittance_information: Some(format!("{other_party} \"card\" payment\nline two")),
    });
    add_transaction(
        book,
        date,
        None,
        vec![own, Split::uncategorized(eur(-minor_units))],
    );
}

fn rule(name: &str, conditions: Vec<Condition>, book_to: Option<BookTo>) -> Rule {
    Rule {
        id: RuleId::generate(),
        name: name.into(),
        match_mode: MatchMode::All,
        conditions,
        actions: Actions {
            book_to,
            payee: None,
            tags: Vec::new(),
        },
    }
}

fn text(field: TextField, operator: TextOperator, value: &str) -> Condition {
    Condition::Text {
        field,
        operator,
        value: value.into(),
        case_sensitive: false,
    }
}

/// A book with something of everything a book holds: settings, three
/// currencies, every kind of account, a closed one and a category tree,
/// rates, a part in another currency converted with a rate, what a bank
/// delivered, Rules with every kind of condition, and parts the Rules booked,
/// one of them by a Rule removed since.
fn household() -> Book {
    let mut book = Book::create_in_memory().expect("book created");
    book.set_rounding_mode(RoundingMode::HalfEven).expect("set");
    book.set_history_retention(HistoryRetention::Days(90))
        .expect("set");
    for currency in [EUR, USD, JPY] {
        book.use_currency(currency).expect("used");
    }
    let checking = add(
        &mut book,
        "Checking",
        AccountKind::Asset,
        Some(AccountType::Checking),
        EUR,
        None,
    );
    let card = add(
        &mut book,
        "Credit card",
        AccountKind::Liability,
        Some(AccountType::CreditCard),
        EUR,
        None,
    );
    let old = add(
        &mut book,
        "Old savings",
        AccountKind::Asset,
        Some(AccountType::Savings),
        EUR,
        None,
    );
    // The checking account is filled from the bank account with SWIFT's
    // example IBAN and was fetched once; the card is linked by its number
    // (M4.4a, D-148).
    book.link_bank_account(&BankLink {
        account: checking,
        iban: Some("DE89370400440532013000".into()),
        bank_code: None,
        number: None,
        last_fetched_on: None,
    })
    .expect("linked");
    book.note_bank_fetch(checking, day(20)).expect("fetched");
    book.link_bank_account(&BankLink {
        account: card,
        iban: None,
        bank_code: Some("37040044".into()),
        number: Some("4000 0000 0000 0001".into()),
        last_fetched_on: None,
    })
    .expect("linked");
    // A dashboard and two views, one of them moved to the front (D-278).
    for (kind, name) in [
        ("dashboard", "Übersicht"),
        ("view", "Spending by month"),
        ("view", "Savings rate"),
    ] {
        book.add_view(&format!(
            r#"{{"format":"kassensturz-dashboard","version":1,"kind":"{kind}","name":"{name}","components":[]}}"#
        ))
        .expect("view saved");
    }
    let last = book.views(Some(ViewKind::View)).expect("read")[1].id;
    book.move_view(last, 0).expect("moved");
    let cash = add(
        &mut book,
        "Dollars",
        AccountKind::Asset,
        Some(AccountType::Cash),
        USD,
        None,
    );
    let start = add(
        &mut book,
        "Starting balances",
        AccountKind::Equity,
        None,
        EUR,
        None,
    );
    let salary = add(&mut book, "Salary", AccountKind::Income, None, EUR, None);
    let food = add(&mut book, "Food", AccountKind::Expense, None, EUR, None);
    let groceries = add(
        &mut book,
        "Groceries",
        AccountKind::Expense,
        None,
        EUR,
        Some(food),
    );
    let bakery = add(
        &mut book,
        "Bakery",
        AccountKind::Expense,
        None,
        EUR,
        Some(groceries),
    );
    let travel = add(&mut book, "Travel", AccountKind::Expense, None, USD, None);
    // Category groups (D-290): "Household" holds "Trips", which comes after
    // it once it is moved to the front, and a category made later shares
    // its name; Bakery is hidden from charts.
    let trips = book
        .add_category_group(
            "Trips",
            GroupKind::Expense,
            &[GroupMember::Category(travel)],
        )
        .expect("group added");
    let household = book
        .add_category_group(
            "Household",
            GroupKind::Expense,
            &[
                GroupMember::Category(groceries),
                GroupMember::Group(trips),
                GroupMember::Category(bakery),
            ],
        )
        .expect("group added");
    book.move_category_group(household, 0).expect("moved");
    book.add_category_group(
        "Earned",
        GroupKind::Income,
        &[GroupMember::Category(salary)],
    )
    .expect("group added");
    add(
        &mut book,
        "Household",
        AccountKind::Expense,
        None,
        EUR,
        None,
    );
    book.set_hidden_categories(&[bakery]).expect("hidden");
    // Budgets (D-344, D-345): a monthly one for Groceries whose amount
    // changes from November on, stopped after the year, and one for some
    // days of Travel, in dollars like the category.
    let on = |year, month, day| Date::new(year, month, day).expect("valid date");
    let monthly = book
        .add_budget(
            &[groceries],
            &[],
            BudgetEvery::Month,
            on(2026, 9, 1),
            None,
            Money::from_minor_units(40_000, EUR),
            true,
        )
        .expect("budget added");
    book.edit_budget_amount(
        monthly,
        on(2026, 11, 1),
        Money::from_minor_units(42_550, EUR),
        false,
    )
    .expect("budget changed");
    book.set_budget_last_day(monthly, Some(on(2026, 12, 31)))
        .expect("budget stopped");
    book.add_budget(
        &[travel],
        &[],
        BudgetEvery::Range,
        on(2026, 7, 10),
        Some(on(2026, 7, 24)),
        Money::from_minor_units(150_000, USD),
        false,
    )
    .expect("budget added");

    let rate = DatedRate {
        id: DatedRateId::generate(),
        date: day(1),
        from: USD,
        to: EUR,
        rate: "0.9210".parse::<ExchangeRate>().expect("valid"),
        source: RateSource::Manual,
    };
    book.add_rate(&rate).expect("added");
    book.add_rate(&DatedRate {
        id: DatedRateId::generate(),
        date: day(2),
        from: EUR,
        to: USD,
        rate: "1.0856".parse::<ExchangeRate>().expect("valid"),
        source: RateSource::Manual,
    })
    .expect("added");

    add_transaction(
        &mut book,
        day(1),
        Some("Opening balance"),
        vec![
            Split::new(checking, eur(100_000)),
            Split::new(start, eur(-100_000)),
        ],
    );
    add_transaction(
        &mut book,
        day(1),
        None,
        vec![Split::new(old, eur(5_000)), Split::new(start, eur(-5_000))],
    );
    add_transaction(
        &mut book,
        day(2),
        None,
        vec![
            Split::new(old, eur(-5_000)),
            Split::new(checking, eur(5_000)),
        ],
    );
    // A yearly plan on the old savings account, paused, that comes back
    // although the account is closed after it (D-769).
    let interest = book
        .add_schedule(&NewSchedule {
            name: "Interest".into(),
            account: old,
            amount: eur(1_234),
            tolerance: eur(100),
            category: None,
            party_iban: None,
            party_name: Some("Example Savings Bank".into()),
            unit: ScheduleUnit::Year,
            every: 2,
            anchor: day(1),
            track_from: day(31),
            ends_on: Some(Date::new(2030, 12, 31).expect("a valid date")),
        })
        .expect("planned");
    book.set_schedule_paused(interest, true).expect("paused");
    book.close_account(old).expect("closed");
    add_transaction(
        &mut book,
        day(3),
        Some("Example Employer"),
        vec![
            Split::new(checking, eur(250_000)),
            Split::new(salary, eur(-250_000)),
        ],
    );
    // Dollars bought with euros, converted with the price table's rate; and
    // a hotel paid in dollars whose euro value the bank gave.
    let (euros, used) = book.convert(usd(10_000), EUR, day(4)).expect("converted");
    let mut dollars = Split::new(cash, euros);
    dollars.foreign = Some(ForeignAmount {
        amount: usd(10_000),
        rate: Some(used),
    });
    add_transaction(
        &mut book,
        day(4),
        Some("Exchange office"),
        vec![
            dollars,
            Split::new(checking, euros.checked_neg().expect("small")),
        ],
    );
    let mut hotel = Split::new(travel, eur(9_000));
    hotel.foreign = Some(ForeignAmount {
        amount: usd(9_800),
        rate: None,
    });
    add_transaction(
        &mut book,
        day(5),
        Some("Hotel"),
        vec![Split::new(card, eur(-9_000)), hotel],
    );
    // Several parts, and a part booked to the same account twice.
    add_transaction(
        &mut book,
        day(6),
        Some("Market"),
        vec![
            Split::new(checking, eur(-3_000)),
            Split::new(groceries, eur(2_000)),
            Split::new(bakery, eur(500)),
            Split::new(bakery, eur(500)),
        ],
    );

    // Rules with every kind of condition; one with a sub-Rule.
    let bread = rule(
        "Bread",
        vec![text(
            TextField::OtherPartyName,
            TextOperator::Contains,
            "Bakery",
        )],
        Some(BookTo::Category(bakery)),
    );
    let mut market = rule(
        "Market",
        vec![
            text(
                TextField::OtherPartyName,
                TextOperator::StartsWith,
                "Market",
            ),
            text(
                TextField::OtherPartyIban,
                TextOperator::Equals,
                "DE89370400440532013000",
            ),
            Condition::Text {
                field: TextField::RemittanceInformation,
                operator: TextOperator::Matches,
                value: "^Market.*$".into(),
                case_sensitive: true,
            },
            Condition::Amount(AmountTest::Between {
                min: eur(-5_000),
                max: eur(-100),
            }),
            Condition::Amount(AmountTest::MoneyOut),
            Condition::BookingDate {
                first: day(1),
                last: day(31),
            },
            Condition::Currency(EUR),
            Condition::Account(checking),
        ],
        Some(BookTo::Category(groceries)),
    );
    market.actions.payee = Some("Market".into());
    let organic = rule(
        "Organic",
        vec![
            text(TextField::Payee, TextOperator::EndsWith, "Organic"),
            Condition::Amount(AmountTest::Equals(eur(-999))),
            Condition::Amount(AmountTest::MoneyIn),
        ],
        None,
    );
    let mut transfer = rule(
        "To the card",
        vec![text(
            TextField::OtherPartyName,
            TextOperator::Contains,
            "Card bill",
        )],
        Some(BookTo::Transfer(card)),
    );
    transfer.match_mode = MatchMode::Any;
    let gone = rule(
        "Gone",
        vec![text(
            TextField::OtherPartyName,
            TextOperator::Contains,
            "Kiosk",
        )],
        Some(BookTo::Category(food)),
    );
    book.add_rule(&bread, None).expect("added");
    book.add_rule(&market, None).expect("added");
    book.add_rule(&organic, Some(market.id)).expect("added");
    book.add_rule(&transfer, None).expect("added");
    book.add_rule(&gone, None).expect("added");

    imported(&mut book, checking, -450, day(7), "Bakery Sunrise");
    imported(&mut book, checking, -1_250, day(8), "Kiosk");
    imported(&mut book, checking, -777, day(9), "Somebody else");
    book.run_rules().expect("ran");
    book.remove_rule(gone.id).expect("removed");
    // The bakery every week from the 7th: the entry on the 7th is matched,
    // the 14th is skipped (D-769).
    let bread = book
        .add_schedule(&NewSchedule {
            name: "Bread".into(),
            account: checking,
            amount: eur(-450),
            tolerance: eur(0),
            category: Some(bakery),
            party_iban: Some("DE89370400440532013000".into()),
            party_name: None,
            unit: ScheduleUnit::Week,
            every: 1,
            anchor: day(7),
            track_from: day(7),
            ends_on: None,
        })
        .expect("planned");
    let matched = book.match_schedules(day(10), None).expect("matched");
    assert_eq!(matched.matched.len(), 1);
    book.skip_schedule_occurrence(bread, day(14))
        .expect("skipped");

    // Two monthly moves the user asked to join by themselves (D-749): one
    // with the other party the paying side named, one without any (B-263).
    book.add_recurring_move(&NewRecurringMove {
        from_account: checking,
        to_account: old,
        amount: eur(20_000),
        day_of_month: 5,
        from_party_iban: Some("DE89370400440532013000".into()),
        from_party_name: Some("Alex Example".into()),
        created_on: day(1),
    })
    .expect("remembered");
    book.add_recurring_move(&NewRecurringMove {
        from_account: old,
        to_account: checking,
        amount: eur(1_550),
        day_of_month: 31,
        from_party_iban: None,
        from_party_name: None,
        created_on: day(2),
    })
    .expect("remembered");

    // The card bill, paid from checking on the 20th and booked by the
    // card's bank on the 21st, joined into a Transfer: the card's part keeps
    // the date and payee the card showed (D-108).
    let paid = add_transaction(
        &mut book,
        day(20),
        Some("Example Card Services"),
        vec![
            Split::new(checking, eur(-9_840)),
            Split::uncategorized(eur(9_840)),
        ],
    );
    let received = add_transaction(
        &mut book,
        day(21),
        Some("Alex Example"),
        vec![
            Split::new(card, eur(9_840)),
            Split::uncategorized(eur(-9_840)),
        ],
    );
    book.join_transfer(paid.id(), received.id())
        .expect("joined");
    book
}

fn complete(book: &Book) -> BookData {
    match export_book(book).expect("gathered") {
        ExportData::Book(data) => data,
        _ => panic!("a book was gathered"),
    }
}

#[test]
fn a_book_comes_back_from_its_export_as_it_was() {
    let book = household();
    let data = complete(&book);
    // Everything is there: the marks of both Rules, one removed since.
    assert_eq!(data.currencies.len(), 3);
    assert_eq!(data.accounts.len(), 11);
    assert_eq!(data.rates.len(), 2);
    assert_eq!(data.transactions.len(), 11);
    let card_part = data
        .transactions
        .iter()
        .flat_map(|transaction| transaction.splits())
        .find(|part| part.own_date.is_some())
        .expect("the card's part of the Transfer");
    assert_eq!(
        (card_part.own_date, card_part.own_payee.as_deref()),
        (Some(day(21)), Some("Alex Example"))
    );
    assert_eq!(data.rule_marks.len(), 2);
    assert_eq!(
        data.rule_marks
            .iter()
            .filter(|mark| mark.rule.is_none())
            .count(),
        1
    );
    assert_eq!(data.bank_links, book.bank_links().expect("read"));
    // Both plans, the paused one too, with what was decided.
    assert_eq!(data.schedules.len(), 2);
    assert_eq!(
        data.schedules
            .iter()
            .map(|plan| plan.decided.len())
            .sum::<usize>(),
        2
    );
    // Both remembered monthly moves are in the export, with their IDs (B-263).
    assert_eq!(data.recurring_moves.len(), 2);
    assert_eq!(data.recurring_moves, book.recurring_moves().expect("read"));
    assert_eq!(data.bank_links.len(), 2);
    assert_eq!(data.bank_links[0].last_fetched_on, Some(day(20)));
    // Dashboards first, then the views in the order of their list.
    let names: Vec<String> = book
        .views(None)
        .expect("read")
        .into_iter()
        .map(|view| view.name)
        .collect();
    assert_eq!(names, ["Übersicht", "Savings rate", "Spending by month"]);
    assert_eq!(
        data.views.iter().map(|view| view.id).collect::<Vec<_>>(),
        book.views(None)
            .expect("read")
            .iter()
            .map(|view| view.id)
            .collect::<Vec<_>>()
    );

    let file = export(&BookExport, &ExportData::Book(data.clone())).expect("written");
    let read = read_book(&file).expect("read back");
    assert_eq!(read, data);

    let mut copy = Book::create_in_memory().expect("book created");
    fill_book(&mut copy, &read).expect("filled");
    // The new book holds the same: written again, it gives the same file.
    assert_eq!(complete(&copy), data);
    let again = export(&BookExport, &export_book(&copy).expect("gathered")).expect("written");
    assert_eq!(
        String::from_utf8(again).expect("UTF-8"),
        String::from_utf8(file).expect("UTF-8")
    );

    for account in book.all_accounts().expect("read") {
        assert_eq!(
            copy.balance(account.id).expect("balance"),
            book.balance(account.id).expect("balance"),
        );
        assert_eq!(
            copy.register(account.id).expect("register"),
            book.register(account.id).expect("register"),
        );
    }
    assert_eq!(
        copy.categories().expect("read"),
        book.categories().expect("read")
    );
    assert_eq!(copy.rules().expect("read"), book.rules().expect("read"));
    // The plans with their IDs, and their matched and skipped payments.
    assert_eq!(
        copy.schedules().expect("read"),
        book.schedules().expect("read")
    );
    assert_eq!(
        copy.decided_occurrences().expect("read"),
        book.decided_occurrences().expect("read")
    );
    // The remembered monthly moves survive the round trip with their IDs,
    // amounts, days and other parties, so the new book still joins them by
    // itself (B-263).
    assert_eq!(
        copy.recurring_moves().expect("read"),
        book.recurring_moves().expect("read")
    );
    assert_eq!(copy.recurring_moves().expect("read").len(), 2);
    assert_eq!(
        copy.bank_links().expect("read"),
        book.bank_links().expect("read")
    );
    // The documents come back with their IDs, places and every byte.
    assert_eq!(
        copy.views(None).expect("read"),
        book.views(None).expect("read")
    );
    // The groups with their IDs, places and members, and the hidden
    // categories (D-290).
    assert_eq!(
        copy.category_groups().expect("read"),
        book.category_groups().expect("read")
    );
    assert_eq!(copy.category_groups().expect("read").len(), 3);
    assert_eq!(
        copy.hidden_categories().expect("read"),
        book.hidden_categories().expect("read")
    );
    assert_eq!(copy.hidden_categories().expect("read").len(), 1);
    // The budgets with their IDs, days and dated amounts (D-345).
    assert_eq!(copy.budgets().expect("read"), book.budgets().expect("read"));
    assert_eq!(copy.budgets().expect("read").len(), 2);
    assert_eq!(copy.budgets().expect("read")[0].amounts.len(), 2);
    assert_eq!(copy.rounding_mode().expect("read"), RoundingMode::HalfEven);
    assert_eq!(
        copy.history_retention().expect("read"),
        HistoryRetention::Days(90)
    );
    // The new book starts without a history; changes are recorded from now.
    assert_eq!(copy.history().expect("read"), vec![]);
}

/// A locked transaction stays locked in a book made from the complete
/// export (D-1018, B-490, D-1025), without an entry in the new book's
/// history, and the Rules leave it alone there too.
#[test]
fn a_locked_transaction_stays_locked_through_the_export() {
    let mut book = household();
    let locked = book.transactions().expect("read")[0].id();
    assert!(book.set_transaction_locked(locked, true).expect("locked"));
    let data = complete(&book);
    assert_eq!(data.locked_transactions, vec![locked]);

    let file = export(&BookExport, &ExportData::Book(data.clone())).expect("written");
    let read = read_book(&file).expect("read back");
    assert_eq!(read.locked_transactions, vec![locked]);
    let mut copy = Book::create_in_memory().expect("book created");
    fill_book(&mut copy, &read).expect("filled");
    assert_eq!(
        copy.locked_transactions().expect("read"),
        book.locked_transactions().expect("read")
    );
    assert!(copy.transaction_locked(locked).expect("read"));
    assert_eq!(copy.history().expect("read"), vec![]);
    assert_eq!(complete(&copy), data);
    // The user can still unlock it there, as one change.
    assert!(
        copy.set_transaction_locked(locked, false)
            .expect("unlocked")
    );
    assert_eq!(copy.history().expect("read").len(), 1);

    // A lock on a transaction the data doesn't have is refused, and the
    // book stays empty.
    let unknown = kassensturz_core::TransactionId::from_bytes([7; 16]);
    let mut wrong = data;
    wrong.locked_transactions.push(unknown);
    let mut other = Book::create_in_memory().expect("book created");
    assert!(matches!(
        fill_book(&mut other, &wrong),
        Err(StoreError::UnknownTransaction(id)) if id == unknown
    ));
    assert!(other.is_empty().expect("read"));
}

#[test]
fn a_book_that_keeps_its_history_forever_says_so() {
    let mut book = Book::create_in_memory().expect("book created");
    book.set_history_retention(HistoryRetention::Forever)
        .expect("set");
    let data = complete(&book);
    assert_eq!(data.history_keep_days, None);
    let mut copy = Book::create_in_memory().expect("book created");
    fill_book(&mut copy, &data).expect("filled");
    assert_eq!(
        copy.history_retention().expect("read"),
        HistoryRetention::Forever
    );
}

#[test]
fn only_a_new_book_is_filled() {
    let data = complete(&household());
    let mut book = Book::create_in_memory().expect("book created");
    book.use_currency(EUR).expect("used");
    assert!(matches!(
        fill_book(&mut book, &data),
        Err(StoreError::NotEmpty)
    ));
}

/// Fills a new book with `data` and returns the error, checking that the
/// book stayed empty.
fn refused(data: &BookData) -> StoreError {
    let mut book = Book::create_in_memory().expect("book created");
    let error = fill_book(&mut book, data).expect_err("refused");
    assert_eq!(book.currencies().expect("read"), vec![]);
    assert_eq!(book.all_accounts().expect("read"), vec![]);
    assert_eq!(book.history().expect("read"), vec![]);
    error
}

#[test]
fn what_a_book_would_refuse_is_refused_and_the_book_stays_empty() {
    let data = complete(&household());

    // A transaction booked to an account the file doesn't have.
    let mut broken = data.clone();
    let checking = broken.accounts[0].id;
    broken.accounts.remove(0);
    broken.rules.clear();
    assert!(matches!(refused(&broken), StoreError::UnknownAccount(id) if id == checking));

    // A remembered move between an account and itself, one for an account
    // the file doesn't have, and one given twice.
    let mut broken = data.clone();
    broken.recurring_moves[0].to_account = broken.recurring_moves[0].from_account;
    assert!(matches!(refused(&broken), StoreError::RecurringMove(_)));
    let mut broken = data.clone();
    broken.recurring_moves[0].to_account = AccountId::generate();
    assert!(matches!(refused(&broken), StoreError::UnknownAccount(_)));
    let mut broken = data.clone();
    let mut twice = broken.recurring_moves[0].clone();
    twice.id = kassensturz_core::RecurringMoveId::generate();
    broken.recurring_moves.push(twice);
    assert!(matches!(
        refused(&broken),
        StoreError::RecurringMoveExists { .. }
    ));

    // A closed account that still holds money.
    let mut broken = data.clone();
    let open = broken
        .accounts
        .iter_mut()
        .find(|account| account.name == "Checking")
        .expect("listed");
    open.closed = true;
    assert!(matches!(
        refused(&broken),
        StoreError::AccountNotEmpty { .. }
    ));

    // Categories inside each other in a loop.
    let mut broken = data.clone();
    let food = broken
        .accounts
        .iter()
        .find(|account| account.name == "Food")
        .expect("listed")
        .id;
    let bakery = broken
        .accounts
        .iter()
        .find(|account| account.name == "Bakery")
        .expect("listed")
        .id;
    broken
        .accounts
        .iter_mut()
        .find(|account| account.id == food)
        .expect("listed")
        .parent = Some(bakery);
    assert!(matches!(
        refused(&broken),
        StoreError::CategoryInsideItself(_)
    ));

    // Two accounts with one name.
    let mut broken = data.clone();
    broken.accounts[1].name = broken.accounts[0].name.to_uppercase();
    assert!(matches!(
        refused(&broken),
        StoreError::DuplicateAccountName { .. }
    ));

    // A plan whose payment names an entry the file doesn't have, and one
    // that ends before it starts (D-769).
    let mut broken = data.clone();
    let paid = broken
        .schedules
        .iter_mut()
        .flat_map(|plan| plan.decided.iter_mut())
        .find(|(_, decided)| matches!(decided, Decided::Matched(_)))
        .expect("a matched payment");
    paid.1 = Decided::Matched(TransactionId::generate());
    assert!(matches!(
        refused(&broken),
        StoreError::UnknownTransaction(_)
    ));
    let mut broken = data.clone();
    broken.schedules[0].schedule.ends_on = Some(Date::new(2020, 1, 1).expect("a valid date"));
    assert!(matches!(
        refused(&broken),
        StoreError::Schedule(ScheduleError::EndBeforeStart)
    ));

    // Amounts the book couldn't add up (B-269): the transaction balances,
    // but its two sides together don't fit in what the book can total.
    let mut broken = data.clone();
    let plain = broken
        .transactions
        .iter_mut()
        .find(|transaction| {
            transaction.splits().len() == 2
                && transaction
                    .splits()
                    .iter()
                    .all(|split| split.foreign.is_none() && split.original.is_none())
        })
        .expect("a plain transaction");
    let big = MAX_CURRENCY_TOTAL / 2 + 1;
    let currency = plain.currency();
    let mut splits = plain.splits().to_vec();
    splits[0].amount = Money::from_minor_units(big, currency);
    splits[1].amount = Money::from_minor_units(-big, currency);
    *plain = Transaction::new(
        plain.id(),
        plain.booking_date(),
        plain.payee().map(str::to_owned),
        splits,
    )
    .expect("it balances");
    assert!(matches!(refused(&broken), StoreError::AmountOverflow));

    // A part in another currency than its account.
    let mut broken = data;
    let dollars = broken
        .accounts
        .iter_mut()
        .find(|account| account.name == "Dollars")
        .expect("listed");
    dollars.currency = JPY;
    assert!(matches!(
        refused(&broken),
        StoreError::SplitCurrencyMismatch { .. }
    ));
}
