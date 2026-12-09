// SPDX-FileCopyrightText: 2026 KassenSturz contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The complete export: a golden file, reading it back, and every way a file
//! is refused. All data is made up (AGENTS.md §3.1 rule 2); the IBAN is the
//! example for Germany in SWIFT's IBAN Registry (D-055).

use std::fs;
use std::path::PathBuf;

use kassensturz_core::{
    Account, AccountId, AccountKind, AccountType, Actions, AmountTest, Attachment, BankLink,
    BookTo, Condition, Currency, CurrencyCode, Date, DatedRate, DatedRateId, ExchangeRate,
    ForeignAmount, ImportedDetails, Institution, InstitutionId, MatchMode, Money, OriginalAmount,
    PartStatus, Payee, PayeeId, PayeeRecognition, RateSource, RoundingMode, Rule, RuleId, RuleNode,
    Split, SplitId, Tag, TagId, TextField, TextOperator, Transaction, TransactionError,
    TransactionId, ViewId,
};
use kassensturz_core::{Budget, BudgetAmount, BudgetCounts, BudgetEvery, BudgetId};
use kassensturz_core::{CategoryGroup, GroupId, GroupKind, GroupMember};
use kassensturz_core::{
    Decided, RecurringMove, RecurringMoveId, Schedule, ScheduleId, ScheduleUnit,
};
use kassensturz_export::{
    BookData, BookExport, BookedByRule, CsvExport, Expected, ExportData, ExportError, ExportKind,
    Exporter, ExporterInfo, MAX_RULE_DEPTH, ScheduleData, TagByRule, ViewData, export, export_file,
    read_book, read_book_file,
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
const DEM: CurrencyCode = match CurrencyCode::new("DEM") {
    Ok(code) => code,
    Err(_) => panic!("DEM is a valid code"),
};

/// A fixed UUIDv7, so the golden file stays the same: `n` is its last byte.
fn id(n: u8) -> [u8; 16] {
    [
        0x01, 0x9a, 0x00, 0x00, 0x00, 0x00, 0x70, 0x00, 0x80, 0x00, 0, 0, 0, 0, 0, n,
    ]
}

fn eur(minor_units: i64) -> Money {
    Money::from_minor_units(minor_units, EUR)
}

fn date(year: i16, month: i8, day: i8) -> Date {
    Date::new(year, month, day).expect("valid date")
}

fn day(day: i8) -> Date {
    Date::new(2026, 10, day).expect("a valid date")
}

fn account(
    n: u8,
    name: &str,
    kind: AccountKind,
    account_type: Option<AccountType>,
    currency: CurrencyCode,
    parent: Option<u8>,
) -> Account {
    Account {
        id: AccountId::from_bytes(id(n)),
        name: name.into(),
        kind,
        currency,
        account_type,
        parent: parent.map(|parent| AccountId::from_bytes(id(parent))),
        closed: false,
        number: None,
        notes: None,
        institution: None,
    }
}

fn split(n: u8, account: Option<u8>, amount: Money) -> Split {
    Split {
        id: SplitId::from_bytes(id(n)),
        account: account.map(|account| AccountId::from_bytes(id(account))),
        amount,
        foreign: None,
        imported: None,
        original: None,
        own_date: None,
        own_payee: None,
        note: None,
        number: None,
        status: None,
        tags: Vec::new(),
    }
}

fn transaction(n: u8, date: Date, payee: Option<&str>, splits: Vec<Split>) -> Transaction {
    Transaction::new(
        TransactionId::from_bytes(id(n)),
        date,
        payee.map(str::to_owned),
        splits,
    )
    .expect("balanced")
}

fn rule(n: u8, name: &str, conditions: Vec<Condition>, book_to: Option<BookTo>) -> Rule {
    Rule {
        id: RuleId::from_bytes(id(n)),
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

fn rate(n: u8, date: Date, from: CurrencyCode, to: CurrencyCode, rate: &str) -> DatedRate {
    DatedRate {
        id: DatedRateId::from_bytes(id(n)),
        date,
        from,
        to,
        rate: rate.parse::<ExchangeRate>().expect("valid"),
        source: RateSource::Manual,
    }
}

/// A small book with something of everything the format holds, and text
/// that needs care: quotes, a line break, umlauts and a formula.
fn sample() -> BookData {
    let checking = 1;
    let cash = 2;
    let start = 3;
    let food = 4;
    let bakery = 5;
    let travel = 6;
    let bank = 80;
    let mut giro = account(
        checking,
        "Girokonto",
        AccountKind::Asset,
        Some(AccountType::Checking),
        EUR,
        None,
    );
    // The account's number at the bank, and what the user noted about it.
    giro.number = Some("DE89 3704 0044 0532 0130 00".into());
    giro.notes = Some("Joint account\nsince 2020".into());
    giro.institution = Some(InstitutionId::from_bytes(id(bank)));
    let mut closed = account(
        7,
        "Old \"savings\"",
        AccountKind::Asset,
        Some(AccountType::Savings),
        EUR,
        None,
    );
    closed.closed = true;
    // The old savings account was grouped under the current account.
    closed.parent = Some(AccountId::from_bytes(id(checking)));

    let mut bought = split(31, Some(checking), eur(-450));
    bought.number = Some("1001".into());
    bought.status = Some(PartStatus::Reconciled);
    bought.tags = vec![TagId::from_bytes(id(84)), TagId::from_bytes(id(83))];
    bought.imported = Some(ImportedDetails {
        bank_id: Some("2026-10-05-0001".into()),
        booking_date: Some(day(5)),
        value_date: Some(day(6)),
        other_party_name: Some("Bäckerei Sonnenschein".into()),
        other_party_iban: Some("DE89 3704 0044 0532 0130 00".into()),
        remittance_information: Some("=Brötchen\nKarte 4711".into()),
    });
    let mut rolls = split(35, Some(bakery), eur(450));
    rolls.note = Some("Rolls for the weekend".into());
    rolls.status = Some(PartStatus::Cleared);
    let mut dollars = split(41, Some(cash), eur(9_210));
    dollars.foreign = Some(ForeignAmount {
        amount: Money::from_minor_units(10_000, USD),
        rate: Some(rate(12, day(1), USD, EUR, "0.9210")),
    });
    // The cash account shows the exchange a day later, from another payee,
    // as the second side of a joined Transfer would (D-108).
    dollars.own_date = Some(day(5));
    dollars.own_payee = Some("Wechselstube \"Am Markt\"".into());
    let mut hotel = split(51, Some(travel), eur(9_000));
    hotel.foreign = Some(ForeignAmount {
        amount: Money::from_minor_units(9_800, USD),
        rate: None,
    });
    // A purchase of 100.00 DEM from a book kept in marks (D-104).
    let fixed = DEM
        .withdrawn()
        .expect("the table lists the mark")
        .dated_rate(DatedRateId::from_bytes(id(73)));
    let mut paid = split(71, Some(checking), eur(-5_113));
    paid.original = Some(OriginalAmount {
        amount: Money::from_minor_units(-10_000, DEM),
        rate: fixed,
    });
    let mut bread_in_marks = split(72, Some(bakery), eur(5_113));
    bread_in_marks.original = Some(OriginalAmount {
        amount: Money::from_minor_units(10_000, DEM),
        rate: DatedRate {
            id: DatedRateId::from_bytes(id(74)),
            ..fixed
        },
    });

    let mut groceries = rule(
        21,
        "Groceries",
        vec![
            Condition::Text {
                field: TextField::OtherPartyName,
                operator: TextOperator::Matches,
                value: "^B(ä|ae)ckerei".into(),
                case_sensitive: true,
            },
            Condition::Amount(AmountTest::Between {
                min: eur(-5_000),
                max: eur(-1),
            }),
            Condition::Amount(AmountTest::MoneyOut),
            Condition::BookingDate {
                first: day(1),
                last: day(31),
            },
            Condition::Currency(EUR),
            Condition::Account(AccountId::from_bytes(id(checking))),
        ],
        Some(BookTo::Category(AccountId::from_bytes(id(food)))),
    );
    groceries.match_mode = MatchMode::Any;
    let mut bread = rule(
        22,
        "Bread",
        vec![
            Condition::Text {
                field: TextField::RemittanceInformation,
                operator: TextOperator::Contains,
                value: "Brötchen".into(),
                case_sensitive: false,
            },
            Condition::Amount(AmountTest::Equals(eur(-450))),
        ],
        Some(BookTo::Category(AccountId::from_bytes(id(bakery)))),
    );
    bread.actions.payee = Some("Bakery".into());
    bread.actions.tags = vec![TagId::from_bytes(id(83))];
    let cash_rule = rule(
        23,
        "Cash",
        vec![
            Condition::Text {
                field: TextField::Payee,
                operator: TextOperator::StartsWith,
                value: "ATM".into(),
                case_sensitive: false,
            },
            Condition::Amount(AmountTest::MoneyIn),
        ],
        Some(BookTo::Transfer(AccountId::from_bytes(id(cash)))),
    );

    BookData {
        rounding_mode: RoundingMode::HalfEven,
        history_keep_days: Some(30),
        currencies: vec![
            Currency::new(EUR, 2).expect("valid"),
            Currency::new(JPY, 0).expect("valid"),
            Currency::new(USD, 2).expect("valid"),
            Currency::new(DEM, 2).expect("valid"),
        ],
        accounts: vec![
            giro,
            account(
                cash,
                "Dollars",
                AccountKind::Asset,
                Some(AccountType::Cash),
                USD,
                None,
            ),
            closed,
            account(
                start,
                "Starting balances",
                AccountKind::Equity,
                None,
                EUR,
                None,
            ),
            account(food, "Food", AccountKind::Expense, None, EUR, None),
            account(
                bakery,
                "Bakery",
                AccountKind::Expense,
                None,
                EUR,
                Some(food),
            ),
            account(travel, "Travel", AccountKind::Expense, None, USD, None),
        ],
        rates: vec![
            rate(11, day(2), EUR, USD, "1.0850"),
            rate(12, day(1), USD, EUR, "0.9210"),
        ],
        rules: vec![
            RuleNode {
                rule: groceries,
                sub_rules: vec![RuleNode {
                    rule: bread,
                    sub_rules: vec![],
                }],
            },
            RuleNode {
                rule: cash_rule,
                sub_rules: vec![],
            },
        ],
        transactions: vec![
            transaction(
                30,
                day(1),
                Some("Opening balance"),
                vec![
                    split(32, Some(checking), eur(100_000)),
                    split(33, Some(start), eur(-100_000)),
                ],
            ),
            transaction(34, day(5), None, vec![bought, rolls])
                .with_note(Some("Saturday \"shopping\"\nwith the kids".into()))
                .with_entry_date(Some(day(6)))
                .with_tags(vec![TagId::from_bytes(id(83))])
                .with_attachments(vec![
                    Attachment {
                        link: "receipts/2026-10-05-bakery.pdf".into(),
                        title: Some("Receipt".into()),
                    },
                    Attachment {
                        link: "https://example.com/orders/4711".into(),
                        title: None,
                    },
                ]),
            transaction(
                40,
                day(4),
                Some("Exchange office"),
                vec![dollars, split(42, Some(checking), eur(-9_210))],
            ),
            transaction(
                50,
                day(6),
                Some("Hotel"),
                vec![split(52, Some(checking), eur(-9_000)), hotel],
            ),
            transaction(
                60,
                day(7),
                Some("Unknown"),
                vec![split(61, Some(checking), eur(-1)), split(62, None, eur(1))],
            ),
            transaction(70, day(8), Some("Bakery"), vec![paid, bread_in_marks]),
        ],
        rule_marks: vec![
            BookedByRule {
                split: SplitId::from_bytes(id(35)),
                rule: Some(RuleId::from_bytes(id(22))),
            },
            BookedByRule {
                split: SplitId::from_bytes(id(62)),
                rule: None,
            },
        ],
        tags_by_rule: vec![TagByRule {
            transaction: TransactionId::from_bytes(id(34)),
            tag: TagId::from_bytes(id(83)),
            rule: Some(RuleId::from_bytes(id(22))),
        }],
        tags_taken_off: vec![(
            TransactionId::from_bytes(id(70)),
            TagId::from_bytes(id(84)),
        )],
        locked_transactions: vec![TransactionId::from_bytes(id(34))],
        institutions: vec![Institution {
            id: InstitutionId::from_bytes(id(bank)),
            name: "Musterbank \"Musterstadt\"".into(),
            bank_code: Some("37040044".into()),
            contact: Some("Erika Mustermann".into()),
            address: Some("Hauptstraße 1\n12345 Musterstadt\nDeutschland".into()),
            phone: Some("+49 221 0000000".into()),
        }],
        payees: vec![
            Payee {
                id: PayeeId::from_bytes(id(81)),
                name: "Bakery".into(),
                address: Some("Marktplatz 2\n12345 Musterstadt".into()),
                email: Some("hello@bakery.example".into()),
                phone: None,
                reference: Some("Customer 4711".into()),
                recognition: PayeeRecognition::ByKeyWords(vec![
                    "Bäckerei".into(),
                    "Brötchen".into(),
                ]),
                recognition_ignores_case: true,
            },
            Payee {
                id: PayeeId::from_bytes(id(82)),
                name: "Hotel".into(),
                address: None,
                email: None,
                phone: Some("+1 555 0100".into()),
                reference: None,
                recognition: PayeeRecognition::ByName,
                recognition_ignores_case: false,
            },
        ],
        tags: vec![
            Tag {
                id: TagId::from_bytes(id(83)),
                name: "Kids".into(),
            },
            Tag {
                id: TagId::from_bytes(id(84)),
                name: "Weekend".into(),
            },
        ],
        // The current account is filled from the bank account with SWIFT's
        // example IBAN, last fetched on the 8th; the old savings account was
        // linked by its number at the bank and never fetched (D-148).
        bank_links: vec![
            BankLink {
                account: AccountId::from_bytes(id(checking)),
                iban: Some("DE89370400440532013000".into()),
                bank_code: Some("37040044".into()),
                number: None,
                last_fetched_on: Some(day(8)),
            },
            BankLink {
                account: AccountId::from_bytes(id(7)),
                iban: None,
                bank_code: Some("37040044".into()),
                number: Some("0532013001".into()),
                last_fetched_on: None,
            },
        ],
        // A dashboard and a view, as the book keeps them: the document is
        // text, with quotes and a non-ASCII letter that must survive (D-278).
        views: vec![
            ViewData {
                id: ViewId::from_bytes(id(0x61)),
                document: r#"{"format":"kassensturz-dashboard","version":1,"kind":"dashboard","name":"Übersicht","components":[]}"#.into(),
            },
            ViewData {
                id: ViewId::from_bytes(id(0x62)),
                document: r#"{"format":"kassensturz-dashboard","version":1,"kind":"view","name":"Spending \"by month\"","components":[{"id":"c1"}]}"#.into(),
            },
        ],
        // Two groups, the first holding the second, which comes later in
        // the list; one hidden category (D-290).
        groups: vec![
            CategoryGroup {
                id: GroupId::from_bytes(id(0x71)),
                name: "Daily \"needs\"".into(),
                kind: GroupKind::Expense,
                position: 0,
                members: vec![
                    GroupMember::Category(AccountId::from_bytes(id(food))),
                    GroupMember::Group(GroupId::from_bytes(id(0x72))),
                ],
            },
            CategoryGroup {
                id: GroupId::from_bytes(id(0x72)),
                name: "Reisen".into(),
                kind: GroupKind::Expense,
                position: 1,
                members: vec![GroupMember::Category(AccountId::from_bytes(id(travel)))],
            },
        ],
        hidden_categories: vec![AccountId::from_bytes(id(bakery))],
        // A monthly budget of two categories paid from one account, whose
        // amount and categories changed, carrying over until then, and a budget for some
        // days in another currency (D-344, D-345, D-639).
        budgets: vec![
            Budget {
                id: BudgetId::from_bytes(id(0x91)),
                name: None,
                counts: vec![
                    BudgetCounts {
                        from_day: date(2026, 9, 1),
                        categories: vec![AccountId::from_bytes(id(food)), AccountId::from_bytes(id(bakery))],
                        accounts: vec![AccountId::from_bytes(id(1))],
                    },
                    // From November on, food alone from every account (D-690).
                    BudgetCounts {
                        from_day: date(2026, 11, 1),
                        categories: vec![AccountId::from_bytes(id(food))],
                        accounts: Vec::new(),
                    },
                ],
                every: BudgetEvery::Month,
                first_day: date(2026, 9, 1),
                last_day: None,
                amounts: vec![
                    BudgetAmount {
                        from_day: date(2026, 9, 1),
                        amount: eur(40_000),
                        carry_over: true,
                    },
                    BudgetAmount {
                        from_day: date(2026, 11, 1),
                        amount: eur(42_550),
                        carry_over: false,
                    },
                ],
            },
            Budget {
                id: BudgetId::from_bytes(id(0x92)),
                name: None,
                counts: vec![BudgetCounts {
                    from_day: date(2026, 7, 10),
                    categories: vec![AccountId::from_bytes(id(travel))],
                    accounts: Vec::new(),
                }],
                every: BudgetEvery::Range,
                first_day: date(2026, 7, 10),
                last_day: Some(date(2026, 7, 24)),
                amounts: vec![BudgetAmount {
                    from_day: date(2026, 7, 10),
                    amount: Money::from_minor_units(150_000, USD),
                    carry_over: false,
                }],
            },
            // A salary month from the 25th to the 24th (D-651), with a
            // name the user gave it (D-664).
            Budget {
                id: BudgetId::from_bytes(id(0x93)),
                name: Some("Food \"until payday\"".into()),
                counts: vec![BudgetCounts {
                    from_day: date(2026, 9, 25),
                    categories: vec![AccountId::from_bytes(id(food))],
                    accounts: vec![AccountId::from_bytes(id(2))],
                }],
                every: BudgetEvery::SalaryMonth { day: 25 },
                first_day: date(2026, 9, 25),
                last_day: Some(date(2026, 12, 24)),
                amounts: vec![BudgetAmount {
                    from_day: date(2026, 9, 25),
                    amount: eur(10_000),
                    carry_over: true,
                }],
            },
        ],
        // A monthly payment with a category and the other party, matched
        // once and skipped once, and a paused yearly one that ends (D-769).
        schedules: vec![
            ScheduleData {
                schedule: Schedule {
                    id: ScheduleId::from_bytes(id(0xa1)),
                    name: "Bakery \"Sonntag\"".into(),
                    account: AccountId::from_bytes(id(checking)),
                    amount: eur(-460),
                    tolerance: eur(40),
                    category: Some(AccountId::from_bytes(id(food))),
                    party_iban: Some("DE89 3704 0044 0532 0130 00".into()),
                    party_name: Some("Bäckerei".into()),
                    unit: ScheduleUnit::Month,
                    every: 1,
                    anchor: date(2026, 8, 5),
                    track_from: date(2026, 9, 1),
                    ends_on: None,
                    paused: false,
                },
                decided: vec![
                    (date(2026, 9, 5), Decided::Skipped),
                    (date(2026, 10, 5), Decided::Matched(TransactionId::from_bytes(id(34)))),
                ],
            },
            ScheduleData {
                schedule: Schedule {
                    id: ScheduleId::from_bytes(id(0xa2)),
                    name: "Insurance".into(),
                    account: AccountId::from_bytes(id(checking)),
                    amount: eur(-9_600),
                    tolerance: eur(0),
                    category: None,
                    party_iban: None,
                    party_name: None,
                    unit: ScheduleUnit::Year,
                    every: 2,
                    anchor: date(2026, 11, 20),
                    track_from: date(2026, 11, 20),
                    ends_on: Some(date(2030, 12, 31)),
                    paused: true,
                },
                decided: Vec::new(),
            },
        ],
        // A monthly move with the other party its paying side named, and one
        // without any, on the last possible day (D-749, B-263).
        recurring_moves: vec![
            RecurringMove {
                id: RecurringMoveId::from_bytes(id(0xb1)),
                from_account: AccountId::from_bytes(id(checking)),
                to_account: AccountId::from_bytes(id(7)),
                amount: eur(20_000),
                day_of_month: 5,
                from_party_iban: Some("DE89 3704 0044 0532 0130 00".into()),
                from_party_name: Some("Alex Example".into()),
                created_on: date(2026, 9, 1),
            },
            RecurringMove {
                id: RecurringMoveId::from_bytes(id(0xb2)),
                from_account: AccountId::from_bytes(id(7)),
                to_account: AccountId::from_bytes(id(checking)),
                amount: eur(1_550),
                day_of_month: 31,
                from_party_iban: None,
                from_party_name: None,
                created_on: date(2026, 9, 2),
            },
        ],
    }
}

fn golden_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden/book/sample.json")
}

fn golden() -> String {
    let path = golden_path();
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

fn written(data: BookData) -> String {
    String::from_utf8(export(&BookExport, &ExportData::Book(data)).expect("written"))
        .expect("UTF-8")
}

/// `KASSENSTURZ_BLESS=1` writes the golden file instead, as for the
/// importers (D-091); check what changed before committing it.
#[test]
fn a_book_is_written_as_the_golden_file_says() {
    if std::env::var_os("KASSENSTURZ_BLESS").is_some_and(|bless| bless == "1") {
        fs::create_dir_all(golden_path().parent().expect("a folder")).expect("folder made");
        fs::write(golden_path(), written(sample())).expect("written");
    }
    assert_eq!(written(sample()), golden());
}

#[test]
fn the_golden_file_reads_back_as_the_book_it_came_from() {
    assert_eq!(read_book(golden().as_bytes()), Ok(sample()));
}

/// The example in `docs/EXPORT_FORMAT.md` reads, and is written back exactly
/// as it is there, so the document can't drift from the code.
#[test]
fn the_documented_example_reads_and_is_written_the_same() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/EXPORT_FORMAT.md");
    let document =
        fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    // Git may check the document out with Windows line endings.
    let document = document.replace("\r\n", "\n");
    let (_, after) = document.split_once("## Example").expect("an example");
    let (_, block) = after.split_once("```json\n").expect("a JSON block");
    let (example, _) = block.split_once("```").expect("its end");
    let book = read_book(example.as_bytes()).expect("the example reads");
    assert_eq!(book.transactions.len(), 1);
    assert_eq!(written(book), example);
}

#[test]
fn the_exporter_says_what_it_writes() {
    assert_eq!(
        BookExport.info(),
        ExporterInfo {
            id: "book",
            kind: ExportKind::Book,
            extension: "json",
        }
    );
}

/// A file another program might write: the least the format needs, with
/// every value that may be `null` left out.
const SHORT: &str = r#"{
  "format": "kassensturz-book",
  "version": 1,
  "settings": {"rounding_mode": "floor"},
  "currencies": [{"code": "EUR", "minor_digits": 2}],
  "accounts": [
    {"id": "019a0000-0000-7000-8000-000000000001", "name": "Cash", "kind": "asset", "currency": "EUR", "closed": false},
    {"id": "019A0000-0000-7000-8000-000000000002", "name": "Food", "kind": "expense", "currency": "EUR", "closed": false}
  ],
  "rates": [],
  "rules": [
    {"id": "019a0000-0000-7000-8000-000000000003", "name": "Market", "match": "all", "conditions": [
      {"field": "payee", "operator": "equals", "text": "Market", "case_sensitive": false}
    ]}
  ],
  "transactions": [
    {"id": "019a0000-0000-7000-8000-000000000004", "date": "2026-10-05", "currency": "EUR", "parts": [
      {"id": "019a0000-0000-7000-8000-000000000005", "account": "019a0000-0000-7000-8000-000000000001", "amount": "-5"},
      {"id": "019a0000-0000-7000-8000-000000000006", "amount": "5.0"}
    ]}
  ]
}"#;

#[test]
fn values_that_may_be_empty_can_be_left_out() {
    let book = read_book(SHORT.as_bytes()).expect("read");
    let mut cash = account(1, "Cash", AccountKind::Asset, None, EUR, None);
    cash.account_type = None;
    assert_eq!(
        book,
        BookData {
            rounding_mode: RoundingMode::Floor,
            history_keep_days: None,
            currencies: vec![Currency::new(EUR, 2).expect("valid")],
            accounts: vec![
                cash,
                account(2, "Food", AccountKind::Expense, None, EUR, None)
            ],
            rates: vec![],
            rules: vec![RuleNode {
                rule: rule(
                    3,
                    "Market",
                    vec![Condition::Text {
                        field: TextField::Payee,
                        operator: TextOperator::Equals,
                        value: "Market".into(),
                        case_sensitive: false,
                    }],
                    None,
                ),
                sub_rules: vec![],
            }],
            transactions: vec![transaction(
                4,
                day(5),
                None,
                vec![split(5, Some(1), eur(-500)), split(6, None, eur(500))],
            )],
            rule_marks: vec![],
            tags_by_rule: vec![],
            tags_taken_off: vec![],
            locked_transactions: vec![],
            institutions: Vec::new(),
            payees: Vec::new(),
            tags: Vec::new(),
            bank_links: Vec::new(),
            views: Vec::new(),
            groups: Vec::new(),
            hidden_categories: Vec::new(),
            budgets: Vec::new(),
            schedules: Vec::new(),
            recurring_moves: Vec::new(),
        }
    );
}

/// `file`, a golden file, without its planned payments: the key a file of
/// version 13 or older doesn't have.
fn without_schedules(file: &str) -> String {
    let (before, rest) = file.split_once("  \"schedules\": [").expect("schedules");
    let (_, after) = rest.split_once("\n  ],\n").expect("their end");
    format!("{before}{after}")
}

/// `file`, a golden file, without its remembered monthly moves: the key a
/// file of version 14 or older doesn't have.
fn without_recurring_moves(file: &str) -> String {
    let (before, rest) = file
        .split_once("  \"recurring_moves\": [")
        .expect("recurring_moves");
    let (_, after) = rest.split_once("\n  ],\n").expect("their end");
    format!("{before}{after}")
}

/// `file`, a golden file, as version 16 has it: without what version 17
/// added, whether each transaction is locked (D-1018, B-490).
fn without_locks(file: &str) -> String {
    let older = file.replacen("\"version\": 17", "\"version\": 16", 1);
    assert_ne!(older, file, "a file of version 17");
    older
        .split('\n')
        .filter(|line| !line.trim_start().starts_with("\"locked\":"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// `file`, a golden file, as version 15 has it (but still saying version
/// 16): without the locks of version 17, and without what version 16 added
/// (D-827): the tags of each Rule, and on each transaction which tags a
/// Rule added and which the user took off.
fn without_rule_tags(file: &str) -> String {
    let file = without_locks(file);
    let lines: Vec<&str> = file.split('\n').collect();
    let mut kept = Vec::with_capacity(lines.len());
    let mut index = 0;
    while index < lines.len() {
        let line = lines[index].trim_start();
        let next = lines.get(index + 1).map_or("", |next| next.trim_start());
        if line.starts_with("\"tags_taken_off\":")
            || (line.starts_with("\"tags\":") && next.starts_with("\"sub_rules\":"))
        {
            index += 1;
            continue;
        }
        if line.starts_with("\"tags_by_rule\":") {
            if !line.ends_with("[],") {
                while lines[index].trim_start() != "]," {
                    index += 1;
                }
            }
            index += 1;
            continue;
        }
        kept.push(lines[index]);
        index += 1;
    }
    kept.join("\n")
}

#[test]
fn rule_tags_come_with_version_16() {
    let file = golden();
    let book = read_book(file.as_bytes()).expect("read");
    assert_eq!(book.tags_by_rule, sample().tags_by_rule);
    assert_eq!(book.tags_taken_off, sample().tags_taken_off);
    let bread = &book.rules[0].sub_rules[0].rule;
    assert_eq!(bread.actions.tags, [TagId::from_bytes(id(83))]);

    // A file of version 15 has none of it, and refuses the new keys.
    let older = without_rule_tags(&file).replacen("\"version\": 16", "\"version\": 15", 1);
    let read = read_book(older.as_bytes()).expect("read");
    assert!(read.tags_by_rule.is_empty() && read.tags_taken_off.is_empty());
    assert!(read.rules[0].sub_rules[0].rule.actions.tags.is_empty());
    let with_keys = without_locks(&file).replacen("\"version\": 16", "\"version\": 15", 1);
    assert!(read_book(with_keys.as_bytes()).is_err());

    // A mark names a tag its transaction carries, once; a tag taken off is
    // one it doesn't carry.
    let marked = "{\"tag\": \"019a0000-0000-7000-8000-000000000053\", \"rule\"";
    let unknown = file.replacen(
        marked,
        "{\"tag\": \"019a0000-0000-7000-8000-000000000054\", \"rule\"",
        1,
    );
    assert_eq!(
        read_book(unknown.as_bytes()),
        bad("transactions[1].tags_by_rule[0].tag", Expected::Id)
    );
    let carried = file.replacen(
        "\"tags_taken_off\": [],\n      \"attachments\": [\n        {\"link\": \"receipts",
        "\"tags_taken_off\": [\"019a0000-0000-7000-8000-000000000053\"],\n      \"attachments\": [\n        {\"link\": \"receipts",
        1,
    );
    assert_ne!(carried, file);
    assert_eq!(
        read_book(carried.as_bytes()),
        bad("transactions[1].tags_taken_off[0]", Expected::Id)
    );
    // A Rule names a tag of the file, once.
    let twice = file.replacen(
        "\"tags\": [\"019a0000-0000-7000-8000-000000000053\"],\n          \"sub_rules\"",
        "\"tags\": [\"019a0000-0000-7000-8000-000000000053\", \"019a0000-0000-7000-8000-000000000053\"],\n          \"sub_rules\"",
        1,
    );
    assert_eq!(
        read_book(twice.as_bytes()),
        bad("rules[0].sub_rules[0].tags[1]", Expected::Id)
    );

    // Written, a mark for a tag the transaction doesn't carry is refused.
    let mut data = sample();
    data.tags_by_rule[0].tag = TagId::from_bytes(id(84));
    assert!(matches!(
        export(&BookExport, &ExportData::Book(data)),
        Err(ExportError::TagMarkWithoutTag { .. })
    ));
}

/// Version 17 says which transactions the user locked (D-1018, B-490,
/// D-1025): a book moved through the complete export keeps them. An older
/// file has none and refuses the key; `locked` left out or `null` means
/// not locked, and anything but yes or no is refused.
#[test]
fn locks_come_with_version_17() {
    let file = golden();
    let book = read_book(file.as_bytes()).expect("read");
    assert_eq!(book.locked_transactions, sample().locked_transactions);
    assert_eq!(book.locked_transactions.len(), 1);
    assert!(file.contains("\"locked\": true"));
    assert!(file.contains("\"locked\": false"));

    // A file of version 16 has no locks, and refuses the key.
    let older = without_locks(&file);
    let read = read_book(older.as_bytes()).expect("read");
    assert!(read.locked_transactions.is_empty());
    assert_eq!(
        read,
        BookData {
            locked_transactions: Vec::new(),
            ..book.clone()
        }
    );
    let with_key = file.replacen("\"version\": 17", "\"version\": 16", 1);
    assert!(matches!(
        read_book(with_key.as_bytes()),
        Err(ExportError::UnknownValue { .. })
    ));

    // Left out or null, a transaction is not locked.
    let left_out = file
        .split('\n')
        .filter(|line| line.trim_start() != "\"locked\": true,")
        .collect::<Vec<_>>()
        .join("\n");
    assert_ne!(left_out, file);
    let read = read_book(left_out.as_bytes()).expect("read");
    assert!(read.locked_transactions.is_empty());
    let null = file.replacen("\"locked\": true", "\"locked\": null", 1);
    let read = read_book(null.as_bytes()).expect("read");
    assert!(read.locked_transactions.is_empty());
    let text = file.replacen("\"locked\": true", "\"locked\": \"yes\"", 1);
    assert!(matches!(
        read_book(text.as_bytes()),
        Err(ExportError::BadValue {
            expected: Expected::YesOrNo,
            ..
        })
    ));
}

/// The golden file with `from` replaced by `to`, once.
fn changed(from: &str, to: &str) -> Vec<u8> {
    let file = golden();
    assert!(file.contains(from), "{from}");
    file.replacen(from, to, 1).into_bytes()
}

fn bad(path: &str, expected: Expected) -> Result<BookData, ExportError> {
    Err(ExportError::BadValue {
        path: path.into(),
        expected,
    })
}

#[test]
fn what_is_not_a_complete_export_is_refused() {
    assert_eq!(
        read_book(b"{\"format\": \"kassensturz-book\",\n  \"version\": 1"),
        Err(ExportError::NotJson {
            line: 2,
            column: 14
        })
    );
    assert_eq!(read_book(b"[1, 2]"), Err(ExportError::NotABook));
    assert_eq!(read_book(b"{\"name\": \"x\"}"), Err(ExportError::NotABook));
    assert_eq!(
        read_book(&changed("\"version\": 17", "\"version\": 18")),
        Err(ExportError::NewerVersion { version: 18 })
    );
    for version in ["\"2\"", "0", "-1", "2.5"] {
        assert_eq!(
            read_book(&changed(
                "\"version\": 17",
                &format!("\"version\": {version}")
            )),
            bad("version", Expected::Number),
            "{version}"
        );
    }
}

#[test]
fn every_value_must_be_what_the_format_says() {
    let part = "transactions[2].parts[0].amount";
    for amount in [
        "\"92.105\"",
        "92.1",
        "\"92,10\"",
        "\"+92.10\"",
        "\"92.\"",
        "\" 92.10\"",
    ] {
        assert_eq!(
            read_book(&changed(
                "\"amount\": \"92.10\"",
                &format!("\"amount\": {amount}")
            )),
            bad(part, Expected::Amount),
            "{amount}"
        );
    }
    // The largest amount fits, one minor unit more doesn't.
    assert!(
        read_book(&changed(
            "\"code\": \"JPY\", \"minor_digits\": 0",
            "\"code\": \"JPY\", \"minor_digits\": 18"
        ))
        .is_ok()
    );
    assert_eq!(
        read_book(&changed(
            "\"amount\": \"-4.50\"",
            "\"amount\": \"-92233720368547758.09\""
        )),
        bad(
            "rules[0].sub_rules[0].conditions[1].amount",
            Expected::Amount
        )
    );
    assert_eq!(
        read_book(&changed(
            "\"date\": \"2026-10-05\"",
            "\"date\": \"5.10.2026\""
        )),
        bad("transactions[1].date", Expected::Date)
    );
    assert_eq!(
        read_book(&changed(
            "\"date\": \"2026-10-05\"",
            "\"date\": \"2026-02-30\""
        )),
        bad("transactions[1].date", Expected::Date)
    );
    assert_eq!(
        read_book(&changed("\"closed\": false", "\"closed\": 0")),
        bad("accounts[0].closed", Expected::YesOrNo)
    );
    assert_eq!(
        read_book(&changed("\"kind\": \"asset\"", "\"kind\": \"Asset\"")),
        bad("accounts[0].kind", Expected::Keyword)
    );
    assert_eq!(
        read_book(&changed("\"name\": \"Girokonto\"", "\"name\": null")),
        bad("accounts[0].name", Expected::Text)
    );
    assert_eq!(
        read_book(&changed("\"rate\": \"1.0850\"", "\"rate\": \"0\"")),
        bad("rates[0].rate", Expected::Rate)
    );
    assert_eq!(
        read_book(&changed("\"rate\": \"1.0850\"", "\"rate\": \"1e3\"")),
        bad("rates[0].rate", Expected::Rate)
    );
    assert_eq!(
        read_book(&changed("\"minor_digits\": 2", "\"minor_digits\": 19")),
        bad("currencies[0].minor_digits", Expected::Number)
    );
    assert_eq!(
        read_book(&changed(
            "\"history_keep_days\": 30",
            "\"history_keep_days\": -1"
        )),
        bad("settings.history_keep_days", Expected::Number)
    );
    assert_eq!(
        read_book(&changed("\"code\": \"EUR\"", "\"code\": \"eur\"")),
        bad("currencies[0].code", Expected::Currency)
    );
    assert_eq!(
        read_book(&changed(
            "\"id\": \"019a0000-0000-7000-8000-000000000001\"",
            "\"id\": \"019a00000000700080000000000000001\""
        )),
        bad("accounts[0].id", Expected::Id)
    );
    assert_eq!(
        read_book(&changed(
            "\"field\": \"currency\"",
            "\"field\": \"weather\""
        )),
        bad("rules[0].conditions[4].field", Expected::Keyword)
    );
    assert_eq!(
        read_book(&changed(
            "\"operator\": \"money_out\"",
            "\"operator\": \"contains\""
        )),
        bad("rules[0].conditions[2].operator", Expected::Keyword)
    );
    assert_eq!(
        read_book(&changed(
            "\"transfer_account\": null",
            "\"transfer_account\": \"019a0000-0000-7000-8000-000000000002\""
        )),
        bad("rules[0].transfer_account", Expected::Null)
    );
    assert_eq!(
        read_book(
            &SHORT
                .replacen("\"rates\": []", "\"rates\": {}", 1)
                .into_bytes()
        ),
        bad("rates", Expected::List)
    );
    assert_eq!(
        read_book(
            &SHORT
                .replacen("\"rates\": []", "\"rates\": [1]", 1)
                .into_bytes()
        ),
        bad("rates[0]", Expected::Object)
    );
}

#[test]
fn a_version_1_file_has_no_original_amounts() {
    // SHORT is a version 1 file. A version 2 file may give its parts the
    // original amounts they had in a withdrawn currency (D-104), with the
    // fixed rate as a rate from `changeover`.
    let original = r#""amount": "5.0", "original": {"amount": "9.78", "currency": "DEM", "rate": {"id": "019a0000-0000-7000-8000-000000000007", "date": "1999-01-01", "from": "EUR", "to": "DEM", "rate": "1.95583", "source": "changeover"}}"#;
    let marks = r#"{"code": "EUR", "minor_digits": 2}, {"code": "DEM", "minor_digits": 2}"#;
    let with_original = SHORT
        .replacen(r#"{"code": "EUR", "minor_digits": 2}"#, marks, 1)
        .replacen(
            r#""amount": "-5""#,
            r#""amount": "-5", "original": null"#,
            1,
        )
        .replacen(r#""amount": "5.0""#, original, 1);
    assert_eq!(
        read_book(with_original.as_bytes()),
        Err(ExportError::UnknownValue {
            path: "transactions[0].parts[0].original".into()
        })
    );
    let version_2 = with_original.replacen("\"version\": 1", "\"version\": 2", 1);
    let book = read_book(version_2.as_bytes()).expect("read");
    let part = &book.transactions[0].splits()[1];
    assert_eq!(
        part.original
            .map(|original| (original.amount, original.rate.source)),
        Some((Money::from_minor_units(978, DEM), RateSource::Changeover))
    );
    // A rate in version 1 is entered by hand.
    let changeover = SHORT.replacen(
        r#""rates": []"#,
        r#""rates": [{"id": "019a0000-0000-7000-8000-000000000007", "date": "1999-01-01", "from": "EUR", "to": "EUR", "rate": "1", "source": "changeover"}]"#,
        1,
    );
    assert_eq!(
        read_book(changeover.as_bytes()),
        bad("rates[0].source", Expected::Keyword)
    );
}

#[test]
fn a_part_has_its_own_date_and_payee_from_version_3() {
    // SHORT is a version 1 file. From version 3, a part may have a date and
    // payee of its own, which its account shows (D-108).
    let own = r#""amount": "5.0", "date": "2026-10-06", "payee": "Card \"Example\"""#;
    let with_own = SHORT.replacen(r#""amount": "5.0""#, own, 1);
    for version in ["1", "2"] {
        let file = with_own.replacen("\"version\": 1", &format!("\"version\": {version}"), 1);
        assert_eq!(
            read_book(file.as_bytes()),
            Err(ExportError::UnknownValue {
                path: "transactions[0].parts[1].date".into()
            }),
            "version {version}"
        );
    }
    let version_3 = with_own.replacen("\"version\": 1", "\"version\": 3", 1);
    let book = read_book(version_3.as_bytes()).expect("read");
    let part = &book.transactions[0].splits()[1];
    assert_eq!(
        (part.own_date, part.own_payee.as_deref()),
        (Some(day(6)), Some("Card \"Example\""))
    );
    assert_eq!(book.transactions[0].splits()[0].own_date, None);
    assert_eq!(
        read_book(
            version_3
                .replacen("\"2026-10-06\"", "\"6 October\"", 1)
                .as_bytes()
        ),
        bad("transactions[0].parts[1].date", Expected::Date)
    );
}

#[test]
fn banks_payees_tags_and_notes_come_with_version_4() {
    // SHORT is a version 1 file. From version 4, the file lists the banks,
    // payees and tags, and accounts, transactions and parts carry what the
    // KMyMoney import used to drop (D-132). An older file may not have any
    // of them, and a version 4 file must have the three lists.
    let with_note = SHORT.replacen(
        r#""amount": "5.0""#,
        r#""amount": "5.0", "note": "Rolls""#,
        1,
    );
    for version in ["1", "2", "3"] {
        let file = with_note.replacen("\"version\": 1", &format!("\"version\": {version}"), 1);
        assert_eq!(
            read_book(file.as_bytes()),
            Err(ExportError::UnknownValue {
                path: "transactions[0].parts[1].note".into()
            }),
            "version {version}"
        );
        let file = SHORT.replacen(
            "\"rates\": []",
            &format!("\"version\": {version}, \"tags\": [], \"rates\": []"),
            1,
        );
        assert_eq!(
            read_book(file.as_bytes()),
            Err(ExportError::UnknownValue {
                path: "tags".into()
            }),
            "version {version}"
        );
    }
    let version_4 = with_note.replacen("\"version\": 1", "\"version\": 4", 1);
    assert_eq!(
        read_book(version_4.as_bytes()),
        Err(ExportError::MissingValue {
            path: "institutions".into()
        })
    );
    let lists = r#""institutions": [], "payees": [], "tags": [{"id": "019a0000-0000-7000-8000-000000000007", "name": "Kids"}], "rates": []"#;
    let complete = version_4.replacen(r#""rates": []"#, lists, 1);
    let book = read_book(complete.as_bytes()).expect("read");
    assert_eq!(book.tags.len(), 1);
    assert_eq!(
        book.transactions[0].splits()[1].note.as_deref(),
        Some("Rolls")
    );
    // A part's tags must be listed, and a payee's key words fit its
    // recognition.
    let tagged = complete.replacen(
        r#""note": "Rolls""#,
        r#""note": "Rolls", "tags": ["019a0000-0000-7000-8000-000000000008"]"#,
        1,
    );
    assert_eq!(
        read_book(tagged.as_bytes()),
        bad("transactions[0].parts[1].tags[0]", Expected::Id)
    );
    let payee = r#""payees": [{"id": "019a0000-0000-7000-8000-000000000009", "name": "Bakery", "recognition": "name", "key_words": ["Bread"], "ignore_case": true}]"#;
    assert_eq!(
        read_book(complete.replacen(r#""payees": []"#, payee, 1).as_bytes()),
        bad("payees[0].key_words", Expected::Null)
    );
    // An attachment is a link with a title, on the transaction, not on a
    // part; a link that is empty is refused.
    let linked = complete.replacen(
        r#""note": "Rolls""#,
        r#""note": "Rolls", "attachments": [{"link": "receipt.pdf", "title": null}]"#,
        1,
    );
    assert_eq!(
        read_book(linked.as_bytes()),
        Err(ExportError::UnknownValue {
            path: "transactions[0].parts[1].attachments".into()
        })
    );
    let linked = complete.replacen(
        r#""currency": "EUR", "parts""#,
        r#""currency": "EUR", "attachments": [{"link": "receipt.pdf", "title": null}], "parts""#,
        1,
    );
    let book = read_book(linked.as_bytes()).expect("read");
    assert_eq!(
        book.transactions[0].attachments(),
        [Attachment {
            link: "receipt.pdf".into(),
            title: None
        }]
    );
    assert_eq!(
        read_book(
            linked
                .replacen(r#""link": "receipt.pdf""#, r#""link": " ""#, 1)
                .as_bytes()
        ),
        bad("transactions[0].attachments[0].link", Expected::Text)
    );
    let payee = payee.replacen(
        r#""recognition": "name""#,
        r#""recognition": "key_words""#,
        1,
    );
    let book = read_book(complete.replacen(r#""payees": []"#, &payee, 1).as_bytes()).expect("read");
    assert_eq!(
        book.payees[0].recognition,
        PayeeRecognition::ByKeyWords(vec!["Bread".into()])
    );
}

#[test]
fn bank_links_come_with_version_5() {
    // An older file has no bank links; a version 5 file must list them,
    // even when there are none (D-148).
    let lists = r#""institutions": [], "payees": [], "tags": [], "rates": []"#;
    let version_4 = SHORT
        .replacen("\"version\": 1", "\"version\": 4", 1)
        .replacen(r#""rates": []"#, lists, 1);
    let with_links = version_4.replacen(r#""rates": []"#, r#""rates": [], "bank_links": []"#, 1);
    assert_eq!(
        read_book(with_links.as_bytes()),
        Err(ExportError::UnknownValue {
            path: "bank_links".into()
        })
    );
    let version_5 = version_4.replacen("\"version\": 4", "\"version\": 5", 1);
    assert_eq!(
        read_book(version_5.as_bytes()),
        Err(ExportError::MissingValue {
            path: "bank_links".into()
        })
    );
    let link = r#""bank_links": [{"account": "019a0000-0000-7000-8000-000000000001", "iban": "DE89370400440532013000", "bank_code": null, "number": null, "last_fetched": "2026-10-08"}]"#;
    let linked = version_5.replacen(r#""rates": []"#, &format!(r#""rates": [], {link}"#), 1);
    let book = read_book(linked.as_bytes()).expect("read");
    assert_eq!(
        book.bank_links,
        vec![BankLink {
            account: AccountId::from_bytes(id(1)),
            iban: Some("DE89370400440532013000".into()),
            bank_code: None,
            number: None,
            last_fetched_on: Some(day(8)),
        }]
    );
    // One link per account; the file says nothing about which account.
    let twice = linked.replacen(r#""bank_links": ["#, r#""bank_links": [{"account": "019a0000-0000-7000-8000-000000000001", "iban": null, "bank_code": "37040044", "number": "1", "last_fetched": null}, "#, 1);
    assert_eq!(
        read_book(twice.as_bytes()),
        Err(ExportError::Duplicate {
            path: "bank_links[1].account".into()
        })
    );
    // A value that may be null may be left out; a date is a date.
    let short = linked.replacen(r#", "last_fetched": "2026-10-08""#, "", 1);
    assert_eq!(
        read_book(short.as_bytes()).expect("read").bank_links[0].last_fetched_on,
        None
    );
    let wrong = linked.replacen(
        r#""last_fetched": "2026-10-08""#,
        r#""last_fetched": "8.10.2026""#,
        1,
    );
    assert_eq!(
        read_book(wrong.as_bytes()),
        bad("bank_links[0].last_fetched", Expected::Date)
    );
}

#[test]
fn nothing_is_missing_or_left_over() {
    assert_eq!(
        read_book(&changed("\"name\": \"Girokonto\", ", "")),
        Err(ExportError::MissingValue {
            path: "accounts[0].name".into()
        })
    );
    assert_eq!(
        read_book(&changed(
            "\"closed\": false",
            "\"closed\": false, \"colour\": \"red\""
        )),
        Err(ExportError::UnknownValue {
            path: "accounts[0].colour".into()
        })
    );
    assert_eq!(
        read_book(&changed(
            "\"format\": \"kassensturz-book\",",
            "\"format\": \"kassensturz-book\", \"notes\": [],"
        )),
        Err(ExportError::UnknownValue {
            path: "notes".into()
        })
    );
    assert_eq!(
        read_book(&changed(
            "\"currency\": \"EUR\", \"type\": \"checking\"",
            "\"currency\": \"EUR\", \"type\": \"checking\", \"currency\": \"USD\""
        )),
        // A key given twice: the last one counts, as with most JSON readers.
        read_book(&changed(
            "\"currency\": \"EUR\", \"type\": \"checking\"",
            "\"currency\": \"USD\", \"type\": \"checking\""
        ))
    );
}

#[test]
fn ids_are_unique_and_amounts_in_listed_currencies() {
    // Part IDs are unique across the whole book.
    assert_eq!(
        read_book(&changed("8000-00000000001f", "8000-000000000020")),
        Err(ExportError::Duplicate {
            path: "transactions[1].parts[0].id".into()
        })
    );
    assert_eq!(
        read_book(&changed(
            "8000-000000000002\", \"name\": \"Dollars",
            "8000-000000000001\", \"name\": \"Dollars"
        )),
        Err(ExportError::Duplicate {
            path: "accounts[1].id".into()
        })
    );
    assert_eq!(
        read_book(&changed(
            "{\"code\": \"JPY\", \"minor_digits\": 0}",
            "{\"code\": \"EUR\", \"minor_digits\": 0}"
        )),
        Err(ExportError::Duplicate {
            path: "currencies[1]".into()
        })
    );
    assert_eq!(
        read_book(&changed(
            "{\"code\": \"USD\", \"minor_digits\": 2}",
            "{\"code\": \"CHF\", \"minor_digits\": 2}"
        )),
        Err(ExportError::UnlistedCurrency {
            currency: USD,
            path: Some("budgets[1].amounts[0].amount".into())
        })
    );
}

#[test]
fn a_transaction_must_add_up() {
    assert_eq!(
        read_book(&changed("\"amount\": \"4.50\"", "\"amount\": \"4.60\"")),
        Err(ExportError::InvalidTransaction {
            path: "transactions[1]".into(),
            error: TransactionError::Unbalanced { total: eur(10) },
        })
    );
}

fn nested(depth: usize) -> Vec<RuleNode> {
    let mut book = sample();
    let mut node = book.rules.remove(1);
    for _ in 1..depth {
        node = RuleNode {
            rule: Rule {
                id: RuleId::generate(),
                ..node.rule.clone()
            },
            sub_rules: vec![node],
        };
    }
    vec![node]
}

#[test]
fn rules_nest_only_so_deep() {
    let mut book = sample();
    book.rules = nested(MAX_RULE_DEPTH);
    let file = written(book.clone());
    assert_eq!(read_book(file.as_bytes()), Ok(book.clone()));

    book.rules = nested(MAX_RULE_DEPTH + 1);
    let too_deep: Result<(), _> = Err(ExportError::RulesTooDeep {
        max: MAX_RULE_DEPTH,
    });
    assert_eq!(
        export(&BookExport, &ExportData::Book(book.clone())).map(|_| ()),
        too_deep.clone()
    );
    // Written by another program, it is refused when read.
    let deeper = file.replacen(
        "\"sub_rules\": []",
        &format!(
            "\"sub_rules\": [{{\"id\": \"{}\", \"name\": \"Deeper\", \"match\": \"all\", \"conditions\": [], \"sub_rules\": []}}]",
            RuleId::generate()
        ),
        1,
    );
    assert_eq!(read_book(deeper.as_bytes()).map(|_| ()), too_deep);
}

#[test]
fn data_that_would_not_read_back_is_not_written() {
    let mut book = sample();
    book.currencies.remove(2);
    assert_eq!(
        export(&BookExport, &ExportData::Book(book)),
        Err(ExportError::UnlistedCurrency {
            currency: USD,
            path: None
        })
    );
    let mut book = sample();
    book.rule_marks[0].split = SplitId::from_bytes(id(99));
    assert_eq!(
        export(&BookExport, &ExportData::Book(book)),
        Err(ExportError::MarkWithoutPart(SplitId::from_bytes(id(99))))
    );
    assert_eq!(
        export(&BookExport, &ExportData::Transactions(vec![])),
        Err(ExportError::WrongKind)
    );
    assert_eq!(
        export(&CsvExport::default(), &ExportData::Book(sample())),
        Err(ExportError::WrongKind)
    );
}

#[test]
fn a_file_is_written_and_read_back() {
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("export-book");
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).expect("test folder");
    let path = folder.join("Household.json");
    export_file(&BookExport, &ExportData::Book(sample()), &path).expect("written");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            fs::metadata(&path).expect("metadata").permissions().mode() & 0o777,
            0o600
        );
    }
    assert_eq!(read_book_file(&path), Ok(sample()));
    assert_eq!(
        export_file(&BookExport, &ExportData::Book(sample()), &path),
        Err(ExportError::AlreadyExists {
            file: path.display().to_string()
        })
    );
    assert_eq!(
        read_book_file(&folder.join("missing.json")),
        Err(ExportError::Io(std::io::ErrorKind::NotFound))
    );
}

#[test]
fn views_come_with_version_6() {
    // A version 5 file has no views; a version 6 file must list them, even
    // when there are none (D-278).
    let lists = r#""institutions": [], "payees": [], "tags": [], "rates": [], "bank_links": []"#;
    let version_5 = SHORT
        .replacen("\"version\": 1", "\"version\": 5", 1)
        .replacen(r#""rates": []"#, lists, 1);
    let with_views = version_5.replacen(r#""rates": []"#, r#""rates": [], "views": []"#, 1);
    assert_eq!(
        read_book(with_views.as_bytes()),
        Err(ExportError::UnknownValue {
            path: "views".into()
        })
    );
    let version_6 = version_5.replacen("\"version\": 5", "\"version\": 6", 1);
    assert_eq!(
        read_book(version_6.as_bytes()),
        Err(ExportError::MissingValue {
            path: "views".into()
        })
    );
    let view = r#""views": [{"id": "019a0000-0000-7000-8000-000000000061", "document": "{\"kind\":\"view\"}"}]"#;
    let viewed = version_6.replacen(r#""rates": []"#, &format!(r#""rates": [], {view}"#), 1);
    let book = read_book(viewed.as_bytes()).expect("read");
    assert_eq!(
        book.views,
        vec![ViewData {
            id: ViewId::from_bytes(id(0x61)),
            document: r#"{"kind":"view"}"#.into(),
        }]
    );
    // An ID twice, or a document that isn't text, is refused with its path.
    let two = r#""views": [{"id": "019a0000-0000-7000-8000-000000000061", "document": "{}"}, {"id": "019a0000-0000-7000-8000-000000000061", "document": "{}"}]"#;
    let twice = version_6.replacen(r#""rates": []"#, &format!(r#""rates": [], {two}"#), 1);
    assert_eq!(
        read_book(twice.as_bytes()),
        Err(ExportError::Duplicate {
            path: "views[1].id".into()
        })
    );
    let object = viewed.replacen(
        r#""document": "{\"kind\":\"view\"}""#,
        r#""document": {}"#,
        1,
    );
    assert_eq!(
        read_book(object.as_bytes()),
        bad("views[0].document", Expected::Text)
    );
}

#[test]
fn groups_and_hidden_categories_come_with_version_7() {
    // A version 6 file has neither; a version 7 file must list both, even
    // when they are empty (D-290).
    let lists = r#""institutions": [], "payees": [], "tags": [], "rates": [], "bank_links": [], "views": []"#;
    let version_6 = SHORT
        .replacen("\"version\": 1", "\"version\": 6", 1)
        .replacen(r#""rates": []"#, lists, 1);
    let with_groups = version_6.replacen(r#""views": []"#, r#""views": [], "groups": []"#, 1);
    assert_eq!(
        read_book(with_groups.as_bytes()),
        Err(ExportError::UnknownValue {
            path: "groups".into()
        })
    );
    let version_7 = version_6.replacen("\"version\": 6", "\"version\": 7", 1);
    assert_eq!(
        read_book(version_7.as_bytes()),
        Err(ExportError::MissingValue {
            path: "groups".into()
        })
    );
    let with = |groups: &str, hidden: &str| {
        version_7.replacen(
            r#""views": []"#,
            &format!(r#""views": [], "groups": {groups}, "hidden_categories": {hidden}"#),
            1,
        )
    };
    let food = "019a0000-0000-7000-8000-000000000002";
    let group = |members: &str| {
        format!(
            r#"[{{"id": "019a0000-0000-7000-8000-000000000071", "name": "Daily", "kind": "expense", "members": {members}}}]"#
        )
    };
    let book = read_book(
        with(
            &group(&format!(r#"[{{"category": "{food}"}}]"#)),
            &format!(r#"["{food}"]"#),
        )
        .as_bytes(),
    )
    .expect("read");
    assert_eq!(
        book.groups,
        vec![CategoryGroup {
            id: GroupId::from_bytes(id(0x71)),
            name: "Daily".into(),
            kind: GroupKind::Expense,
            position: 0,
            members: vec![GroupMember::Category(AccountId::from_bytes(id(2)))],
        }]
    );
    assert_eq!(book.hidden_categories, [AccountId::from_bytes(id(2))]);
    // A member is a category or a group, never both or neither, and each
    // is in a group once; a hidden category is listed once.
    let both = format!(r#"[{{"category": "{food}", "group": "{food}"}}]"#);
    assert_eq!(
        read_book(with(&group(&both), "[]").as_bytes()),
        Err(ExportError::UnknownValue {
            path: "groups[0].members[0].group".into()
        })
    );
    assert_eq!(
        read_book(with(&group("[{}]"), "[]").as_bytes()),
        Err(ExportError::MissingValue {
            path: "groups[0].members[0].category".into()
        })
    );
    let twice = format!(r#"[{{"category": "{food}"}}, {{"category": "{food}"}}]"#);
    assert_eq!(
        read_book(with(&group(&twice), "[]").as_bytes()),
        Err(ExportError::Duplicate {
            path: "groups[0].members[1]".into()
        })
    );
    assert_eq!(
        read_book(with("[]", &format!(r#"["{food}", "{food}"]"#)).as_bytes()),
        Err(ExportError::Duplicate {
            path: "hidden_categories[1]".into()
        })
    );
    // An ID twice, or a kind the format doesn't know, is refused with its
    // path.
    let one = group("[]");
    let two = format!("[{}, {}]", &one[1..one.len() - 1], &one[1..one.len() - 1]);
    assert_eq!(
        read_book(with(&two, "[]").as_bytes()),
        Err(ExportError::Duplicate {
            path: "groups[1].id".into()
        })
    );
    assert_eq!(
        read_book(with(&one.replace("expense", "asset"), "[]").as_bytes()),
        bad("groups[0].kind", Expected::Keyword)
    );
}

#[test]
fn budgets_come_with_version_8() {
    // A version 7 file has none; a version 8 file must list them, even when
    // there are none (D-345).
    let lists = r#""institutions": [], "payees": [], "tags": [], "rates": [], "bank_links": [], "views": [], "groups": [], "hidden_categories": []"#;
    let version_7 = SHORT
        .replacen("\"version\": 1", "\"version\": 7", 1)
        .replacen(r#""rates": []"#, lists, 1);
    let with_budgets = version_7.replacen(
        r#""hidden_categories": []"#,
        r#""hidden_categories": [], "budgets": []"#,
        1,
    );
    assert_eq!(
        read_book(with_budgets.as_bytes()),
        Err(ExportError::UnknownValue {
            path: "budgets".into()
        })
    );
    let version_8 = version_7.replacen("\"version\": 7", "\"version\": 8", 1);
    assert_eq!(
        read_book(version_8.as_bytes()),
        Err(ExportError::MissingValue {
            path: "budgets".into()
        })
    );
    let with = |budgets: &str| {
        version_8.replacen(
            r#""hidden_categories": []"#,
            &format!(r#""hidden_categories": [], "budgets": {budgets}"#),
            1,
        )
    };
    let food = "019a0000-0000-7000-8000-000000000002";
    let budget = |every: &str, amounts: &str| {
        format!(
            r#"{{"id": "019a0000-0000-7000-8000-000000000091", "category": "{food}", "every": "{every}", "first_day": "2026-09-01", "amounts": {amounts}}}"#
        )
    };
    let monthly = budget(
        "month",
        r#"[{"from_day": "2026-09-01", "amount": "400", "currency": "EUR", "carry_over": true}]"#,
    );
    // A left-out last day is none: the budget keeps going.
    let book = read_book(with(&format!("[{monthly}]")).as_bytes()).expect("read");
    assert_eq!(
        book.budgets,
        vec![Budget {
            id: BudgetId::from_bytes(id(0x91)),
            name: None,
            counts: vec![BudgetCounts {
                from_day: date(2026, 9, 1),
                categories: vec![AccountId::from_bytes(id(2))],
                accounts: Vec::new(),
            }],
            every: BudgetEvery::Month,
            first_day: date(2026, 9, 1),
            last_day: None,
            amounts: vec![BudgetAmount {
                from_day: date(2026, 9, 1),
                amount: eur(40_000),
                carry_over: true,
            }],
        }]
    );
    // An ID twice, a kind of period the format doesn't know, or an amount
    // that isn't exact in its currency is refused with its path.
    assert_eq!(
        read_book(with(&format!("[{monthly}, {monthly}]")).as_bytes()),
        Err(ExportError::Duplicate {
            path: "budgets[1].id".into()
        })
    );
    assert_eq!(
        read_book(with(&format!("[{}]", monthly.replace("month", "week"))).as_bytes()),
        bad("budgets[0].every", Expected::Keyword)
    );
    assert_eq!(
        read_book(with(&format!("[{}]", monthly.replace("\"400\"", "\"400.001\""))).as_bytes()),
        bad("budgets[0].amounts[0].amount", Expected::Amount)
    );
    assert_eq!(
        read_book(with(&format!("[{}]", monthly.replace("\"EUR\"", "\"USD\""))).as_bytes()),
        Err(ExportError::UnlistedCurrency {
            currency: USD,
            path: Some("budgets[0].amounts[0].amount".into())
        })
    );
}

#[test]
fn a_budgets_categories_and_accounts_are_lists_from_version_9() {
    // Version 9 lists a budget's categories and accounts; version 8 named
    // one category, which is read as a list of one with every account
    // (D-640).
    let lists = r#""institutions": [], "payees": [], "tags": [], "rates": [], "bank_links": [], "views": [], "groups": [], "hidden_categories": []"#;
    let version = |number: u64, budgets: &str| {
        SHORT
            .replacen("\"version\": 1", &format!("\"version\": {number}"), 1)
            .replacen(r#""rates": []"#, lists, 1)
            .replacen(
                r#""hidden_categories": []"#,
                &format!(r#""hidden_categories": [], "budgets": [{budgets}]"#),
                1,
            )
    };
    let food = "019a0000-0000-7000-8000-000000000002";
    let account = "019a0000-0000-7000-8000-000000000001";
    let amounts = r#""every": "month", "first_day": "2026-09-01", "amounts": [{"from_day": "2026-09-01", "amount": "400", "currency": "EUR", "carry_over": false}]"#;
    let id_91 = r#""id": "019a0000-0000-7000-8000-000000000091""#;
    let new =
        format!(r#"{{{id_91}, "categories": ["{food}"], "accounts": ["{account}"], {amounts}}}"#);
    let old = format!(r#"{{{id_91}, "category": "{food}", {amounts}}}"#);
    let book = read_book(version(9, &new).as_bytes()).expect("read");
    assert_eq!(
        book.budgets[0].counts[0].categories,
        [AccountId::from_bytes(id(2))]
    );
    assert_eq!(
        book.budgets[0].counts[0].accounts,
        [AccountId::from_bytes(id(1))]
    );
    let book = read_book(version(8, &old).as_bytes()).expect("read");
    assert_eq!(
        book.budgets[0].counts[0].categories,
        [AccountId::from_bytes(id(2))]
    );
    assert!(book.budgets[0].counts[0].accounts.is_empty());
    // Each version has its own keys.
    assert_eq!(
        read_book(version(9, &old).as_bytes()),
        Err(ExportError::UnknownValue {
            path: "budgets[0].category".into()
        })
    );
    assert_eq!(
        read_book(version(8, &new).as_bytes()),
        Err(ExportError::UnknownValue {
            path: "budgets[0].accounts".into()
        })
    );
    let no_accounts = new.replacen(&format!(r#", "accounts": ["{account}"]"#), "", 1);
    assert_eq!(
        read_book(version(9, &no_accounts).as_bytes()),
        Err(ExportError::MissingValue {
            path: "budgets[0].accounts".into()
        })
    );
    let not_an_id = new.replacen(&format!(r#"["{food}"]"#), r#"["food"]"#, 1);
    assert_eq!(
        read_book(version(9, &not_an_id).as_bytes()),
        bad("budgets[0].categories[0]", Expected::Id)
    );
}

#[test]
fn what_a_budget_counts_is_a_dated_list_from_version_12() {
    // Version 12 lists a budget's sets, each from its day on (D-690);
    // version 11 has one set on the budget itself, read as one set from
    // the first day.
    let lists = r#""institutions": [], "payees": [], "tags": [], "rates": [], "bank_links": [], "views": [], "groups": [], "hidden_categories": []"#;
    let version = |number: u64, budgets: &str| {
        SHORT
            .replacen("\"version\": 1", &format!("\"version\": {number}"), 1)
            .replacen(r#""rates": []"#, lists, 1)
            .replacen(
                r#""hidden_categories": []"#,
                &format!(r#""hidden_categories": [], "budgets": [{budgets}]"#),
                1,
            )
    };
    let food = "019a0000-0000-7000-8000-000000000002";
    let account = "019a0000-0000-7000-8000-000000000001";
    let rest = r#""every": "month", "first_day": "2026-09-01", "amounts": [{"from_day": "2026-09-01", "amount": "400", "currency": "EUR", "carry_over": false}]"#;
    let id_91 = r#""id": "019a0000-0000-7000-8000-000000000091""#;
    let one =
        format!(r#"{{{id_91}, "categories": ["{food}"], "accounts": ["{account}"], {rest}}}"#);
    let sets = format!(
        r#"{{{id_91}, "counts": [{{"from_day": "2026-09-01", "categories": ["{food}"], "accounts": ["{account}"]}}, {{"from_day": "2026-11-01", "categories": ["{food}"], "accounts": []}}], {rest}}}"#
    );
    let book = read_book(version(12, &sets).as_bytes()).expect("read");
    assert_eq!(
        book.budgets[0].counts,
        [
            BudgetCounts {
                from_day: date(2026, 9, 1),
                categories: vec![AccountId::from_bytes(id(2))],
                accounts: vec![AccountId::from_bytes(id(1))],
            },
            BudgetCounts {
                from_day: date(2026, 11, 1),
                categories: vec![AccountId::from_bytes(id(2))],
                accounts: Vec::new(),
            },
        ]
    );
    let book = read_book(version(11, &one).as_bytes()).expect("read");
    assert_eq!(
        book.budgets[0].counts,
        [BudgetCounts {
            from_day: date(2026, 9, 1),
            categories: vec![AccountId::from_bytes(id(2))],
            accounts: vec![AccountId::from_bytes(id(1))],
        }]
    );
    // The keys of one version are refused in the other.
    assert_eq!(
        read_book(version(12, &one).as_bytes()),
        Err(ExportError::UnknownValue {
            path: "budgets[0].accounts".into()
        })
    );
    assert_eq!(
        read_book(version(11, &sets).as_bytes()),
        Err(ExportError::UnknownValue {
            path: "budgets[0].counts".into()
        })
    );
    let no_day = sets.replacen(r#""from_day": "2026-11-01", "#, "", 1);
    assert_eq!(
        read_book(version(12, &no_day).as_bytes()),
        Err(ExportError::MissingValue {
            path: "budgets[0].counts[1].from_day".into()
        })
    );
}

#[test]
fn a_monthly_budget_keeps_its_salary_day_from_version_10() {
    // Version 10 gives a monthly budget the day its periods start on
    // (D-651); a file of version 9 has none, so its months are calendar
    // months.
    let lists = r#""institutions": [], "payees": [], "tags": [], "rates": [], "bank_links": [], "views": [], "groups": [], "hidden_categories": []"#;
    let version = |number: u64, budgets: &str| {
        SHORT
            .replacen("\"version\": 1", &format!("\"version\": {number}"), 1)
            .replacen(r#""rates": []"#, lists, 1)
            .replacen(
                r#""hidden_categories": []"#,
                &format!(r#""hidden_categories": [], "budgets": [{budgets}]"#),
                1,
            )
    };
    let food = "019a0000-0000-7000-8000-000000000002";
    let budget = |every: &str, salary_day: &str| {
        format!(
            r#"{{"id": "019a0000-0000-7000-8000-000000000091", "categories": ["{food}"], "accounts": [], "every": "{every}"{salary_day}, "first_day": "2026-09-25", "amounts": [{{"from_day": "2026-09-25", "amount": "400", "currency": "EUR", "carry_over": false}}]}}"#
        )
    };
    let book =
        read_book(version(10, &budget("month", r#", "salary_day": 25"#)).as_bytes()).expect("read");
    assert_eq!(book.budgets[0].every, BudgetEvery::SalaryMonth { day: 25 });
    let book = read_book(version(10, &budget("month", r#", "salary_day": null"#)).as_bytes())
        .expect("read");
    assert_eq!(book.budgets[0].every, BudgetEvery::Month);
    // Left out is none, as for a last day; version 9 doesn't know the key.
    let book = read_book(version(10, &budget("month", "")).as_bytes()).expect("read");
    assert_eq!(book.budgets[0].every, BudgetEvery::Month);
    assert_eq!(
        read_book(version(9, &budget("month", r#", "salary_day": 25"#)).as_bytes()),
        Err(ExportError::UnknownValue {
            path: "budgets[0].salary_day".into()
        })
    );
    // Only a month has one, and only a day from 2 to 31.
    for day in ["1", "32", "0", "-3", "\"25\""] {
        assert_eq!(
            read_book(
                version(10, &budget("month", &format!(r#", "salary_day": {day}"#))).as_bytes()
            ),
            Err(ExportError::BadValue {
                path: "budgets[0].salary_day".into(),
                expected: Expected::Number
            }),
            "{day}"
        );
    }
    assert_eq!(
        read_book(version(10, &budget("quarter", r#", "salary_day": 25"#)).as_bytes()),
        Err(ExportError::BadValue {
            path: "budgets[0].salary_day".into(),
            expected: Expected::Null
        })
    );
}

#[test]
fn a_budget_keeps_its_name_from_version_11() {
    // Version 11 gives a budget the name the user gave it (D-664); a file
    // of version 10 has none, so its budgets are called by their
    // categories.
    let lists = r#""institutions": [], "payees": [], "tags": [], "rates": [], "bank_links": [], "views": [], "groups": [], "hidden_categories": []"#;
    let version = |number: u64, budgets: &str| {
        SHORT
            .replacen("\"version\": 1", &format!("\"version\": {number}"), 1)
            .replacen(r#""rates": []"#, lists, 1)
            .replacen(
                r#""hidden_categories": []"#,
                &format!(r#""hidden_categories": [], "budgets": [{budgets}]"#),
                1,
            )
    };
    let food = "019a0000-0000-7000-8000-000000000002";
    let budget = |name: &str| {
        format!(
            r#"{{"id": "019a0000-0000-7000-8000-000000000091"{name}, "categories": ["{food}"], "accounts": [], "every": "month", "first_day": "2026-09-01", "amounts": [{{"from_day": "2026-09-01", "amount": "400", "currency": "EUR", "carry_over": false}}]}}"#
        )
    };
    let book =
        read_book(version(11, &budget(r#", "name": "Weekly shop""#)).as_bytes()).expect("read");
    assert_eq!(book.budgets[0].name.as_deref(), Some("Weekly shop"));
    // `null` or left out is no name.
    for none in [r#", "name": null"#, ""] {
        let book = read_book(version(11, &budget(none)).as_bytes()).expect("read");
        assert_eq!(book.budgets[0].name, None, "{none}");
    }
    // Version 10 doesn't know the key.
    assert_eq!(
        read_book(version(10, &budget(r#", "name": "Weekly shop""#)).as_bytes()),
        Err(ExportError::UnknownValue {
            path: "budgets[0].name".into()
        })
    );
    assert_eq!(
        read_book(version(11, &budget(r#", "name": 7"#)).as_bytes()),
        Err(ExportError::BadValue {
            path: "budgets[0].name".into(),
            expected: Expected::Text
        })
    );
}

/// Version 13 has the tags on a whole transaction (D-712); an older file
/// has none, and the key is refused there. A tag the file doesn't list, or
/// one given twice, is refused.
#[test]
fn a_transaction_has_tags_on_the_whole_from_version_13() {
    // As a file of version 15 has it, without the tags of Rules.
    let file = without_rule_tags(&golden()).replacen("\"version\": 16", "\"version\": 15", 1);
    let tagged = "\"tags\": [\"019a0000-0000-7000-8000-000000000053\"],\n";
    let book = read_book(file.as_bytes()).expect("read");
    let kids = TagId::from_bytes(id(83));
    assert!(book.transactions.iter().any(|t| t.tags() == [kids]));

    let older = without_recurring_moves(&without_schedules(&file)).replacen(
        "\"version\": 15",
        "\"version\": 12",
        1,
    );
    assert_eq!(
        read_book(older.as_bytes()),
        Err(ExportError::UnknownValue {
            path: "transactions[0].tags".into()
        })
    );
    let without =
        older
            .replace("      \"tags\": [],\n", "")
            .replacen(&format!("      {tagged}"), "", 1);
    let book = read_book(without.as_bytes()).expect("read");
    assert!(book.transactions.iter().all(|t| t.tags().is_empty()));

    let twice = file.replacen(
        tagged,
        "\"tags\": [\"019a0000-0000-7000-8000-000000000053\", \"019a0000-0000-7000-8000-000000000053\"],\n",
        1,
    );
    assert_eq!(
        read_book(twice.as_bytes()),
        bad("transactions[1].tags[1]", Expected::Id)
    );
    let unknown = file.replacen(
        tagged,
        "\"tags\": [\"019a0000-0000-7000-8000-0000000000ff\"],\n",
        1,
    );
    assert_eq!(
        read_book(unknown.as_bytes()),
        bad("transactions[1].tags[0]", Expected::Id)
    );
}

/// Version 14 lists the planned payments with their decided occurrences
/// (D-769); an older file has none, and the key is refused there. A
/// matched occurrence names its entry, a skipped one none.
#[test]
fn planned_payments_come_with_version_14() {
    let file = golden();
    let book = read_book(file.as_bytes()).expect("read");
    assert_eq!(book.schedules.len(), 2);
    assert_eq!(book.schedules[0].decided.len(), 2);

    let older = without_recurring_moves(&without_rule_tags(&file)).replacen(
        "\"version\": 16",
        "\"version\": 13",
        1,
    );
    assert_eq!(
        read_book(older.as_bytes()),
        Err(ExportError::UnknownValue {
            path: "schedules".into()
        })
    );
    let none = without_schedules(&older);
    assert!(
        read_book(none.as_bytes())
            .expect("read")
            .schedules
            .is_empty()
    );
    assert_eq!(
        read_book(without_schedules(&file).as_bytes()),
        Err(ExportError::MissingValue {
            path: "schedules".into()
        })
    );

    let skipped = "{\"due_on\": \"2026-09-05\", \"status\": \"skipped\", \"transaction\": null}";
    assert!(file.contains(skipped));
    let with_entry = file.replacen(
        skipped,
        "{\"due_on\": \"2026-09-05\", \"status\": \"skipped\", \"transaction\": \"019a0000-0000-7000-8000-000000000022\"}",
        1,
    );
    assert_eq!(
        read_book(with_entry.as_bytes()),
        bad("schedules[0].occurrences[0].transaction", Expected::Null)
    );
    let matched_without = file.replacen(
        skipped,
        "{\"due_on\": \"2026-09-05\", \"status\": \"matched\", \"transaction\": null}",
        1,
    );
    assert_eq!(
        read_book(matched_without.as_bytes()),
        bad("schedules[0].occurrences[0].transaction", Expected::Id)
    );
    let twice = file.replacen(
        skipped,
        "{\"due_on\": \"2026-10-05\", \"status\": \"skipped\", \"transaction\": null}",
        1,
    );
    assert_eq!(
        read_book(twice.as_bytes()),
        Err(ExportError::Duplicate {
            path: "schedules[0].occurrences[1].due_on".into()
        })
    );
    assert_eq!(
        read_book(&changed("\"unit\": \"month\"", "\"unit\": \"fortnight\"")),
        bad("schedules[0].unit", Expected::Keyword)
    );
    assert_eq!(
        read_book(&changed("\"every\": 1,", "\"every\": 300,")),
        bad("schedules[0].every", Expected::Number)
    );
    assert_eq!(
        read_book(&changed(
            "\"tolerance\": \"0.40\"",
            "\"tolerance\": \"0.405\""
        )),
        bad("schedules[0].tolerance", Expected::Amount)
    );
}

/// Version 15 lists the remembered monthly moves (B-263); an older file has
/// none, and the key is refused there. A move's day, amount and accounts
/// are checked when the book is filled, but a day that is no number, an ID
/// given twice or an amount with too many decimals is refused on reading.
#[test]
fn monthly_moves_come_with_version_15() {
    let file = golden();
    let book = read_book(file.as_bytes()).expect("read");
    assert_eq!(book.recurring_moves, sample().recurring_moves);
    assert_eq!(book.recurring_moves.len(), 2);

    let older = without_rule_tags(&file).replacen("\"version\": 16", "\"version\": 14", 1);
    assert_eq!(
        read_book(older.as_bytes()),
        Err(ExportError::UnknownValue {
            path: "recurring_moves".into()
        })
    );
    let none = without_recurring_moves(&older);
    assert!(
        read_book(none.as_bytes())
            .expect("read")
            .recurring_moves
            .is_empty()
    );
    assert_eq!(
        read_book(without_recurring_moves(&file).as_bytes()),
        Err(ExportError::MissingValue {
            path: "recurring_moves".into()
        })
    );

    assert_eq!(
        read_book(&changed("\"day_of_month\": 5", "\"day_of_month\": \"5\"")),
        bad("recurring_moves[0].day_of_month", Expected::Number)
    );
    assert_eq!(
        read_book(&changed("\"day_of_month\": 5", "\"day_of_month\": 300")),
        bad("recurring_moves[0].day_of_month", Expected::Number)
    );
    assert_eq!(
        read_book(&changed(
            "\"amount\": \"200.00\"",
            "\"amount\": \"200.001\""
        )),
        bad("recurring_moves[0].amount", Expected::Amount)
    );
    let twice = golden().replacen(
        "019a0000-0000-7000-8000-0000000000b2",
        "019a0000-0000-7000-8000-0000000000b1",
        1,
    );
    assert_eq!(
        read_book(twice.as_bytes()),
        Err(ExportError::Duplicate {
            path: "recurring_moves[1].id".into()
        })
    );
}
