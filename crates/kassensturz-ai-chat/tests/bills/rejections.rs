// SPDX-FileCopyrightText: 2026 KassenSturz contributors
// SPDX-License-Identifier: GPL-3.0-or-later

use super::*;
use common::Step;
use kassensturz_core::ErrorParam;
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

#[test]
fn repeated_invalid_receipt_proposals_return_the_first_reason_and_allow_a_correction() {
    for correct in [false, true] {
        let (sandbox, book, payment, valid, mut chat) = receipt();
        let mut invalid = valid.clone();
        invalid["tag_transactions"] = json!([{"transaction_id": payment.to_string()}]);
        let reordered = format!(
            r#"{{"tag_transactions":{},"split_transactions":{},"file_bills":{}}}"#,
            invalid["tag_transactions"], invalid["split_transactions"], invalid["file_bills"]
        );
        assert_ne!(reordered, invalid.to_string());
        let mut steps = vec![
            propose("first", &invalid),
            calls(&[("retry", PROPOSE_CHANGES.name, &reordered)]),
        ];
        if correct {
            steps.push(propose("corrected", &valid));
        }
        steps.push(says("Finished."));
        let (provider, seen) = Script::provider(settings(true, None, KeyUse::None), steps);
        let answer = chat
            .ask(&book, &provider, None, REQUEST, TODAY, &mut NoHooks)
            .unwrap();
        let requests = seen.seen();
        let reason = tool_result(&requests[2].messages, "first");
        assert_eq!(tool_result(&requests[2].messages, "retry"), reason);
        assert_eq!(reason["reason"], "no-tag-change");
        assert_eq!(reason["list"], "tag_transactions");
        assert_eq!(
            chat.log()
                .iter()
                .filter(|entry| matches!(entry, LogEntry::Called { error: Some(_), .. }))
                .count(),
            1
        );
        if correct {
            assert_eq!(answer.changes.len(), 1);
            assert_eq!(answer.changes[0].changes().len(), 2);
            assert!(answer.change_error.is_none());
        } else {
            assert!(answer.no_change);
            assert!(answer.changes.is_empty());
            let error = answer.change_error.unwrap();
            assert_eq!(error.code, "ai-tools.bad-argument");
            assert_eq!(
                error.param("reason"),
                Some(&ErrorParam::Keyword("no-tag-change"))
            );
        }
        assert_untouched(&sandbox, &book, payment);
    }
}

#[test]
fn an_identical_proposal_can_retry_after_the_receipt_appears() {
    let (sandbox, book, payment, valid, mut chat) = receipt();
    let receipt_path = sandbox.root.join("Inbox/receipt.png");
    fs::remove_file(&receipt_path).unwrap();
    let content = propose("retry", &valid);
    let (provider, seen) = Script::provider(
        settings(true, None, KeyUse::None),
        vec![
            propose("first", &valid),
            Box::new(move |request, reply| {
                fs::write(&receipt_path, SYNTHETIC_PNG).unwrap();
                content(request, reply)
            }),
            says("Ready for review."),
        ],
    );
    let answer = chat
        .ask(&book, &provider, None, REQUEST, TODAY, &mut NoHooks)
        .unwrap();
    let requests = seen.seen();
    assert_eq!(
        tool_result(&requests[2].messages, "first")["error"],
        "ai-tools.bill-not-found"
    );
    assert_eq!(answer.changes.len(), 1);
    assert!(!answer.no_change);
    assert!(answer.change_error.is_none());
    assert_untouched(&sandbox, &book, payment);
}
