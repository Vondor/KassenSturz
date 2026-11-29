// SPDX-FileCopyrightText: 2026 KassenSturz contributors
// SPDX-License-Identifier: GPL-3.0-or-later

use super::*;
use common::Step;
use kassensturz_ai_chat::AnswerNote;
use kassensturz_core::ai_switch::Field;

const REQUEST: &str = "Split my payment and file the receipt.";

fn receipt() -> (Sandbox, Book, TransactionId, Value, ChatSession) {
    let sandbox = Sandbox::new("proposal");
    sandbox.write("Inbox/receipt.png", SYNTHETIC_PNG);
    let (book, _, payment, _) = bill_book();
    let id = payment.to_string();
    let call = json!({
        "file_bills": [{"transaction_id": id, "file": "receipt.png", "bill_total": "19.90"}],
        "split_transactions": [{"transaction_id": id, "parts": [{"amount": "-10.00"}, {"amount": "-9.90"}]}]
    });
    let chat = ChatSession::new(BuildInfo::new("0.261125.0", "abc1234"))
        .with_permissions(Permissions::all().with_lock(Field::Category, false))
        .with_folders(sandbox.folders());
    (sandbox, book, payment, call, chat)
}

fn assert_untouched(sandbox: &Sandbox, book: &Book, payment: TransactionId) {
    assert_eq!(
        fs::read(sandbox.root.join("Inbox/receipt.png")).unwrap(),
        SYNTHETIC_PNG
    );
    assert_eq!(
        fs::read_dir(sandbox.root.join("Archive")).unwrap().count(),
        0
    );
    let tx = book.transaction(payment).unwrap();
    assert_eq!(tx.splits().len(), 2);
    assert!(tx.attachments().is_empty());
}

fn propose(id: &str, call: &Value) -> Step {
    calls(&[(id, PROPOSE_CHANGES.name, &call.to_string())])
}

fn tool_result(messages: &[kassensturz_ai::Message], id: &str) -> Value {
    let message = messages
        .iter()
        .find(|m| m.call_id.as_deref() == Some(id))
        .unwrap();
    serde_json::from_str(&message.content).unwrap()
}

fn proposal_schema(body: &str) -> Value {
    let mut wire: Value = serde_json::from_str(body).unwrap();
    wire["tools"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|tool| tool["function"]["name"] == PROPOSE_CHANGES.name)
        .unwrap()["function"]["parameters"]
        .take()
}

#[test]
fn dry_run_checks_the_whole_receipt_proposal_and_submission_creates_one_review() {
    let (sandbox, book, payment, valid, mut chat) = receipt();
    let mut check = valid.clone();
    check["check_only"] = json!(true);
    let mut invalid = check.clone();
    invalid["split_transactions"][0]["parts"][0]["amount"] = json!("-9.99");
    let (provider, seen) = Script::provider(
        settings(true, None, KeyUse::None),
        vec![
            propose("invalid", &invalid),
            says("Could not prepare it."),
            propose("check", &check),
            says("Your proposal is ready."),
            propose("submit", &valid),
            says("Ready for review."),
        ],
    );
    let mut recorder = PreviewRecorder::default();
    let invalid = chat
        .ask(&book, &provider, None, REQUEST, TODAY, &mut recorder)
        .unwrap();
    assert!(invalid.no_change);
    assert_eq!(
        tool_result(&seen.seen()[1].messages, "invalid"),
        json!({"error": "ai-tools.parts-dont-add-up"})
    );
    assert!(invalid.changes.is_empty());
    assert_untouched(&sandbox, &book, payment);

    let answer = chat
        .ask(&book, &provider, None, REQUEST, TODAY, &mut recorder)
        .unwrap();
    let schema = proposal_schema(&recorder.wire_bodies.lock().unwrap()[0]);
    assert_eq!(schema["properties"]["check_only"]["type"], "boolean");
    let result = tool_result(&seen.seen()[3].messages, "check");
    assert_eq!(result, json!({"check_only": true, "status": "validated"}));
    assert!(answer.changes.is_empty());
    assert_eq!(answer.notes, [AnswerNote::CheckedOnly]);
    assert_untouched(&sandbox, &book, payment);

    let answer = chat
        .ask(&book, &provider, None, REQUEST, TODAY, &mut NoHooks)
        .unwrap();
    assert_eq!(answer.changes.len(), 1);
    assert_eq!(answer.changes[0].changes().len(), 2);
    assert!(answer.notes.is_empty());
    assert_untouched(&sandbox, &book, payment);
}

#[test]
fn check_only_keeps_receipt_matching_private_and_honours_a_new_category_lock() {
    let (sandbox, book, payment, valid, chat) = receipt();
    let mut check = valid;
    check["check_only"] = json!(true);
    let mut differs = check.clone();
    differs["file_bills"][0]["bill_total"] = json!("19.91");
    let (provider, seen) = Script::provider(
        settings(true, None, KeyUse::None),
        vec![
            propose("match", &check),
            propose("differs", &differs),
            says("Checked."),
            propose("locked", &check),
            says("Could not check."),
        ],
    );
    let mut chat = chat;
    chat.ask(&book, &provider, None, REQUEST, TODAY, &mut NoHooks)
        .unwrap();
    let requests = seen.seen();
    assert_eq!(
        tool_result(&requests[2].messages, "match"),
        tool_result(&requests[2].messages, "differs")
    );
    let mut locked = chat.with_permissions(Permissions::all().with_lock(Field::Category, true));
    let mut recorder = PreviewRecorder::default();
    let answer = locked
        .ask(&book, &provider, None, REQUEST, TODAY, &mut recorder)
        .unwrap();
    let schema = proposal_schema(&recorder.wire_bodies.lock().unwrap()[0]);
    assert!(schema["properties"].get("split_transactions").is_none());
    assert_eq!(schema["properties"]["file_bills"]["type"], "array");
    assert_eq!(schema["properties"]["check_only"]["type"], "boolean");
    // A removed proposal list is refused by the normal Category-lock check.
    assert_eq!(
        tool_result(&seen.seen()[4].messages, "locked"),
        json!({"error": "ai-tools.not-allowed"})
    );
    assert!(answer.no_change);
    assert!(answer.changes.is_empty());
    assert_untouched(&sandbox, &book, payment);
}

#[test]
fn a_lookup_only_claim_has_a_kassensturz_correction() {
    let (sandbox, book, payment, _, mut chat) = receipt();
    let (provider, _) = Script::provider(
        settings(true, None, KeyUse::None),
        vec![
            calls(&[("lookup", "list_categories", "{}")]),
            says("Your proposal is ready."),
        ],
    );
    let answer = chat
        .ask(&book, &provider, None, REQUEST, TODAY, &mut NoHooks)
        .unwrap();
    assert!(answer.changes.is_empty());
    assert_eq!(answer.notes, [AnswerNote::NothingPrepared]);
    assert_untouched(&sandbox, &book, payment);
}
