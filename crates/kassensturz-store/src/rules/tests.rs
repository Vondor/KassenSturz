// SPDX-FileCopyrightText: 2026 KassenSturz contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Tests of Rules in a book and of running them, on books in memory. All
//! data is made up (AGENTS.md §3.1 rule 2); the IBAN is the example for
//! Germany in SWIFT's IBAN Registry (D-055).

use kassensturz_core::{
    AccountKind, DatedRate, DatedRateId, ImportedDetails, RateSource, RuleError,
};
use rusqlite::params;

use super::*;
use crate::tests::{EUR, Sample, USD, account, date, eur, sample, transaction};

/// A purchase as an import (M2) adds it: the account's part with what the
/// bank delivered, and a part without a category yet (D-083). `day` is in
/// October 2026; the 5th is a Monday.
fn imported(
    book: &mut Book,
    account: AccountId,
    minor_units: i64,
    day: i8,
    other_party: &str,
) -> Transaction {
    let delivered = ImportedDetails {
        bank_id: Some(format!("2026-10-{day:02}-{minor_units}-{other_party}")),
        booking_date: Some(date(2026, 10, day)),
        value_date: Some(date(2026, 10, day)),
        other_party_name: Some(other_party.into()),
        other_party_iban: Some("DE89370400440532013000".into()),
        remittance_information: Some(format!("{other_party} card payment")),
    };
    let booked = Split {
        imported: Some(delivered),
        ..Split::new(account, eur(minor_units))
    };
    let transaction = Transaction::new(
        TransactionId::generate(),
        date(2026, 10, day),
        None,
        vec![booked, Split::uncategorized(eur(-minor_units))],
    )
    .expect("balanced")
    .with_note(Some(format!("Noted: {other_party}")))
    .with_entry_date(Some(date(2026, 10, day)));
    book.add_transaction(&transaction).expect("added");
    transaction
}

fn name_contains(value: &str) -> Condition {
    Condition::Text {
        field: TextField::OtherPartyName,
        operator: TextOperator::Contains,
        value: value.into(),
        case_sensitive: false,
    }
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

/// Adds a Rule that books to `category` what comes from `other_party`.
fn add(
    book: &mut Book,
    name: &str,
    other_party: &str,
    book_to: Option<BookTo>,
    parent: Option<RuleId>,
) -> Rule {
    let rule = rule(name, vec![name_contains(other_party)], book_to);
    book.add_rule(&rule, parent).expect("Rule added");
    rule
}

/// The category, or account, the part without the account is booked to.
fn other_side(book: &Book, transaction: &Transaction, account: AccountId) -> Option<AccountId> {
    let stored = book.transaction(transaction.id()).expect("read");
    stored
        .splits()
        .iter()
        .find(|split| split.account != Some(account))
        .expect("two parts")
        .account
}

fn names(nodes: &[RuleNode]) -> Vec<String> {
    let mut found = Vec::new();
    for node in nodes {
        found.push(node.rule.name.clone());
        for sub in names(&node.sub_rules) {
            found.push(format!("{}/{sub}", node.rule.name));
        }
    }
    found
}

fn changed(run: &RuleRun) -> Vec<(TransactionId, RuleId)> {
    run.changed
        .iter()
        .map(|change| (change.transaction, change.rule))
        .collect()
}

fn history_length(book: &Book) -> usize {
    book.history().expect("history").len()
}

#[test]
fn rules_are_kept_as_a_tree_in_the_users_order() {
    let Sample {
        mut book,
        groceries,
        ..
    } = sample();
    let before = history_length(&book);
    let food = Some(BookTo::Category(groceries));
    let fresho = add(&mut book, "FRESHO", "FRESHO", food, None);
    let brightmart = add(&mut book, "Brightmart", "Brightmart", food, None);
    let drinks = add(&mut book, "Drinks", "Getränke", None, Some(fresho.id));
    let mut detailed = rule(
        "Details",
        vec![
            Condition::Amount(AmountTest::Between {
                min: eur(-10_000),
                max: eur(-1000),
            }),
            Condition::Amount(AmountTest::Equals(eur(-5320))),
            Condition::Amount(AmountTest::MoneyOut),
            Condition::BookingDate {
                first: date(2026, 1, 1),
                last: date(2026, 12, 31),
            },
            Condition::Currency(EUR),
            Condition::Text {
                field: TextField::RemittanceInformation,
                operator: TextOperator::Matches,
                value: r"^\d+ PFAND$".into(),
                case_sensitive: true,
            },
        ],
        None,
    );
    detailed.match_mode = MatchMode::Any;
    detailed.actions.payee = Some("Supermarket".into());
    book.add_rule(&detailed, Some(drinks.id)).expect("added");

    let tree = book.rules().expect("Rules");
    assert_eq!(
        names(&tree),
        [
            "FRESHO",
            "FRESHO/Drinks",
            "FRESHO/Drinks/Details",
            "Brightmart"
        ]
    );
    assert_eq!(tree[0].rule, fresho);
    assert_eq!(tree[1].rule, brightmart);
    assert_eq!(tree[0].sub_rules[0].sub_rules[0].rule, detailed);
    assert_eq!(book.rule(detailed.id).expect("read"), detailed);
    assert_eq!(
        history_length(&book),
        before + 4,
        "each Rule is one user action, conditions included"
    );
}

#[test]
fn a_rule_is_checked_before_it_is_added() {
    let Sample {
        mut book,
        checking,
        groceries,
        ..
    } = sample();
    let first = add(&mut book, "Groceries", "FRESHO", None, None);
    let refused = |book: &mut Book, rule: Rule, parent| book.add_rule(&rule, parent).unwrap_err();

    let again = rule(" groceries ", vec![name_contains("Brightmart")], None);
    assert!(matches!(
        refused(&mut book, again.clone(), None),
        StoreError::DuplicateRuleName { existing } if existing == first.id
    ));
    // The same name is fine in another place.
    book.add_rule(&again, Some(first.id)).expect("a sub-Rule");
    assert!(matches!(
        refused(
            &mut book,
            rule(" ", vec![name_contains("Brightmart")], None),
            None
        ),
        StoreError::EmptyRuleName
    ));
    assert!(matches!(
        refused(&mut book, first.clone(), None),
        StoreError::RuleIdInUse(id) if id == first.id
    ));
    let nowhere = RuleId::generate();
    assert!(matches!(
        refused(&mut book, rule("Brightmart", vec![name_contains("Brightmart")], None), Some(nowhere)),
        StoreError::UnknownRule(id) if id == nowhere
    ));
    let empty = rule("Brightmart", vec![], None);
    assert!(matches!(
        refused(&mut book, empty.clone(), None),
        StoreError::Rule(RuleError::NoConditions(id)) if id == empty.id
    ));
    let into_account = rule(
        "Brightmart",
        vec![name_contains("Brightmart")],
        Some(BookTo::Category(checking)),
    );
    assert!(matches!(
        refused(&mut book, into_account, None),
        StoreError::RuleNeedsCategory(id) if id == checking
    ));
    let into_category = rule(
        "Brightmart",
        vec![name_contains("Brightmart")],
        Some(BookTo::Transfer(groceries)),
    );
    assert!(matches!(
        refused(&mut book, into_category, None),
        StoreError::NotAnAccount(id) if id == groceries
    ));
    let on_category = rule("Brightmart", vec![Condition::Account(groceries)], None);
    assert!(matches!(
        refused(&mut book, on_category, None),
        StoreError::NotAnAccount(id) if id == groceries
    ));
    let in_dollars = rule("Brightmart", vec![Condition::Currency(USD)], None);
    assert!(matches!(
        refused(&mut book, in_dollars, None),
        StoreError::UnknownCurrency(currency) if currency == USD
    ));
    let dollar_amount = rule(
        "Brightmart",
        vec![Condition::Amount(AmountTest::Equals(
            Money::from_minor_units(-999, USD),
        ))],
        None,
    );
    assert!(matches!(
        refused(&mut book, dollar_amount, None),
        StoreError::UnknownCurrency(currency) if currency == USD
    ));
    let unknown = AccountId::generate();
    let to_nowhere = rule(
        "Brightmart",
        vec![name_contains("Brightmart")],
        Some(BookTo::Category(unknown)),
    );
    assert!(matches!(
        refused(&mut book, to_nowhere, None),
        StoreError::UnknownAccount(id) if id == unknown
    ));
    assert_eq!(
        names(&book.rules().expect("Rules")),
        ["Groceries", "Groceries/ groceries "]
    );
}

#[test]
fn a_rule_can_be_changed_in_place() {
    let Sample {
        mut book,
        groceries,
        salary,
        ..
    } = sample();
    let first = add(&mut book, "Shops", "FRESHO", None, None);
    let sub = add(&mut book, "Food", "Markt", None, Some(first.id));
    add(
        &mut book,
        "Pay",
        "Employer",
        Some(BookTo::Category(salary)),
        None,
    );
    let before = history_length(&book);

    let mut changed = first.clone();
    changed.name = "Supermarkets".into();
    changed.match_mode = MatchMode::Any;
    changed.conditions.push(name_contains("Brightmart"));
    changed.actions = Actions {
        book_to: Some(BookTo::Category(groceries)),
        payee: Some("Supermarket".into()),
        tags: Vec::new(),
    };
    book.update_rule(&changed).expect("changed");
    let tree = book.rules().expect("Rules");
    assert_eq!(tree[0].rule, changed);
    assert_eq!(tree[0].sub_rules[0].rule, sub, "its sub-Rules stay");
    assert_eq!(names(&tree)[2], "Pay", "its place stays");
    assert_eq!(history_length(&book), before + 1);

    // Its first condition stayed, so the history copies only what changed.
    let copies: i64 = book
        .conn
        .query_row(
            "SELECT count(*) FROM main.changed_rule_conditions WHERE change_id = (
                 SELECT id FROM main.changes ORDER BY sequence DESC LIMIT 1)",
            [],
            |row| row.get(0),
        )
        .expect("counted");
    assert_eq!(copies, 1);
    // Changing nothing records nothing.
    book.update_rule(&changed).expect("unchanged");
    assert_eq!(history_length(&book), before + 1);

    let missing = rule("Missing", vec![name_contains("x")], None);
    assert!(matches!(
        book.update_rule(&missing),
        Err(StoreError::UnknownRule(id)) if id == missing.id
    ));
    assert!(matches!(
        book.update_rule_and_rebook(&missing),
        Err(StoreError::UnknownRule(id)) if id == missing.id
    ));
    assert!(matches!(
        book.preview_rebook(&missing),
        Err(StoreError::UnknownRule(id)) if id == missing.id
    ));
    let mut clash = sub.clone();
    clash.name = "food".into();
    let other = add(&mut book, "Other", "Other", None, Some(first.id));
    clash.id = other.id;
    assert!(matches!(
        book.update_rule(&clash),
        Err(StoreError::DuplicateRuleName { existing }) if existing == sub.id
    ));
    assert!(matches!(
        book.update_rule_and_rebook(&clash),
        Err(StoreError::DuplicateRuleName { existing }) if existing == sub.id
    ));
    let mut no_conditions = changed.clone();
    no_conditions.conditions.clear();
    assert!(matches!(
        book.preview_rebook(&no_conditions),
        Err(StoreError::Rule(RuleError::NoConditions(id))) if id == changed.id
    ));
    assert_eq!(book.rule(first.id).expect("read"), changed);
}

#[test]
fn rules_move_within_their_list_and_into_other_rules() {
    let Sample { mut book, .. } = sample();
    let a = add(&mut book, "A", "a", None, None);
    let b = add(&mut book, "B", "b", None, None);
    let c = add(&mut book, "C", "c", None, None);
    let a1 = add(&mut book, "A1", "a1", None, Some(a.id));

    book.move_rule(c.id, None, 0).expect("moved first");
    assert_eq!(
        names(&book.rules().expect("Rules")),
        ["C", "A", "A/A1", "B"]
    );
    book.move_rule(c.id, None, 99).expect("moved last");
    assert_eq!(
        names(&book.rules().expect("Rules")),
        ["A", "A/A1", "B", "C"]
    );
    book.move_rule(b.id, Some(a.id), 0).expect("moved inside");
    assert_eq!(
        names(&book.rules().expect("Rules")),
        ["A", "A/B", "A/A1", "C"]
    );
    book.move_rule(a.id, None, 1)
        .expect("moved with its sub-Rules");
    assert_eq!(
        names(&book.rules().expect("Rules")),
        ["C", "A", "A/B", "A/A1"]
    );

    for inside in [a.id, a1.id] {
        assert!(matches!(
            book.move_rule(a.id, Some(inside), 0),
            Err(StoreError::RuleInsideItself(id)) if id == a.id
        ));
    }
    let a_again = add(&mut book, "A", "x", None, Some(b.id));
    assert!(matches!(
        book.move_rule(a_again.id, None, 0),
        Err(StoreError::DuplicateRuleName { existing }) if existing == a.id
    ));
    // Undo puts it back where it was.
    book.move_rule(c.id, Some(a.id), 1).expect("moved");
    book.undo().expect("undone");
    assert_eq!(
        names(&book.rules().expect("Rules")),
        ["C", "A", "A/B", "A/B/A", "A/A1"]
    );
}

#[test]
fn removing_a_rule_removes_its_sub_rules() {
    let Sample {
        mut book,
        checking,
        groceries,
        ..
    } = sample();
    let shops = add(
        &mut book,
        "Shops",
        "FRESHO",
        Some(BookTo::Category(groceries)),
        None,
    );
    let sub = add(&mut book, "Sub", "FRESHO", None, Some(shops.id));
    add(&mut book, "Later", "Brightmart", None, None);
    let purchase = imported(&mut book, checking, -5320, 5, "FRESHO Markt");
    book.run_rules().expect("run");
    assert_eq!(
        book.rule_mark(purchase.id()).expect("mark").map(|m| m.rule),
        Some(Some(sub.id))
    );

    book.remove_rule(shops.id).expect("removed");
    assert_eq!(names(&book.rules().expect("Rules")), ["Later"]);
    assert!(matches!(book.rule(sub.id), Err(StoreError::UnknownRule(_))));
    let conditions: i64 = book
        .conn
        .query_row("SELECT count(*) FROM rule_conditions", [], |row| row.get(0))
        .expect("counted");
    assert_eq!(conditions, 1);
    let position: i64 = book
        .conn
        .query_row("SELECT position FROM rules", [], |row| row.get(0))
        .expect("read");
    assert_eq!(position, 0);
    // What they did stays, but no longer says which Rule it was.
    assert_eq!(other_side(&book, &purchase, checking), Some(groceries));
    assert_eq!(
        book.rule_mark(purchase.id()).expect("mark").map(|m| m.rule),
        Some(None)
    );
    // Undo brings them back, and the mark with them.
    book.undo().expect("undone");
    assert_eq!(
        names(&book.rules().expect("Rules")),
        ["Shops", "Shops/Sub", "Later"]
    );
    assert_eq!(
        book.rule_mark(purchase.id()).expect("mark").map(|m| m.rule),
        Some(Some(sub.id))
    );
    assert!(matches!(
        book.remove_rule(RuleId::generate()),
        Err(StoreError::UnknownRule(_))
    ));
}

#[test]
fn running_the_rules_books_what_has_no_category_yet() {
    let Sample {
        mut book,
        checking,
        groceries,
        salary,
    } = sample();
    let shops = add(
        &mut book,
        "Shops",
        "FRESHO",
        Some(BookTo::Category(groceries)),
        None,
    );
    let mut pay = rule(
        "Pay",
        vec![
            name_contains("Example Employer"),
            Condition::Amount(AmountTest::MoneyIn),
        ],
        Some(BookTo::Category(salary)),
    );
    pay.actions.payee = Some("Salary".into());
    book.add_rule(&pay, None).expect("added");
    let purchase = imported(&mut book, checking, -5320, 5, "FRESHO Markt");
    let wages = imported(&mut book, checking, 240_000, 1, "Example Employer");
    let other = imported(&mut book, checking, -1250, 6, "Bakery");
    let before = history_length(&book);

    let preview = book.preview_rules().expect("preview");
    assert_eq!(
        changed(&preview),
        [(wages.id(), pay.id), (purchase.id(), shops.id)],
        "oldest first"
    );
    assert_eq!(
        other_side(&book, &purchase, checking),
        None,
        "nothing changed"
    );
    assert_eq!(history_length(&book), before);

    let run = book.run_rules().expect("run");
    assert_eq!(changed(&run), changed(&preview));
    assert!(run.skipped.is_empty());
    assert_eq!(other_side(&book, &purchase, checking), Some(groceries));
    assert_eq!(other_side(&book, &wages, checking), Some(salary));
    assert_eq!(other_side(&book, &other, checking), None);
    let paid = book.transaction(wages.id()).expect("read");
    assert_eq!(paid.payee(), Some("Salary"));
    // What the bank delivered stays as it was (D-067), and so do the
    // note and entry date (D-132).
    assert_eq!(paid.splits()[0], wages.splits()[0]);
    assert_eq!(paid.note(), Some("Noted: Example Employer"));
    assert_eq!(paid.entered_on(), Some(date(2026, 10, 1)));
    assert_eq!(
        book.balance(checking).expect("balance"),
        eur(240_000 - 5320 - 1250)
    );
    assert_eq!(book.balance(groceries).expect("balance"), eur(5320));

    // One user action, which undo takes back as a whole.
    assert_eq!(history_length(&book), before + 1);
    assert_eq!(
        book.change_to_undo().expect("read").map(|c| c.action),
        Some(Action::RunRules)
    );
    book.undo().expect("undone");
    assert_eq!(book.transaction(purchase.id()).expect("read"), purchase);
    assert_eq!(book.transaction(wages.id()).expect("read"), wages);
    assert_eq!(book.rule_mark(purchase.id()).expect("mark"), None);
    book.redo().expect("redone");
    assert_eq!(other_side(&book, &purchase, checking), Some(groceries));

    // Running them again changes nothing, and records nothing.
    let again = book.run_rules().expect("run");
    assert!(again.changed.is_empty());
    assert_eq!(history_length(&book), before + 1);
}

#[test]
fn the_rules_can_run_on_some_transactions_only() {
    let Sample {
        mut book,
        checking,
        groceries,
        ..
    } = sample();
    let shops = add(
        &mut book,
        "Shops",
        "FRESHO",
        Some(BookTo::Category(groceries)),
        None,
    );
    let earlier = imported(&mut book, checking, -5320, 5, "FRESHO Markt");
    let new = imported(&mut book, checking, -1999, 6, "FRESHO City");
    let before = history_length(&book);

    let run = book.run_rules_on(&[new.id()]).expect("run");
    assert_eq!(changed(&run), [(new.id(), shops.id)]);
    assert_eq!(other_side(&book, &new, checking), Some(groceries));
    assert_eq!(
        other_side(&book, &earlier, checking),
        None,
        "not among them"
    );
    assert_eq!(history_length(&book), before + 1);
    assert_eq!(
        book.change_to_undo().expect("read").map(|c| c.action),
        Some(Action::RunRules)
    );

    // What has a category already stays, and an ID the book doesn't have
    // changes nothing.
    let again = book
        .run_rules_on(&[new.id(), TransactionId::generate()])
        .expect("run");
    assert!(again.changed.is_empty());
    assert_eq!(history_length(&book), before + 1);
}

#[test]
fn manual_choices_win() {
    let Sample {
        mut book,
        checking,
        groceries,
        salary,
    } = sample();
    let household = account(&mut book, "Household", AccountKind::Expense, EUR);
    add(
        &mut book,
        "Shops",
        "FRESHO",
        Some(BookTo::Category(groceries)),
        None,
    );
    // Categorized by hand when it was entered.
    let by_hand = transaction(
        date(2026, 10, 5),
        "FRESHO Markt",
        &[(checking, eur(-5320)), (household, eur(5320))],
    );
    book.add_transaction(&by_hand).expect("added");
    // Broken into Parts by the user (D-017), with one Part still open.
    let parts = Transaction::new(
        TransactionId::generate(),
        date(2026, 10, 6),
        None,
        vec![
            Split {
                imported: imported(&mut book, checking, -100, 1, "FRESHO Markt").splits()[0]
                    .imported
                    .clone(),
                ..Split::new(checking, eur(-3000))
            },
            Split::new(household, eur(1000)),
            Split::uncategorized(eur(2000)),
        ],
    )
    .expect("balanced");
    book.add_transaction(&parts).expect("added");
    // Categorized by a Rule, then changed by the user.
    let changed_later = imported(&mut book, checking, -999, 7, "FRESHO Markt");
    book.run_rules().expect("run");
    let mut edited = book.transaction(changed_later.id()).expect("read");
    let splits = edited
        .splits()
        .iter()
        .map(|split| Split {
            account: split
                .account
                .map(|id| if id == groceries { household } else { id }),
            ..split.clone()
        })
        .collect();
    edited = Transaction::new(edited.id(), edited.booking_date(), None, splits).expect("ok");
    book.update_transaction(&edited).expect("edited");
    assert_eq!(book.rule_mark(changed_later.id()).expect("mark"), None);

    // Even a Rule that matches all of them leaves them alone.
    let everything = rule(
        "Everything",
        vec![Condition::Account(checking)],
        Some(BookTo::Category(salary)),
    );
    book.add_rule(&everything, None).expect("added");
    book.move_rule(everything.id, None, 0).expect("first");
    let run = book.run_rules().expect("run");
    let touched: Vec<TransactionId> = run.changed.iter().map(|c| c.transaction).collect();
    assert!(!touched.contains(&by_hand.id()));
    assert!(!touched.contains(&parts.id()));
    assert!(!touched.contains(&changed_later.id()));
    assert_eq!(book.transaction(by_hand.id()).expect("read"), by_hand);
    assert_eq!(book.transaction(parts.id()).expect("read"), parts);
    assert_eq!(book.transaction(changed_later.id()).expect("read"), edited);
}

#[test]
fn a_rule_books_a_transaction_once() {
    let Sample {
        mut book,
        checking,
        groceries,
        ..
    } = sample();
    let household = account(&mut book, "Household", AccountKind::Expense, EUR);
    let mut shops = add(
        &mut book,
        "Shops",
        "FRESHO",
        Some(BookTo::Category(groceries)),
        None,
    );
    let purchase = imported(&mut book, checking, -5320, 5, "FRESHO Markt");
    book.run_rules().expect("run");
    assert_eq!(other_side(&book, &purchase, checking), Some(groceries));

    // The user decides FRESHO is household shopping after all. What the Rule
    // booked earlier keeps its booking (Q-044).
    shops.actions.book_to = Some(BookTo::Category(household));
    book.update_rule(&shops).expect("changed");
    assert!(book.preview_rules().expect("preview").changed.is_empty());
    assert!(book.run_rules().expect("run again").changed.is_empty());
    assert_eq!(other_side(&book, &purchase, checking), Some(groceries));
    // A new purchase gets the changed Rule's category.
    let later = imported(&mut book, checking, -1999, 6, "FRESHO Markt");
    assert_eq!(
        changed(&book.run_rules().expect("run")),
        [(later.id(), shops.id)]
    );
    assert_eq!(other_side(&book, &later, checking), Some(household));
    assert_eq!(other_side(&book, &purchase, checking), Some(groceries));
}

#[test]
fn changing_a_rule_can_rebook_what_it_booked() {
    let Sample {
        mut book,
        checking,
        groceries,
        ..
    } = sample();
    let household = account(&mut book, "Household", AccountKind::Expense, EUR);
    let food = Some(BookTo::Category(groceries));
    let mut shops = add(&mut book, "Shops", "FRESHO", food, None);
    // A sub-Rule that leaves the category to its parent.
    let mut drinks = rule("Drinks", vec![name_contains("Getränke")], None);
    drinks.actions.payee = Some("Drinks shop".into());
    book.add_rule(&drinks, Some(shops.id)).expect("added");
    let bakery = add(&mut book, "Bakery", "Bakery", food, None);
    let purchase = imported(&mut book, checking, -5320, 5, "FRESHO Markt");
    let water = imported(&mut book, checking, -699, 6, "FRESHO Getränke");
    let bread = imported(&mut book, checking, -350, 7, "Bakery");
    let by_hand = imported(&mut book, checking, -1250, 8, "FRESHO Markt");
    book.run_rules().expect("run");
    // Changed by the user after a Rule booked it: their choice wins (D-031).
    let mut edited = book.transaction(by_hand.id()).expect("read");
    edited = Transaction::new(
        edited.id(),
        edited.booking_date(),
        Some("Corner shop".into()),
        edited.splits().to_vec(),
    )
    .expect("balanced");
    book.update_transaction(&edited).expect("edited");
    let before = history_length(&book);

    shops.actions.book_to = Some(BookTo::Category(household));
    let preview = book.preview_rebook(&shops).expect("preview");
    assert_eq!(
        changed(&preview),
        [(purchase.id(), shops.id), (water.id(), drinks.id)]
    );
    assert!(preview.skipped.is_empty());
    assert_eq!(
        book.rule(shops.id).expect("read").actions.book_to,
        food,
        "a preview changes nothing"
    );
    assert_eq!(other_side(&book, &purchase, checking), Some(groceries));
    assert_eq!(history_length(&book), before);

    let run = book.update_rule_and_rebook(&shops).expect("changed");
    assert_eq!(changed(&run), changed(&preview));
    assert_eq!(book.rule(shops.id).expect("read"), shops);
    assert_eq!(other_side(&book, &purchase, checking), Some(household));
    assert_eq!(other_side(&book, &water, checking), Some(household));
    let water_now = book.transaction(water.id()).expect("read");
    assert_eq!(water_now.payee(), Some("Drinks shop"));
    // What another Rule booked, and what the user changed, stay as they are.
    assert_eq!(other_side(&book, &bread, checking), Some(groceries));
    assert_eq!(book.transaction(by_hand.id()).expect("read"), edited);
    // One user action, the change of the Rule with what it booked again.
    assert_eq!(history_length(&book), before + 1);
    assert_eq!(
        book.change_to_undo().expect("read").map(|c| c.action),
        Some(Action::EditRule)
    );
    book.undo().expect("undone");
    assert_eq!(book.rule(shops.id).expect("read").actions.book_to, food);
    assert_eq!(other_side(&book, &purchase, checking), Some(groceries));
    assert_eq!(other_side(&book, &water, checking), Some(groceries));
    book.redo().expect("redone");
    assert_eq!(other_side(&book, &purchase, checking), Some(household));

    // The first matching Rule decides, as in a run, which may now be one
    // added since.
    let market_food = account(&mut book, "Market food", AccountKind::Expense, EUR);
    let markets = rule(
        "Markets",
        vec![name_contains("Markt")],
        Some(BookTo::Category(market_food)),
    );
    book.add_rule(&markets, None).expect("added");
    book.move_rule(markets.id, None, 0).expect("first");
    let run = book.update_rule_and_rebook(&shops).expect("unchanged Rule");
    assert_eq!(changed(&run), [(purchase.id(), markets.id)]);
    assert_eq!(other_side(&book, &purchase, checking), Some(market_food));
    assert_eq!(
        book.rule_mark(purchase.id()).expect("mark").map(|m| m.rule),
        Some(Some(markets.id))
    );
    assert_eq!(other_side(&book, &water, checking), Some(household));

    // When a Rule no longer matches, what it booked stays (Q-046).
    let mut elsewhere = shops.clone();
    elsewhere.conditions = vec![name_contains("NORDLICHT")];
    let run = book.update_rule_and_rebook(&elsewhere).expect("changed");
    assert!(run.changed.is_empty());
    assert_eq!(other_side(&book, &water, checking), Some(household));
    assert_eq!(book.rule(shops.id).expect("read"), elsewhere);
    assert_eq!(other_side(&book, &bread, checking), Some(groceries));
    assert_eq!(
        book.rule_mark(bread.id()).expect("mark").map(|m| m.rule),
        Some(Some(bakery.id))
    );
}

#[test]
fn a_rule_can_make_a_transfer_into_an_own_account() {
    let Sample {
        mut book, checking, ..
    } = sample();
    let cash = account(&mut book, "Cash", AccountKind::Asset, EUR);
    let atm = Rule {
        actions: Actions {
            book_to: Some(BookTo::Transfer(cash)),
            payee: Some("Cash withdrawal".into()),
            tags: Vec::new(),
        },
        ..rule("ATM", vec![name_contains("ATM")], None)
    };
    book.add_rule(&atm, None).expect("added");
    let withdrawal = imported(&mut book, checking, -10_000, 5, "ATM Main Street");
    let run = book.run_rules().expect("run");
    assert_eq!(changed(&run), [(withdrawal.id(), atm.id)]);
    assert_eq!(other_side(&book, &withdrawal, checking), Some(cash));
    assert_eq!(book.balance(cash).expect("balance"), eur(10_000));
    assert_eq!(
        book.transaction(withdrawal.id()).expect("read").payee(),
        Some("Cash withdrawal")
    );

    // A Transfer into the account the money comes from goes nowhere.
    let into_checking = Rule {
        actions: Actions {
            book_to: Some(BookTo::Transfer(checking)),
            payee: None,
            tags: Vec::new(),
        },
        ..rule("Back", vec![name_contains("Refund")], None)
    };
    book.add_rule(&into_checking, None).expect("added");
    let refund = imported(&mut book, checking, -500, 6, "Refund desk");
    let run = book.run_rules().expect("run");
    assert!(run.changed.is_empty());
    assert_eq!(run.skipped.len(), 1);
    assert_eq!(run.skipped[0].transaction, refund.id());
    assert!(matches!(
        run.skipped[0].reason,
        StoreError::Transfer(TransferError::SameAccount(id)) if id == checking
    ));
}

#[test]
fn a_rule_that_only_sets_the_payee_leaves_the_category_open() {
    let Sample {
        mut book,
        checking,
        groceries,
        ..
    } = sample();
    let mut tidy = rule("Tidy", vec![name_contains("FRESHO")], None);
    tidy.actions.payee = Some("Supermarket".into());
    book.add_rule(&tidy, None).expect("added");
    let purchase = imported(&mut book, checking, -5320, 5, "FRESHO Markt");
    book.run_rules().expect("run");
    let read = book.transaction(purchase.id()).expect("read");
    assert_eq!(read.payee(), Some("Supermarket"));
    assert_eq!(other_side(&book, &purchase, checking), None);
    // It still has no category, so a later run can book it.
    let mark = book
        .rule_mark(purchase.id())
        .expect("mark")
        .expect("marked");
    assert_eq!(mark.split, purchase.splits()[1].id);
    let shops = add(
        &mut book,
        "Shops",
        "FRESHO",
        Some(BookTo::Category(groceries)),
        None,
    );
    book.move_rule(shops.id, None, 0).expect("first");
    book.run_rules().expect("run");
    assert_eq!(other_side(&book, &purchase, checking), Some(groceries));
}

#[test]
fn sides_of_a_suggested_transfer_wait_for_the_user() {
    let Sample {
        mut book,
        checking,
        groceries,
        ..
    } = sample();
    let savings = account(&mut book, "Savings account", AccountKind::Asset, EUR);
    let rule = add(
        &mut book,
        "Bank",
        "Own",
        Some(BookTo::Category(groceries)),
        None,
    );
    let out = imported(&mut book, checking, -20_000, 5, "Own transfer");
    let into = imported(&mut book, savings, 20_000, 6, "Own transfer");
    let run = book.run_rules().expect("run");
    assert!(run.changed.is_empty());
    let skipped: Vec<(TransactionId, RuleId)> = run
        .skipped
        .iter()
        .map(|skip| (skip.transaction, skip.rule))
        .collect();
    assert_eq!(skipped, [(out.id(), rule.id), (into.id(), rule.id)]);
    assert!(matches!(
        run.skipped[0].reason,
        StoreError::TransferSuggested(id) if id == out.id()
    ));
    assert_eq!(other_side(&book, &out, checking), None);
}

#[test]
fn a_category_in_another_currency_gets_the_amount_converted() {
    let Sample {
        mut book, checking, ..
    } = sample();
    book.use_currency(USD).expect("used");
    let travel = account(&mut book, "Travel", AccountKind::Expense, USD);
    let hotel = add(
        &mut book,
        "Hotel",
        "Hotel",
        Some(BookTo::Category(travel)),
        None,
    );
    let bill = imported(&mut book, checking, -9250, 5, "Hotel New York");
    let run = book.run_rules().expect("run");
    assert!(run.changed.is_empty());
    assert!(matches!(
        run.skipped[0].reason,
        StoreError::NoRate { from, to, .. } if from == EUR && to == USD
    ));
    assert_eq!(run.skipped[0].rule, hotel.id);

    let rate = DatedRate {
        id: DatedRateId::generate(),
        date: date(2026, 10, 1),
        from: EUR,
        to: USD,
        rate: "1.0856".parse().expect("valid rate"),
        source: RateSource::Manual,
    };
    book.add_rate(&rate).expect("rate added");
    let run = book.run_rules().expect("run");
    assert_eq!(changed(&run), [(bill.id(), hotel.id)]);
    let booked = book.transaction(bill.id()).expect("read");
    let travel_part = &booked.splits()[1];
    assert_eq!(travel_part.amount, eur(9250));
    assert_eq!(
        travel_part.foreign,
        Some(ForeignAmount {
            amount: Money::from_minor_units(10_042, USD),
            rate: Some(rate),
        })
    );
    assert_eq!(
        book.balance(travel).expect("balance"),
        Money::from_minor_units(10_042, USD)
    );

    // A newer rate doesn't change what is booked already, not even when
    // what the Rule booked follows a change of the Rule.
    let newer = DatedRate {
        id: DatedRateId::generate(),
        date: date(2026, 10, 2),
        rate: "1.2".parse().expect("valid rate"),
        ..rate
    };
    book.add_rate(&newer).expect("rate added");
    assert!(book.run_rules().expect("run").changed.is_empty());
    let mut renamed = hotel.clone();
    renamed.name = "Hotels".into();
    let run = book.update_rule_and_rebook(&renamed).expect("changed");
    assert!(run.changed.is_empty());
    assert!(run.skipped.is_empty());
    assert_eq!(book.transaction(bill.id()).expect("read"), booked);
}

#[test]
fn closed_accounts_stay_as_they_are() {
    let Sample {
        mut book,
        checking,
        groceries,
        ..
    } = sample();
    let cash = account(&mut book, "Cash", AccountKind::Asset, EUR);
    book.close_account(cash).expect("closed");
    let atm = add(&mut book, "ATM", "ATM", Some(BookTo::Transfer(cash)), None);
    let withdrawal = imported(&mut book, checking, -10_000, 5, "ATM Main Street");
    let run = book.run_rules().expect("run");
    assert!(matches!(
        run.skipped[0].reason,
        StoreError::AccountClosed(id) if id == cash
    ));
    assert_eq!(other_side(&book, &withdrawal, checking), None);

    // Money a Rule moved into an account that is closed since stays there.
    book.reopen_account(cash).expect("opened");
    book.run_rules().expect("run");
    assert_eq!(other_side(&book, &withdrawal, checking), Some(cash));
    // Moved back by hand, so the account can be closed again.
    let back = transaction(
        date(2026, 10, 7),
        "Back to checking",
        &[(cash, eur(-10_000)), (checking, eur(10_000))],
    );
    book.add_transaction(&back).expect("added");
    book.close_account(cash).expect("closed");
    let mut groceries_instead = atm.clone();
    groceries_instead.actions.book_to = Some(BookTo::Category(groceries));
    let run = book
        .update_rule_and_rebook(&groceries_instead)
        .expect("changed");
    assert!(run.changed.is_empty());
    assert!(matches!(
        run.skipped[0].reason,
        StoreError::AccountClosed(id) if id == cash
    ));
    assert_eq!(other_side(&book, &withdrawal, checking), Some(cash));
    assert_eq!(
        book.rule(atm.id).expect("read"),
        groceries_instead,
        "the Rule changes all the same"
    );
}

#[test]
fn the_rules_check_the_payee_the_user_or_a_rule_set() {
    let Sample {
        mut book,
        checking,
        groceries,
        ..
    } = sample();
    let bakery = Condition::Text {
        field: TextField::Payee,
        operator: TextOperator::StartsWith,
        value: "corner".into(),
        case_sensitive: false,
    };
    let food = rule("Bakery", vec![bakery], Some(BookTo::Category(groceries)));
    book.add_rule(&food, None).expect("added");
    // Entered by hand, without a category yet (D-083).
    let entered = Transaction::new(
        TransactionId::generate(),
        date(2026, 10, 5),
        Some("Corner Bakery".into()),
        vec![
            Split::new(checking, eur(-450)),
            Split::uncategorized(eur(450)),
        ],
    )
    .expect("balanced");
    book.add_transaction(&entered).expect("added");
    assert_eq!(
        changed(&book.run_rules().expect("run")),
        [(entered.id(), food.id)]
    );
}

#[test]
fn the_rules_check_the_date_and_payee_the_account_shows() {
    // A part with a date and payee of its own, as the second side of a
    // joined Transfer keeps them (D-108), here turned back into a
    // transaction without a category.
    let Sample {
        mut book,
        checking,
        groceries,
        ..
    } = sample();
    let card = Condition::Text {
        field: TextField::Payee,
        operator: TextOperator::Equals,
        value: "Alex Example".into(),
        case_sensitive: false,
    };
    let on_the_21st = Condition::BookingDate {
        first: date(2026, 10, 21),
        last: date(2026, 10, 21),
    };
    let mut payment = rule(
        "Card payment",
        vec![card, on_the_21st],
        Some(BookTo::Category(groceries)),
    );
    payment.actions.payee = Some("Card payment".into());
    book.add_rule(&payment, None).expect("added");
    let shown = Split {
        own_date: Some(date(2026, 10, 21)),
        own_payee: Some("Alex Example".into()),
        ..Split::new(checking, eur(-9840))
    };
    let entered = Transaction::new(
        TransactionId::generate(),
        date(2026, 10, 20),
        Some("Example Card Services".into()),
        vec![shown, Split::uncategorized(eur(9840))],
    )
    .expect("balanced");
    book.add_transaction(&entered).expect("added");
    assert_eq!(
        changed(&book.run_rules().expect("run")),
        [(entered.id(), payment.id)]
    );
    // The payee the Rule set is the one the account shows now.
    let entry = &book.register(checking).expect("register")[0];
    assert_eq!(
        (entry.booking_date, entry.payee.as_deref()),
        (date(2026, 10, 21), Some("Card payment"))
    );
    let read = book.transaction(entered.id()).expect("read");
    assert_eq!(read.splits()[0].own_payee, None);
    assert_eq!(read.splits()[0].own_date, Some(date(2026, 10, 21)));
}

#[test]
fn a_broken_pattern_in_a_book_stops_the_run() {
    let Sample { mut book, .. } = sample();
    let rule = add(&mut book, "Shops", "FRESHO", None, None);
    book.as_another_program()
        .execute(
            "UPDATE rule_conditions SET operator = 'matches', text_value = 'FRESHO ('",
            [],
        )
        .expect("changed");
    assert!(matches!(
        book.run_rules(),
        Err(StoreError::Rule(RuleError::BadPattern { rule: id, condition: 0 })) if id == rule.id
    ));
}

#[test]
fn damaged_rules_are_reported() {
    let Sample { mut book, .. } = sample();
    let parent = add(&mut book, "Parent", "a", None, None);
    let child = add(&mut book, "Child", "b", None, Some(parent.id));
    let damage = |sql: &str| {
        book.as_another_program().execute(sql, []).expect("changed");
    };
    // An amount condition with a text.
    damage("UPDATE rule_conditions SET field = 'amount' WHERE position = 0");
    assert!(matches!(
        book.rules(),
        Err(StoreError::Corrupt(Corruption::BadRule(_)))
    ));
    damage("UPDATE rule_conditions SET field = 'other_party_name'");
    book.rules().expect("readable again");
    // A text condition without its text.
    book.as_another_program()
        .execute(
            "UPDATE rule_conditions SET text_value = NULL WHERE rule_id = ?1",
            [parent.id.to_bytes()],
        )
        .expect("changed");
    assert!(matches!(
        book.rule(parent.id),
        Err(StoreError::Corrupt(Corruption::BadRule(id))) if id == parent.id
    ));
    book.as_another_program()
        .execute(
            "UPDATE rule_conditions SET text_value = 'a' WHERE rule_id = ?1",
            [parent.id.to_bytes()],
        )
        .expect("changed");

    // Two Rules inside each other, which no top-level Rule leads to.
    book.as_another_program()
        .execute(
            "UPDATE rules SET parent_id = ?1 WHERE id = ?2",
            params![child.id.to_bytes(), parent.id.to_bytes()],
        )
        .expect("changed");
    let lowest = parent.id.min(child.id);
    assert!(matches!(
        book.rules(),
        Err(StoreError::Corrupt(Corruption::BadRuleTree(id))) if id == lowest
    ));
}

#[test]
fn the_matches_of_the_rules_include_what_nobody_booked_through_them() {
    let Sample {
        mut book,
        checking,
        groceries,
        ..
    } = sample();
    assert_eq!(book.rule_matches().expect("matches"), [], "no Rules");
    let shops = add(
        &mut book,
        "Shops",
        "FRESHO",
        Some(BookTo::Category(groceries)),
        None,
    );
    let big = rule(
        "Big",
        vec![Condition::Amount(AmountTest::MoneyOut)],
        Some(BookTo::Category(groceries)),
    );
    let big_shops = {
        let mut sub = big.clone();
        sub.id = RuleId::generate();
        sub.name = "Big shop".into();
        sub.conditions = vec![name_contains("Big Market")];
        sub
    };
    book.add_rule(&big, None).expect("added");
    book.add_rule(&big_shops, Some(big.id)).expect("added");
    let booked = imported(&mut book, checking, -5320, 5, "FRESHO Markt");
    let waiting = imported(&mut book, checking, -1250, 6, "FRESHO Express");
    let sub = imported(&mut book, checking, -990, 7, "Big Market");
    let other = imported(&mut book, checking, -300, 8, "Bakery");
    book.run_rules().expect("run");

    let found = book.rule_matches().expect("matches");
    let seen: Vec<(TransactionId, Vec<RuleId>)> = found
        .iter()
        .map(|found| (found.transaction, found.rules.clone()))
        .collect();
    assert_eq!(
        seen,
        [
            (booked.id(), vec![shops.id]),
            (waiting.id(), vec![shops.id]),
            (sub.id(), vec![big.id, big_shops.id]),
            (other.id(), vec![big.id]),
        ],
        "oldest first, with the chain of Rules down to the one that decided"
    );
    assert!(found.iter().all(|found| found.account == checking));

    // What the user entered and sorted by hand matches too, but a move
    // between two of the user's own accounts doesn't.
    let household = account(&mut book, "Household", AccountKind::Expense, EUR);
    let savings = account(&mut book, "Savings account", AccountKind::Asset, EUR);
    let by_hand = transaction(
        date(2026, 10, 9),
        "Corner Hardware",
        &[(checking, eur(-2000)), (household, eur(2000))],
    );
    book.add_transaction(&by_hand).expect("added");
    let moved = transaction(
        date(2026, 10, 10),
        "Corner Hardware",
        &[(checking, eur(-5000)), (savings, eur(5000))],
    );
    book.add_transaction(&moved).expect("added");
    let found = book.rule_matches().expect("matches");
    let hardware: Vec<(TransactionId, Vec<RuleId>)> = found
        .iter()
        .filter(|found| [by_hand.id(), moved.id()].contains(&found.transaction))
        .map(|found| (found.transaction, found.rules.clone()))
        .collect();
    // "Big" comes before the others and takes every payment, so it decides.
    assert_eq!(hardware, [(by_hand.id(), vec![big.id])]);
}

#[test]
fn a_rule_that_is_not_in_the_book_yet_can_be_previewed_on_its_own() {
    let Sample {
        mut book,
        checking,
        groceries,
        ..
    } = sample();
    let first = imported(&mut book, checking, -5320, 5, "FRESHO Markt");
    let second = imported(&mut book, checking, -1250, 6, "FRESHO Express");
    imported(&mut book, checking, -300, 7, "Bakery");
    // A Rule before the previewed one takes everything it fits first, but a
    // preview looks at the conditions alone.
    add(
        &mut book,
        "Shops",
        "FRESHO",
        Some(BookTo::Category(groceries)),
        None,
    );
    let draft = rule("Express", vec![name_contains("Express")], None);
    let before = history_length(&book);

    let found = book.rule_preview(&draft).expect("preview");
    assert_eq!(
        found
            .iter()
            .map(|found| (found.transaction, found.rules.clone()))
            .collect::<Vec<_>>(),
        [(second.id(), vec![draft.id])]
    );
    let wide = rule("Shops", vec![name_contains("fresho")], None);
    let ids: Vec<TransactionId> = book
        .rule_preview(&wide)
        .expect("preview")
        .iter()
        .map(|found| found.transaction)
        .collect();
    assert_eq!(ids, [first.id(), second.id()], "oldest first");
    assert_eq!(history_length(&book), before, "nothing was written");

    // A Rule the book would refuse is refused here too.
    let broken = rule(
        "Broken",
        vec![Condition::Text {
            field: TextField::OtherPartyName,
            operator: TextOperator::Matches,
            value: "(".into(),
            case_sensitive: false,
        }],
        None,
    );
    assert!(book.rule_preview(&broken).is_err());
}

#[test]
fn a_category_is_removed_only_when_nothing_uses_it_and_undo_brings_it_back() {
    let Sample {
        mut book,
        checking,
        groceries,
        ..
    } = sample();
    let empty = crate::tests::category_in(&mut book, "Empty", AccountKind::Expense, None);
    let inside = crate::tests::category_in(&mut book, "Inside", AccountKind::Expense, Some(empty));
    let used_by = |result: Result<(), StoreError>, id: AccountId| match result {
        Err(StoreError::CategoryInUse { category, used_by }) if category == id => used_by,
        other => panic!("expected CategoryInUse, got {other:?}"),
    };
    // A subcategory, a transaction part and a Rule each keep a category.
    assert_eq!(used_by(book.remove_category(empty), empty), "subcategories");
    book.add_transaction(&transaction(
        date(2026, 10, 5),
        "Corner Grocery",
        &[(checking, eur(-100)), (groceries, eur(100))],
    ))
    .expect("added");
    assert_eq!(
        used_by(book.remove_category(groceries), groceries),
        "transactions"
    );
    let ruled = crate::tests::category_in(&mut book, "Ruled", AccountKind::Expense, None);
    book.add_rule(
        &rule(
            "Ruled",
            vec![name_contains("x")],
            Some(BookTo::Category(ruled)),
        ),
        None,
    )
    .expect("rule added");
    assert_eq!(used_by(book.remove_category(ruled), ruled), "rules");
    // An account is not a category.
    assert!(matches!(
        book.remove_category(checking),
        Err(StoreError::NotACategory(id)) if id == checking
    ));
    // Nothing was changed by the refusals.
    let before = book.history().expect("history").len();
    // An unused category goes, as one change one undo takes back.
    book.remove_category(inside).expect("removed");
    assert!(matches!(
        book.account(inside),
        Err(StoreError::UnknownAccount(_))
    ));
    assert_eq!(book.history().expect("history").len(), before + 1);
    assert_eq!(
        book.change_to_undo()
            .expect("history")
            .map(|change| change.action),
        Some(crate::Action::RemoveCategory)
    );
    book.undo().expect("undone");
    let back = book.account(inside).expect("the category is back");
    assert_eq!(back.name, "Inside");
    assert_eq!(back.parent, Some(empty));
    book.redo().expect("redone");
    assert!(book.account(inside).is_err());
    // With its subcategory gone, the parent can go too.
    book.remove_category(empty).expect("removed");
}

#[test]
fn applying_the_rules_sorts_what_has_no_category_as_one_undo_step() {
    let Sample {
        mut book,
        checking,
        groceries,
        ..
    } = sample();
    let household = account(&mut book, "Household", AccountKind::Expense, EUR);
    // Already in the book before the Rules exist, as an import leaves them.
    let shop = imported(&mut book, checking, -5320, 5, "FRESHO Markt");
    let bakery = imported(&mut book, checking, -450, 6, "Corner Bakery");
    let nothing_fits = imported(&mut book, checking, -999, 7, "Cinema");
    // Sorted by hand when it was typed in.
    let by_hand = transaction(
        date(2026, 10, 8),
        "FRESHO Markt",
        &[(checking, eur(-1999)), (household, eur(1999))],
    );
    book.add_transaction(&by_hand).expect("added");
    let shops = add(
        &mut book,
        "Shops",
        "FRESHO",
        Some(BookTo::Category(groceries)),
        None,
    );
    let mut named = rule(
        "Bakery",
        vec![name_contains("Bakery")],
        Some(BookTo::Category(household)),
    );
    named.actions.payee = Some("The bakery".into());
    book.add_rule(&named, None).expect("added");
    let before = history_length(&book);

    // The preview says what would change and changes nothing (D-630).
    let preview = book
        .preview_apply_rules(ApplyRules::default())
        .expect("preview");
    assert_eq!(
        changed(&preview),
        [(shop.id(), shops.id), (bakery.id(), named.id)]
    );
    assert_eq!(preview.changed[0].account, checking);
    assert_eq!(preview.changed[0].booked_to, Some(groceries));
    assert_eq!(preview.changed[0].payee, None);
    assert_eq!(preview.changed[1].booked_to, Some(household));
    assert_eq!(preview.changed[1].payee.as_deref(), Some("The bakery"));
    assert!(preview.skipped.is_empty());
    assert_eq!(history_length(&book), before);
    assert_eq!(other_side(&book, &shop, checking), None);

    // Applying does what the preview said, as one user action.
    let run = book.apply_rules(ApplyRules::default()).expect("applied");
    assert_eq!(changed(&run), changed(&preview));
    assert_eq!(history_length(&book), before + 1);
    assert_eq!(
        book.change_to_undo().expect("read").map(|c| c.action),
        Some(Action::RunRules)
    );
    assert_eq!(other_side(&book, &shop, checking), Some(groceries));
    assert_eq!(other_side(&book, &bakery, checking), Some(household));
    assert_eq!(
        book.transaction(bakery.id()).expect("read").payee(),
        Some("The bakery")
    );
    assert_eq!(other_side(&book, &nothing_fits, checking), None);
    assert_eq!(book.transaction(by_hand.id()).expect("read"), by_hand);
    assert!(book.rule_mark(shop.id()).expect("mark").is_some());

    // Nothing is left to do, and one undo takes the whole run back.
    let again = book.apply_rules(ApplyRules::default()).expect("again");
    assert!(again.changed.is_empty());
    assert_eq!(history_length(&book), before + 1);
    book.undo().expect("undone");
    assert_eq!(book.transaction(shop.id()).expect("read"), shop);
    assert_eq!(book.transaction(bakery.id()).expect("read"), bakery);
    assert_eq!(book.rule_mark(shop.id()).expect("mark"), None);
    assert_eq!(book.transaction(by_hand.id()).expect("read"), by_hand);
}

#[test]
fn applying_one_rule_sorts_only_what_it_decides() {
    let Sample {
        mut book,
        checking,
        groceries,
        salary,
    } = sample();
    let household = account(&mut book, "Household", AccountKind::Expense, EUR);
    let market = imported(&mut book, checking, -5320, 5, "FRESHO Markt");
    let city = imported(&mut book, checking, -1250, 6, "FRESHO City");
    let center = imported(&mut book, checking, -830, 7, "FRESHO Center");
    let bakery = imported(&mut book, checking, -450, 8, "Corner Bakery");
    // An earlier Rule takes "FRESHO Markt" first (D-031).
    let first = add(
        &mut book,
        "Market",
        "FRESHO Markt",
        Some(BookTo::Category(salary)),
        None,
    );
    let shops = add(
        &mut book,
        "Shops",
        "FRESHO",
        Some(BookTo::Category(groceries)),
        None,
    );
    let inside = add(
        &mut book,
        "City",
        "City",
        Some(BookTo::Category(household)),
        Some(shops.id),
    );
    add(
        &mut book,
        "Bakery",
        "Bakery",
        Some(BookTo::Category(household)),
        None,
    );

    let only = ApplyRules {
        rule: Some(shops.id),
        resort: false,
    };
    let preview = book.preview_apply_rules(only).expect("preview");
    // The Rule itself and the Rule inside it; not what the earlier Rule
    // takes, nor what another Rule decides.
    assert_eq!(
        changed(&preview),
        [(city.id(), inside.id), (center.id(), shops.id)]
    );
    let run = book.apply_rules(only).expect("applied");
    assert_eq!(changed(&run), changed(&preview));
    assert_eq!(other_side(&book, &city, checking), Some(household));
    assert_eq!(other_side(&book, &center, checking), Some(groceries));
    assert_eq!(other_side(&book, &market, checking), None);
    assert_eq!(other_side(&book, &bakery, checking), None);

    // Applying the sub-Rule alone has nothing left; the earlier Rule still
    // has its own.
    let sub = ApplyRules {
        rule: Some(inside.id),
        resort: false,
    };
    assert!(
        book.preview_apply_rules(sub)
            .expect("preview")
            .changed
            .is_empty()
    );
    let earlier = ApplyRules {
        rule: Some(first.id),
        resort: false,
    };
    assert_eq!(
        changed(&book.preview_apply_rules(earlier).expect("preview")),
        [(market.id(), first.id)]
    );

    // A Rule that isn't in the book is refused, and nothing changes.
    let missing = RuleId::generate();
    let unknown = ApplyRules {
        rule: Some(missing),
        resort: false,
    };
    assert!(matches!(
        book.preview_apply_rules(unknown),
        Err(StoreError::UnknownRule(id)) if id == missing
    ));
    assert!(matches!(
        book.apply_rules(unknown),
        Err(StoreError::UnknownRule(id)) if id == missing
    ));
    assert_eq!(other_side(&book, &market, checking), None);
}

#[test]
fn sorting_again_what_rules_sorted_is_a_separate_switch() {
    let Sample {
        mut book,
        checking,
        groceries,
        salary,
    } = sample();
    let household = account(&mut book, "Household", AccountKind::Expense, EUR);
    let mut shops = add(
        &mut book,
        "Shops",
        "FRESHO",
        Some(BookTo::Category(groceries)),
        None,
    );
    let booked = imported(&mut book, checking, -5320, 5, "FRESHO Markt");
    let edited_later = imported(&mut book, checking, -999, 6, "FRESHO City");
    book.run_rules().expect("run");
    // The user changes one of them afterwards, so the Rules leave it alone
    // (D-031).
    let mut edited = book.transaction(edited_later.id()).expect("read");
    let splits = edited
        .splits()
        .iter()
        .map(|split| Split {
            account: split
                .account
                .map(|id| if id == groceries { salary } else { id }),
            ..split.clone()
        })
        .collect();
    edited = Transaction::new(edited.id(), edited.booking_date(), None, splits).expect("ok");
    book.update_transaction(&edited).expect("edited");
    let by_hand = transaction(
        date(2026, 10, 7),
        "FRESHO Markt",
        &[(checking, eur(-1999)), (salary, eur(1999))],
    );
    book.add_transaction(&by_hand).expect("added");
    let open = imported(&mut book, checking, -830, 8, "FRESHO Center");

    // The Rule changes, without sorting again what it sorted.
    shops.actions.book_to = Some(BookTo::Category(household));
    book.update_rule(&shops).expect("changed");

    // By default only what has no category yet is sorted.
    let plain = book
        .preview_apply_rules(ApplyRules::default())
        .expect("preview");
    assert_eq!(changed(&plain), [(open.id(), shops.id)]);

    // With the switch, what the Rule sorted before follows too; what the
    // user sorted or changed stays.
    let resort = ApplyRules {
        rule: None,
        resort: true,
    };
    let run = book.apply_rules(resort).expect("applied");
    assert_eq!(
        changed(&run),
        [(booked.id(), shops.id), (open.id(), shops.id)]
    );
    assert_eq!(other_side(&book, &booked, checking), Some(household));
    assert_eq!(other_side(&book, &open, checking), Some(household));
    assert_eq!(book.transaction(edited_later.id()).expect("read"), edited);
    assert_eq!(book.transaction(by_hand.id()).expect("read"), by_hand);

    // A Rule moved to the top takes over, with "Apply now" and the switch,
    // what another Rule sorted, and the mark names it now.
    let market = add(
        &mut book,
        "Market",
        "Markt",
        Some(BookTo::Category(groceries)),
        None,
    );
    book.move_rule(market.id, None, 0).expect("first");
    let now = ApplyRules {
        rule: Some(market.id),
        resort: true,
    };
    assert_eq!(
        changed(&book.apply_rules(now).expect("applied")),
        [(booked.id(), market.id)]
    );
    assert_eq!(other_side(&book, &booked, checking), Some(groceries));
    assert_eq!(
        book.rule_mark(booked.id()).expect("mark").map(|m| m.rule),
        Some(Some(market.id))
    );

    // When no Rule fits anymore, what a Rule did stays (Q-046).
    book.remove_rule(market.id).expect("removed");
    book.remove_rule(shops.id).expect("removed");
    assert!(
        book.apply_rules(resort)
            .expect("applied")
            .changed
            .is_empty()
    );
    assert_eq!(other_side(&book, &booked, checking), Some(groceries));
    assert_eq!(other_side(&book, &open, checking), Some(household));
}

#[test]
fn a_rule_the_ai_made_stays_marked_until_the_user_opens_it() {
    let Sample {
        mut book,
        groceries,
        ..
    } = sample();
    let food = Some(BookTo::Category(groceries));
    let made = rule("FRESHO", vec![name_contains("FRESHO")], food);
    let by_hand = add(&mut book, "Brightmart", "Brightmart", food, None);
    book.as_one_action(Action::ApplyAiChanges, |book| {
        book.add_rule(&made, None)?;
        book.mark_rule_made_by_ai(made.id)
    })
    .expect("applied");
    assert_eq!(
        book.unchecked_ai_rules().expect("read"),
        HashSet::from([made.id])
    );
    // Opening a Rule without the mark changes nothing; a Rule not in the
    // book can't be marked.
    book.mark_rule_checked(by_hand.id)
        .expect("nothing to take off");
    assert!(book.mark_rule_made_by_ai(RuleId::generate()).is_err());
    assert_eq!(book.unchecked_ai_rules().expect("read").len(), 1);
    // Undo takes the Rule away and the mark with it; redo brings the Rule
    // back with its mark, since the user never opened it (B-370).
    book.undo().expect("undone");
    assert!(book.unchecked_ai_rules().expect("read").is_empty());
    book.redo().expect("redone");
    assert!(book.rule(made.id).is_ok());
    assert_eq!(
        book.unchecked_ai_rules().expect("read"),
        HashSet::from([made.id])
    );
    // And again for a second undo and redo.
    book.undo().expect("undone again");
    assert!(book.unchecked_ai_rules().expect("read").is_empty());
    book.redo().expect("redone again");
    assert_eq!(
        book.unchecked_ai_rules().expect("read"),
        HashSet::from([made.id])
    );
    // Opening a marked Rule takes the mark off.
    book.as_one_action(Action::ApplyAiChanges, |book| {
        book.mark_rule_made_by_ai(made.id)
    })
    .expect("marked again");
    book.mark_rule_checked(made.id).expect("opened");
    assert!(book.unchecked_ai_rules().expect("read").is_empty());
    // Removing a marked Rule removes its mark.
    book.as_one_action(Action::ApplyAiChanges, |book| {
        book.mark_rule_made_by_ai(made.id)
    })
    .expect("marked again");
    book.remove_rule(made.id).expect("removed");
    assert!(book.unchecked_ai_rules().expect("read").is_empty());
}

/// B-272, round 8: a Rule's name, or the payee it sets, with a character
/// that can't be seen or turns the text around could look like another.
#[test]
fn a_look_alike_rule_name_or_payee_is_refused() {
    let Sample { mut book, .. } = sample();
    let hidden = rule("Shop\u{200B}", vec![name_contains("shop")], None);
    assert!(matches!(
        book.add_rule(&hidden, None),
        Err(StoreError::HiddenText {
            field: "rule-name",
            reason: "invisible"
        })
    ));
    let mut turned = rule("Shop", vec![name_contains("shop")], None);
    turned.actions.payee = Some("Shop\u{202E}live".into());
    assert!(matches!(
        book.add_rule(&turned, None),
        Err(StoreError::HiddenText {
            field: "payee",
            reason: "invisible"
        })
    ));
    assert!(book.rules().expect("rules").is_empty());
    // Renaming one into a look-alike is refused too.
    let mut fine = rule("Shop", vec![name_contains("shop")], None);
    book.add_rule(&fine, None).expect("added");
    fine.name = "Shop\u{FEFF}".into();
    assert!(matches!(
        book.update_rule(&fine),
        Err(StoreError::HiddenText {
            field: "rule-name",
            ..
        })
    ));
}

/// D-782, the rogue run's recheck: a Rule's name typed with an accent on
/// its own, or with a ligature, is the same name, and it is kept composed.
#[test]
fn a_rule_name_that_only_looks_different_is_taken() {
    let Sample { mut book, .. } = sample();
    let composed = rule("R\u{E9}gel", vec![name_contains("shop")], None);
    book.add_rule(&composed, None).expect("added");
    let decomposed = rule("Re\u{301}gel", vec![name_contains("shop")], None);
    assert!(matches!(
        book.add_rule(&decomposed, None),
        Err(StoreError::DuplicateRuleName { existing }) if existing == composed.id
    ));
    let typed = rule("Cafe\u{301}", vec![name_contains("coffee")], None);
    book.add_rule(&typed, None).expect("added");
    assert_eq!(book.rule(typed.id).expect("read").name, "Caf\u{E9}");
    let fine = rule("Finanz", vec![name_contains("bank")], None);
    book.add_rule(&fine, None).expect("added");
    let ligature = rule("\u{FB01}nanz", vec![name_contains("bank")], None);
    assert!(matches!(
        book.add_rule(&ligature, None),
        Err(StoreError::DuplicateRuleName { existing }) if existing == fine.id
    ));
    // Renaming one into the other is refused too.
    let mut renamed = book.rule(typed.id).expect("read");
    renamed.name = "R\u{C9}GEL".into();
    assert!(matches!(
        book.update_rule(&renamed),
        Err(StoreError::DuplicateRuleName { existing }) if existing == composed.id
    ));
}

/// B-370 (D-815): the mark of a Rule the AI made comes back with the Rule
/// also when the book was closed and opened again between the Undo that
/// took the Rule away and the Redo that brings it back.
#[test]
fn a_rule_the_ai_made_keeps_its_mark_through_undo_closing_and_redo() {
    let folder = crate::test_folder::TempFolder::new();
    let computer = crate::Computer {
        name: "Laptop".into(),
        backup_folder: folder.join("Backups"),
    };
    let path = folder.join("Household.ksz");
    let made = rule("FRESHO", vec![name_contains("FRESHO")], None);
    {
        let mut book = Book::create(&path, &computer).expect("created");
        book.as_one_action(Action::ApplyAiChanges, |book| {
            book.add_rule(&made, None)?;
            book.mark_rule_made_by_ai(made.id)
        })
        .expect("applied");
        book.undo().expect("undone");
        assert!(book.rule(made.id).is_err());
        assert!(book.unchecked_ai_rules().expect("read").is_empty());
    }
    {
        let mut book = Book::open(&path, &computer).expect("opened again");
        book.redo().expect("redone");
        assert!(book.rule(made.id).is_ok());
        assert_eq!(
            book.unchecked_ai_rules().expect("read"),
            HashSet::from([made.id])
        );
        // Taken away once more, and the book closed again.
        book.undo().expect("undone again");
        assert!(book.unchecked_ai_rules().expect("read").is_empty());
    }
    let mut book = Book::open(&path, &computer).expect("opened a third time");
    book.redo().expect("redone again");
    assert_eq!(
        book.unchecked_ai_rules().expect("read"),
        HashSet::from([made.id])
    );
    // Back with its mark, nothing waits aside any more.
    let parked: i64 = book
        .conn
        .query_row("SELECT count(*) FROM parked_ai_rule_marks", [], |row| {
            row.get(0)
        })
        .expect("counted");
    assert_eq!(parked, 0);
    // Opening it takes the mark off, as before.
    book.mark_rule_checked(made.id).expect("opened");
    assert!(book.unchecked_ai_rules().expect("read").is_empty());
}

// Rules that add tags (D-827, D-828).

fn tag(book: &mut Book, name: &str) -> TagId {
    let id = TagId::generate();
    book.add_tag(&kassensturz_core::Tag {
        id,
        name: name.into(),
    })
    .expect("tag added");
    id
}

fn tagging(name: &str, other_party: &str, tags: Vec<TagId>) -> Rule {
    let mut rule = rule(name, vec![name_contains(other_party)], None);
    rule.actions.tags = tags;
    rule
}

fn tags_of(book: &Book, transaction: TransactionId) -> Vec<(TagId, crate::TagAddedBy)> {
    book.tag_sources(transaction).expect("tags read")
}

#[test]
fn a_rule_that_only_tags_leaves_the_sorting_to_a_later_rule() {
    let Sample {
        mut book,
        checking,
        groceries,
        ..
    } = sample();
    let taxes = tag(&mut book, "Tax relevant");
    // Placed first: it doesn't decide, so the sorting Rule after it still
    // sorts, and it tags whatever sorts the transaction.
    let only_tags = tagging("Tax: pension", "Lumen Life|Orbit Mutual", vec![taxes]);
    let only_tags = Rule {
        conditions: vec![Condition::Text {
            field: TextField::OtherPartyName,
            operator: TextOperator::Matches,
            value: "Lumen Life|Orbit Mutual".into(),
            case_sensitive: false,
        }],
        ..only_tags
    };
    book.add_rule(&only_tags, None).expect("added");
    let sorting = rule(
        "Pension insurance",
        vec![Condition::Text {
            field: TextField::OtherPartyName,
            operator: TextOperator::Matches,
            value: "Lumen Life|Orbit Mutual|Nova Assurance".into(),
            case_sensitive: false,
        }],
        Some(BookTo::Category(groceries)),
    );
    book.add_rule(&sorting, None).expect("added");

    let lumen = imported(&mut book, checking, -9_000, 3, "Lumen Life");
    let nova = imported(&mut book, checking, -7_000, 4, "Nova Assurance");
    let run = book.run_rules_on(&[lumen.id(), nova.id()]).expect("ran");
    assert_eq!(other_side(&book, &lumen, checking), Some(groceries));
    assert_eq!(other_side(&book, &nova, checking), Some(groceries));
    assert_eq!(
        changed(&run),
        [(lumen.id(), sorting.id), (nova.id(), sorting.id)]
    );
    assert_eq!(run.tagged.len(), 1);
    assert_eq!(run.tagged[0].transaction, lumen.id());
    assert_eq!(
        tags_of(&book, lumen.id()),
        [(taxes, crate::TagAddedBy::Rule(Some(only_tags.id)))]
    );
    assert!(tags_of(&book, nova.id()).is_empty());
    // A Rule that only tags is never the one that sorted.
    assert_eq!(
        book.rule_mark(lumen.id())
            .expect("mark")
            .and_then(|m| m.rule),
        Some(sorting.id)
    );

    // Running again adds nothing.
    let again = book.apply_rules(ApplyRules::default()).expect("ran");
    assert!(again.changes_nothing());
}

#[test]
fn a_tag_taken_off_by_hand_is_not_put_back_and_comes_back_by_hand() {
    let Sample {
        mut book, checking, ..
    } = sample();
    let taxes = tag(&mut book, "Tax relevant");
    book.add_rule(&tagging("Tax", "Lumen Life", vec![taxes]), None)
        .expect("added");
    let first = imported(&mut book, checking, -9_000, 3, "Lumen Life");
    let second = imported(&mut book, checking, -9_000, 5, "Lumen Life");
    let run = book.apply_rules(ApplyRules::default()).expect("ran");
    assert_eq!(run.tagged.len(), 2);

    // The user takes it off one of them.
    let stored = book.transaction(first.id()).expect("read");
    book.update_transaction(&stored.clone().with_tags(Vec::new()))
        .expect("changed");
    let again = book.apply_rules(ApplyRules::default()).expect("ran");
    assert!(again.changes_nothing(), "{again:?}");
    assert!(tags_of(&book, first.id()).is_empty());
    assert_eq!(tags_of(&book, second.id()).len(), 1);
    assert_eq!(
        book.removed_transaction_tags().expect("read"),
        HashSet::from([(first.id(), taxes)])
    );

    // A change that keeps the tag keeps who added it.
    let kept = book.transaction(second.id()).expect("read");
    book.update_transaction(&kept.with_note(Some("Checked".into())))
        .expect("changed");
    assert!(matches!(
        tags_of(&book, second.id())[0].1,
        crate::TagAddedBy::Rule(Some(_))
    ));

    // Put back by hand: the user's own, and nothing is remembered.
    book.update_transaction(&stored.with_tags(vec![taxes]))
        .expect("changed");
    assert_eq!(
        tags_of(&book, first.id()),
        [(taxes, crate::TagAddedBy::User)]
    );
    assert!(book.removed_transaction_tags().expect("read").is_empty());
}

#[test]
fn no_rule_tags_a_transaction_the_user_locked() {
    // B-488: the tags of a Rule, alone or with a category, leave a locked
    // transaction as it is, as its category does (D-1018).
    let Sample {
        mut book,
        checking,
        groceries,
        ..
    } = sample();
    let (taxes, shop) = (tag(&mut book, "Tax relevant"), tag(&mut book, "Shop"));
    let only_tags = tagging("Tax", "Lumen Life", vec![taxes]);
    book.add_rule(&only_tags, None).expect("added");
    let mut sorting = rule(
        "Market",
        vec![name_contains("Fresho")],
        Some(BookTo::Category(groceries)),
    );
    sorting.actions.tags = vec![shop];
    book.add_rule(&sorting, None).expect("added");

    let pension = imported(&mut book, checking, -9_000, 3, "Lumen Life");
    let other = imported(&mut book, checking, -9_000, 4, "Lumen Life");
    let bought = imported(&mut book, checking, -2_000, 5, "Fresho Market");
    for id in [pension.id(), bought.id()] {
        assert!(book.set_transaction_locked(id, true).expect("locked"));
    }
    let (pension, bought) = (
        book.transaction(pension.id()).expect("read"),
        book.transaction(bought.id()).expect("read"),
    );
    let untouched = |book: &Book| {
        assert_eq!(book.transaction(pension.id()).expect("read"), pension);
        assert_eq!(book.transaction(bought.id()).expect("read"), bought);
        assert!(tags_of(book, pension.id()).is_empty());
        assert!(tags_of(book, bought.id()).is_empty());
    };

    // Named one by one, as after an import.
    let run = book
        .run_rules_on(&[pension.id(), bought.id()])
        .expect("ran");
    assert!(run.changes_nothing(), "{run:?}");
    untouched(&book);

    // A preview and "Apply all" with "sort again" only tag the open one.
    let resort = ApplyRules {
        rule: None,
        resort: true,
    };
    let preview = book.preview_apply_rules(resort).expect("preview");
    let tagged: Vec<TransactionId> = preview.tagged.iter().map(|t| t.transaction).collect();
    assert_eq!(tagged, [other.id()]);
    book.apply_rules(resort).expect("applied");
    untouched(&book);
    assert_eq!(tags_of(&book, other.id()).len(), 1);

    // One Rule at a time, and a plain run.
    for rule in [only_tags.id, sorting.id] {
        let run = book
            .apply_rules(ApplyRules {
                rule: Some(rule),
                resort: true,
            })
            .expect("applied");
        assert!(run.tagged.is_empty(), "{run:?}");
    }
    assert!(book.run_rules().expect("run").tagged.is_empty());
    untouched(&book);

    // Unlocked, the Rules tag and sort them as usual.
    for id in [pension.id(), bought.id()] {
        book.set_transaction_locked(id, false).expect("unlocked");
    }
    book.apply_rules(ApplyRules::default()).expect("applied");
    assert_eq!(
        tags_of(&book, pension.id()),
        [(taxes, crate::TagAddedBy::Rule(Some(only_tags.id)))]
    );
    assert_eq!(
        tags_of(&book, bought.id()),
        [(shop, crate::TagAddedBy::Rule(Some(sorting.id)))]
    );
    assert_eq!(other_side(&book, &bought, checking), Some(groceries));
}

#[test]
fn a_sub_rule_adds_its_tags_to_its_parents() {
    let Sample {
        mut book,
        checking,
        groceries,
        ..
    } = sample();
    let (shop, fresh) = (tag(&mut book, "Shop"), tag(&mut book, "Fresh food"));
    let mut parent = rule(
        "Market",
        vec![name_contains("Fresho")],
        Some(BookTo::Category(groceries)),
    );
    parent.actions.tags = vec![shop];
    book.add_rule(&parent, None).expect("added");
    let mut sub = rule("Vegetables", vec![name_contains("Veg")], None);
    sub.actions.tags = vec![fresh, shop];
    book.add_rule(&sub, Some(parent.id)).expect("added");
    let bought = imported(&mut book, checking, -2_000, 3, "Fresho Veg");
    book.run_rules_on(&[bought.id()]).expect("ran");
    assert_eq!(
        tags_of(&book, bought.id()),
        [
            (shop, crate::TagAddedBy::Rule(Some(parent.id))),
            (fresh, crate::TagAddedBy::Rule(Some(sub.id))),
        ]
    );
    assert_eq!(other_side(&book, &bought, checking), Some(groceries));
}

#[test]
fn a_transaction_sorted_by_hand_gets_tags_and_keeps_its_category() {
    let Sample {
        mut book,
        checking,
        groceries,
        salary,
    } = sample();
    let shop = tag(&mut book, "Shop");
    let mut sorting = rule(
        "Market",
        vec![name_contains("Fresho")],
        Some(BookTo::Category(groceries)),
    );
    sorting.actions.tags = vec![shop];
    book.add_rule(&sorting, None).expect("added");
    let bought = imported(&mut book, checking, -2_000, 3, "Fresho");
    // The user sorts it elsewhere first.
    let stored = book.transaction(bought.id()).expect("read");
    let splits = stored
        .splits()
        .iter()
        .map(|split| {
            let mut split = split.clone();
            if split.account.is_none() {
                split.account = Some(salary);
            }
            split
        })
        .collect();
    let sorted = Transaction::new(stored.id(), stored.booking_date(), None, splits)
        .expect("balanced")
        .with_details_of(&stored);
    book.update_transaction(&sorted).expect("sorted");
    let run = book
        .apply_rules(ApplyRules {
            rule: None,
            resort: true,
        })
        .expect("ran");
    assert!(run.changed.is_empty());
    assert_eq!(other_side(&book, &bought, checking), Some(salary));
    assert_eq!(tags_of(&book, bought.id()).len(), 1);
}

#[test]
fn only_rules_that_only_tag_tag_a_transfer() {
    let Sample {
        mut book,
        checking,
        groceries,
        ..
    } = sample();
    let savings = account(&mut book, "Savings", AccountKind::Asset, EUR);
    let (moved, sorted) = (tag(&mut book, "Saving"), tag(&mut book, "Sorted"));
    let mut sorting = rule(
        "Everything",
        vec![Condition::Amount(AmountTest::MoneyOut)],
        Some(BookTo::Category(groceries)),
    );
    sorting.actions.tags = vec![sorted];
    book.add_rule(&sorting, None).expect("added");
    let mut only_tags = rule("Saving", vec![Condition::Account(savings)], None);
    only_tags.actions.tags = vec![moved];
    book.add_rule(&only_tags, None).expect("added");
    let transfer = transaction(
        date(2026, 10, 1),
        "Monthly saving",
        &[(checking, eur(-10_000)), (savings, eur(10_000))],
    );
    book.add_transaction(&transfer).expect("added");
    book.apply_rules(ApplyRules::default()).expect("ran");
    assert_eq!(
        tags_of(&book, transfer.id()),
        [(moved, crate::TagAddedBy::Rule(Some(only_tags.id)))]
    );
}

#[test]
fn a_split_transaction_gets_the_tag_on_the_whole() {
    let Sample {
        mut book,
        checking,
        groceries,
        salary,
    } = sample();
    let shop = tag(&mut book, "Shop");
    let mut only_tags = rule("Shop", vec![Condition::Account(checking)], None);
    only_tags.actions.tags = vec![shop];
    book.add_rule(&only_tags, None).expect("added");
    let split = transaction(
        date(2026, 10, 2),
        "Fresho",
        &[
            (checking, eur(-3_000)),
            (groceries, eur(2_000)),
            (salary, eur(1_000)),
        ],
    );
    book.add_transaction(&split).expect("added");
    book.apply_rules(ApplyRules::default()).expect("ran");
    let stored = book.transaction(split.id()).expect("read");
    assert_eq!(stored.tags(), [shop]);
    assert!(stored.splits().iter().all(|part| part.tags.is_empty()));
}

#[test]
fn undo_takes_the_tags_of_a_run_back() {
    let Sample {
        mut book, checking, ..
    } = sample();
    let taxes = tag(&mut book, "Tax relevant");
    let only_tags = tagging("Tax", "Lumen Life", vec![taxes]);
    book.add_rule(&only_tags, None).expect("added");
    let paid = imported(&mut book, checking, -9_000, 3, "Lumen Life");
    let before = history_length(&book);
    book.apply_rules(ApplyRules::default()).expect("ran");
    assert_eq!(history_length(&book), before + 1);
    book.undo().expect("undone");
    assert!(tags_of(&book, paid.id()).is_empty());
    book.redo().expect("made again");
    assert_eq!(tags_of(&book, paid.id()).len(), 1);

    // A Rule removed later leaves its tags, which no longer say which Rule.
    book.remove_rule(only_tags.id).expect("removed");
    assert_eq!(
        tags_of(&book, paid.id()),
        [(taxes, crate::TagAddedBy::Rule(None))]
    );
}

#[test]
fn removing_a_tag_takes_it_off_every_rule_and_keeps_the_rules() {
    let Sample { mut book, .. } = sample();
    let (taxes, other) = (tag(&mut book, "Tax relevant"), tag(&mut book, "Other"));
    let only_tags = tagging("Tax", "Lumen Life", vec![taxes, other]);
    book.add_rule(&only_tags, None).expect("added");
    book.remove_tag(taxes).expect("removed");
    assert_eq!(
        book.rule(only_tags.id).expect("still there").actions.tags,
        [other]
    );
    book.undo().expect("undone");
    assert_eq!(
        book.rule(only_tags.id).expect("there").actions.tags,
        [taxes, other]
    );

    // Merging gives the Rule the tag merged into, once.
    book.merge_tags(other, taxes).expect("merged");
    assert_eq!(
        book.rule(only_tags.id).expect("there").actions.tags,
        [taxes]
    );
}

#[test]
fn a_rule_names_known_tags_only_and_each_once() {
    let Sample { mut book, .. } = sample();
    let taxes = tag(&mut book, "Tax relevant");
    let unknown = tagging("Tax", "Lumen Life", vec![TagId::generate()]);
    assert!(matches!(
        book.add_rule(&unknown, None),
        Err(StoreError::UnknownTag(_))
    ));
    let twice = tagging("Tax", "Lumen Life", vec![taxes, taxes]);
    assert!(matches!(
        book.add_rule(&twice, None),
        Err(StoreError::Rule(RuleError::DuplicateTag(_)))
    ));
}

#[test]
fn no_rule_changes_a_transaction_the_user_locked() {
    // Cash from the machine is booked as "Other" by a Rule; one withdrawal
    // the user knows the purpose of is locked (#1518, D-1018).
    let Sample {
        mut book,
        checking,
        groceries,
        ..
    } = sample();
    let other = account(&mut book, "Other", AccountKind::Expense, EUR);
    let mut cash = add(
        &mut book,
        "Cash",
        "Cash machine",
        Some(BookTo::Category(other)),
        None,
    );
    let known = imported(&mut book, checking, -20_000, 5, "Cash machine Market");
    let usual = imported(&mut book, checking, -5_000, 6, "Cash machine Station");
    book.run_rules().expect("run");
    assert_eq!(other_side(&book, &known, checking), Some(other));
    // Locked as the Rule booked it, so it still carries the Rule's mark.
    assert!(
        book.set_transaction_locked(known.id(), true)
            .expect("locked")
    );
    assert!(book.rule_mark(known.id()).expect("mark").is_some());
    let locked = book.transaction(known.id()).expect("read");
    // One without a category yet, locked too.
    let open = imported(&mut book, checking, -1_000, 7, "Cash machine Park");
    book.set_transaction_locked(open.id(), true)
        .expect("locked");
    let open = book.transaction(open.id()).expect("read");

    // A run leaves the open one alone.
    let run = book.run_rules().expect("run");
    assert!(run.changed.is_empty());
    assert_eq!(book.transaction(open.id()).expect("read"), open);

    // Changing the Rule and booking again moves only the other one.
    cash.actions.book_to = Some(BookTo::Category(groceries));
    let run = book.update_rule_and_rebook(&cash).expect("changed");
    assert_eq!(changed(&run), [(usual.id(), cash.id)]);
    assert_eq!(book.transaction(known.id()).expect("read"), locked);

    // "Apply all" with "sort again" too.
    let resort = ApplyRules {
        rule: None,
        resort: true,
    };
    assert!(
        changed(&book.preview_apply_rules(resort).expect("preview"))
            .iter()
            .all(|(id, _)| *id != known.id() && *id != open.id())
    );
    book.apply_rules(resort).expect("applied");
    assert_eq!(book.transaction(known.id()).expect("read"), locked);
    assert_eq!(book.transaction(open.id()).expect("read"), open);

    // The user can still change it by hand, and it stays locked.
    let mut edited = book.transaction(known.id()).expect("read");
    edited = Transaction::new(
        edited.id(),
        edited.booking_date(),
        Some("Birthday present".into()),
        edited.splits().to_vec(),
    )
    .expect("balanced");
    book.update_transaction(&edited).expect("edited");
    assert!(book.transaction_locked(known.id()).expect("read"));

    // Unlocked, the Rules sort the open one; the one whose payee the user
    // changed by hand stays theirs, as always (D-031).
    book.set_transaction_locked(known.id(), false)
        .expect("unlocked");
    book.set_transaction_locked(open.id(), false)
        .expect("unlocked");
    let run = book.apply_rules(resort).expect("applied");
    assert_eq!(changed(&run), [(open.id(), cash.id)]);
    assert_eq!(other_side(&book, &open, checking), Some(groceries));
    assert_eq!(book.transaction(known.id()).expect("read"), edited);
}
