// SPDX-FileCopyrightText: 2026 KassenSturz contributors
// SPDX-License-Identifier: GPL-3.0-or-later

use kassensturz_core::ai_switch::Field;
use kassensturz_core::{AccountType, Date, ErrorParam};
use serde_json::json;

use super::*;
use crate::FUNCTIONS;
use kassensturz_report::Component;

const EUR: CurrencyCode = match CurrencyCode::new("EUR") {
    Ok(code) => code,
    Err(_) => panic!("EUR is a valid code"),
};

const USD: CurrencyCode = match CurrencyCode::new("USD") {
    Ok(code) => code,
    Err(_) => panic!("USD is a valid code"),
};

fn eur(cents: i64) -> Money {
    Money::from_minor_units(cents, EUR)
}

/// A made-up book: a checking and a savings account, the categories Food ›
/// Groceries, Salary and Travel (in dollars), and a purchase at the
/// grocer's, one without a category, a transfer and a split purchase.
struct Sample {
    book: Book,
    checking: AccountId,
    food: AccountId,
    groceries: AccountId,
    salary: AccountId,
    travel: AccountId,
    bought: TransactionId,
    unsorted: TransactionId,
    transfer: TransactionId,
    split: TransactionId,
}

fn account(name: &str, kind: AccountKind, currency: CurrencyCode) -> Account {
    Account {
        id: AccountId::generate(),
        name: name.into(),
        kind,
        currency,
        account_type: kind.is_account().then_some(AccountType::Checking),
        parent: None,
        closed: false,
        number: None,
        notes: None,
        institution: None,
    }
}

fn add(book: &mut Book, account: Account) -> AccountId {
    book.use_currency(account.currency).expect("currency");
    book.add_account(&account).expect("added");
    account.id
}

fn bought(book: &mut Book, payee: &str, splits: Vec<Split>) -> TransactionId {
    let transaction = Transaction::new(
        TransactionId::generate(),
        Date::constant(2026, 10, 5),
        Some(payee.into()),
        splits,
    )
    .expect("balances");
    book.add_transaction(&transaction).expect("added");
    transaction.id()
}

fn sample() -> Sample {
    let mut book = Book::create_in_memory().expect("book");
    let checking = add(
        &mut book,
        account("Checking account", AccountKind::Asset, EUR),
    );
    let savings = add(&mut book, account("Savings", AccountKind::Asset, EUR));
    let food = add(&mut book, account("Food", AccountKind::Expense, EUR));
    let groceries = add(
        &mut book,
        Account {
            parent: Some(food),
            ..account("Groceries", AccountKind::Expense, EUR)
        },
    );
    let salary = add(&mut book, account("Salary", AccountKind::Income, EUR));
    let travel = add(&mut book, account("Travel", AccountKind::Expense, USD));
    let bought_at_grocer = bought(
        &mut book,
        "Corner Grocery",
        vec![
            Split::new(checking, eur(-5320)),
            Split::new(groceries, eur(5320)),
        ],
    );
    let unsorted = bought(
        &mut book,
        "Pet Shop",
        vec![
            Split::new(checking, eur(-1999)),
            Split::uncategorized(eur(1999)),
        ],
    );
    let transfer = bought(
        &mut book,
        "Savings",
        vec![
            Split::new(checking, eur(-10000)),
            Split::new(savings, eur(10000)),
        ],
    );
    let split = bought(
        &mut book,
        "Market",
        vec![
            Split::new(checking, eur(-3000)),
            Split::new(groceries, eur(2000)),
            Split::new(food, eur(1000)),
        ],
    );
    Sample {
        book,
        checking,
        food,
        groceries,
        salary,
        travel,
        bought: bought_at_grocer,
        unsorted,
        transfer,
        split,
    }
}

/// Prepares changes with every kind of change allowed; the permissions
/// have their own tests below.
/// The lists of a call, with the chart in `new_views` as `propose_view`
/// and the user's edits make it (D-352, D-297).
fn propose(book: &Book, arguments: &Value) -> Result<Proposal, ToolError> {
    super::prepare(book, arguments, Permissions::all())
}

fn code(result: Result<Proposal, ToolError>) -> String {
    match result.map_err(ToolError::without_item) {
        Ok(_) => "prepared".into(),
        Err(
            ToolError::BadArgument { argument }
            | ToolError::NotShaped { argument, .. }
            | ToolError::NotForChart { argument, .. },
        ) => {
            format!("bad-argument {argument}")
        }
        Err(ToolError::UnknownField { argument, .. }) => format!("unknown-field {argument}"),
        Err(ToolError::BadCondition { condition, reason }) => format!(
            "bad-condition {} {reason}",
            condition.map_or_else(|| "-".to_owned(), |place| place.to_string())
        ),
        Err(error) => error.report().code.into(),
    }
}

/// Everything in the book a change set could touch, to see that nothing
/// changed.
fn state(book: &Book) -> (Vec<Account>, Vec<Transaction>, usize, usize) {
    (
        book.all_accounts().expect("accounts"),
        book.transactions().expect("transactions"),
        book.rules().expect("rules").len(),
        book.history().expect("history").len(),
    )
}

#[test]
fn a_proposal_changes_nothing_and_applying_it_is_one_change_that_undo_takes_back() {
    let Sample {
        mut book,
        food,
        unsorted,
        bought,
        ..
    } = sample();
    let before = state(&book);
    let proposal = propose(
        &book,
        &json!({
            "new_categories": [{"key": "pets", "name": " Pets ", "parent_id": food.to_string()}],
            "new_rules": [{
                "name": "Pet shop",
                "conditions": [
                    {"field": "payee", "test": "contains", "text": "pet"},
                    {"money_out": true},
                ],
                "new_category": "pets",
            }],
            "categorize": [{"transaction_id": unsorted.to_string(), "new_category": "pets"}],
        }),
    )
    .expect("prepared");
    assert_eq!(state(&book), before, "proposing changes nothing");
    assert_eq!(proposal.output.value["prepared"], 3);
    assert_eq!(
        proposal.output.value["note"],
        crate::DATA_NOTE,
        "the answer says what all results say"
    );

    let changes = proposal.changes.changes();
    let ProposedChange::NewCategory(pets) = &changes[0] else {
        panic!("a new category first: {changes:?}");
    };
    assert_eq!(pets.path, ["Food", "Pets"]);
    assert_eq!((pets.income, pets.currency), (false, EUR));
    let ProposedChange::NewRule(rule) = &changes[1] else {
        panic!("then the Rule");
    };
    assert_eq!(
        rule.category.as_deref(),
        Some(&["Food".to_owned(), "Pets".to_owned()][..])
    );
    assert_eq!(rule.rule.actions.book_to, Some(BookTo::Category(pets.id)));
    let ProposedChange::Categorize(moved) = &changes[2] else {
        panic!("then the transaction");
    };
    assert_eq!(moved.account, "Checking account");
    assert_eq!(moved.amount, eur(-1999));
    assert_eq!(moved.payee.as_deref(), Some("Pet Shop"));
    assert_eq!(moved.before, None);
    assert_eq!(moved.after, ["Food", "Pets"]);
    let pets_id = pets.id;

    proposal
        .changes
        .apply(&mut book, Confirmed::by_the_user())
        .expect("applied");
    let history = book.history().expect("history");
    assert_eq!(history.len(), before.3 + 1, "one change in the history");
    assert_eq!(history[0].action, Action::ApplyAiChanges, "newest first");
    assert_eq!(book.account(pets_id).expect("added").name, "Pets");
    let rules = book.rules().expect("rules");
    assert_eq!(rules.last().expect("a Rule").rule.name, "Pet shop");
    let parts = book.transaction(unsorted).expect("there").splits().to_vec();
    assert_eq!(parts[1].account, Some(pets_id));
    assert_eq!(parts[1].amount, eur(1999));
    assert_eq!(
        book.transaction(bought).expect("there").splits()[1].amount,
        eur(5320),
        "the others stay"
    );

    book.undo().expect("undone");
    assert_eq!(state(&book).0, before.0);
    assert_eq!(state(&book).1, before.1);
    assert_eq!(state(&book).2, before.2);
    book.redo().expect("made again");
    assert_eq!(
        book.transaction(unsorted).expect("there").splits()[1].account,
        Some(pets_id)
    );
}

#[test]
fn a_transaction_can_move_from_one_category_to_another() {
    let Sample {
        mut book,
        bought,
        food,
        groceries,
        ..
    } = sample();
    let proposal = propose(
        &book,
        &json!({"categorize": [{"transaction_id": bought.to_string(), "category_id": food.to_string()}]}),
    )
    .expect("prepared");
    let ProposedChange::Categorize(moved) = &proposal.changes.changes()[0] else {
        panic!("a move");
    };
    assert_eq!(
        moved.before.as_deref(),
        Some(&["Food".to_owned(), "Groceries".to_owned()][..])
    );
    assert_eq!(moved.after, ["Food"]);
    proposal
        .changes
        .apply(&mut book, Confirmed::by_the_user())
        .expect("applied");
    let parts = book.transaction(bought).expect("there").splits().to_vec();
    assert_eq!(parts[1].account, Some(food));
    assert_ne!(parts[1].account, Some(groceries));
}

#[test]
fn the_book_changed_since_the_review_so_nothing_is_applied() {
    let Sample {
        mut book,
        checking,
        groceries,
        unsorted,
        ..
    } = sample();
    let proposal = propose(
        &book,
        &json!({
            "new_categories": [{"key": "pets", "name": "Pets"}],
            "categorize": [{"transaction_id": unsorted.to_string(), "new_category": "pets"}],
        }),
    )
    .expect("prepared");
    // The user books it themselves before confirming.
    let edited = Transaction::new(
        unsorted,
        Date::constant(2026, 10, 5),
        Some("Pet Shop".into()),
        vec![
            Split::new(checking, eur(-1999)),
            Split::new(groceries, eur(1999)),
        ],
    )
    .expect("balances");
    book.update_transaction(&edited).expect("edited");
    let before = state(&book);
    let error = proposal
        .changes
        .apply(&mut book, Confirmed::by_the_user())
        .expect_err("out of date");
    assert!(matches!(error, ChangeError::OutOfDate), "{error:?}");
    assert_eq!(error.report().code, "ai-changes.out-of-date");
    assert_eq!(state(&book), before, "not even the new category is added");

    // A transaction removed since is out of date too.
    let proposal = propose(
        &book,
        &json!({"categorize": [{"transaction_id": unsorted.to_string(), "category_id": book_food(&book)}]}),
    )
    .expect("prepared");
    book.remove_transaction(unsorted).expect("removed");
    assert!(matches!(
        proposal.changes.apply(&mut book, Confirmed::by_the_user()),
        Err(ChangeError::OutOfDate)
    ));
}

fn book_food(book: &Book) -> String {
    book.all_accounts()
        .expect("accounts")
        .into_iter()
        .find(|account| account.name == "Food")
        .expect("Food")
        .id
        .to_string()
}

#[test]
fn a_change_the_book_refuses_takes_back_the_whole_set() {
    let Sample {
        mut book, unsorted, ..
    } = sample();
    let proposal = propose(
        &book,
        &json!({
            "new_rules": [{"name": "Pets", "conditions": [{"money_out": true}], "category_id": book_food(&book)}],
            "new_categories": [{"key": "pets", "name": "Pets"}],
            "categorize": [{"transaction_id": unsorted.to_string(), "new_category": "pets"}],
        }),
    )
    .expect("prepared");
    // The user adds a category of the same name in the meantime.
    add(&mut book, account("pets", AccountKind::Expense, EUR));
    let before = state(&book);
    let error = proposal
        .changes
        .apply(&mut book, Confirmed::by_the_user())
        .expect_err("refused");
    assert_eq!(error.report().code, "ai-changes.not-applied");
    assert!(matches!(
        error,
        ChangeError::NotApplied(StoreError::DuplicateAccountName { .. })
    ));
    assert_eq!(state(&book), before);
}

#[test]
fn only_simple_transactions_get_a_category() {
    let s = sample();
    let categorize = |id: TransactionId, category: AccountId| {
        code(propose(
            &s.book,
            &json!({"categorize": [{"transaction_id": id.to_string(), "category_id": category.to_string()}]}),
        ))
    };
    assert_eq!(categorize(s.unsorted, s.food), "prepared");
    assert_eq!(categorize(s.unsorted, s.salary), "prepared");
    assert_eq!(categorize(s.transfer, s.food), "ai-tools.not-categorizable");
    assert_eq!(categorize(s.split, s.food), "ai-tools.not-categorizable");
    assert_eq!(categorize(s.unsorted, s.travel), "ai-tools.other-currency");
    assert_eq!(
        categorize(s.unsorted, s.checking),
        "ai-tools.unknown-category"
    );
    assert_eq!(
        categorize(s.bought, s.groceries),
        "bad-argument category_id",
        "already there"
    );
    assert_eq!(
        categorize(TransactionId::generate(), s.food),
        "ai-tools.unknown-transaction"
    );
    let twice = json!({"categorize": [
        {"transaction_id": s.unsorted.to_string(), "category_id": s.food.to_string()},
        {"transaction_id": s.unsorted.to_string(), "category_id": s.salary.to_string()},
    ]});
    assert_eq!(code(propose(&s.book, &twice)), "ai-tools.not-changeable");
}

#[test]
fn calls_that_are_not_what_the_function_takes_are_refused() {
    let s = sample();
    let food = s.food.to_string();
    let salary = s.salary.to_string();
    let cases = [
        (json!({}), "bad-argument arguments"),
        (json!(null), "bad-argument arguments"),
        (json!({"delete": []}), "unknown-field arguments"),
        (json!({"new_categories": {}}), "bad-argument new_categories"),
        (
            json!({"new_categories": [{"key": "a", "name": "A", "sql": "x"}]}),
            "unknown-field new_categories",
        ),
        (
            json!({"new_categories": [{"key": "a", "name": ""}]}),
            "bad-argument name",
        ),
        (
            json!({"new_categories": [{"key": "a", "name": "Pets\u{202E}"}]}),
            "bad-argument name",
        ),
        (
            json!({"new_categories": [{"key": "a", "name": "Line\nbreak"}]}),
            "bad-argument name",
        ),
        (
            json!({"new_categories": [{"key": "a", "name": "x".repeat(101)}]}),
            "bad-argument name",
        ),
        (
            json!({"new_categories": [{"key": "a", "name": "A"}, {"key": "a", "name": "B"}]}),
            "bad-argument key",
        ),
        (
            json!({"new_categories": [{"key": "a", "name": "groceries", "parent_id": food}]}),
            "ai-tools.name-taken",
        ),
        (
            json!({"new_categories": [{"key": "a", "name": "A"}, {"key": "b", "name": "a"}]}),
            "ai-tools.name-taken",
        ),
        (
            json!({"new_categories": [{"key": "a", "name": "Bonus", "parent_id": salary, "income": false}]}),
            "bad-argument income",
        ),
        (
            json!({"new_categories": [{"key": "a", "name": "Games", "parent_id": salary}]}),
            "bad-argument income",
        ),
        (
            json!({"new_categories": [{"key": "a", "name": "A", "currency": "DEM"}]}),
            "bad-argument currency",
        ),
        (
            json!({"new_categories": [{"key": "a", "name": "A", "parent_id": food, "currency": "USD"}]}),
            "bad-argument currency",
        ),
        (
            json!({"new_rules": [{"name": "A", "conditions": [], "category_id": food}]}),
            "bad-condition - none",
        ),
        (
            json!({"new_rules": [{"name": "A", "conditions": [{"field": "other_party_iban", "test": "contains", "text": "DE"}], "category_id": food}]}),
            "bad-condition 1 field",
        ),
        (
            json!({"new_rules": [{"name": "A", "conditions": [{"field": "payee", "test": "like", "text": ".*"}], "category_id": food}]}),
            "bad-condition 1 test",
        ),
        (
            json!({"new_rules": [{"name": "A", "conditions": [{"money_in": true, "money_out": true}], "category_id": food}]}),
            "bad-condition 1 shape",
        ),
        (
            json!({"new_rules": [{"name": "A", "conditions": [{"money_in": false}], "category_id": food}]}),
            "bad-condition 1 shape",
        ),
        (
            json!({"new_rules": [{"name": "A", "conditions": [{"money_out": true}]}]}),
            "bad-argument category_id",
        ),
        (
            json!({"new_rules": [{"name": "A", "conditions": [{"money_out": true}], "new_category": "nope"}]}),
            "bad-argument new_category",
        ),
        (
            json!({"new_rules": [
                {"name": "A", "conditions": [{"money_out": true}], "category_id": food},
                {"name": "a", "conditions": [{"money_in": true}], "category_id": food},
            ]}),
            "ai-tools.name-taken",
        ),
        (
            json!({"categorize": [{"transaction_id": "not an ID", "category_id": food}]}),
            "bad-argument transaction_id",
        ),
    ];
    for (call, expected) in cases {
        assert_eq!(code(propose(&s.book, &call)), expected, "{call}");
    }

    let many: Vec<Value> = (0..=MAX_CHANGES)
        .map(|n| json!({"key": format!("k{n}"), "name": format!("Category {n}")}))
        .collect();
    assert_eq!(
        code(propose(&s.book, &json!({"new_categories": many}))),
        "ai-tools.too-many-changes"
    );
}

#[test]
fn a_rule_with_the_name_of_one_in_the_book_is_refused() {
    let mut s = sample();
    let first = propose(
        &s.book,
        &json!({"new_rules": [{"name": "Groceries", "conditions": [{"field": "payee", "test": "contains", "text": "grocery"}], "category_id": s.groceries.to_string()}]}),
    )
    .expect("prepared");
    first
        .changes
        .apply(&mut s.book, Confirmed::by_the_user())
        .expect("applied");
    let again = json!({"new_rules": [{"name": " groceries", "conditions": [{"money_out": true}], "category_id": s.food.to_string()}]});
    assert_eq!(code(propose(&s.book, &again)), "ai-tools.name-taken");
}

#[test]
fn a_new_category_takes_the_usual_currency_or_has_to_name_one() {
    let mut s = sample();
    let call = json!({"new_categories": [{"key": "a", "name": "Gifts", "income": true}]});
    let proposal = propose(&s.book, &call).expect("prepared");
    let ProposedChange::NewCategory(gifts) = &proposal.changes.changes()[0] else {
        panic!("a category");
    };
    assert_eq!(
        (gifts.income, gifts.currency, gifts.parent),
        (true, EUR, None)
    );

    // Accounts in two currencies: the model has to say which.
    add(
        &mut s.book,
        account("Dollar account", AccountKind::Asset, USD),
    );
    // Its own refusal says why, as the schema can't (#652).
    assert_eq!(code(propose(&s.book, &call)), "ai-tools.currency-needed");
    let named = json!({"new_categories": [{"key": "a", "name": "Gifts", "currency": "USD"}]});
    assert_eq!(code(propose(&s.book, &named)), "prepared");
    // The same for a new account; one inside a category takes its parent's.
    let account_call = json!({"new_accounts": [{"name": "Wallet", "type": "cash"}]});
    assert_eq!(
        code(propose(&s.book, &account_call)),
        "ai-tools.currency-needed"
    );
    let inside = json!({"new_categories": [{"key": "a", "name": "Cinema", "parent_id": s.food.to_string()}]});
    assert_eq!(code(propose(&s.book, &inside)), "prepared");
}

#[test]
fn the_function_is_offered_apart_from_the_read_functions() {
    assert!(
        FUNCTIONS
            .iter()
            .all(|function| function.name != PROPOSE_CHANGES.name),
        "the read functions stay read-only, for the MCP server too"
    );
    let schema: Value = serde_json::from_str(PROPOSE_CHANGES.parameters).expect("JSON");
    // Every name at any depth is a keyword of `ai-tools.bad-argument`.
    fn names(value: &Value, found: &mut Vec<String>) {
        if let Some(properties) = value.get("properties").and_then(Value::as_object) {
            for (name, inner) in properties {
                found.push(name.clone());
                names(inner, found);
            }
        }
        if let Some(items) = value.get("items") {
            names(items, found);
        }
        if value.get("type").and_then(Value::as_str) == Some("object") {
            assert_eq!(
                value["additionalProperties"], false,
                "every object refuses other names: {value}"
            );
        }
    }
    let mut found = Vec::new();
    names(&schema, &mut found);
    for name in &found {
        assert!(ARGUMENTS.contains(&name.as_str()), "{name}");
    }
    // The keys of a `new_views` item are made by propose_view and the
    // user's edits only, not offered here (D-352).
    for name in ARGUMENTS.iter().filter(|name| {
        ![
            "new_views",
            "edit_views",
            "title",
            "dataset",
            "chart",
            "grouping",
            "measure",
            "compare",
            "period",
        ]
        .contains(name)
    }) {
        assert!(found.iter().any(|found| found == name), "{name} is unused");
    }
    // Named in the threat model, like every function (T-23).
    let threats = include_str!("../../../../docs/THREAT_MODEL.md");
    let row = threats
        .lines()
        .find(|line| line.starts_with("| T-23 |"))
        .expect("T-23");
    assert!(row.contains("`propose_changes`"));
}

/// A book with three top-level Rules in a known order, a Rule with a
/// sub-Rule and one that books a Transfer.
fn with_rules() -> (Sample, Vec<Rule>) {
    let mut sample = sample();
    let mut rules = Vec::new();
    for (name, text) in [("Grocer", "grocer"), ("Pets", "pet"), ("Market", "market")] {
        let rule = Rule {
            id: RuleId::generate(),
            name: name.into(),
            match_mode: MatchMode::All,
            conditions: vec![Condition::Text {
                field: TextField::Payee,
                operator: TextOperator::Contains,
                value: text.into(),
                case_sensitive: false,
            }],
            actions: Actions {
                book_to: Some(BookTo::Category(sample.groceries)),
                payee: None,
                tags: Vec::new(),
            },
        };
        sample.book.add_rule(&rule, None).expect("Rule");
        rules.push(rule);
    }
    (sample, rules)
}

fn names(book: &Book) -> Vec<String> {
    book.rules()
        .expect("rules")
        .into_iter()
        .map(|node| node.rule.name)
        .collect()
}

/// The formula of the saved number card `id`, as the store keeps it.
fn card_formula(book: &Book, id: kassensturz_core::ViewId) -> String {
    let document =
        kassensturz_report::Document::read(&book.view(id).expect("view").document).expect("read");
    let kassensturz_report::Item::Component(component) = &document.entries[0].item else {
        panic!("a component");
    };
    match component.get("formula") {
        Some(kassensturz_report::Setting::Text(text)) => text.clone(),
        other => panic!("no formula: {other:?}"),
    }
}

#[test]
fn a_confirmed_set_keeps_saved_formulas_naming_what_they_named() {
    // D-1021: the set's renames, moves and new namesakes are followed in
    // the saved charts, in the same undo step.
    let Sample {
        mut book,
        groceries,
        ..
    } = sample();
    let mut card = kassensturz_report::Component::new(
        kassensturz_report::ComponentType::KpiCard,
        "income_expense_by_month",
    )
    .expect("card");
    card.set(
        "measure",
        kassensturz_report::Setting::Word(kassensturz_report::FORMULA_MEASURE.into()),
    )
    .expect("measure");
    card.set(
        "formula",
        kassensturz_report::Setting::Text("=Groceries * 2".into()),
    )
    .expect("formula");
    let id = book
        .add_view(&kassensturz_report::Document::view("Twice", None, card).to_json())
        .expect("saved");
    let proposal = propose(
        &book,
        &json!({
            "edit_categories": [{"category_id": groceries.to_string(), "name": "Supermarket"}],
        }),
    )
    .expect("prepared");
    proposal
        .changes
        .apply(&mut book, Confirmed::by_the_user())
        .expect("applied");
    assert_eq!(card_formula(&book, id), "=Supermarket * 2");
    book.undo().expect("one undo takes both back");
    assert_eq!(card_formula(&book, id), "=Groceries * 2");
    assert_eq!(book.account(groceries).expect("there").name, "Groceries");
}

#[test]
fn categories_are_renamed_and_moved_with_what_is_inside_them() {
    let Sample {
        mut book,
        food,
        groceries,
        salary,
        travel,
        ..
    } = sample();
    let before = state(&book);
    let proposal = propose(
        &book,
        &json!({
            "new_categories": [{"key": "survival", "name": "Survival"}],
            "edit_categories": [
                {"category_id": food.to_string(), "name": "Essentials", "new_parent": "survival"},
                {"category_id": groceries.to_string(), "name": "Supermarket"},
            ],
        }),
    )
    .expect("prepared");
    assert_eq!(state(&book), before, "proposing changes nothing");
    let changes = proposal.changes.changes();
    let ProposedChange::NewCategory(survival) = &changes[0] else {
        panic!("the new category first");
    };
    assert_eq!(survival.path, ["Survival"]);
    let survival_id = survival.id;
    let ProposedChange::EditCategory(edit) = &changes[1] else {
        panic!("then the move");
    };
    assert_eq!(edit.before, ["Food"]);
    assert_eq!(edit.after, ["Survival", "Essentials"]);
    let ProposedChange::EditCategory(edit) = &changes[2] else {
        panic!("then the rename");
    };
    assert_eq!(edit.before, ["Food", "Groceries"]);
    assert_eq!(
        edit.after,
        ["Survival", "Essentials", "Supermarket"],
        "the path after holds the earlier move"
    );
    proposal
        .changes
        .apply(&mut book, Confirmed::by_the_user())
        .expect("applied");
    assert_eq!(book.account(food).expect("there").name, "Essentials");
    assert_eq!(book.account(food).expect("there").parent, Some(survival_id));
    assert_eq!(book.account(groceries).expect("there").name, "Supermarket");
    assert_eq!(
        book.history().expect("history")[0].action,
        Action::ApplyAiChanges
    );
    book.undo().expect("one undo takes all back");
    assert_eq!(state(&book).0, before.0);

    // Refused: into itself or below itself, another kind or currency,
    // a name that is taken, nothing to change, twice, a category made by
    // the same call, and an unknown one.
    for (call, expected) in [
        (
            json!({"edit_categories": [{"category_id": food.to_string(), "parent_id": groceries.to_string()}]}),
            "ai-tools.bad-argument",
        ),
        (
            json!({"edit_categories": [{"category_id": groceries.to_string(), "parent_id": salary.to_string()}]}),
            "bad-argument parent_id",
        ),
        (
            json!({"edit_categories": [{"category_id": groceries.to_string(), "parent_id": travel.to_string()}]}),
            "bad-argument parent_id",
        ),
        (
            json!({"edit_categories": [{"category_id": groceries.to_string(), "name": " food ", "to_top": true}]}),
            "ai-tools.name-taken",
        ),
        (
            json!({"edit_categories": [{"category_id": food.to_string()}]}),
            "bad-argument category_id",
        ),
        (
            json!({"edit_categories": [{"category_id": food.to_string(), "name": "Food"}]}),
            "bad-argument category_id",
        ),
        (
            json!({"edit_categories": [
                {"category_id": food.to_string(), "name": "A"},
                {"category_id": food.to_string(), "name": "B"},
            ]}),
            "bad-argument category_id",
        ),
        (
            json!({"edit_categories": [{"category_id": food.to_string(), "to_top": true, "parent_id": salary.to_string()}]}),
            "bad-argument parent_id",
        ),
        (
            json!({"edit_categories": [{"category_id": AccountId::generate().to_string(), "name": "X"}]}),
            "ai-tools.unknown-category",
        ),
    ] {
        assert_eq!(code(propose(&book, &call)), expected, "{call}");
    }
}

#[test]
fn the_summary_names_each_change_in_plain_words() {
    let (Sample { book, food, .. }, rules) = with_rules();
    let proposal = propose(
        &book,
        &json!({
            "new_categories": [{"key": "p", "name": "Pets", "parent_id": food.to_string()}],
            "edit_rules": [{"rule_id": rules[0].id.to_string(), "name": "Supermarket"}],
            "delete_rules": [{"rule_id": rules[1].id.to_string()}],
            "move_rules": [{"rule_id": rules[2].id.to_string(), "position": 1}],
        }),
    )
    .expect("prepared");
    assert_eq!(
        proposal.changes.summary(),
        "new spending category \"Food › Pets\"; \
         Rule \"Grocer\" becomes \"Supermarket\" to Food › Groceries; \
         delete Rule \"Pets\"; \
         Rule \"Market\" moves from place 2 to 1"
    );
    assert!(!proposal.changes.summary().contains("ChangeSet"));
}

#[test]
fn rules_are_edited_moved_and_deleted_in_the_order_they_are_listed() {
    let (
        Sample {
            mut book,
            food,
            groceries,
            ..
        },
        rules,
    ) = with_rules();
    let [grocer, pets, market] = [rules[0].id, rules[1].id, rules[2].id];
    let before = state(&book);
    let proposal = propose(
        &book,
        &json!({
            "new_rules": [{
                "name": "Survival essentials",
                "conditions": [{"field": "bank_text", "test": "contains", "text": "water"}],
                "category_id": food.to_string(),
            }],
            "edit_rules": [{
                "rule_id": grocer.to_string(),
                "name": "Supermarket",
                "match": "any",
                "conditions": [{"field": "payee", "test": "contains", "text": "market"}],
                "category_id": food.to_string(),
            }],
            "delete_rules": [{"rule_id": pets.to_string()}],
            "move_rules": [{"rule_id": market.to_string(), "position": 1}],
        }),
    )
    .expect("prepared");
    assert_eq!(state(&book), before, "proposing changes nothing");
    let changes = proposal.changes.changes();
    // Changing and deleting come before new Rules, so a Rule can be
    // replaced by one of the same name (M6-B191).
    let ProposedChange::EditRule(edit) = &changes[0] else {
        panic!("the edit first: {changes:?}");
    };
    assert_eq!(edit.before.name, "Grocer");
    assert_eq!(
        edit.before_category.as_deref(),
        Some(&["Food".to_owned(), "Groceries".to_owned()][..])
    );
    assert_eq!(edit.category.as_deref(), Some(&["Food".to_owned()][..]));
    assert_eq!(edit.rule.match_mode, MatchMode::Any);
    let ProposedChange::MoveRule(moved) = &changes[3] else {
        panic!("the move last");
    };
    // After the delete, "Market" is the second of three: Grocer, Market,
    // Survival essentials.
    assert_eq!((moved.from, moved.to), (2, 1));

    proposal
        .changes
        .apply(&mut book, Confirmed::by_the_user())
        .expect("applied");
    assert_eq!(
        names(&book),
        ["Market", "Supermarket", "Survival essentials"]
    );
    let edited = book.rule(grocer).expect("kept its ID");
    assert_eq!(edited.actions.book_to, Some(BookTo::Category(food)));
    assert_eq!(edited.actions.payee, None);
    assert_eq!(
        book.history().expect("history")[0].action,
        Action::ApplyAiChanges
    );
    book.undo().expect("one undo takes all back");
    assert_eq!(names(&book), ["Grocer", "Pets", "Market"]);
    assert_eq!(
        book.rule(grocer).expect("back").actions.book_to,
        Some(BookTo::Category(groceries))
    );
}

#[test]
fn a_rule_change_is_refused_when_it_cannot_be_reviewed_or_made_right() {
    let (
        Sample {
            mut book,
            checking,
            food,
            ..
        },
        rules,
    ) = with_rules();
    let grocer = rules[0].id;
    // Rules a model can't write back in full, and one that books a Transfer.
    let iban = Rule {
        id: RuleId::generate(),
        name: "By IBAN".into(),
        match_mode: MatchMode::All,
        conditions: vec![Condition::Text {
            field: TextField::OtherPartyIban,
            operator: TextOperator::Equals,
            value: "DE89370400440532013000".into(),
            case_sensitive: false,
        }],
        actions: Actions {
            book_to: Some(BookTo::Transfer(checking)),
            payee: None,
            tags: Vec::new(),
        },
    };
    book.add_rule(&iban, None).expect("Rule");
    let parent = Rule {
        id: RuleId::generate(),
        name: "Parent".into(),
        ..rules[0].clone()
    };
    book.add_rule(&parent, None).expect("Rule");
    let child = Rule {
        id: RuleId::generate(),
        name: "Child".into(),
        ..rules[0].clone()
    };
    book.add_rule(&child, Some(parent.id)).expect("sub-Rule");
    for (call, expected) in [
        (
            json!({"edit_rules": [{"rule_id": iban.id.to_string(), "conditions": [{"money_in": true}]}]}),
            "ai-tools.not-changeable",
        ),
        (
            json!({"edit_rules": [{"rule_id": iban.id.to_string(), "category_id": food.to_string()}]}),
            "ai-tools.not-changeable",
        ),
        (
            json!({"delete_rules": [{"rule_id": parent.id.to_string()}]}),
            "ai-tools.not-changeable",
        ),
        (
            json!({"move_rules": [{"rule_id": child.id.to_string(), "position": 1}]}),
            "ai-tools.not-changeable",
        ),
        (
            json!({"edit_rules": [{"rule_id": RuleId::generate().to_string(), "name": "X"}]}),
            "ai-tools.unknown-rule",
        ),
        (
            json!({"edit_rules": [{"rule_id": grocer.to_string(), "name": "pets"}]}),
            "ai-tools.name-taken",
        ),
        (
            json!({"edit_rules": [{"rule_id": grocer.to_string()}]}),
            "bad-argument rule_id",
        ),
        (
            // Deleting a Rule the set changes too says why (M6-B196).
            json!({"edit_rules": [{"rule_id": grocer.to_string(), "name": "A"}], "delete_rules": [{"rule_id": grocer.to_string()}]}),
            "ai-tools.not-changeable",
        ),
        (
            json!({"move_rules": [{"rule_id": grocer.to_string(), "position": 1}]}),
            "bad-argument position",
        ),
        (
            json!({"move_rules": [{"rule_id": grocer.to_string(), "position": 0}]}),
            "bad-argument position",
        ),
        (
            json!({"move_rules": [{"rule_id": grocer.to_string(), "position": 99}]}),
            "bad-argument position",
        ),
    ] {
        assert_eq!(code(propose(&book, &call)), expected, "{call}");
    }
    // A name change alone keeps the conditions a model can't see.
    let proposal = propose(
        &book,
        &json!({"edit_rules": [{"rule_id": iban.id.to_string(), "name": "By bank"}]}),
    )
    .expect("prepared");
    proposal
        .changes
        .apply(&mut book, Confirmed::by_the_user())
        .expect("applied");
    assert_eq!(
        book.rule(iban.id).expect("there").conditions,
        iban.conditions
    );
}

#[test]
fn rule_changes_are_out_of_date_when_the_user_changed_the_rules_since() {
    let (Sample { mut book, .. }, rules) = with_rules();
    let [grocer, pets, market] = [rules[0].id, rules[1].id, rules[2].id];
    for call in [
        json!({"edit_rules": [{"rule_id": grocer.to_string(), "name": "Supermarket"}]}),
        json!({"delete_rules": [{"rule_id": grocer.to_string()}]}),
        json!({"move_rules": [{"rule_id": market.to_string(), "position": 1}]}),
    ] {
        let proposal = propose(&book, &call).expect("prepared");
        // The user moves a Rule and renames another while the set waits.
        book.move_rule(pets, None, 0).expect("moved");
        let mut changed = book.rule(grocer).expect("there");
        changed.name = "Grocer, edited".into();
        book.update_rule(&changed).expect("edited");
        let result = proposal.changes.apply(&mut book, Confirmed::by_the_user());
        assert!(
            matches!(result, Err(ChangeError::OutOfDate)),
            "{call}: {result:?}"
        );
        // Back to how it was for the next call.
        book.move_rule(pets, None, 1).expect("moved back");
        changed.name = "Grocer".into();
        book.update_rule(&changed).expect("edited back");
    }
    assert_eq!(names(&book), ["Grocer", "Pets", "Market"]);
}

#[test]
fn a_list_the_user_does_not_allow_is_refused_and_one_they_allow_is_prepared() {
    let s = sample();
    let call = json!({
        "new_categories": [{"key": "pets", "name": "Pets"}],
        "delete_rules": [{"rule_id": "x"}],
    });
    let only_additions = additions();
    assert_eq!(
        super::propose(&s.book, &call, only_additions)
            .err()
            .map(|e| e.report().code),
        Some("ai-tools.not-allowed")
    );
    let not_new_categories = Permissions::all().with(Permission::NewCategories, false);
    let error = super::propose(
        &s.book,
        &json!({"new_categories": [{"key": "a", "name": "A"}]}),
        not_new_categories,
    )
    .expect_err("refused");
    let report = error.report();
    assert_eq!(report.code, "ai-tools.not-allowed");
    assert!(matches!(
        report.params.as_slice(),
        [("argument", ErrorParam::Keyword("new_categories"))]
    ));
    // Read only allows nothing; an empty list of a forbidden kind is fine.
    assert!(
        super::propose(
            &s.book,
            &json!({"new_categories": [{"key": "a", "name": "A"}]}),
            Permissions::NONE
        )
        .is_err()
    );
    assert!(
        super::propose(
            &s.book,
            &json!({"new_categories": [{"key": "a", "name": "A"}], "edit_rules": []}),
            only_additions
        )
        .is_ok()
    );
}

#[test]
fn each_list_needs_its_own_permission() {
    let s = sample();
    let calls = [
        (
            json!({"new_categories": [{"key": "a", "name": "A"}]}),
            Permission::NewCategories,
        ),
        (
            json!({"edit_categories": [{"category_id": s.groceries.to_string(), "name": "Food shop"}]}),
            Permission::EditCategories,
        ),
        (
            json!({"new_rules": [{"name": "R", "conditions": [{"money_out": true}], "category_id": s.groceries.to_string()}]}),
            Permission::NewRules,
        ),
        (
            json!({"categorize": [{"transaction_id": s.unsorted.to_string(), "category_id": s.groceries.to_string()}]}),
            Permission::SortTransactions,
        ),
        (
            json!({"move_rules": [{"rule_id": "x", "position": 1}]}),
            Permission::EditRules,
        ),
        (
            json!({"edit_rules": [{"rule_id": "x", "name": "n"}]}),
            Permission::EditRules,
        ),
        (
            json!({"delete_rules": [{"rule_id": "x"}]}),
            Permission::DeleteRules,
        ),
    ];
    for (call, needed) in calls {
        let without = Permissions::all().with(needed, false);
        assert_eq!(
            code(super::propose(&s.book, &call, without)),
            "ai-tools.not-allowed",
            "{call}"
        );
        // With only that permission the refusal is gone (the call may still
        // fail on its made-up IDs, but not for this reason).
        let only = Permissions::NONE.with(needed, true);
        assert_ne!(
            code(super::propose(&s.book, &call, only)),
            "ai-tools.not-allowed",
            "{call}"
        );
    }
}

#[test]
fn a_set_is_checked_again_against_the_permissions_of_the_moment_it_is_confirmed() {
    let s = sample();
    let proposal = propose(
        &s.book,
        &json!({
            "new_categories": [{"key": "a", "name": "A"}],
            "categorize": [{"transaction_id": s.unsorted.to_string(), "new_category": "a"}],
        }),
    )
    .expect("prepared");
    let set = proposal.changes;
    assert!(set.check_allowed(additions()).is_ok());
    let later = additions().with(Permission::SortTransactions, false);
    let error = set.check_allowed(later).expect_err("turned off meanwhile");
    assert_eq!(error.report().code, "ai-changes.not-allowed");
    assert!(set.check_allowed(Permissions::NONE).is_err());
}

#[test]
fn a_model_is_offered_only_the_lists_the_user_allows() {
    assert_eq!(propose_spec(Permissions::NONE), None);
    // Reading alone prepares nothing.
    assert_eq!(
        propose_spec(Permissions::NONE.with(Permission::RulesRead, true)),
        None
    );
    // With every field unlocked, the model is offered the whole function.
    let unlocked = Field::ALL
        .into_iter()
        .fold(Permissions::all(), |permissions, field| {
            permissions.with_lock(field, false)
        });
    let all = propose_spec(unlocked).expect("offered");
    assert_eq!(all.name, PROPOSE_CHANGES.name);
    let full: Value = serde_json::from_str(PROPOSE_CHANGES.parameters).expect("json");
    assert_eq!(
        serde_json::from_str::<Value>(&all.parameters).expect("json"),
        full
    );
    assert!(all.description.contains("move_rules"));

    let additions = propose_spec(additions()).expect("offered");
    let parameters: Value = serde_json::from_str(&additions.parameters).expect("json");
    let lists: Vec<&str> = parameters["properties"]
        .as_object()
        .expect("properties")
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(lists.len(), 5, "{lists:?}");
    for list in [
        "new_categories",
        "new_rules",
        "categorize",
        "edit_transactions",
        "sort_with_rules",
    ] {
        assert!(lists.contains(&list), "{list}");
    }
    assert!(!additions.description.contains("move_rules"));
    assert!(!additions.description.contains("deleting"));

    // Without new categories nothing points at their keys.
    let none_new =
        propose_spec(Permissions::all().with(Permission::NewCategories, false)).expect("offered");
    assert!(!none_new.parameters.contains("new_category"));
    assert!(!none_new.parameters.contains("\"new_parent\""));
    assert!(!none_new.parameters.contains("new_categories"));

    // One kind alone is still a complete, valid tool.
    // Charts alone are offered as propose_view, not here (D-352).
    for permission in Permission::ALL.into_iter().filter(|p| {
        !p.is_read()
            && !matches!(
                p,
                // Chart descriptions prepare nothing alone (D-729), and
                // neither does making tags without tagging (D-830).
                Permission::NewViews
                    | Permission::EditViews
                    | Permission::CustomCharts
                    | Permission::NewTags
            )
    }) {
        let none = Field::ALL
            .iter()
            .fold(Permissions::NONE, |p, field| p.with_lock(*field, false));
        let spec = propose_spec(none.with(permission, true)).expect("offered");
        let value: Value = serde_json::from_str(&spec.parameters).expect("json");
        assert!(
            !value["properties"]
                .as_object()
                .expect("properties")
                .is_empty()
        );
    }
}

/// What the chat could prepare before the grid: the additions and sorting.
fn additions() -> Permissions {
    Permissions::NONE
        .with(Permission::NewCategories, true)
        .with(Permission::NewRules, true)
        .with(Permission::SortTransactions, true)
}

#[test]
fn sorting_transactions_needs_the_category_field_not_locked() {
    let s = sample();
    let call = json!({"categorize": [{"transaction_id": s.unsorted.to_string(), "category_id": s.groceries.to_string()}]});
    let locked = additions().with_lock(Field::Category, true);
    assert_eq!(
        code(super::propose(&s.book, &call, locked)),
        "ai-tools.not-allowed"
    );
    let unlocked = additions().with_lock(Field::Category, false);
    assert!(super::propose(&s.book, &call, unlocked).is_ok());
    // A locked Category field leaves the list out of what a model is offered.
    let offered = propose_spec(locked).expect("the additions are still offered");
    assert!(!offered.parameters.contains("categorize"));
    // And a set prepared earlier is refused when the user locks it meanwhile.
    let set = super::propose(&s.book, &call, unlocked)
        .expect("prepared")
        .changes;
    assert!(set.check_allowed(unlocked).is_ok());
    assert!(set.check_allowed(locked).is_err());
}

#[test]
fn only_an_empty_category_is_deleted_and_undo_brings_it_back() {
    let Sample {
        mut book,
        food,
        groceries,
        salary,
        ..
    } = sample();
    for id in [food, groceries] {
        let refused = propose(
            &book,
            &json!({"delete_categories": [{"category_id": id.to_string()}]}),
        );
        assert_eq!(code(refused), "ai-tools.category-in-use");
    }
    let report = ToolError::CategoryInUse {
        used_by: "subcategories",
    }
    .report();
    assert_eq!(report.params[0].1, ErrorParam::Keyword("subcategories"));
    // A category a Rule books to is in use too.
    let rule = Rule {
        id: RuleId::generate(),
        name: "Pay day".into(),
        match_mode: MatchMode::All,
        conditions: vec![Condition::Text {
            field: TextField::Payee,
            operator: TextOperator::Contains,
            value: "employer".into(),
            case_sensitive: false,
        }],
        actions: Actions {
            book_to: Some(BookTo::Category(salary)),
            payee: None,
            tags: Vec::new(),
        },
    };
    book.add_rule(&rule, None).expect("added");
    assert_eq!(
        code(propose(
            &book,
            &json!({"delete_categories": [{"category_id": salary.to_string()}]}),
        )),
        "ai-tools.category-in-use"
    );
    book.remove_rule(rule.id).expect("removed");

    let proposal = propose(
        &book,
        &json!({"delete_categories": [{"category_id": salary.to_string()}]}),
    )
    .expect("an empty category");
    let ProposedChange::DeleteCategory(delete) = &proposal.changes.changes()[0] else {
        panic!("a deletion");
    };
    assert_eq!(delete.path, ["Salary"]);
    assert!(
        proposal
            .changes
            .summary()
            .contains("delete category \"Salary\"")
    );
    proposal
        .changes
        .apply(&mut book, Confirmed::by_the_user())
        .expect("applied");
    assert!(book.account(salary).is_err());
    assert_eq!(
        book.history().expect("history")[0].action,
        Action::ApplyAiChanges
    );
    book.undo().expect("undone");
    assert_eq!(book.account(salary).expect("back").name, "Salary");
}

#[test]
fn a_category_used_since_the_review_is_not_deleted() {
    let Sample {
        mut book,
        checking,
        salary,
        ..
    } = sample();
    let proposal = propose(
        &book,
        &json!({"delete_categories": [{"category_id": salary.to_string()}]}),
    )
    .expect("prepared");
    bought(
        &mut book,
        "Employer",
        vec![
            Split::new(checking, eur(100_000)),
            Split::new(salary, eur(-100_000)),
        ],
    );
    let before = state(&book);
    let error = proposal
        .changes
        .apply(&mut book, Confirmed::by_the_user())
        .expect_err("used since");
    assert_eq!(error.report().code, "ai-changes.not-applied");
    assert_eq!(state(&book), before);
}

#[test]
fn a_deletion_names_a_category_of_the_book_once() {
    let Sample {
        book,
        checking,
        salary,
        ..
    } = sample();
    let id = salary.to_string();
    for (call, expected) in [
        (
            json!({"delete_categories": [{"category_id": checking.to_string()}]}),
            "ai-tools.unknown-category",
        ),
        (
            json!({"delete_categories": [{"category_id": id}, {"category_id": id}]}),
            "ai-tools.unknown-category",
        ),
        (
            json!({"delete_categories": [{}]}),
            "bad-argument category_id",
        ),
    ] {
        assert_eq!(code(propose(&book, &call)), expected, "{call}");
    }
}

#[test]
fn a_new_account_has_a_name_a_type_and_a_currency_and_never_a_number() {
    let Sample { mut book, .. } = sample();
    let proposal = propose(
        &book,
        &json!({"new_accounts": [{"name": " Holiday money ", "type": "cash"}]}),
    )
    .expect("prepared");
    let ProposedChange::NewAccount(new) = &proposal.changes.changes()[0] else {
        panic!("a new account");
    };
    assert_eq!(
        (new.name.as_str(), new.account_type, new.currency),
        ("Holiday money", AccountType::Cash, EUR)
    );
    let id = new.id;
    proposal
        .changes
        .apply(&mut book, Confirmed::by_the_user())
        .expect("applied");
    let stored = book.account(id).expect("added");
    assert_eq!(stored.kind, AccountKind::Asset);
    assert_eq!((stored.number, stored.institution), (None, None));
    book.undo().expect("undone");
    assert!(book.account(id).is_err());

    for (call, expected) in [
        (
            json!({"new_accounts": [{"name": "Wallet", "type": "cash", "number": "DE00"}]}),
            "unknown-field new_accounts",
        ),
        (
            json!({"new_accounts": [{"name": "Wallet", "type": "bank"}]}),
            "bad-argument type",
        ),
        (
            json!({"new_accounts": [{"name": "savings", "type": "cash"}]}),
            "ai-tools.name-taken",
        ),
        (
            json!({"new_accounts": [{"name": "A", "type": "cash"}, {"name": "a", "type": "savings"}]}),
            "ai-tools.name-taken",
        ),
        (
            json!({"new_accounts": [{"name": "Card", "type": "credit_card", "currency": "XXX"}]}),
            "bad-argument currency",
        ),
    ] {
        assert_eq!(code(propose(&book, &call)), expected, "{call}");
    }
    let card = propose(
        &book,
        &json!({"new_accounts": [{"name": "Card", "type": "credit_card", "currency": "USD"}]}),
    )
    .expect("prepared");
    let ProposedChange::NewAccount(card) = &card.changes.changes()[0] else {
        panic!("a new account");
    };
    assert_eq!(card.currency, USD);
    assert_eq!(card.account_type.kind(), AccountKind::Liability);
}

#[test]
fn an_account_is_renamed_closed_and_opened_again_but_never_deleted() {
    let Sample {
        mut book,
        checking,
        food,
        ..
    } = sample();
    let wallet = add(&mut book, account("Wallet", AccountKind::Asset, EUR));
    let before = state(&book);

    let proposal = propose(
        &book,
        &json!({"edit_accounts": [{"account_id": wallet.to_string(), "name": "Old wallet", "closed": true}]}),
    )
    .expect("prepared");
    let ProposedChange::EditAccount(edit) = &proposal.changes.changes()[0] else {
        panic!("an edit");
    };
    assert_eq!(
        (edit.before.as_str(), edit.after.as_str()),
        ("Wallet", "Old wallet")
    );
    assert_eq!((edit.was_closed, edit.closed), (false, true));
    assert!(
        proposal
            .changes
            .summary()
            .contains("becomes \"Old wallet\" and is closed")
    );
    proposal
        .changes
        .apply(&mut book, Confirmed::by_the_user())
        .expect("applied");
    let stored = book.account(wallet).expect("kept");
    assert_eq!((stored.name.as_str(), stored.closed), ("Old wallet", true));
    assert_eq!(
        book.history().expect("history")[0].action,
        Action::ApplyAiChanges
    );
    book.undo().expect("one undo takes both back");
    assert_eq!(state(&book).0, before.0);

    // Open again.
    book.close_account(wallet).expect("closed");
    let reopen = propose(
        &book,
        &json!({"edit_accounts": [{"account_id": wallet.to_string(), "closed": false}]}),
    )
    .expect("prepared");
    reopen
        .changes
        .apply(&mut book, Confirmed::by_the_user())
        .expect("applied");
    assert!(!book.account(wallet).expect("there").closed);

    for (call, expected) in [
        // Money in it: closing would hide it.
        (
            json!({"edit_accounts": [{"account_id": checking.to_string(), "closed": true}]}),
            "ai-tools.account-not-empty",
        ),
        (
            json!({"edit_accounts": [{"account_id": wallet.to_string(), "name": "Wallet"}]}),
            "bad-argument account_id",
        ),
        (
            json!({"edit_accounts": [{"account_id": wallet.to_string(), "name": "Savings"}]}),
            "ai-tools.name-taken",
        ),
        (
            json!({"edit_accounts": [{"account_id": wallet.to_string()}]}),
            "bad-argument account_id",
        ),
        (
            json!({"edit_accounts": [{"account_id": food.to_string(), "name": "Eating"}]}),
            "ai-tools.unknown-account",
        ),
        (
            json!({"edit_accounts": [{"account_id": wallet.to_string(), "delete": true}]}),
            "unknown-field edit_accounts",
        ),
    ] {
        assert_eq!(code(propose(&book, &call)), expected, "{call}");
    }
}

#[test]
fn an_account_gets_another_type_and_keeps_its_balance() {
    let Sample {
        mut book, checking, ..
    } = sample();
    // An account another program left without a type ("other").
    let depot = add(
        &mut book,
        Account {
            account_type: None,
            ..account("Depot", AccountKind::Asset, EUR)
        },
    );
    let balance = book.balance(checking).expect("balance");

    let proposal = propose(
        &book,
        &json!({"edit_accounts": [
            {"account_id": checking.to_string(), "type": "savings"},
            {"account_id": depot.to_string(), "type": "credit_card"},
        ]}),
    )
    .expect("prepared");
    let changes = proposal.changes.changes();
    let ProposedChange::EditAccount(savings) = &changes[0] else {
        panic!("an edit");
    };
    assert_eq!(
        (savings.type_before, savings.account_type),
        (Some(AccountType::Checking), Some(AccountType::Savings))
    );
    assert!(!savings.renames() && savings.changes_type() && !savings.changes_kind());
    let ProposedChange::EditAccount(card) = &changes[1] else {
        panic!("an edit");
    };
    assert!(card.changes_kind());
    let summary = proposal.changes.summary();
    assert!(
        summary.contains("changes type from checking to savings"),
        "{summary}"
    );
    assert!(
        summary.contains("changes type from other to credit_card (its balance"),
        "{summary}"
    );

    proposal
        .changes
        .apply(&mut book, Confirmed::by_the_user())
        .expect("applied");
    let stored = book.account(checking).expect("kept");
    assert_eq!(stored.account_type, Some(AccountType::Savings));
    assert_eq!(book.balance(checking).expect("balance"), balance);
    assert_eq!(
        book.account(depot).expect("kept").kind,
        AccountKind::Liability
    );
    book.undo().expect("one undo takes both back");
    assert_eq!(
        book.account(checking).expect("kept").account_type,
        Some(AccountType::Checking)
    );
    assert_eq!(book.account(depot).expect("kept").account_type, None);

    for (call, expected) in [
        // The type it has already is nothing to change.
        (
            json!({"edit_accounts": [{"account_id": checking.to_string(), "type": "checking"}]}),
            "bad-argument account_id",
        ),
        (
            json!({"edit_accounts": [{"account_id": checking.to_string(), "type": "investment"}]}),
            "bad-argument type",
        ),
    ] {
        assert_eq!(code(propose(&book, &call)), expected, "{call}");
    }
}

#[test]
fn an_account_changed_since_the_review_is_out_of_date() {
    let Sample {
        mut book, checking, ..
    } = sample();
    let wallet = add(&mut book, account("Wallet", AccountKind::Asset, EUR));
    let proposal = propose(
        &book,
        &json!({"edit_accounts": [{"account_id": wallet.to_string(), "name": "Purse"}]}),
    )
    .expect("prepared");
    book.rename_account(wallet, "Pocket").expect("renamed");
    assert!(matches!(
        proposal.changes.apply(&mut book, Confirmed::by_the_user()),
        Err(ChangeError::OutOfDate)
    ));

    // Money arrived before the confirm: closing is refused by the book.
    let close = propose(
        &book,
        &json!({"edit_accounts": [{"account_id": wallet.to_string(), "closed": true}]}),
    )
    .expect("prepared");
    bought(
        &mut book,
        "Gift",
        vec![
            Split::new(wallet, eur(500)),
            Split::new(checking, eur(-500)),
        ],
    );
    let before = state(&book);
    let error = close
        .changes
        .apply(&mut book, Confirmed::by_the_user())
        .expect_err("not empty");
    assert_eq!(error.report().code, "ai-changes.not-applied");
    assert_eq!(state(&book), before);
}

#[test]
fn the_new_lists_follow_their_cells() {
    let Sample { book, salary, .. } = sample();
    let wallet_call = json!({"new_accounts": [{"name": "Wallet", "type": "cash"}]});
    let delete_call = json!({"delete_categories": [{"category_id": salary.to_string()}]});
    let savings = book
        .all_accounts()
        .expect("accounts")
        .into_iter()
        .find(|account| account.name == "Savings")
        .expect("there")
        .id;
    let edit_call =
        json!({"edit_accounts": [{"account_id": savings.to_string(), "name": "Rainy day"}]});
    for (call, cell, argument) in [
        (&wallet_call, Permission::NewAccounts, "new_accounts"),
        (
            &delete_call,
            Permission::DeleteCategories,
            "delete_categories",
        ),
        (&edit_call, Permission::EditAccounts, "edit_accounts"),
    ] {
        let off = Permissions::defaults().with(Permission::NewCategories, true);
        assert!(matches!(
            super::propose(&book, call, off),
            Err(ToolError::NotAllowed { argument: a }) if a == argument
        ));
        let on = off.with(cell, true);
        let proposal = super::propose(&book, call, on).expect("allowed");
        assert!(proposal.changes.check_allowed(on).is_ok());
        assert!(matches!(
            proposal.changes.check_allowed(off),
            Err(ChangeError::NotAllowed)
        ));
        let spec = propose_spec(on).expect("offered");
        assert!(spec.parameters.contains(&format!("\"{argument}\"")));
        let other = propose_spec(off).expect("offered");
        assert!(!other.parameters.contains(&format!("\"{argument}\"")));
    }
}

/// The properties of one item of `edit_transactions` a model is offered.
fn edit_properties(allowed: Permissions) -> Option<Vec<String>> {
    let spec = propose_spec(allowed)?;
    let parameters: Value = serde_json::from_str(&spec.parameters).expect("json");
    let item = parameters["properties"].get("edit_transactions")?;
    let mut names: Vec<String> = item["items"]["properties"]
        .as_object()
        .expect("properties")
        .keys()
        .cloned()
        .collect();
    names.sort();
    Some(names)
}

#[test]
fn a_locked_field_is_not_offered_and_a_list_with_every_field_locked_is_left_out() {
    // The amount, the date and the payee are locked until the user chooses.
    // The account's name may go next to its ID (D-675).
    let by_default = additions();
    assert_eq!(
        edit_properties(by_default),
        Some(vec![
            "account_id".into(),
            "account_name".into(),
            "note".into(),
            "transaction_id".into()
        ])
    );
    // Which setting left fields out, but not which ones (D-676).
    let spec = propose_spec(by_default).expect("offered");
    let parameters: Value = serde_json::from_str(&spec.parameters).expect("JSON");
    let note = parameters["properties"]["edit_transactions"]["description"]
        .as_str()
        .expect("a note");
    assert!(note.contains("What the AI may do"), "{note}");
    for field in ["amount", "date", "payee"] {
        assert!(!note.contains(field), "{note}");
    }
    let unlocked = Field::ALL
        .into_iter()
        .fold(Permissions::all(), |p, field| p.with_lock(field, false));
    let spec = propose_spec(unlocked).expect("offered");
    let parameters: Value = serde_json::from_str(&spec.parameters).expect("JSON");
    assert!(
        parameters["properties"]["edit_transactions"]
            .get("description")
            .is_none()
    );
    let amount_free = by_default.with_lock(Field::Amount, false);
    assert!(
        edit_properties(amount_free)
            .unwrap()
            .contains(&"amount".to_owned())
    );
    let all_locked = Field::ALL
        .into_iter()
        .fold(by_default, |permissions, field| {
            permissions.with_lock(field, true)
        });
    assert_eq!(edit_properties(all_locked), None);
    // Locking the category stops sorting, not editing the other fields.
    let spec = propose_spec(all_locked.with_lock(Field::Note, false)).expect("offered");
    assert!(!spec.parameters.contains("categorize"));
    assert!(spec.parameters.contains("edit_transactions"));
}

/// Everything allowed and no field locked.
fn open() -> Permissions {
    Field::ALL
        .iter()
        .fold(Permissions::all(), |p, field| p.with_lock(*field, false))
}

fn edit(book: &Book, arguments: &Value) -> Result<Proposal, ToolError> {
    super::propose(book, &json!({"edit_transactions": [arguments]}), open())
}

#[test]
fn a_transaction_gets_new_fields_and_still_balances() {
    let Sample {
        mut book,
        bought,
        checking,
        ..
    } = sample();
    let before = state(&book);
    let proposal = edit(
        &book,
        &json!({
            "transaction_id": bought.to_string(),
            "amount": "-60.00",
            "date": "2026-10-06",
            "payee": " Market Hall ",
            "note": "weekly",
        }),
    )
    .expect("prepared");
    assert_eq!(state(&book), before, "proposing changes nothing");
    let ProposedChange::EditTransaction(change) = &proposal.changes.changes()[0] else {
        panic!("an edit");
    };
    let fields: Vec<_> = change.edits.iter().map(|line| line.field).collect();
    assert_eq!(
        fields,
        [Field::Amount, Field::Date, Field::Payee, Field::Note]
    );
    assert_eq!(
        change.amount,
        eur(-5320),
        "the preview starts from the book"
    );
    assert_eq!(change.account, "Checking account");
    proposal
        .changes
        .apply(&mut book, Confirmed::by_the_user())
        .expect("applied");
    let now = book.transaction(bought).expect("there");
    assert_eq!(now.booking_date(), Date::constant(2026, 10, 6));
    assert_eq!(now.payee(), Some("Market Hall"));
    assert_eq!(now.note(), Some("weekly"));
    let parts = now.splits();
    assert_eq!(parts[0].account, Some(checking));
    assert_eq!(parts[0].account_amount(), eur(-6000));
    assert_eq!(parts[1].account_amount(), eur(6000), "both parts move");
    assert_eq!(book.history().unwrap()[0].action, Action::ApplyAiChanges);

    book.undo().expect("undone").expect("a change");
    let undone = state(&book);
    assert_eq!((&undone.0, &undone.1), (&before.0, &before.1));
}

#[test]
fn only_what_the_model_names_changes() {
    let Sample {
        mut book, bought, ..
    } = sample();
    let stored = book.transaction(bought).expect("there");
    edit(
        &book,
        &json!({"transaction_id": bought.to_string(), "note": "x"}),
    )
    .expect("prepared")
    .changes
    .apply(&mut book, Confirmed::by_the_user())
    .expect("applied");
    let now = book.transaction(bought).expect("there");
    assert_eq!(now.booking_date(), stored.booking_date());
    assert_eq!(now.payee(), stored.payee());
    assert_eq!(now.splits(), stored.splits());
    assert_eq!(now.note(), Some("x"));
}

#[test]
fn the_account_changes_to_another_open_one_in_the_same_currency() {
    let Sample {
        mut book, bought, ..
    } = sample();
    let savings = book
        .all_accounts()
        .unwrap()
        .into_iter()
        .find(|account| account.name == "Savings")
        .unwrap();
    edit(
        &book,
        &json!({"transaction_id": bought.to_string(), "account_id": savings.id.to_string()}),
    )
    .expect("prepared")
    .changes
    .apply(&mut book, Confirmed::by_the_user())
    .expect("applied");
    let parts = book.transaction(bought).unwrap().splits().to_vec();
    assert_eq!(parts[0].account, Some(savings.id));
    assert_eq!(parts[0].account_amount(), eur(-5320));
}

#[test]
fn what_is_not_plain_or_not_allowed_is_refused() {
    let Sample {
        book,
        bought,
        transfer,
        split,
        travel,
        salary,
        ..
    } = sample();
    let id = |id: TransactionId| id.to_string();
    // A transfer and a split keep their amount and account; their date,
    // payee and note can change.
    for (transaction, key, value) in [
        (transfer, "amount", "-5.00"),
        (split, "amount", "-5.00"),
        (transfer, "account_id", &salary.to_string()[..]),
    ] {
        assert_eq!(
            code(edit(
                &book,
                &json!({"transaction_id": id(transaction), key: value})
            )),
            "ai-tools.not-editable",
            "{key}"
        );
    }
    // The refusal says why, so the model can tell the user (M6-B215).
    let reason = |transaction: TransactionId| {
        edit(
            &book,
            &json!({"transaction_id": id(transaction), "amount": "-5.00"}),
        )
        .expect_err("refused")
        .without_item()
        .model_report()
        .params
    };
    assert_eq!(
        reason(transfer),
        [("reason", ErrorParam::Keyword("transfer"))]
    );
    assert_eq!(reason(split), [("reason", ErrorParam::Keyword("split"))]);
    for transaction in [transfer, split] {
        assert_eq!(
            code(edit(
                &book,
                &json!({"transaction_id": id(transaction), "note": "ok"})
            )),
            "prepared"
        );
    }
    // Another currency, a category or an unknown account as the new account.
    assert_eq!(
        code(edit(
            &book,
            &json!({"transaction_id": id(bought), "account_id": travel.to_string()})
        )),
        "ai-tools.unknown-account"
    );
    assert_eq!(
        code(edit(
            &book,
            &json!({"transaction_id": id(bought), "account_id": AccountId::generate().to_string()})
        )),
        "ai-tools.unknown-account"
    );
    // Amounts: unchanged, zero, too many decimals, a float's notation.
    for amount in ["-53.20", "0", "-1.005", "1e2", "-5,5"] {
        assert_eq!(
            code(edit(
                &book,
                &json!({"transaction_id": id(bought), "amount": amount})
            )),
            "bad-argument amount",
            "{amount}"
        );
    }
    // Nothing to change, an unknown key and a day that isn't one.
    assert_eq!(
        code(edit(&book, &json!({"transaction_id": id(bought)}))),
        "bad-argument edit_transactions"
    );
    assert_eq!(
        code(edit(
            &book,
            &json!({"transaction_id": id(bought), "category_id": "x"})
        )),
        "unknown-field edit_transactions"
    );
    assert_eq!(
        code(edit(
            &book,
            &json!({"transaction_id": id(bought), "date": "06.10.2026"})
        )),
        "bad-argument date"
    );
}

#[test]
fn a_locked_field_is_refused_and_an_unlocked_one_is_not() {
    let Sample { book, bought, .. } = sample();
    let call = |allowed: Permissions, key: &str, value: &str| {
        code(super::propose(
            &book,
            &json!({"edit_transactions": [{"transaction_id": bought.to_string(), key: value}]}),
            allowed,
        ))
    };
    // The defaults lock the amount, the date and the payee.
    for (key, value) in [("amount", "-1.00"), ("date", "2026-10-06"), ("payee", "X")] {
        assert_eq!(
            call(Permissions::all(), key, value),
            "ai-tools.field-locked"
        );
        assert_eq!(call(open(), key, value), "prepared");
    }
    assert_eq!(call(Permissions::all(), "note", "ok"), "prepared");
    let note_locked = Permissions::all().with_lock(Field::Note, true);
    assert_eq!(call(note_locked, "note", "ok"), "ai-tools.field-locked");
    // The Change cell of Transactions is the switch for all of it.
    assert_eq!(
        call(Permissions::defaults(), "note", "ok"),
        "ai-tools.not-allowed"
    );
}

#[test]
fn a_lock_switched_on_after_the_review_stops_the_set() {
    let Sample { book, bought, .. } = sample();
    let proposal = edit(
        &book,
        &json!({"transaction_id": bought.to_string(), "amount": "-1.00"}),
    )
    .expect("prepared");
    assert!(proposal.changes.check_allowed(open()).is_ok());
    assert!(proposal.changes.check_allowed(Permissions::all()).is_err());
}

#[test]
fn the_entry_changed_after_the_review_so_the_edit_is_not_applied() {
    let Sample {
        mut book, bought, ..
    } = sample();
    let first = edit(
        &book,
        &json!({"transaction_id": bought.to_string(), "note": "one"}),
    )
    .expect("prepared");
    let second = edit(
        &book,
        &json!({"transaction_id": bought.to_string(), "note": "two"}),
    )
    .expect("prepared");
    first
        .changes
        .apply(&mut book, Confirmed::by_the_user())
        .expect("applied");
    let before = state(&book);
    assert!(matches!(
        second.changes.apply(&mut book, Confirmed::by_the_user()),
        Err(ChangeError::OutOfDate)
    ));
    assert_eq!(state(&book), before);
}

#[test]
fn a_category_and_other_fields_of_one_transaction_are_one_set() {
    // #718: categorize and edit_transactions for one transaction in one
    // call set different fields, so both are prepared and applied together.
    let Sample {
        mut book,
        bought,
        food,
        groceries,
        checking,
        ..
    } = sample();
    let id = bought.to_string();
    let both = json!({
        "categorize": [{"transaction_id": id, "category_id": food.to_string()}],
        "edit_transactions": [{"transaction_id": id, "note": "weekly shop", "amount": "-60.00"}],
    });
    let proposal = super::propose(&book, &both, open()).expect("prepared");
    assert_eq!(
        proposal
            .changes
            .slots()
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>(),
        ["categorize/0", "edit_transactions/0"]
    );
    let before = book.transaction(bought).expect("there");
    proposal
        .changes
        .apply(&mut book, Confirmed::by_the_user())
        .expect("applied in one go");
    let after = book.transaction(bought).expect("there");
    assert_eq!(after.note(), Some("weekly shop"));
    let mut parts: Vec<_> = after
        .splits()
        .iter()
        .map(|split| (split.account, split.amount))
        .collect();
    parts.sort_by_key(|(_, amount)| amount.minor_units());
    assert_eq!(
        parts,
        [(Some(checking), eur(-6000)), (Some(food), eur(6000))]
    );
    // One Undo takes both back.
    book.undo().expect("undo");
    assert_eq!(book.transaction(bought).expect("there"), before);
    assert!(
        before
            .splits()
            .iter()
            .any(|split| split.account == Some(groceries))
    );

    // Left out in the review, each one stands alone.
    let set = super::propose(&book, &both, open())
        .expect("prepared")
        .changes;
    for left_out in ["categorize/0", "edit_transactions/0"] {
        let rest = set
            .leave_out(&book, slot(left_out), open())
            .expect("still checks");
        assert_eq!(rest.changes().len(), 1, "{left_out}");
        rest.apply(&mut book, Confirmed::by_the_user())
            .expect("applies alone");
        book.undo().expect("undo");
    }

    // The same field twice, or a removal with a change, is still refused,
    // with the clash named (D-693).
    let other = json!({"transaction_id": id, "category_id": book_food(&book)});
    for clash in [
        json!({"categorize": [other.clone(), other.clone()]}),
        json!({
            "categorize": [other.clone()],
            "edit_transactions": [
                {"transaction_id": id, "note": "a"},
                {"transaction_id": id, "payee": "b"}
            ],
        }),
    ] {
        assert_eq!(
            super::propose(&book, &clash, open())
                .map_err(|error| error.without_item().report())
                .map(|_| ())
                .unwrap_err()
                .params,
            ToolError::NotChangeable {
                argument: "transaction_id",
                reason: "also-changed",
            }
            .report()
            .params,
            "{clash}"
        );
    }
}

/// The sample with a cash account, "Wallet", that has a payment of 4.50 at
/// the kiosk entered by hand (in the Groceries category) and a payment of
/// 2.00 booked to no category.
struct WithCash {
    sample: Sample,
    wallet: AccountId,
    kiosk: TransactionId,
    unsorted: TransactionId,
}

fn with_cash() -> WithCash {
    let mut sample = sample();
    let wallet = add(
        &mut sample.book,
        Account {
            account_type: Some(AccountType::Cash),
            ..account("Wallet", AccountKind::Asset, EUR)
        },
    );
    let groceries = sample.groceries;
    let kiosk = bought(
        &mut sample.book,
        "Kiosk",
        vec![
            Split::new(wallet, eur(-450)),
            Split::new(groceries, eur(450)),
        ],
    );
    let unsorted = bought(
        &mut sample.book,
        "Bus",
        vec![
            Split::new(wallet, eur(-200)),
            Split::uncategorized(eur(200)),
        ],
    );
    WithCash {
        sample,
        wallet,
        kiosk,
        unsorted,
    }
}

fn add_call(book: &Book, item: Value, allowed: Permissions) -> Result<Proposal, ToolError> {
    super::propose(book, &json!({"new_transactions": [item]}), allowed)
}

fn delete_call(
    book: &Book,
    id: TransactionId,
    allowed: Permissions,
) -> Result<Proposal, ToolError> {
    super::propose(
        book,
        &json!({"delete_transactions": [{"transaction_id": id.to_string()}]}),
        allowed,
    )
}

#[test]
fn a_category_made_its_own_parent_and_a_category_sent_as_a_rule_say_so() {
    // #860: the two mistakes a small model made again and again.
    let Sample {
        book,
        food,
        groceries,
        ..
    } = sample();
    let reason = |call: Value| {
        let report = propose(&book, &call).expect_err("refused").model_report();
        let word = |name| match report.param(name) {
            Some(kassensturz_core::ErrorParam::Keyword(word)) => Some(*word),
            _ => None,
        };
        (report.code, word("argument"), word("reason"))
    };
    let own = json!({"edit_categories": [{"category_id": food.to_string(),
        "parent_id": food.to_string()}]});
    assert_eq!(
        reason(own),
        (
            "ai-tools.bad-argument",
            Some("parent_id"),
            Some("own-parent")
        )
    );
    let below = json!({"edit_categories": [{"category_id": food.to_string(),
        "parent_id": groceries.to_string()}]});
    assert_eq!(
        reason(below),
        (
            "ai-tools.bad-argument",
            Some("parent_id"),
            Some("inside-itself")
        )
    );
    // A category's ID where a Rule's belongs: its own code and a fixed hint.
    for call in [
        json!({"delete_rules": [{"rule_id": groceries.to_string()}]}),
        json!({"edit_rules": [{"rule_id": groceries.to_string(), "name": "X"}]}),
        json!({"move_rules": [{"rule_id": groceries.to_string(), "position": 1}]}),
        json!({"new_rules": [{"name": "X", "parent_rule_id": groceries.to_string(),
            "conditions": [{"field": "payee", "test": "contains", "text": "x"}],
            "category_id": groceries.to_string()}]}),
    ] {
        let error = propose(&book, &call).expect_err("refused");
        assert_eq!(error.model_report().code, "ai-tools.category-not-a-rule");
        assert_eq!(error.hint(), Some(crate::error::CATEGORY_NOT_RULE_HINT));
    }
    // An ID that is nothing at all stays an unknown Rule.
    let none = json!({"delete_rules": [{"rule_id": "00000000-0000-0000-0000-000000000009"}]});
    assert_eq!(
        propose(&book, &none)
            .expect_err("refused")
            .model_report()
            .code,
        "ai-tools.unknown-rule"
    );
}

#[test]
fn a_text_refused_says_why() {
    // #826: a note with a line break was refused with `argument: note` and
    // nothing else; the answer now has a reason, as the budget name has.
    let WithCash { sample, wallet, .. } = with_cash();
    let refused = |field: &str, text: &str| {
        let result = add_call(
            &sample.book,
            json!({"account_id": wallet.to_string(), "date": "2026-10-20",
                "amount": "-7.80", field: text}),
            open(),
        );
        let report = result.expect_err("refused").model_report();
        assert_eq!(report.code, "ai-tools.bad-argument");
        let word = |name| match report.param(name) {
            Some(kassensturz_core::ErrorParam::Keyword(word)) => *word,
            other => panic!("{name}: {other:?}"),
        };
        (word("argument"), word("reason"))
    };
    assert_eq!(refused("note", "one\ntwo"), ("note", "line-break"));
    assert_eq!(refused("note", "tab\there"), ("note", "line-break"));
    assert_eq!(refused("payee", "a\r\nb"), ("payee", "line-break"));
    assert_eq!(refused("note", "a\u{202e}b"), ("note", "hidden-character"));
    assert_eq!(refused("note", &"x".repeat(513)), ("note", "too-long"));
    assert_eq!(refused("payee", &"x".repeat(201)), ("payee", "too-long"));
}

#[test]
fn a_payment_in_cash_is_written_down_and_undo_takes_it_back() {
    let WithCash {
        sample: Sample {
            mut book,
            groceries,
            ..
        },
        wallet,
        ..
    } = with_cash();
    let before = state(&book);
    let proposal = add_call(
        &book,
        json!({
            "account_id": wallet.to_string(),
            "date": "2026-10-20",
            "amount": "-7.80",
            "payee": " Market stall ",
            "note": "tomatoes",
            "category_id": groceries.to_string(),
        }),
        open(),
    )
    .expect("prepared");
    assert_eq!(state(&book), before, "proposing changes nothing");
    let ProposedChange::NewTransaction(new) = &proposal.changes.changes()[0] else {
        panic!("a new transaction");
    };
    assert_eq!(new.account_name, "Wallet");
    assert_eq!(new.amount, eur(-780));
    assert_eq!(
        new.category.as_deref(),
        Some(&["Food".to_owned(), "Groceries".to_owned()][..])
    );
    let id = new.transaction;
    proposal
        .changes
        .apply(&mut book, Confirmed::by_the_user())
        .expect("applied");
    let made = book.transaction(id).expect("there");
    assert_eq!(made.booking_date(), Date::constant(2026, 10, 20));
    assert_eq!(made.payee(), Some("Market stall"));
    assert_eq!(made.note(), Some("tomatoes"));
    let parts = made.splits();
    assert_eq!(parts[0].account, Some(wallet));
    assert_eq!(parts[0].account_amount(), eur(-780));
    assert_eq!(parts[1].account, Some(groceries));
    assert_eq!(parts[1].account_amount(), eur(780), "it balances");
    assert_eq!(book.history().unwrap()[0].action, Action::ApplyAiChanges);

    book.undo().expect("undone").expect("a change");
    assert!(matches!(
        book.transaction(id),
        Err(StoreError::UnknownTransaction(_))
    ));
    let undone = state(&book);
    assert_eq!((&undone.0, &undone.1), (&before.0, &before.1));
}

#[test]
fn only_a_cash_account_gets_a_transaction_and_what_is_wrong_is_refused() {
    let WithCash {
        sample:
            Sample {
                book,
                checking,
                travel,
                ..
            },
        wallet,
        ..
    } = with_cash();
    let call = |item: Value| code(add_call(&book, item, open()));
    let good = |extra: Value| {
        let mut item =
            json!({"account_id": wallet.to_string(), "date": "2026-10-20", "amount": "-1.00"});
        for (key, value) in extra.as_object().unwrap() {
            item[key] = value.clone();
        }
        item
    };
    assert_eq!(call(good(json!({}))), "prepared");
    // A bank account, an unknown account and a category as the account.
    assert_eq!(
        call(good(json!({"account_id": checking.to_string()}))),
        "ai-tools.not-cash-account"
    );
    assert_eq!(
        call(good(
            json!({"account_id": AccountId::generate().to_string()})
        )),
        "ai-tools.unknown-account"
    );
    assert_eq!(
        call(good(json!({"account_id": travel.to_string()}))),
        "ai-tools.unknown-account"
    );
    // A category in another currency or one that doesn't exist.
    assert_eq!(
        call(good(json!({"category_id": travel.to_string()}))),
        "ai-tools.other-currency"
    );
    assert_eq!(
        call(good(
            json!({"category_id": AccountId::generate().to_string()})
        )),
        "ai-tools.unknown-category"
    );
    // Amounts and days that aren't exact.
    for amount in ["0", "-1.005", "1e2", "-5,5", ""] {
        assert_eq!(
            call(good(json!({"amount": amount}))),
            "bad-argument amount",
            "{amount:?}"
        );
    }
    assert_eq!(
        call(good(json!({"date": "20.10.2026"}))),
        "bad-argument date"
    );
    // The account, the day and the amount are needed.
    for key in ["account_id", "date", "amount"] {
        let mut item = good(json!({}));
        item.as_object_mut().unwrap().remove(key);
        assert_eq!(call(item), format!("bad-argument {key}"));
    }
    // Too many at once.
    let many: Vec<Value> = (0..21).map(|_| good(json!({}))).collect();
    assert_eq!(
        code(super::propose(
            &book,
            &json!({"new_transactions": many}),
            open()
        )),
        "ai-tools.too-many-changes"
    );
}

#[test]
fn a_closed_cash_account_gets_nothing() {
    let WithCash {
        sample: Sample { mut book, .. },
        wallet,
        kiosk,
        unsorted,
    } = with_cash();
    book.remove_transaction(kiosk).unwrap();
    book.remove_transaction(unsorted).unwrap();
    book.close_account(wallet).expect("closed");
    assert_eq!(
        code(add_call(
            &book,
            json!({"account_id": wallet.to_string(), "date": "2026-10-20", "amount": "-1.00"}),
            open(),
        )),
        "ai-tools.unknown-account"
    );
}

#[test]
fn the_locks_apply_to_what_the_ai_writes() {
    let WithCash {
        sample: Sample { book, .. },
        wallet,
        ..
    } = with_cash();
    let item = |extra: Value| {
        let mut item =
            json!({"account_id": wallet.to_string(), "date": "2026-10-20", "amount": "-1.00"});
        for (key, value) in extra.as_object().unwrap() {
            item[key] = value.clone();
        }
        item
    };
    // The defaults lock the amount and the day, so the list isn't offered.
    assert_eq!(
        code(add_call(&book, item(json!({})), Permissions::all())),
        "ai-tools.not-allowed"
    );
    assert!(!adds_allowed(Permissions::all()));
    assert!(adds_allowed(open()));
    // With those two open, a locked payee, note or category can't be written.
    let unlocked = Permissions::all()
        .with_lock(Field::Amount, false)
        .with_lock(Field::Date, false);
    assert_eq!(
        code(add_call(&book, item(json!({"payee": "Kiosk"})), unlocked)),
        "ai-tools.field-locked"
    );
    assert_eq!(
        code(add_call(
            &book,
            item(json!({"note": "x"})),
            unlocked.with_lock(Field::Note, true)
        )),
        "ai-tools.field-locked"
    );
    assert_eq!(
        code(add_call(&book, item(json!({"note": "x"})), unlocked)),
        "prepared"
    );
    // A lock switched on after the review stops the set.
    let proposal = add_call(&book, item(json!({})), open()).expect("prepared");
    assert!(proposal.changes.check_allowed(open()).is_ok());
    assert!(proposal.changes.check_allowed(Permissions::all()).is_err());
    assert!(
        proposal
            .changes
            .check_allowed(open().with(Permission::NewTransactions, false))
            .is_err()
    );
}

#[test]
fn the_lists_are_offered_only_with_their_cells_and_their_unlocked_fields() {
    let spec = |allowed| propose_spec(allowed).map(|spec| spec.parameters);
    let only = |permission| {
        Field::ALL
            .iter()
            .fold(Permissions::NONE, |p, field| p.with_lock(*field, false))
            .with(permission, true)
    };
    let adds = spec(only(Permission::NewTransactions)).expect("offered");
    assert!(adds.contains("new_transactions") && !adds.contains("delete_transactions"));
    let removes = spec(only(Permission::DeleteTransactions)).expect("offered");
    assert!(removes.contains("delete_transactions") && !removes.contains("new_transactions"));
    // Locked payee and note are left out of what a model sees; a locked
    // amount leaves the whole list out.
    let locked_payee = only(Permission::NewTransactions).with_lock(Field::Payee, true);
    let text = spec(locked_payee).unwrap();
    assert!(text.contains("new_transactions"));
    let value: Value = serde_json::from_str(&text).unwrap();
    let properties = &value["properties"]["new_transactions"]["items"]["properties"];
    assert!(properties.get("payee").is_none());
    assert!(properties.get("note").is_some());
    let locked_amount = only(Permission::NewTransactions).with_lock(Field::Amount, true);
    assert!(spec(locked_amount).is_none_or(|text| !text.contains("new_transactions")));
}

#[test]
fn a_transaction_the_user_entered_in_a_cash_account_is_removed_and_undo_brings_it_back() {
    let WithCash {
        sample: Sample { mut book, .. },
        kiosk,
        unsorted,
        ..
    } = with_cash();
    let before = state(&book);
    for id in [kiosk, unsorted] {
        let proposal = delete_call(&book, id, open()).expect("prepared");
        let ProposedChange::DeleteTransaction(gone) = &proposal.changes.changes()[0] else {
            panic!("a removal");
        };
        assert_eq!(gone.account, "Wallet");
        assert_eq!(gone.transaction, id);
        proposal
            .changes
            .apply(&mut book, Confirmed::by_the_user())
            .expect("applied");
        assert!(matches!(
            book.transaction(id),
            Err(StoreError::UnknownTransaction(_))
        ));
    }
    assert_eq!(book.history().unwrap()[0].action, Action::ApplyAiChanges);
    book.undo().expect("undone").expect("a change");
    book.undo().expect("undone").expect("a change");
    let undone = state(&book);
    assert_eq!((&undone.0, &undone.1), (&before.0, &before.1));
}

#[test]
fn nothing_but_a_plain_hand_entered_cash_transaction_is_removed() {
    let WithCash {
        sample:
            Sample {
                mut book,
                bought: bank_purchase,
                transfer,
                split,
                groceries,
                ..
            },
        wallet,
        ..
    } = with_cash();
    // A purchase in the bank account, a transfer and a split purchase.
    for id in [bank_purchase, transfer, split] {
        assert_eq!(
            code(delete_call(&book, id, open())),
            "ai-tools.not-deletable"
        );
    }
    // A move from the wallet to the savings account is a transfer too.
    let savings = book
        .all_accounts()
        .unwrap()
        .into_iter()
        .find(|account| account.name == "Savings")
        .unwrap()
        .id;
    let moved = bought(
        &mut book,
        "To savings",
        vec![Split::new(wallet, eur(-500)), Split::new(savings, eur(500))],
    );
    assert_eq!(
        code(delete_call(&book, moved, open())),
        "ai-tools.not-deletable"
    );
    // A cash payment split over two categories.
    let food = book
        .all_accounts()
        .unwrap()
        .into_iter()
        .find(|account| account.name == "Food")
        .unwrap()
        .id;
    let several = bought(
        &mut book,
        "Two things",
        vec![
            Split::new(wallet, eur(-300)),
            Split::new(groceries, eur(100)),
            Split::new(food, eur(200)),
        ],
    );
    assert_eq!(
        code(delete_call(&book, several, open())),
        "ai-tools.not-deletable"
    );
    // An ID the book doesn't have.
    assert_eq!(
        code(delete_call(&book, TransactionId::generate(), open())),
        "ai-tools.unknown-transaction"
    );
    // Without the cell it's refused, however the set came.
    assert_eq!(
        code(delete_call(&book, bank_purchase, Permissions::defaults())),
        "ai-tools.not-allowed"
    );
}

#[test]
fn a_removal_is_out_of_date_when_the_entry_changed_in_between() {
    let WithCash {
        sample: Sample { mut book, .. },
        kiosk,
        ..
    } = with_cash();
    let removal = delete_call(&book, kiosk, open()).expect("prepared");
    let edit = edit(
        &book,
        &json!({"transaction_id": kiosk.to_string(), "note": "changed"}),
    )
    .expect("prepared");
    edit.changes
        .apply(&mut book, Confirmed::by_the_user())
        .expect("applied");
    let before = state(&book);
    assert!(matches!(
        removal.changes.apply(&mut book, Confirmed::by_the_user()),
        Err(ChangeError::OutOfDate)
    ));
    assert_eq!(state(&book), before);
    // Removed by the user meanwhile.
    let second = delete_call(&book, kiosk, open()).expect("prepared");
    book.remove_transaction(kiosk).unwrap();
    assert!(matches!(
        second.changes.apply(&mut book, Confirmed::by_the_user()),
        Err(ChangeError::OutOfDate)
    ));
}

#[test]
fn the_same_transaction_cannot_be_removed_and_changed_in_one_set() {
    let WithCash {
        sample: Sample { book, .. },
        kiosk,
        ..
    } = with_cash();
    let id = kiosk.to_string();
    assert_eq!(
        code(super::propose(
            &book,
            &json!({
                "delete_transactions": [{"transaction_id": id}],
                "edit_transactions": [{"transaction_id": id, "note": "x"}],
            }),
            open(),
        )),
        "ai-tools.not-changeable"
    );
}

#[test]
fn the_money_flow_is_proposed_like_any_chart_and_reads_back_as_a_component() {
    let Sample { book, .. } = sample();
    // `auto` and the named way both give the money flow (US7, D-773).
    for chart in ["auto", "chart.flow"] {
        let proposal = propose(
            &book,
            &json!({"new_views": [{
                "title": "Where my money went",
                "dataset": "money_flow",
                "chart": chart,
                "period": "this-year"
            }]}),
        )
        .expect("prepared");
        let ProposedChange::NewView(new) = &proposal.changes.changes()[0] else {
            panic!("a chart");
        };
        assert_eq!(
            (new.type_id(), new.dataset_id()),
            ("chart.flow", "money_flow")
        );
        let component = Component::from_json(&new.component_json()).expect("a component");
        assert_eq!(component.kind().id(), "chart.flow");
    }
    // A way that is not the flow's is refused for this data.
    assert!(
        propose(
            &book,
            &json!({"new_views": [{
                "title": "T", "dataset": "money_flow", "chart": "chart.pie"
            }]}),
        )
        .is_err()
    );
}

#[test]
fn a_chart_is_chosen_from_lists_checked_and_saved_only_when_confirmed() {
    use kassensturz_core::ViewKind;
    let Sample { mut book, .. } = sample();
    let proposal = propose(
        &book,
        &json!({"new_views": [{
            "title": " Where the money goes ",
            "dataset": "spending_by_category",
            "chart": "auto",
            "period": "this-year"
        }]}),
    )
    .expect("prepared");
    let ProposedChange::NewView(new) = &proposal.changes.changes()[0] else {
        panic!("a chart");
    };
    // `auto` for money by category is a pie.
    assert_eq!(
        (
            new.title.as_str(),
            new.type_id(),
            new.dataset_id(),
            new.period.as_str()
        ),
        (
            "Where the money goes",
            "chart.pie",
            "spending_by_category",
            "this-year"
        )
    );
    // The preview reads the component the way a hand-made one is read.
    let component = Component::from_json(&new.component_json()).expect("a component");
    assert_eq!(component.kind().id(), "chart.pie");
    assert!(
        proposal
            .changes
            .summary()
            .contains("new chart \"Where the money goes\"")
    );
    assert!(book.views(Some(ViewKind::View)).expect("views").is_empty());

    proposal
        .changes
        .apply(&mut book, Confirmed::by_the_user())
        .expect("applied");
    let saved = book.views(Some(ViewKind::View)).expect("views");
    assert_eq!(saved.len(), 1);
    assert_eq!(saved[0].name, "Where the money goes");
    assert_eq!(
        book.history().expect("history")[0].action,
        Action::ApplyAiChanges
    );
    book.undo().expect("undone");
    assert!(book.views(Some(ViewKind::View)).expect("views").is_empty());
}

#[test]
fn a_chart_that_does_not_fit_its_dataset_or_names_a_taken_title_is_refused() {
    let Sample { mut book, .. } = sample();
    let view = |extra: Value| {
        let mut view = json!({
            "title": "Months",
            "dataset": "income_expense_by_month",
            "chart": "chart.line"
        });
        view.as_object_mut()
            .expect("object")
            .extend(extra.as_object().expect("object").clone());
        json!({"new_views": [view]})
    };
    assert_eq!(code(propose(&book, &view(json!({})))), "prepared");
    for (extra, expected) in [
        (json!({"chart": "chart.pie"}), "bad-argument chart"),
        (json!({"chart": "chart.nothing"}), "bad-argument chart"),
        (json!({"dataset": "everything"}), "bad-argument dataset"),
        // The AI sees no groups and no hide list in M6b (D-291).
        (
            json!({"dataset": "category_over_time"}),
            "bad-argument dataset",
        ),
        (
            json!({"dataset": "spending_by_category", "chart": "chart.pie", "grouping": "groups"}),
            "bad-argument grouping",
        ),
        (json!({"grouping": "category"}), "bad-argument grouping"),
        (json!({"measure": "net"}), "bad-argument measure"),
        (json!({"period": "last-century"}), "bad-argument period"),
        (json!({"title": ""}), "bad-argument title"),
        (json!({"title": "two\nlines"}), "bad-argument title"),
        (json!({"title": "x".repeat(201)}), "bad-argument title"),
        (json!({"unit": "euro"}), "unknown-field new_views"),
    ] {
        assert_eq!(
            code(propose(&book, &view(extra.clone()))),
            expected,
            "{extra}"
        );
    }
    // A key figure takes a measure; a line chart doesn't.
    assert_eq!(
        code(propose(
            &book,
            &view(json!({"chart": "kpi.card", "measure": "net", "compare": "previous_period"}))
        )),
        "prepared"
    );
    // Two charts of one title in one set, and a title the book has.
    let twice = json!({"new_views": [
        {"title": "A", "dataset": "income_expense_by_month", "chart": "auto"},
        {"title": "a", "dataset": "income_expense_by_month", "chart": "auto"}
    ]});
    assert_eq!(code(propose(&book, &twice)), "ai-tools.name-taken");
    propose(&book, &view(json!({})))
        .expect("prepared")
        .changes
        .apply(&mut book, Confirmed::by_the_user())
        .expect("applied");
    assert_eq!(
        code(propose(&book, &view(json!({"title": "MONTHS"})))),
        "ai-tools.name-taken"
    );
    // At most three at a time.
    let many = json!({"new_views": (0..4).map(|n| json!({
        "title": format!("Chart {n}"), "dataset": "spending_by_category", "chart": "auto"
    })).collect::<Vec<_>>()});
    assert_eq!(code(propose(&book, &many)), "ai-tools.too-many-changes");
}

#[test]
fn a_chart_needs_its_own_cell_of_the_grid_and_propose_changes_has_no_list_for_it() {
    let Sample { book, .. } = sample();
    let call = json!({"new_views": [
        {"title": "Months", "dataset": "income_expense_by_month", "chart": "auto"}
    ]});
    let without = Permissions::all().with(Permission::NewViews, false);
    assert!(matches!(
        super::prepare(&book, &call, without),
        Err(ToolError::NotAllowed {
            argument: "new_views"
        })
    ));
    let proposal = super::prepare(&book, &call, Permissions::all()).expect("prepared");
    assert!(proposal.changes.check_allowed(Permissions::all()).is_ok());
    assert!(matches!(
        proposal.changes.check_allowed(without),
        Err(ChangeError::NotAllowed)
    ));
    // A model's call of propose_changes can't name the list: charts have
    // their own function since M6c.8 (D-352).
    assert!(matches!(
        super::propose(&book, &call, Permissions::all()),
        Err(ToolError::UnknownArgument {
            argument: Some("new_views"),
            ..
        })
    ));
    let schema: Value = serde_json::from_str(PROPOSE_CHANGES.parameters).expect("JSON");
    assert!(schema["properties"].get("new_views").is_none());
    // Only this cell: the AI may propose a chart and nothing else, so it is
    // offered propose_view and not propose_changes.
    let only = Permissions::NONE.with(Permission::NewViews, true);
    assert!(propose_spec(only).is_none());
    assert!(propose_view_spec(only).is_some());
    // Changing a saved chart is offered through it too (D-681): only with
    // neither cell is there no propose_view.
    assert!(propose_view_spec(without).is_some());
    assert!(propose_view_spec(without.with(Permission::EditViews, false)).is_none());
    let all = propose_spec(Permissions::all()).expect("spec");
    assert!(!all.parameters.contains("new_views"));
    assert!(all.description.contains("propose_view"));
    assert!(
        !propose_spec(without.with(Permission::EditViews, false))
            .expect("spec")
            .description
            .contains("propose_view")
    );
}

/// A set with a change of every kind the user may edit (D-293): a new
/// category, a Rule booking to it, a transaction sorted into it and a chart.
fn set_to_edit(sample: &Sample) -> ChangeSet {
    propose(
        &sample.book,
        &json!({
            "new_categories": [{"key": "pets", "name": "Pets", "parent_id": sample.food.to_string()}],
            "new_rules": [{
                "name": "Pet shop",
                "conditions": [{"field": "payee", "test": "contains", "text": "pet"}],
                "new_category": "pets",
            }],
            "categorize": [{"transaction_id": sample.unsorted.to_string(), "new_category": "pets"}],
            "new_views": [{
                "title": "Net this month",
                "dataset": "income_expense_by_month",
                "chart": "kpi.card",
                "measure": "net",
            }],
        }),
    )
    .expect("prepared")
    .changes
}

fn slot(text: &str) -> Slot {
    Slot::parse(text).expect("a slot")
}

fn edit_code(result: Result<ChangeSet, EditError>) -> String {
    match result {
        Ok(_) => "kept".into(),
        Err(error) => error.report().code.into(),
    }
}

#[test]
fn slots_name_each_change_by_its_place_in_the_call() {
    let sample = sample();
    let set = set_to_edit(&sample);
    let slots: Vec<String> = set.slots().iter().map(ToString::to_string).collect();
    assert_eq!(
        slots,
        [
            "new_categories/0",
            "new_rules/0",
            "categorize/0",
            "new_views/0"
        ]
    );
    for (slot, change) in set.slots().iter().zip(set.changes()) {
        assert_eq!(Slot::parse(&slot.to_string()), Some(*slot));
        assert_eq!(
            slot.to_string().split('/').next(),
            Some(edits::list_of(change))
        );
    }
    assert_eq!(slot("new_rules/0").editable().len(), 5);
    assert!(slot("edit_rules/3").editable().is_empty(), "only left out");
    for bad in ["", "new_rules", "new_rules/x", "rules/0", "new_rules/-1"] {
        assert_eq!(Slot::parse(bad), None, "{bad}");
    }
    let keys: Vec<&str> = set.new_categories().map(|(key, _)| key).collect();
    assert_eq!(keys, ["pets"]);
}

#[test]
fn an_edited_set_is_applied_as_the_ai_change_the_user_corrected_and_one_undo_takes_back() {
    let sample = sample();
    let Sample {
        food,
        groceries,
        unsorted,
        ..
    } = sample;
    let set = set_to_edit(&sample);
    let mut book = sample.book;
    let before = state(&book);
    let all = Permissions::all();
    let set = set
        .edit(
            &book,
            slot("new_categories/0"),
            &json!({"name": " Animals ", "parent_id": null}),
            all,
        )
        .expect("renamed and moved to the top");
    let set = set
        .edit(
            &book,
            slot("new_rules/0"),
            &json!({
                "name": "Vet",
                "match": "any",
                "conditions": [
                    {"field": "other_party_name", "test": "starts_with", "text": "Vet"},
                    {"money_out": true},
                ],
                "category_id": groceries.to_string(),
            }),
            all,
        )
        .expect("the Rule edited");
    let set = set
        .edit(
            &book,
            slot("categorize/0"),
            &json!({"category_id": food.to_string()}),
            all,
        )
        .expect("another category");
    let set = set
        .edit(
            &book,
            slot("new_views/0"),
            &json!({"title": "Spending", "chart": "chart.line", "period": "this-year"}),
            all,
        )
        .expect("another chart");
    assert_eq!(state(&book), before, "editing changes nothing");
    assert!(set.slots().iter().all(|slot| set.edited(*slot)));
    assert_eq!(
        set.item(slot("new_views/0"))
            .and_then(|item| item.get("measure")),
        None,
        "a line chart takes no key figure"
    );

    let changes = set.changes();
    let ProposedChange::NewCategory(animals) = &changes[0] else {
        panic!("the new category first: {changes:?}");
    };
    assert_eq!(
        (animals.path.clone(), animals.parent),
        (vec!["Animals".to_owned()], None)
    );
    let ProposedChange::NewRule(rule) = &changes[1] else {
        panic!("then the Rule");
    };
    assert_eq!(rule.rule.name, "Vet");
    assert_eq!(rule.rule.match_mode, MatchMode::Any);
    assert_eq!(rule.rule.conditions.len(), 2);
    assert_eq!(
        rule.category.as_deref(),
        Some(&["Food".to_owned(), "Groceries".to_owned()][..])
    );
    let ProposedChange::Categorize(sorted) = &changes[2] else {
        panic!("then the transaction");
    };
    assert_eq!(sorted.after, ["Food"]);
    let ProposedChange::NewView(chart) = &changes[3] else {
        panic!("then the chart");
    };
    assert_eq!(
        (chart.title.as_str(), chart.type_id(), chart.period.as_str()),
        ("Spending", "chart.line", "this-year")
    );
    let animals_id = animals.id;

    set.check_allowed(all).expect("still allowed");
    set.apply(&mut book, Confirmed::by_the_user())
        .expect("applied");
    let history = book.history().expect("history");
    assert_eq!(history.len(), before.3 + 1, "one change in the history");
    assert_eq!(history[0].action, Action::ApplyAiChanges, "still the AI's");
    assert_eq!(book.account(animals_id).expect("added").parent, None);
    assert_eq!(
        book.transaction(unsorted).expect("there").splits()[1].account,
        Some(food)
    );
    assert_eq!(
        book.rules()
            .expect("rules")
            .last()
            .expect("a Rule")
            .rule
            .name,
        "Vet"
    );

    book.undo().expect("undone");
    let after = state(&book);
    assert_eq!((after.0, after.1, after.2), (before.0, before.1, before.2));
}

#[test]
fn an_edit_the_checks_refuse_is_not_kept() {
    let sample = sample();
    let set = set_to_edit(&sample);
    let book = &sample.book;
    let unknown = "00000000-0000-4000-8000-000000000000";
    let cases = [
        (
            "new_categories/0",
            json!({"name": ""}),
            "ai-changes.edit-text",
        ),
        (
            "new_categories/0",
            json!({"name": "x".repeat(101)}),
            "ai-changes.edit-text",
        ),
        (
            "new_categories/0",
            json!({"name": "two\nlines"}),
            "ai-changes.edit-text",
        ),
        (
            "new_categories/0",
            json!({"name": "a\u{202e}b"}),
            "ai-changes.edit-text",
        ),
        (
            "new_categories/0",
            json!({"name": "groceries"}),
            "ai-changes.edit-name-taken",
        ),
        // An income category can't hold a spending one.
        (
            "new_categories/0",
            json!({"parent_id": sample.salary.to_string()}),
            "ai-changes.edit-refused",
        ),
        // In dollars, so the euro transaction can't be sorted into it.
        (
            "new_categories/0",
            json!({"parent_id": sample.travel.to_string()}),
            "ai-changes.edit-refused",
        ),
        (
            "new_categories/0",
            json!({"parent_id": unknown}),
            "ai-changes.edit-refused",
        ),
        (
            "new_categories/0",
            json!({"income": true}),
            "ai-changes.not-editable",
        ),
        (
            "new_categories/0",
            json!({"key": "dogs"}),
            "ai-changes.not-editable",
        ),
        ("new_categories/0", json!({}), "ai-changes.not-editable"),
        (
            "new_categories/0",
            json!("Animals"),
            "ai-changes.not-editable",
        ),
        ("new_rules/0", json!({"name": " "}), "ai-changes.edit-text"),
        (
            "new_rules/0",
            json!({"match": "some"}),
            "ai-changes.edit-refused",
        ),
        (
            "new_rules/0",
            json!({"conditions": []}),
            "ai-changes.edit-refused",
        ),
        (
            "new_rules/0",
            json!({"conditions": [{"field": "iban", "test": "equals", "text": "x"}]}),
            "ai-changes.edit-refused",
        ),
        (
            "new_rules/0",
            json!({"conditions": [{"field": "payee", "test": "matches", "text": "x"}]}),
            "ai-changes.edit-refused",
        ),
        (
            "new_rules/0",
            json!({"conditions": [{"field": "payee", "test": "equals", "text": ""}]}),
            "ai-changes.edit-text",
        ),
        (
            "new_rules/0",
            json!({"conditions": [{"money_in": true, "money_out": true}]}),
            "ai-changes.edit-refused",
        ),
        (
            "new_rules/0",
            json!({"category_id": unknown}),
            "ai-changes.edit-refused",
        ),
        (
            "new_rules/0",
            json!({"new_category": "dogs"}),
            "ai-changes.edit-in-use",
        ),
        (
            "new_rules/0",
            json!({"payee": "Vet"}),
            "ai-changes.not-editable",
        ),
        (
            "categorize/0",
            json!({"category_id": sample.travel.to_string()}),
            "ai-changes.edit-refused",
        ),
        (
            "categorize/0",
            json!({"transaction_id": sample.bought.to_string()}),
            "ai-changes.not-editable",
        ),
        ("new_views/0", json!({"title": ""}), "ai-changes.edit-text"),
        (
            "new_views/0",
            json!({"period": "last-century"}),
            "ai-changes.edit-refused",
        ),
        (
            "new_views/0",
            json!({"chart": "chart.sankey"}),
            "ai-changes.edit-refused",
        ),
        (
            "new_views/0",
            json!({"dataset": "spending_by_category"}),
            "ai-changes.not-editable",
        ),
        (
            "edit_rules/0",
            json!({"name": "Vet"}),
            "ai-changes.not-editable",
        ),
    ];
    for (place, fields, expected) in cases {
        assert_eq!(
            edit_code(set.edit(book, slot(place), &fields, Permissions::all())),
            expected,
            "{place} {fields}"
        );
    }
    // The kind of change the user turned off since.
    let no_rules = Permissions::all().with(Permission::NewRules, false);
    assert_eq!(
        edit_code(set.edit(book, slot("new_rules/0"), &json!({"name": "Vet"}), no_rules)),
        "ai-changes.not-allowed"
    );
    // A Rule and a transaction use the new category.
    assert_eq!(
        edit_code(set.leave_out(book, slot("new_categories/0"), Permissions::all())),
        "ai-changes.edit-in-use"
    );
    assert_eq!(
        edit_code(set.leave_out(book, slot("new_rules/1"), Permissions::all())),
        "ai-changes.not-editable"
    );
    assert!(
        set.slots().iter().all(|slot| !set.edited(*slot)),
        "the set is as it was"
    );
}

#[test]
fn a_change_can_be_left_out_and_brought_back_as_the_ai_prepared_it() {
    let sample = sample();
    let set = set_to_edit(&sample);
    let book = &sample.book;
    let all = Permissions::all();
    let without = set
        .leave_out(book, slot("categorize/0"), all)
        .expect("left out");
    assert_eq!(without.changes().len(), 3);
    assert_eq!(without.item(slot("categorize/0")), None);
    let left: Vec<(String, bool)> = without
        .left_out()
        .map(|(slot, change)| {
            (
                slot.to_string(),
                matches!(change, ProposedChange::Categorize(_)),
            )
        })
        .collect();
    assert_eq!(left, [("categorize/0".to_owned(), true)]);
    assert_eq!(
        edit_code(without.edit(
            book,
            slot("categorize/0"),
            &json!({"category_id": sample.food.to_string()}),
            all
        )),
        "ai-changes.not-editable",
        "a change left out is brought back first"
    );
    let back = without
        .back_to_ai(book, slot("categorize/0"), all)
        .expect("back");
    assert_eq!(back.summary(), set.summary());
    assert_eq!(back.left_out().count(), 0);
    assert!(!set.corrected() && without.corrected() && !back.corrected());

    // An edit back to what the AI wrote is no edit.
    let renamed = set
        .edit(book, slot("new_rules/0"), &json!({"name": "Vet"}), all)
        .expect("renamed");
    assert!(renamed.edited(slot("new_rules/0")));
    let same = renamed
        .edit(book, slot("new_rules/0"), &json!({"name": "Pet shop"}), all)
        .expect("named back");
    assert!(!same.edited(slot("new_rules/0")));
    let undone = renamed
        .back_to_ai(book, slot("new_rules/0"), all)
        .expect("back");
    assert_eq!(undone.summary(), set.summary());
    assert_eq!(
        edit_code(set.back_to_ai(book, slot("new_rules/0"), all)),
        "ai-changes.not-editable",
        "nothing to go back from"
    );

    // Leaving the users of the new category out first lets it go too.
    let mut rest = set.clone();
    for place in [
        "new_rules/0",
        "categorize/0",
        "new_categories/0",
        "new_views/0",
    ] {
        rest = rest.leave_out(book, slot(place), all).expect("left out");
    }
    assert!(rest.changes().is_empty());
    let mut book = sample.book;
    let before = state(&book);
    rest.apply(&mut book, Confirmed::by_the_user())
        .expect("nothing to make");
    assert_eq!(state(&book), before, "no entry in the history either");
}

#[test]
fn edit_transaction_review_card_edits_respect_locks_validation_and_back_to_ai() {
    let mut sample = sample();
    let all_unlocked = Field::ALL
        .into_iter()
        .fold(Permissions::all(), |p, field| p.with_lock(field, false));
    let id = sample.unsorted;
    let proposal = super::prepare(
        &sample.book,
        &json!({
            "edit_transactions": [{
                "transaction_id": id.to_string(),
                "payee": "Fresh Bakery",
                "note": "Morning bread",
            }]
        }),
        all_unlocked,
    )
    .expect("prepared");
    let set = proposal.changes;

    // Field-lock filtering on Slot::editable_under:
    assert_eq!(
        slot("edit_transactions/0").editable_under(all_unlocked),
        ["payee", "note"]
    );
    let payee_locked = all_unlocked.with_lock(Field::Payee, true);
    assert_eq!(
        slot("edit_transactions/0").editable_under(payee_locked),
        ["note"]
    );
    let both_locked = payee_locked.with_lock(Field::Note, true);
    assert!(
        slot("edit_transactions/0")
            .editable_under(both_locked)
            .is_empty()
    );

    // Inline editing both payee and note works, marks the slot edited, and
    // validates through the same rules (line breaks, hidden chars, length).
    let edited = set
        .edit(
            &sample.book,
            slot("edit_transactions/0"),
            &json!({"payee": "  Corner Bakery  ", "note": "Ref 42 · Sourdough"}),
            all_unlocked,
        )
        .expect("edited");
    assert!(edited.edited(slot("edit_transactions/0")));
    let ProposedChange::EditTransaction(change) = &edited.changes()[0] else {
        panic!("editTransaction");
    };
    assert_eq!(change.note(), None);
    assert!(
        change.edits.iter().any(|e| e.field == Field::Payee
            && e.after == FieldValue::Text(Some("Corner Bakery".into())))
    );
    assert!(change.edits.iter().any(|e| e.field == Field::Note
        && e.after == FieldValue::Text(Some("Ref 42 · Sourdough".into()))));

    // Invalid texts map to ai-changes.edit-text; non-editable fields map to
    // ai-changes.not-editable; locked fields map to ai-changes.not-allowed.
    assert_eq!(
        edit_code(edited.edit(
            &sample.book,
            slot("edit_transactions/0"),
            &json!({"note": "line1\nline2"}),
            all_unlocked,
        )),
        "ai-changes.edit-text"
    );
    assert_eq!(
        edit_code(edited.edit(
            &sample.book,
            slot("edit_transactions/0"),
            &json!({"payee": "a\u{202e}b"}),
            all_unlocked,
        )),
        "ai-changes.edit-text"
    );
    assert_eq!(
        edit_code(edited.edit(
            &sample.book,
            slot("edit_transactions/0"),
            &json!({"note": "x".repeat(513)}),
            all_unlocked,
        )),
        "ai-changes.edit-text"
    );
    assert_eq!(
        edit_code(edited.edit(
            &sample.book,
            slot("edit_transactions/0"),
            &json!({"date": "2026-10-01"}),
            all_unlocked,
        )),
        "ai-changes.not-editable"
    );
    assert_eq!(
        edit_code(set.edit(
            &sample.book,
            slot("edit_transactions/0"),
            &json!({"payee": "Blocked"}),
            payee_locked,
        )),
        "ai-changes.not-allowed"
    );
    assert_eq!(
        edit_code(set.edit(
            &sample.book,
            slot("edit_transactions/0"),
            &json!({"payee": null}),
            payee_locked,
        )),
        "ai-changes.not-allowed"
    );

    // Removing one field with null keeps the other edit intact.
    let note_only = edited
        .edit(
            &sample.book,
            slot("edit_transactions/0"),
            &json!({"payee": null, "note": "Ref 42 · Sourdough"}),
            all_unlocked,
        )
        .expect("note-only edit");
    let ProposedChange::EditTransaction(note_change) = &note_only.changes()[0] else {
        panic!("editTransaction");
    };
    assert_eq!(note_change.edits.len(), 1);
    assert_eq!(note_change.edits[0].field, Field::Note);

    // Back to the AI's version restores the original proposal cleanly.
    let restored = note_only
        .back_to_ai(&sample.book, slot("edit_transactions/0"), all_unlocked)
        .expect("restored");
    assert!(!restored.edited(slot("edit_transactions/0")));
    assert_eq!(restored.summary(), set.summary());

    // Applying the edited version updates the book and one Undo takes it back.
    edited
        .apply(&mut sample.book, Confirmed::by_the_user())
        .expect("applied");
    let after = sample.book.transaction(id).expect("still there");
    assert_eq!(after.payee(), Some("Corner Bakery"));
    assert_eq!(after.note(), Some("Ref 42 · Sourdough"));
    sample.book.undo().expect("undone");
    let undone = sample.book.transaction(id).expect("still there");
    assert_eq!(undone.note(), None);
}

#[test]
fn edit_transactions_note_schema_guides_preserving_existing_note() {
    let schema: Value = serde_json::from_str(PROPOSE_CHANGES.parameters).expect("valid schema");
    let desc =
        schema["properties"]["edit_transactions"]["items"]["properties"]["note"]["description"]
            .as_str()
            .expect("note description");
    assert!(
        desc.contains("Preserve") && desc.contains("append"),
        "expected preserve/append guidance in edit_transactions.note: {desc}"
    );
}

mod custom_charts;
mod id_names;
mod joins;
mod races;
mod rule_batches;
mod rule_conditions;
mod rule_tags;
mod rule_tools;
mod saved_views;
mod shape_hints;
mod sort_rules;
mod tool_review;
mod view_call;
mod view_columns;
mod view_daily;

// A bank's amount keeps its figure, and the AI is told why (M6-B215).
#[test]
fn an_amount_the_bank_delivered_is_refused_with_its_reason() {
    let Sample {
        mut book,
        checking,
        groceries,
        ..
    } = sample();
    let mut paid = Split::new(checking, eur(-3_980));
    paid.imported = Some(kassensturz_core::ImportedDetails::default());
    let fuel = bought(
        &mut book,
        "Fuel Station",
        vec![paid, Split::new(groceries, eur(3_980))],
    );
    let refused = edit(
        &book,
        &json!({"transaction_id": fuel.to_string(), "amount": "-40.00"}),
    )
    .expect_err("refused")
    .model_report();
    assert_eq!(refused.code, "ai-tools.not-editable");
    assert!(
        refused
            .params
            .contains(&("reason", ErrorParam::Keyword("bank-delivered"))),
        "{:?}",
        refused.params
    );
}

#[test]
fn a_transaction_the_user_locked_is_left_out_of_every_change() {
    // #1518, D-1018: the user locked an entry sorted by hand.
    let Sample {
        mut book,
        food,
        bought,
        unsorted,
        ..
    } = sample();
    let today = Date::constant(2026, 11, 30);
    let categorize = |id: TransactionId| json!({"categorize": [{"transaction_id": id.to_string(), "category_id": food.to_string()}]});
    // Prepared while it was not locked yet.
    let before_lock = propose(&book, &categorize(unsorted)).expect("prepared");
    book.set_transaction_locked(bought, true).expect("locked");
    book.set_transaction_locked(unsorted, true).expect("locked");

    let refused = propose(&book, &categorize(bought)).map(|_| ());
    assert_eq!(
        code(propose(&book, &categorize(bought))),
        "ai-tools.transaction-locked"
    );
    let Err(error @ ToolError::TransactionLocked { transaction }) = refused else {
        panic!("{refused:?}");
    };
    assert_eq!(transaction, bought);
    // B-475, D-1020: the model is told it is the user's deliberate exception.
    assert_eq!(error.hint(), Some(crate::error::TRANSACTION_LOCKED_HINT));
    let note = json!({"edit_transactions": [{"transaction_id": bought.to_string(), "note": "x"}]});
    assert_eq!(code(propose(&book, &note)), "ai-tools.transaction-locked");
    let mixed = json!({
        "new_categories": [{"key": "gifts", "name": "Gifts"}],
        "edit_transactions": [{"transaction_id": bought.to_string(), "note": "x"}],
    });
    assert_eq!(code(propose(&book, &mixed)), "ai-tools.transaction-locked");

    // A set prepared before the lock is out of date, and changes nothing.
    let before = book.transaction(unsorted).expect("read");
    let error = before_lock
        .changes
        .apply(&mut book, Confirmed::by_the_user())
        .expect_err("refused");
    assert!(matches!(error, ChangeError::OutOfDate), "{error:?}");
    assert_eq!(book.transaction(unsorted).expect("read"), before);

    // A search says which entries the user locked, and once what that
    // means (B-475, D-1020).
    let found = crate::call(&book, "search_transactions", &json!({}), today).expect("found");
    let rows = found.value["rows"].as_array().expect("rows");
    assert!(!rows.is_empty());
    for row in rows {
        let id = row["transaction_id"].as_str().expect("an ID");
        let locked = id == bought.to_string() || id == unsorted.to_string();
        assert_eq!(
            row.get("locked_by_user") == Some(&json!(true)),
            locked,
            "{row}"
        );
        if !locked {
            assert!(row.get("locked_by_user").is_none());
        }
        assert!(row.get("locked").is_none(), "{row}");
    }
    assert_eq!(
        found.value["locked_by_user_note"],
        json!(crate::read::LOCKED_BY_USER_NOTE)
    );

    // Unlocked, it may be changed again, and a search without locked rows
    // carries no note.
    book.set_transaction_locked(unsorted, false)
        .expect("unlocked");
    book.set_transaction_locked(bought, false)
        .expect("unlocked");
    let found = crate::call(&book, "search_transactions", &json!({}), today).expect("found");
    assert!(
        found.value.get("locked_by_user_note").is_none(),
        "{}",
        found.value
    );
    propose(&book, &categorize(unsorted))
        .expect("prepared")
        .changes
        .apply(&mut book, Confirmed::by_the_user())
        .expect("applied");
}
