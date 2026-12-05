// SPDX-FileCopyrightText: 2026 KassenSturz contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Saved formulas follow the categories and groups they name (D-1021), and
//! a full path from the top names exactly that category (B-476, D-1022):
//! renames, moves, a new category of the same name and a renamed group,
//! each through a real book and saved documents read back from the store,
//! and undo taking the change and the rewritten formulas back together.

use kassensturz_core::{AccountId, AccountKind, GroupKind, GroupMember, ViewId};
use kassensturz_store::{Action, Book};

use super::tests::{EUR, account, autumn, sample};
use super::*;

/// A saved number card showing `formula`.
fn card(book: &mut Book, title: &str, formula: &str) -> ViewId {
    let mut component = Component::new(ComponentType::KpiCard, "income_expense_by_month").unwrap();
    component
        .set("measure", Setting::Word(FORMULA_MEASURE.into()))
        .unwrap();
    component
        .set("formula", Setting::Text(formula.into()))
        .unwrap();
    book.add_view(&Document::view(title, None, component).to_json())
        .unwrap()
}

/// A saved pie whose first column has `members` and whose second is
/// `formula`.
fn pie(book: &mut Book, title: &str, members: &[AccountId], formula: &str) -> ViewId {
    let mut component = Component::new(ComponentType::ChartPie, "spending_by_category").unwrap();
    component
        .set(
            "columns",
            Setting::Columns(vec![
                ColumnSetting {
                    name: "Fixed".into(),
                    members: members.iter().map(ToString::to_string).collect(),
                    formula: String::new(),
                },
                ColumnSetting {
                    name: "Left over".into(),
                    members: Vec::new(),
                    formula: formula.into(),
                },
            ]),
        )
        .unwrap();
    book.add_view(&Document::view(title, None, component).to_json())
        .unwrap()
}

/// The formulas of a saved document as the store gives it back.
fn formulas(book: &Book, id: ViewId) -> Vec<String> {
    let document = Document::read(&book.view(id).unwrap().document).unwrap();
    let Item::Component(component) = &document.entries[0].item else {
        panic!("a component");
    };
    let mut found = Vec::new();
    for (_, setting) in component.settings() {
        match setting {
            Setting::Text(text) if text.starts_with('=') || text.contains('\'') => {
                found.push(text.clone());
            }
            Setting::Columns(list) => found.extend(
                list.iter()
                    .filter(|column| !column.formula.is_empty())
                    .map(|column| column.formula.clone()),
            ),
            _ => {}
        }
    }
    found
}

/// What `text` names in `book` now, or the error code.
fn names(book: &Book, text: &str) -> Result<Vec<Vec<String>>, String> {
    let source = Source::read(book, autumn()).unwrap();
    Formula::parse(text)
        .and_then(|formula| formula.evaluate(&source, autumn(), &Filter::default(), EUR))
        .map(|result| {
            result
                .counted
                .into_iter()
                .map(|counted| counted.path)
                .collect()
        })
        .map_err(|error| kassensturz_core::Report::report(&error).code.to_owned())
}

#[test]
fn a_full_path_from_the_top_names_exactly_that_category() {
    let mut sample = sample();
    let child = account(
        &mut sample.book,
        "Salary",
        AccountKind::Income,
        EUR,
        Some(sample.salary),
    );
    let book = &sample.book;
    // The top-level one and its namesake inside it (B-476).
    assert_eq!(
        names(book, "='Salary'"),
        Ok(vec![vec!["Salary".to_owned()]])
    );
    assert_eq!(names(book, "=Salary"), Ok(vec![vec!["Salary".to_owned()]]));
    assert_eq!(
        names(book, "=Income.Salary"),
        Ok(vec![vec!["Salary".to_owned()]])
    );
    assert_eq!(
        names(book, "='Salary > Salary'"),
        Ok(vec![vec!["Salary".to_owned(), "Salary".to_owned()]])
    );
    // Both can be offered while typing, each written to read back as itself.
    let source = Source::read(book, autumn()).unwrap();
    let known = Formula::known_names(&source);
    let written = |id: AccountId| {
        let entry = book.categories().unwrap();
        let path = &entry.iter().find(|e| e.category.id == id).unwrap().path;
        known
            .iter()
            .find(|name| &name.path == path)
            .map(|name| name.written.clone())
    };
    assert_eq!(written(sample.salary).as_deref(), Some("Salary"));
    assert_eq!(written(child).as_deref(), Some("'Salary > Salary'"));
    // Two that only end alike are still refused, never guessed (T-42).
    let mut sample = super::tests::sample();
    account(
        &mut sample.book,
        "Groceries",
        AccountKind::Expense,
        EUR,
        Some(sample.rent),
    );
    assert_eq!(
        names(&sample.book, "=Groceries"),
        Err("report.formula-ambiguous-name".to_owned())
    );
}

#[test]
fn renamed_categories_are_written_anew_in_every_saved_formula() {
    let mut sample = sample();
    let child = account(
        &mut sample.book,
        "Salary",
        AccountKind::Income,
        EUR,
        Some(sample.salary),
    );
    let other = account(&mut sample.book, "Other", AccountKind::Income, EUR, None);
    account(
        &mut sample.book,
        "Other",
        AccountKind::Expense,
        EUR,
        Some(sample.food),
    );
    let book = &mut sample.book;
    let first = card(
        book,
        "Pay left",
        "='Salary > Salary'@\"last month\" - Spending.ALL",
    );
    let second = card(book, "Other in", "=Spending.ALL  -  Income.Other");
    let broken = card(book, "Broken", "=Nothing + 'Salary > Salary'");
    let groceries = sample.groceries;
    let third = pie(book, "Shares", &[sample.rent], "Fixed - 'Food > Groceries'");
    let rename = |book: &mut Book, id, name: &str| {
        keeping_formulas(book, Action::RenameCategory, |book| {
            book.rename_account(id, name)
        })
        .unwrap();
    };
    rename(book, sample.salary, "Income money");
    rename(book, child, "Monthly");
    rename(book, other, "Other income");
    rename(book, groceries, "Supermarket");
    // Periods, the kind in front, spacing and the other names stay.
    assert_eq!(
        formulas(book, first),
        ["=Monthly@\"last month\" - Spending.ALL"]
    );
    assert_eq!(
        formulas(book, second),
        ["=Spending.ALL  -  Income.'Other income'"]
    );
    // The column `Fixed` is the chart's own, not a category.
    assert_eq!(formulas(book, third), ["Fixed - Supermarket"]);
    // A name that named nothing is left for its user to fix; the names
    // beside it that did name something are kept.
    assert_eq!(formulas(book, broken), ["=Nothing + Monthly"]);
    // What the new text names is the same category, under its new path.
    assert_eq!(
        names(book, "=Monthly"),
        Ok(vec![vec!["Income money".to_owned(), "Monthly".to_owned()]])
    );
    // One undo takes back the last rename and its formula together.
    book.undo().unwrap();
    assert_eq!(formulas(book, third), ["Fixed - 'Food > Groceries'"]);
    assert_eq!(
        book.categories()
            .unwrap()
            .iter()
            .find(|entry| entry.category.id == groceries)
            .unwrap()
            .category
            .name,
        "Groceries"
    );
}

#[test]
fn moves_new_namesakes_and_renamed_groups_keep_what_a_formula_names() {
    let mut sample = sample();
    let book = &mut sample.book;
    let household = book
        .add_category_group(
            "Household",
            GroupKind::Expense,
            &[GroupMember::Category(sample.rent)],
        )
        .unwrap();
    let card = card(book, "Mixed", "=Groceries + 'Food > Groceries' + Household");
    let groceries = sample.groceries;
    // A second Groceries would make the bare name unclear: it is written
    // with its path at once.
    let rent = sample.rent;
    let second = keeping_formulas(book, Action::AddCategory, |book| {
        Ok::<_, kassensturz_store::StoreError>(account(
            book,
            "Groceries",
            AccountKind::Expense,
            EUR,
            Some(rent),
        ))
    })
    .unwrap();
    assert_eq!(
        formulas(book, card),
        ["='Food > Groceries' + 'Food > Groceries' + Household"]
    );
    // Moved to the top, it is named by its path from there.
    keeping_formulas(book, Action::MoveCategory, |book| {
        book.move_category(groceries, None)
    })
    .unwrap();
    assert_eq!(formulas(book, card), ["=Groceries + Groceries + Household"]);
    assert_eq!(
        names(book, &formulas(book, card)[0]).map(|named| named.len()),
        // Groceries counted once, and the group.
        Ok(2)
    );
    // A renamed group too.
    keeping_formulas(book, Action::EditGroup, |book| {
        book.edit_category_group(household, "Home", &[GroupMember::Category(rent)])
    })
    .unwrap();
    assert_eq!(formulas(book, card), ["=Groceries + Groceries + Home"]);
    // A change that names nothing new leaves the document untouched.
    let before = book.view(card).unwrap().document;
    keeping_formulas(book, Action::RenameCategory, |book| {
        book.rename_account(second, "Snacks")
    })
    .unwrap();
    assert_eq!(book.view(card).unwrap().document, before);
}

/// A dashboard session holding one number card with `formula`.
fn session_with(formula: &str) -> (Editor, String) {
    let mut editor = Editor::new(Document::default_overview().unwrap()).unwrap();
    let id = editor
        .add(Component::new(ComponentType::KpiCard, "income_expense_by_month").unwrap())
        .unwrap();
    editor
        .change(&id, |component| {
            component.set("measure", Setting::Word(FORMULA_MEASURE.into()))?;
            component.set("formula", Setting::Text(formula.into()))
        })
        .unwrap();
    (editor, id)
}

fn formula_of(document: &Document, id: &str) -> String {
    let entry = document
        .entries
        .iter()
        .find(|entry| entry.id == id)
        .unwrap();
    let Item::Component(component) = &entry.item else {
        panic!("not a component");
    };
    match component.get("formula") {
        Some(Setting::Text(text)) => text.clone(),
        other => panic!("no formula: {other:?}"),
    }
}

#[test]
fn an_open_session_follows_formulas_the_saved_dashboard_was_rewritten_to() {
    // B-480: Undo of a rename rewrites the saved dashboard; a session that
    // is open on it follows, and none of it counts as the user's edit.
    let (mut editor, id) = session_with("='Groceries'");
    let changed_by_user = editor.has_changes();
    let before = editor.document().clone();
    let mut after = before.clone();
    for entry in &mut after.entries {
        if entry.id == id {
            let Item::Component(component) = &mut entry.item else {
                unreachable!()
            };
            component
                .set("formula", Setting::Text("='Food'".into()))
                .unwrap();
        }
    }
    assert!(editor.follow_stored_formulas(&before, &after));
    assert_eq!(formula_of(editor.document(), &id), "='Food'");
    assert_eq!(editor.has_changes(), changed_by_user);
    // The user's own edit of the same formula is left alone.
    let (mut edited, id) = session_with("='Mine'");
    assert!(!edited.follow_stored_formulas(&before, &after));
    assert_eq!(formula_of(edited.document(), &id), "='Mine'");
}
