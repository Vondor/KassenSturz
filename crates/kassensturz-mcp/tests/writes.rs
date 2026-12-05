// SPDX-FileCopyrightText: 2026 KassenSturz contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The write tools of the running program (M5.10, D-216, D-217): offered
//! only while the user turned them on, and every prepared set goes to the
//! app as a request file, never into the book. The app's side here is the
//! real request folder and the real check of the call (`propose`); the
//! window's confirm and apply are tested in `kassensturz-ui-bridge`.

// Only Linux knows where the settings and the request folder are yet.
#![cfg(all(feature = "ai", target_os = "linux"))]

mod common;

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use common::{Folder, Session};
use kassensturz_ai_tools::refusal::RefusalReasons;
use kassensturz_ai_tools::requests::{FOLDER_NAME, Inbox, Reply, RequestFolder};
use kassensturz_store::Book;
use serde_json::{Value, json};

/// A call that prepares one new category.
fn bakery() -> Value {
    json!({"new_categories": [{"key": "b", "name": "Bakery"}]})
}

fn tool_names(session: &mut Session) -> Vec<String> {
    let answer = session.request("tools/list", json!({}));
    answer["result"]["tools"]
        .as_array()
        .expect("tools")
        .iter()
        .map(|tool| tool["name"].as_str().expect("a name").to_owned())
        .collect()
}

fn request_folder(folder: &Folder) -> std::path::PathBuf {
    folder
        .data()
        .join("io.github.vondor.KassenSturz")
        .join(FOLDER_NAME)
}

fn files_in(path: &Path) -> Vec<String> {
    std::fs::read_dir(path)
        .map(|entries| {
            entries
                .map(|entry| {
                    entry
                        .expect("entry")
                        .file_name()
                        .to_string_lossy()
                        .into_owned()
                })
                .collect()
        })
        .unwrap_or_default()
}

#[test]
fn the_write_tools_are_off_until_the_user_turns_them_on() {
    let folder = Folder::new("writes-off");
    folder.switch_write_tools(false);
    let book = folder.book();
    let mut session = Session::start(folder.path(), &book);
    let answer = session.initialize("2025-06-18");
    let instructions = answer["result"]["instructions"].as_str().expect("text");
    assert!(
        instructions.contains("can't change anything"),
        "{instructions}"
    );
    let names = tool_names(&mut session);
    assert!(
        !names.iter().any(|name| name == "propose_changes"),
        "{names:?}"
    );
    let (answer, is_error) = session.call("propose_changes", bakery());
    assert!(is_error);
    assert_eq!(answer, json!({"error": "mcp-writes.off"}));
    assert!(files_in(&request_folder(&folder)).is_empty());

    // Turned on while the server runs: offered at the next look.
    folder.switch_write_tools(true);
    let names = tool_names(&mut session);
    assert_eq!(
        names[names.len() - 2..],
        ["propose_changes", "check_proposed_changes"]
    );
    assert!(session.finish().status.success());
}

#[test]
fn the_user_chooses_which_lists_the_ai_tool_may_use_and_it_is_seen_at_once() {
    let folder = Folder::new("writes-which-lists");
    folder.allow(&[]);
    let book = folder.book();
    let mut session = Session::start(folder.path(), &book);
    session.initialize("2025-06-18");
    let schema_of = |session: &mut Session| {
        let answer = session.request("tools/list", json!({}));
        let tool = answer["result"]["tools"]
            .as_array()
            .expect("tools")
            .iter()
            .find(|tool| tool["name"] == "propose_changes")
            .cloned();
        tool.map(|tool| {
            let mut lists: Vec<String> = tool["inputSchema"]["properties"]
                .as_object()
                .expect("properties")
                .keys()
                .cloned()
                .collect();
            lists.sort();
            lists
        })
    };
    // Nothing chosen yet: only adding is allowed, and of a transaction only
    // what isn't locked at first (the note and the account) may change.
    // `check_only` is the server's own argument next to the lists (D-674).
    assert_eq!(
        schema_of(&mut session),
        Some(vec![
            "categorize".into(),
            "check_only".into(),
            "edit_transactions".into(),
            "new_categories".into(),
            "new_rules".into(),
            "sort_with_rules".into()
        ])
    );
    // With those two locked as well, the list of edits is not offered (D-257).
    folder.allow(&["LockNote=true", "LockAccount=true"]);
    let lists = schema_of(&mut session).expect("still offered");
    assert!(
        !lists.contains(&"edit_transactions".to_owned()),
        "{lists:?}"
    );
    assert!(lists.contains(&"categorize".to_owned()), "{lists:?}");
    folder.allow(&[]);
    // Joining two sides as one Transfer is its own cell, offered only once
    // the user switches it on (D-693).
    assert!(!lists.contains(&"join_transfers".to_owned()), "{lists:?}");
    folder.allow(&["AllowJoinTransfers=true"]);
    let lists = schema_of(&mut session).expect("offered");
    assert!(lists.contains(&"join_transfers".to_owned()), "{lists:?}");
    folder.allow(&[]);
    // A list that is not offered is refused when called anyway.
    let (answer, is_error) = session.call(
        "propose_changes",
        json!({"delete_rules": [{"rule_id": "00000000-0000-0000-0000-000000000001"}]}),
    );
    assert!(is_error);
    assert_eq!(answer["error"], "ai-tools.not-allowed", "{answer}");
    assert_eq!(answer["argument"], "delete_rules", "{answer}");
    // Where the user can allow it, in both languages of the app (D-676).
    assert_eq!(
        answer["setting"],
        json!({
            "en": "Settings › AI provider and privacy › What the AI may do",
            "de": "Einstellungen › KI-Anbieter und Datenschutz › Was die KI darf",
        }),
        "{answer}"
    );
    assert!(files_in(&request_folder(&folder)).is_empty());

    // The user ticks one more box: seen at the next look, no restart.
    folder.allow(&["AllowDeleteRules=true", "AllowNewRules=false"]);
    let lists = schema_of(&mut session).expect("still offered");
    assert!(lists.contains(&"delete_rules".to_owned()), "{lists:?}");
    assert!(!lists.contains(&"new_rules".to_owned()), "{lists:?}");

    // Nothing allowed: the write tools are not offered at all.
    folder.allow(&[
        "AllowNewCategories=false",
        "AllowNewRules=false",
        "AllowSortTransactions=false",
    ]);
    let names = tool_names(&mut session);
    assert!(
        !names.iter().any(|name| name.contains("propose")),
        "{names:?}"
    );
    let (answer, is_error) = session.call("propose_changes", bakery());
    assert!(is_error);
    assert_eq!(answer, json!({"error": "mcp-writes.off"}));
    assert!(session.finish().status.success());
}

/// The case of M6-B231 (#711): the AI tool already runs the server, every
/// other cell is on, and the user switches "Moves between your accounts ›
/// Change" on last. The server tells the AI tool that its tools changed,
/// and the new list offers `join_transfers` and names it among the kinds of
/// change, without a restart. (In the tested build an AI tool that showed no
/// such list was still running an older server.)
#[test]
fn joining_transfers_switched_on_while_the_server_runs_is_offered_at_once() {
    let folder = Folder::new("writes-join-later");
    let others = [
        "AllowReadTransactions=true",
        "AllowSortTransactions=true",
        "AllowNewTransactions=true",
        "AllowDeleteTransactions=true",
        "AllowReadAccounts=true",
        "AllowReadBudgets=true",
        "AllowNewBudgets=true",
    ];
    folder.allow(&others);
    let book = folder.book();
    let mut session = Session::start(folder.path(), &book);
    session.initialize("2025-06-18");
    let propose = |session: &mut Session| -> Value {
        let answer = session.request("tools/list", json!({}));
        answer["result"]["tools"]
            .as_array()
            .expect("tools")
            .iter()
            .find(|tool| tool["name"] == "propose_changes")
            .cloned()
            .expect("propose_changes is offered")
    };
    let before = propose(&mut session);
    assert!(
        before["inputSchema"]["properties"]
            .get("join_transfers")
            .is_none(),
        "{before}"
    );
    assert!(
        !before["description"]
            .as_str()
            .expect("a description")
            .contains("joining Transfers"),
        "{before}"
    );

    let mut now = others.to_vec();
    now.push("AllowJoinTransfers=true");
    folder.allow(&now);
    let notice = session.receive().expect("a notification");
    assert_eq!(
        notice,
        json!({"jsonrpc": "2.0", "method": "notifications/tools/list_changed"})
    );
    let after = propose(&mut session);
    assert!(
        after["inputSchema"]["properties"]
            .get("join_transfers")
            .is_some(),
        "{after}"
    );
    assert!(
        after["description"]
            .as_str()
            .expect("a description")
            .contains("joining Transfers"),
        "{after}"
    );
    // And a call is checked against the book, not refused as not allowed:
    // the ID here names no transaction of the book.
    let (answer, is_error) = session.call(
        "propose_changes",
        json!({
            "check_only": true,
            "join_transfers": [{
                "transaction_id": "00000000-0000-0000-0000-000000000001",
                "other_transaction_id": "00000000-0000-0000-0000-000000000002",
            }],
        }),
    );
    assert!(is_error, "{answer}");
    assert_ne!(answer["error"], "ai-tools.not-allowed", "{answer}");
    assert_eq!(answer["list"], "join_transfers", "{answer}");
    assert!(files_in(&request_folder(&folder)).is_empty());
    assert!(session.finish().status.success());
}

#[test]
fn a_bad_call_is_refused_at_once_and_reaches_no_app() {
    let folder = Folder::new("writes-bad-call");
    folder.switch_write_tools(true);
    let book = folder.book();
    let mut session = Session::start(folder.path(), &book);
    session.initialize("2025-06-18");
    let (answer, is_error) = session.call(
        "propose_changes",
        json!({"categorize": [{"transaction_id": "00000000-0000-0000-0000-00000000000f", "new_category": "x"}]}),
    );
    assert!(is_error);
    assert_eq!(answer["error"], "ai-tools.unknown-transaction", "{answer}");
    assert!(files_in(&request_folder(&folder)).is_empty());
    assert!(session.finish().status.success());
}

#[test]
fn without_a_running_app_the_request_is_taken_back() {
    let folder = Folder::new("writes-no-app");
    folder.switch_write_tools(true);
    let book = folder.book();
    let mut session = Session::start(folder.path(), &book);
    session.initialize("2025-06-18");
    let (answer, is_error) = session.call("propose_changes", bakery());
    assert!(is_error);
    assert_eq!(answer, json!({"error": "mcp-writes.app-not-running"}));
    assert!(files_in(&request_folder(&folder)).is_empty());
    // The book is as it was.
    let book = Book::open_to_read(&book).expect("read");
    assert!(
        !book
            .accounts(true)
            .expect("accounts")
            .iter()
            .any(|account| account.name == "Bakery")
    );
    assert!(session.finish().status.success());
}

/// Plays the running app: looks into the request folder like the window
/// does, checks each call against the book with the real `propose`, says
/// it shows the set, then answers `decision`.
fn app(
    folder: &Path,
    book: &Path,
    decision: Reply,
    done: Arc<AtomicBool>,
) -> Arc<Mutex<Vec<Value>>> {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let calls = Arc::clone(&seen);
    let (folder, book) = (folder.to_path_buf(), book.to_path_buf());
    std::thread::spawn(move || {
        let mut inbox = RequestFolder::open(folder).expect("the app's folder");
        while !done.load(Ordering::SeqCst) {
            for request in inbox.take_new(&book) {
                let read = Book::open_to_read(&book).expect("read");
                let proposal = kassensturz_ai_tools::prepare_named(
                    &read,
                    request.function,
                    &request.arguments,
                    kassensturz_core::ai_switch::Permissions::all(),
                    kassensturz_core::Date::constant(2026, 10, 31),
                )
                .expect("proposed");
                inbox
                    .reply(
                        &request.id,
                        &Reply::Shown {
                            changes: proposal.changes.changes().len(),
                        },
                    )
                    .expect("answered");
                calls.lock().expect("calls").push(request.arguments);
                std::thread::sleep(Duration::from_millis(300));
                inbox.reply(&request.id, &decision).expect("answered");
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    });
    seen
}

#[test]
fn the_app_shows_the_set_and_the_ai_tool_hears_the_users_decision() {
    let folder = Folder::new("writes-decided");
    folder.switch_write_tools(true);
    let book = folder.book();
    let place = request_folder(&folder);
    let done = Arc::new(AtomicBool::new(false));
    let calls = app(
        &place,
        &book,
        Reply::Declined {
            reasons: RefusalReasons::NONE,
        },
        Arc::clone(&done),
    );

    let mut session = Session::start(folder.path(), &book);
    let answer = session.initialize("2025-06-18");
    let instructions = answer["result"]["instructions"].as_str().expect("text");
    assert!(
        instructions.contains("Confirm applies them"),
        "{instructions}"
    );
    let (answer, is_error) = session.call("propose_changes", bakery());
    assert!(!is_error, "{answer}");
    assert_eq!(answer["status"], "declined", "{answer}");
    assert_eq!(answer["request"].as_str().map(str::len), Some(32));
    // The app got the call exactly as the AI tool sent it.
    assert_eq!(*calls.lock().expect("calls"), [bakery()]);
    // The final answer was read, so no file is left.
    assert!(files_in(&place).is_empty(), "{:?}", files_in(&place));
    // Only the user's confirm in the window changes the book; nothing did.
    let read = Book::open_to_read(&book).expect("read");
    assert!(
        !read
            .accounts(true)
            .expect("accounts")
            .iter()
            .any(|account| account.name == "Bakery")
    );
    done.store(true, Ordering::SeqCst);

    let (answer, is_error) = session.call(
        "check_proposed_changes",
        json!({"request": answer["request"]}),
    );
    assert!(is_error);
    assert_eq!(answer, json!({"error": "mcp-writes.unknown-request"}));
    assert!(session.finish().status.success());
}

#[test]
fn an_applied_set_is_reported_as_applied() {
    let folder = Folder::new("writes-applied");
    folder.switch_write_tools(true);
    let book = folder.book();
    let done = Arc::new(AtomicBool::new(false));
    let calls = app(
        &request_folder(&folder),
        &book,
        Reply::Applied,
        Arc::clone(&done),
    );
    let mut session = Session::start(folder.path(), &book);
    session.initialize("2025-06-18");
    // check_only: false is the server's own argument: the app gets the call
    // without it, and its own check takes it (D-674).
    let mut call = bakery();
    call["check_only"] = json!(false);
    let (answer, is_error) = session.call("propose_changes", call);
    done.store(true, Ordering::SeqCst);
    assert!(!is_error, "{answer}");
    assert_eq!(answer["status"], "applied", "{answer}");
    assert_eq!(*calls.lock().expect("calls"), [bakery()]);
    assert!(session.finish().status.success());
}

#[test]
fn an_applied_key_figure_answers_with_the_figure_it_shows() {
    // US3.12 (D-685): the AI tool hears what the saved card shows, worked
    // out by KassenSturz when it checked the call.
    let folder = Folder::new("writes-figure");
    folder.allow(&["AllowNewViews=true"]);
    let book = folder.book();
    let done = Arc::new(AtomicBool::new(false));
    let calls = app(
        &request_folder(&folder),
        &book,
        Reply::Applied,
        Arc::clone(&done),
    );
    let mut session = Session::start(folder.path(), &book);
    session.initialize("2025-06-18");
    let card = json!({"title": "Spent in October", "data": "spending_by_category",
        "show_as": "figure", "period": {"from": "2026-10-01", "to": "2026-10-31"}});
    let (answer, is_error) = session.call("propose_view", card.clone());
    done.store(true, Ordering::SeqCst);
    assert!(!is_error, "{answer}");
    assert_eq!(answer["status"], "applied", "{answer}");
    let entry = &answer["computed"][0];
    assert_eq!(entry["measure"], "total", "{answer}");
    assert_eq!(entry["value"], "42.50", "{answer}");
    assert_eq!(entry["currency"], "EUR", "{answer}");
    assert_eq!(entry["from"], "2026-10-01", "{answer}");
    assert!(answer["computed_note"].is_string(), "{answer}");
    // The app got the call as the AI tool sent it, without the figure.
    assert_eq!(*calls.lock().expect("calls"), std::slice::from_ref(&card));
    // A check only says it too, and sends nothing.
    let mut checked = card;
    checked["check_only"] = json!(true);
    let (answer, is_error) = session.call("propose_view", checked);
    assert!(!is_error, "{answer}");
    assert_eq!(answer["computed"][0]["value"], "42.50", "{answer}");
    // A chart that is grouped says how, the default too, both checked and
    // while it waits (#634).
    let bars = json!({"title": "Where it went", "data": "spending_by_category",
        "show_as": "bar", "check_only": true});
    let (answer, is_error) = session.call("propose_view", bars);
    assert!(!is_error, "{answer}");
    assert_eq!(answer["group_by"], "category", "{answer}");
    assert!(session.finish().status.success());
}

#[cfg(unix)]
#[test]
fn the_request_folder_is_the_users_only() {
    use std::os::unix::fs::PermissionsExt;
    let folder = Folder::new("writes-permissions");
    folder.switch_write_tools(true);
    let book = folder.book();
    let place = request_folder(&folder);
    let mut session = Session::start(folder.path(), &book);
    session.initialize("2025-06-18");
    // The server made the folder for its request.
    session.call("propose_changes", bakery());
    let mode = std::fs::metadata(&place)
        .expect("made")
        .permissions()
        .mode()
        & 0o777;
    assert_eq!(mode, 0o700);
    assert!(session.finish().status.success());
}

#[test]
fn the_program_names_the_request_folder_only_with_the_write_tools_on() {
    let folder = Folder::new("writes-folder-flag");
    folder.switch_write_tools(false);
    let refused = common::run(folder.path(), &["--request-folder"]);
    assert_eq!(refused.status.code(), Some(common::REFUSED));
    assert!(!request_folder(&folder).exists());

    folder.switch_write_tools(true);
    let named = common::run(folder.path(), &["--request-folder"]);
    assert!(named.status.success(), "{}", common::stderr(&named));
    let place = request_folder(&folder);
    assert_eq!(
        common::stderr(&named).trim(),
        format!("request folder: {}", place.display())
    );
    assert!(place.is_dir());
}

#[test]
fn a_chart_with_a_formula_is_checked_against_the_book_through_the_server() {
    // M6-B198: the formula's figures read the book again inside the
    // server's read of the call, which failed with ai-tools.book-unreadable.
    let folder = Folder::new("writes-formula");
    folder.allow(&["AllowNewViews=true"]);
    let book = folder.book();
    let mut session = Session::start(folder.path(), &book);
    session.initialize("2025-06-18");
    let checking = common::CHECKING.to_string();
    let view = |show_as: &str, formula: &str| {
        json!({"title": "Food", "data": "income_expense_by_month", "show_as": show_as,
            "formula": formula, "period": "this-month", "accounts": [checking]})
    };
    for (show_as, formula) in [
        ("figure", "=Spending.ALL"),
        ("figure", "=Groceries@\"last month\""),
        ("progress", "=Groceries@\"last 1 complete months\""),
    ] {
        let (answer, is_error) = session.call("propose_view", view(show_as, formula));
        assert!(is_error, "{formula}: {answer}");
        // Checked and handed on; only the app that would show it is missing.
        assert_eq!(
            answer,
            json!({"error": "mcp-writes.app-not-running"}),
            "{formula}"
        );
    }
    // A formula the book can't use is refused with its own code and the
    // place of the mistake.
    let (answer, is_error) = session.call("propose_view", view("figure", "=Groceries +"));
    assert!(is_error);
    assert_eq!(answer["error"], "ai-tools.bad-formula", "{answer}");
    assert!(answer["position"].is_number(), "{answer}");
    assert!(session.finish().status.success());
}

#[test]
fn a_budget_refused_names_the_category_by_its_id() {
    // #830: the refusal named `edit_budgets` and the place of the category,
    // but not which category; it now carries the ID the AI got from
    // list_categories, never its name.
    let folder = Folder::new("writes-has-budget");
    folder.allow(&["AllowNewBudgets=true"]);
    let book = folder.book();
    let mut session = Session::start(folder.path(), &book);
    session.initialize("2025-06-18");
    let groceries = common::GROCERIES.to_string();
    let (answer, is_error) = session.call(
        "propose_changes",
        json!({"check_only": true, "new_budgets": [
            {"category_id": groceries, "every": "month", "amount": "250.00"},
            {"category_id": groceries, "every": "year", "amount": "900.00"},
        ]}),
    );
    assert!(is_error, "{answer}");
    assert_eq!(answer["error"], "ai-tools.has-budget", "{answer}");
    assert_eq!(answer["argument"], "category_id", "{answer}");
    assert_eq!(answer["category_id"], json!(groceries), "{answer}");
    assert_eq!(answer["use_instead"], "edit_budgets", "{answer}");
    assert!(!answer.to_string().contains("Groceries"), "{answer}");
    assert!(session.finish().status.success());
}

#[test]
fn a_locked_transaction_is_refused_by_its_id() {
    // B-481: the refusal says the lock is on purpose, and now also which
    // transaction of the batch it is, so the AI can leave just that one out.
    let folder = Folder::new("writes-locked-transaction");
    folder.allow(&["AllowEditTransactions=true"]);
    let path = folder.book();
    let locked = kassensturz_core::TransactionId::from_bytes([2; 16]);
    {
        let mut book = Book::open(&path, &folder.computer()).expect("book opened");
        assert!(book.set_transaction_locked(locked, true).expect("locked"));
    }
    let mut session = Session::start(folder.path(), &path);
    session.initialize("2025-06-18");
    let (answer, is_error) = session.call(
        "propose_changes",
        json!({"check_only": true, "edit_transactions": [
            {"transaction_id": locked.to_string(), "note": "Weekly shop"},
        ]}),
    );
    assert!(is_error, "{answer}");
    assert_eq!(answer["error"], "ai-tools.transaction-locked", "{answer}");
    assert_eq!(
        answer["transaction_id"],
        json!(locked.to_string()),
        "{answer}"
    );
    assert!(session.finish().status.success());
}

#[test]
fn a_call_only_checked_answers_what_it_would_prepare_and_sends_nothing() {
    let folder = Folder::new("writes-check-only");
    folder.allow(&["AllowNewBudgets=true", "AllowNewViews=true"]);
    let book = folder.book();
    let mut session = Session::start(folder.path(), &book);
    session.initialize("2025-06-18");
    // Both tools that prepare changes offer it (D-674).
    let tools = session.request("tools/list", json!({}));
    for name in ["propose_changes", "propose_view"] {
        let tool = tools["result"]["tools"]
            .as_array()
            .expect("tools")
            .iter()
            .find(|tool| tool["name"] == name)
            .unwrap_or_else(|| panic!("{name} in {tools}"));
        assert_eq!(
            tool["inputSchema"]["properties"]["check_only"]["type"], "boolean",
            "{name}"
        );
    }
    let groceries = common::GROCERIES.to_string();
    let (answer, is_error) = session.call(
        "propose_changes",
        json!({
            "check_only": true,
            "new_categories": [{"key": "b", "name": "Bakery"}],
            "new_budgets": [{"category_id": groceries, "every": "month", "amount": "250.00"}],
        }),
    );
    assert!(!is_error, "{answer}");
    assert_eq!(answer["check_only"], json!(true), "{answer}");
    assert_eq!(answer["would_prepare"], json!(2));
    assert_eq!(
        answer["lists"],
        json!({"new_categories": 1, "new_budgets": 1})
    );
    assert_eq!(answer["budget_amounts"][0]["amount"], json!("250.00"));
    assert_eq!(answer["budget_amounts"][0]["currency"], json!("EUR"));
    assert_eq!(answer["budget_amounts"][0]["item"], json!(1));
    // Nothing went to an app, and no app was needed.
    assert!(files_in(&request_folder(&folder)).is_empty());
    let read = Book::open_to_read(&book).expect("read");
    assert!(
        !read
            .accounts(true)
            .expect("accounts")
            .iter()
            .any(|account| account.name == "Bakery")
    );
    // A check of a bad call is refused like the call.
    let (answer, is_error) = session.call(
        "propose_changes",
        json!({"check_only": true, "new_categories": [{"key": "b"}]}),
    );
    assert!(is_error);
    assert_eq!(answer["error"], "ai-tools.bad-argument", "{answer}");
    let (answer, is_error) = session.call(
        "propose_changes",
        json!({"check_only": "yes", "new_categories": [{"key": "b", "name": "Bakery"}]}),
    );
    assert!(is_error);
    assert_eq!(answer["argument"], "check_only", "{answer}");
    // check_only: false prepares as before: with no app, it is taken back.
    let (answer, is_error) = session.call(
        "propose_changes",
        json!({"check_only": false, "new_categories": [{"key": "b", "name": "Bakery"}]}),
    );
    assert!(is_error);
    assert_eq!(answer, json!({"error": "mcp-writes.app-not-running"}));
    assert!(session.finish().status.success());
}

#[test]
fn a_custom_chart_is_offered_and_checked_only_with_chart_descriptions() {
    // #700 part B (D-729): the cell widens Charts › Add; without it the
    // server offers no `description` and refuses one.
    // Part A's example `left-each-month` (D-720), as the help shows it.
    let description = r#"{
  "title": "What is left each month",
  "data": { "name": "income_expense_by_month" },
  "mark": "bar",
  "encoding": {
    "x": { "field": "month", "type": "temporal", "timeUnit": "yearmonth" },
    "y": { "field": "net", "type": "quantitative", "title": "Left over" }
  }
}
"#;
    let chart = json!({"title": "Left over", "show_as": "custom", "description": description});
    let folder = Folder::new("writes-custom-off");
    folder.allow(&["AllowNewViews=true"]);
    let book = folder.book();
    let mut session = Session::start(folder.path(), &book);
    session.initialize("2025-06-18");
    let (answer, is_error) = session.call("propose_view", chart.clone());
    assert!(is_error);
    assert_eq!(answer["error"], "ai-tools.unknown-argument", "{answer}");
    // A key KassenSturz knows is named, and the answer lists what the model
    // may send instead, without the cell that is off (#580).
    assert_eq!(answer["argument"], "description", "{answer}");
    let allowed = answer["allowed"].as_array().expect("a list");
    assert!(allowed.contains(&json!("title")), "{answer}");
    assert!(!allowed.contains(&json!("description")), "{answer}");
    // A made-up key is never repeated, but the list is there too.
    let (answer, is_error) = session.call(
        "propose_view",
        json!({"title": "Left over", "data": "spending_by_category", "show_as": "bar",
            "foo_bar": 1, "check_only": true}),
    );
    assert!(is_error);
    assert_eq!(answer["error"], "ai-tools.unknown-argument", "{answer}");
    assert!(answer.get("argument").is_none(), "{answer}");
    assert!(answer["allowed"].as_array().is_some(), "{answer}");
    assert!(!answer.to_string().contains("foo_bar"), "{answer}");
    assert!(session.finish().status.success());

    let folder = Folder::new("writes-custom-on");
    folder.allow(&["AllowNewViews=true", "AllowCustomCharts=true"]);
    let book = folder.book();
    let mut session = Session::start(folder.path(), &book);
    session.initialize("2025-06-18");
    let (answer, is_error) = session.call("propose_view", chart);
    assert!(is_error, "{answer}");
    // Checked and handed on; only the app that would show it is missing.
    assert_eq!(answer, json!({"error": "mcp-writes.app-not-running"}));
    // A part the subset doesn't read is refused in KassenSturz's words.
    let calc = description.replacen(
        "\"mark\": \"bar\"",
        "\"transform\": [{\"calculate\": \"1\", \"as\": \"one\"}], \"mark\": \"bar\"",
        1,
    );
    let (answer, is_error) = session.call(
        "propose_view",
        json!({"title": "Left over", "show_as": "custom", "description": calc}),
    );
    assert!(is_error);
    assert_eq!(answer["error"], "ai-tools.bad-description", "{answer}");
    assert_eq!(answer["reason"], "not-supported", "{answer}");
    assert_eq!(answer["why"], "expression", "{answer}");
    assert!(!answer.to_string().contains("calculate"), "{answer}");
    assert!(session.finish().status.success());
}
