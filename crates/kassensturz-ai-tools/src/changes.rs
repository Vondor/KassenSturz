// SPDX-FileCopyrightText: 2026 KassenSturz contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Change sets: what a model wants to change in a book, held for the user
//! to review, and applied only when the user confirms (D-171, D-199 to
//! D-201, AGENTS.md §3.1 rule 9, §8).
//!
//! A model prepares one with [`PROPOSE_CHANGES`]: new categories, renaming
//! or moving categories, new Rules, editing, moving and deleting Rules, and
//! a category for transactions, nothing else (D-236). [`propose`] checks the
//! call against the book and turns it into a [`ChangeSet`] whose
//! [`ProposedChange`]s are what the user sees, before and after, with exact
//! amounts. Nothing in the book changes then. Only [`ChangeSet::apply`]
//! changes it, and it takes a [`Confirmed`], which only the user's confirm
//! button makes. It runs the store's own operations as one user action,
//! [`Action::ApplyAiChanges`] (D-198), so one undo takes back the whole set
//! and the history keeps it apart from the user's own changes.
//!
//! The set doesn't care how the call arrived: the chat hands it over in
//! memory, and the MCP write tools (M5.10) will hand over the same JSON
//! through a request file. Whatever the way, the app checks and shows it
//! here, and applies it here.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

mod accounts;
mod bills;
mod budgets;
mod cash;
mod check_only;
mod custom_chart;
mod danger;
mod edits;
mod filing;
mod joins;
mod limits;
mod names;
mod planned;
mod sort_rules;
mod splits;
mod tags;

#[cfg(test)]
pub(crate) use names::NAMED_IDS;
mod transactions;
mod view_call;
mod view_figure;
mod view_table;
mod views;

pub use check_only::{CHECK_ONLY, CHECK_ONLY_SCHEMA, check_only_answer, take_check_only};

use kassensturz_core::ai_switch::{Field, Permission, Permissions};
use kassensturz_core::{
    Account, AccountId, AccountKind, Actions, AmountTest, BookTo, Condition, CurrencyCode, Date,
    ErrorReport, MatchMode, Money, Report, Rule, RuleError, RuleId, RuleNode, Split, SplitId,
    TextField, TextOperator, Transaction, TransactionId,
};
use kassensturz_store::{Action, Book, StoreError};
use serde_json::{Map, Value, json};

use crate::error::{ToolError, shape};
use crate::figures::Figures;
use crate::functions::{Function, Output};
use crate::read::MAX_RULE_DEPTH;
use crate::text::{for_model, hides_text, mixes_alphabets};

pub use accounts::{DeleteCategory, EditAccount, NewAccount};
pub(crate) use bills::has_bill_type;
pub use bills::{
    AttachBill, BILL_FOLDER, BILL_TYPES, bill_folder_answer, bill_folder_answer_allowed, bill_path,
};
pub use budgets::{AmountBasis, EditBudget, NewBudget, NewCounts, every_word};
pub use cash::{DeleteTransaction, NewTransaction};
pub use custom_chart::{
    DESCRIPTION_DATA, MAX_AI_DESCRIPTION_BYTES, SHOW_AS_CUSTOM, description_titles,
};
pub use danger::Danger;
pub use edits::{EditError, Slot};
pub(crate) use filing::inbox_file_path;
pub use filing::{
    FileBill, INBOX, MAX_BILL_BYTES, MAX_FILED_BYTES, TotalCheck, inbox_answer,
    inbox_answer_allowed,
};
pub use joins::JoinTransfer;
pub use planned::{EditPlan, NewPlan};
pub use sort_rules::SortWithRules;
pub use splits::{SplitPart, SplitTransaction};
pub use tags::{NewTag, TagTransaction};
pub use transactions::{EditTransaction, FieldEdit, FieldValue};
#[cfg(test)]
pub(crate) use view_call::ARGUMENTS as VIEW_ARGUMENTS;
pub(crate) use view_call::LENGTHS;
pub(crate) use view_call::list_views;
pub use view_call::{
    MAX_VIEW_ACCOUNTS, MAX_VIEW_CALL_BYTES, MAX_VIEW_CATEGORIES, MAX_VIEWS_PER_ANSWER,
    PROPOSE_VIEW_NAME, propose_view, propose_view_spec, propose_view_text, view_choices,
};
#[cfg(test)]
use view_call::{default_period, fits, formula_help};
pub use views::{DeleteView, EditView, NewView};

/// The function a model calls to prepare changes. It is not in
/// [`crate::FUNCTIONS`], the read functions every way in offers: the chat
/// offers it next to them, and the MCP server only once its write tools are
/// turned on (M5.10, D-035).
pub const PROPOSE_CHANGES: Function = Function {
    name: "propose_changes",
    description: "Prepares changes to the user's book for the user to review: new \
        categories, renaming or moving categories, new Rules that sort future transactions \
        into a category, changing, moving or deleting existing Rules, and a category for \
        transactions you found with search_transactions, sorting transactions with the user's \
        own Rules, deleting empty categories, \
        adding, renaming, closing, reopening or changing the type of accounts, preparing or changing budgets, and \
        tags on transactions, also new tags the user asked for. A \
        chart is prepared with propose_view instead (only when the user allows it). Nothing changes until the user confirms them in KassenSturz's window, and the user may refuse them. A new category \
        has a key of your choice, which edit_categories (as new_parent), new_rules, \
        edit_rules, categorize and split_transactions use as new_category. Only a transaction with one category, \
        or none yet, can get another one; a transfer between the user's own accounts can't. \
        Rules are checked in order and the first that matches wins, so a new Rule goes last \
        until you move it with move_rules. A Rule's name is used once among Rules next to each \
        other, ignoring capitals; to replace a Rule by a new one of the same name, delete the \
        old one in the same call. One call can both change and move a Rule, but what it \
        deletes it can't also change or move. A Rule can sit inside another (parent_rule_id, or new_parent_rule \
        with the key of a Rule earlier in new_rules): a sub-Rule is checked only when its \
        parent matched, and one Rule with a pattern or many conditions is better than a \
        second Rule with a number in its name. Categories and Rules are named by the IDs that \
        list_categories and list_rules give. A transaction with \"locked_by_user\" in \
        search_transactions is the user's deliberate exception: leave it out. Prepare \
        everything that belongs together in one call.",
    parameters: r#"{"type":"object","properties":{"new_categories":{"type":"array","maxItems":20,"items":{"type":"object","properties":{"key":{"type":"string","maxLength":40,"description":"Your short name for it, used as new_category below."},"name":{"type":"string","maxLength":100},"parent_id":{"type":"string","description":"Put it inside this category, ID from list_categories. Default: at the top."},"parent_name":{"type":"string","description":"Optional, only together with parent_id: its name from list_categories, checked against parent_id. Omit both parent_id and parent_name for a top-level category."},"income":{"type":"boolean","description":"An income category, not a spending one. Default false. Inside a category it must be the same kind."},"currency":{"type":"string","description":"ISO 4217 code. Default: the parent's, or the one all the user's accounts use; needed when their accounts use more than one."}},"required":["key","name"],"additionalProperties":false}},"new_rules":{"type":"array","maxItems":100,"items":{"type":"object","properties":{"key":{"type":"string","maxLength":40,"description":"Your short name for the Rule, so that a later Rule of this list can sit inside it with new_parent_rule."},"name":{"type":"string","maxLength":100},"parent_rule_id":{"type":"string","description":"Make it a sub-Rule of this Rule, ID from list_rules. A sub-Rule is checked only when its parent matched; the deepest one that matches decides. Default: a top-level Rule."},"parent_rule_name":{"type":"string","description":"Optional: its name from list_rules, checked against the ID."},"new_parent_rule":{"type":"string","description":"Or the key of a Rule earlier in this list."},"match":{"type":"string","enum":["all","any"],"description":"Whether every condition must hold or one is enough. Default all."},"conditions":{"type":"array","minItems":1,"maxItems":100,"items":{"type":"object","description":"Either field, test and text, or money_in: true, or money_out: true.","properties":{"field":{"type":"string","enum":["payee","other_party_name","bank_text"]},"test":{"type":"string","enum":["contains","equals","starts_with","ends_with","matches_pattern"],"description":"matches_pattern: text is a pattern in the syntax of Rust's regex crate (for example \"fresho|brightmart\"); lookahead, lookbehind and backreferences are not supported. One pattern can replace many contains conditions."},"text":{"type":"string","maxLength":1000,"description":"At most 100 characters, but a matches_pattern pattern may have up to 1000."},"case_sensitive":{"type":"boolean","description":"Default false: capitals are ignored, also in a pattern."},"money_in":{"type":"boolean"},"money_out":{"type":"boolean"}},"additionalProperties":false}},"category_id":{"type":"string","description":"Where it books what it finds, ID from list_categories."},"category_name":{"type":"string","description":"Optional: its name from list_categories, checked against the ID."},"new_category":{"type":"string","description":"Or the key of a category in new_categories."},"add_tag_ids":{"type":"array","maxItems":20,"items":{"type":"string"},"description":"Tags it adds to every transaction it matches, IDs from list_tags; it never takes a tag off. With tags you may leave out the category: the Rule then only adds tags and a later Rule still sorts."}},"required":["name","conditions"],"additionalProperties":false}},"edit_categories":{"type":"array","maxItems":20,"items":{"type":"object","properties":{"category_id":{"type":"string","description":"The category to rename or move, ID from list_categories."},"category_name":{"type":"string","description":"Optional: its name from list_categories, checked against the ID."},"name":{"type":"string","maxLength":100,"description":"Its new name."},"parent_id":{"type":"string","description":"Move it, with everything inside it, into this category, ID from list_categories. It must be the same kind and currency."},"parent_name":{"type":"string","description":"Optional: its name from list_categories, checked against the ID."},"new_parent":{"type":"string","description":"Or into the new category with this key."},"to_top":{"type":"boolean","description":"Move it to the top level."}},"required":["category_id"],"additionalProperties":false}},"edit_rules":{"type":"array","maxItems":100,"items":{"type":"object","properties":{"rule_id":{"type":"string","description":"The Rule to change, ID from list_rules."},"rule_name":{"type":"string","description":"Optional: its name from list_rules, checked against the ID."},"name":{"type":"string","maxLength":100},"match":{"type":"string","enum":["all","any"]},"conditions":{"type":"array","minItems":1,"maxItems":100,"description":"All of its conditions as they should be, same shape as in new_rules: they replace the old ones, so list every condition to keep. Only for a Rule that list_rules shows with \"conditions_complete\": true. To add or remove a few, use add_conditions and remove_conditions instead.","items":{"type":"object","properties":{"field":{"type":"string","enum":["payee","other_party_name","bank_text"]},"test":{"type":"string","enum":["contains","equals","starts_with","ends_with","matches_pattern"],"description":"matches_pattern: text is a pattern in the syntax of Rust's regex crate; lookahead, lookbehind and backreferences are not supported."},"text":{"type":"string","maxLength":1000,"description":"At most 100 characters, but a matches_pattern pattern may have up to 1000."},"case_sensitive":{"type":"boolean","description":"Default false: capitals are ignored, also in a pattern."},"money_in":{"type":"boolean"},"money_out":{"type":"boolean"}},"additionalProperties":false}},"add_conditions":{"type":"array","minItems":1,"maxItems":100,"description":"Conditions to add at the end, same shape as in new_rules; the others stay exactly as they are. Also for a Rule with \"conditions_complete\": false.","items":{"type":"object","properties":{"field":{"type":"string","enum":["payee","other_party_name","bank_text"]},"test":{"type":"string","enum":["contains","equals","starts_with","ends_with","matches_pattern"],"description":"matches_pattern: text is a pattern in the syntax of Rust's regex crate; lookahead, lookbehind and backreferences are not supported."},"text":{"type":"string","maxLength":1000,"description":"At most 100 characters, but a matches_pattern pattern may have up to 1000."},"case_sensitive":{"type":"boolean","description":"Default false: capitals are ignored, also in a pattern."},"money_in":{"type":"boolean"},"money_out":{"type":"boolean"}},"additionalProperties":false}},"remove_conditions":{"type":"array","minItems":1,"maxItems":100,"description":"Conditions to take away, each by its place in the Rule's conditions as list_rules shows them, 1 is the first. At least one condition must stay.","items":{"type":"integer","minimum":1}},"category_id":{"type":"string","description":"The category it books to, ID from list_categories."},"category_name":{"type":"string","description":"Optional: its name from list_categories, checked against the ID."},"new_category":{"type":"string","description":"Or the key of a category in new_categories."},"add_tag_ids":{"type":"array","maxItems":20,"items":{"type":"string"},"description":"Tags it adds from now on, IDs from list_tags."},"remove_tag_ids":{"type":"array","maxItems":20,"items":{"type":"string"},"description":"Tags it stops adding, from its tag_ids in list_rules. Tags already on transactions stay."}},"required":["rule_id"],"additionalProperties":false}},"move_rules":{"type":"array","maxItems":100,"items":{"type":"object","properties":{"rule_id":{"type":"string","description":"A top-level Rule, ID from list_rules."},"rule_name":{"type":"string","description":"Optional: its name from list_rules, checked against the ID."},"position":{"type":"integer","minimum":1,"description":"Its new place in the list of top-level Rules, 1 is the first. New Rules in this call are at the end."}},"required":["rule_id","position"],"additionalProperties":false}},"delete_rules":{"type":"array","maxItems":100,"items":{"type":"object","properties":{"rule_id":{"type":"string","description":"The Rule to delete, ID from list_rules. It must have no sub-Rules. What it booked stays as it is."},"rule_name":{"type":"string","description":"Optional: its name from list_rules, checked against the ID."}},"required":["rule_id"],"additionalProperties":false}},"new_transactions":{"type":"array","maxItems":20,"items":{"type":"object","properties":{"account_id":{"type":"string","description":"A cash account of the user, ID from list_accounts."},"account_name":{"type":"string","description":"Optional: its name from list_accounts, checked against the ID."},"date":{"type":"string","description":"The day of the purchase, YYYY-MM-DD."},"amount":{"type":"string","description":"Exact decimal text with a dot, in the account's currency: negative is money out, positive money in, e.g. -12.50."},"payee":{"type":"string","maxLength":200,"description":"Who was paid or who paid, e.g. the shop."},"note":{"type":"string","maxLength":512,"description":"A note, e.g. what the money was for. One line without line breaks: a note with a line break inside is refused as ai-tools.bad-argument with the reason line-break."},"category_id":{"type":"string","description":"The category it belongs to, ID from list_categories, in the account's currency. Leave it out for none yet."},"category_name":{"type":"string","description":"Optional: its name from list_categories, checked against the ID."}},"required":["account_id","date","amount"],"additionalProperties":false}},"delete_transactions":{"type":"array","maxItems":20,"items":{"type":"object","properties":{"transaction_id":{"type":"string","description":"A transaction of a cash account that the user entered by hand, ID from search_transactions."}},"required":["transaction_id"],"additionalProperties":false}},"edit_transactions":{"type":"array","maxItems":100,"items":{"type":"object","properties":{"transaction_id":{"type":"string","description":"ID from search_transactions, once per call."},"date":{"type":"string","description":"The new day, YYYY-MM-DD."},"payee":{"type":"string","maxLength":200,"description":"The new payee: who was paid or who paid. An empty text removes it."},"note":{"type":"string","maxLength":512,"description":"The new note. Preserve any existing note or reference text and append to it unless the user explicitly asked to replace or clear it. An empty text removes it. One line without line breaks: a note with a line break inside is refused as ai-tools.bad-argument with the reason line-break."},"amount":{"type":"string","description":"The new amount of the transaction in the account, exact decimal text with a dot, in the transaction's currency: negative is money out, positive money in, e.g. -12.50. Only for a plain transaction with one account and one category."},"account_id":{"type":"string","description":"Move the transaction to this other account, ID from list_accounts, in the same currency. Only for a plain transaction."},"account_name":{"type":"string","description":"Optional: its name from list_accounts, checked against the ID."}},"required":["transaction_id"],"additionalProperties":false}},"sort_with_rules":{"type":"array","maxItems":1,"description":"Sort the transactions already in the book with the user's own Rules, as Apply Rules on the Rules page does: the Rules decide where each transaction goes, in their order. Only in a call of its own. Transactions the user sorted or changed by hand are never touched.","items":{"type":"object","properties":{"rule_id":{"type":"string","description":"Only the transactions this Rule decides, ID from list_rules; the Rules before it in the list still come first. Leave it out to sort with all Rules."},"rule_name":{"type":"string","description":"Optional: its name from list_rules, checked against the ID."},"sort_again":{"type":"boolean","description":"Also sort again what Rules sorted before and the user didn't change since, e.g. after a Rule was changed or moved. Default false: only transactions without a category."}},"additionalProperties":false}},"join_transfers":{"type":"array","maxItems":50,"description":"Join two transactions that are the two sides of one move of money between the user's own accounts as one Transfer: one takes the money out of one account, the other puts the same amount into another, in the same currency. Their categories go; both accounts' balances stay. A transaction can be in only one change of the call.","items":{"type":"object","properties":{"transaction_id":{"type":"string","description":"ID from search_transactions."},"other_transaction_id":{"type":"string","description":"The other side's ID from search_transactions, in another account; the order of the two doesn't matter."}},"required":["transaction_id","other_transaction_id"],"additionalProperties":false}},"new_tags":{"type":"array","maxItems":5,"description":"New tags, only with a name the user gave or clearly asked for, never one list_tags shows (use its tag_id). Each must go on a transaction in tag_transactions of this call.","items":{"type":"object","properties":{"key":{"type":"string","maxLength":40,"description":"Your short name for it, used in add_new_tags."},"name":{"type":"string","maxLength":60}},"required":["key","name"],"additionalProperties":false}},"tag_transactions":{"type":"array","maxItems":100,"description":"Put tags on whole transactions or take them off. Only tags the user has, IDs from list_tags, or new ones of new_tags; never make up a tag. A part's own tags stay. A transaction can be in only one change of the call.","items":{"type":"object","properties":{"transaction_id":{"type":"string","description":"ID from search_transactions."},"add_tag_ids":{"type":"array","maxItems":20,"items":{"type":"string"},"description":"Tags to put on it, IDs from list_tags; not ones it already has on the whole."},"add_new_tags":{"type":"array","maxItems":5,"items":{"type":"string"},"description":"Keys of new tags in new_tags to put on it."},"remove_tag_ids":{"type":"array","maxItems":20,"items":{"type":"string"},"description":"Tags to take off it, from its tag_ids in search_transactions; only ones on the whole transaction."}},"required":["transaction_id"],"additionalProperties":false}},"split_transactions":{"type":"array","maxItems":100,"description":"Break a transaction into parts, e.g. one debit that paid two bills, or join its parts back into one with a single part. Give every part: they replace the parts it has now, and the part in the user's account stays as it is. The parts' amounts must add up exactly to the transaction's amount in its account; nothing is filled in for you. A transaction can be in only one change of the call.","items":{"type":"object","properties":{"transaction_id":{"type":"string","description":"ID from search_transactions."},"parts":{"type":"array","minItems":1,"maxItems":50,"items":{"type":"object","properties":{"category_id":{"type":"string","description":"ID from list_categories, in the transaction's currency. Leave it out for not sorted yet."},"new_category":{"type":"string","description":"Or the key of a category in new_categories, in the transaction's currency."},"amount":{"type":"string","description":"Exact decimal text with a dot, as seen from the account like the transaction's amount in search_transactions: negative is money out, e.g. -12.50."},"name":{"type":"string","maxLength":512,"description":"What this part was for, e.g. an invoice number; one line."}},"required":["amount"],"additionalProperties":false}}},"required":["transaction_id","parts"],"additionalProperties":false}},"attach_bills":{"type":"array","maxItems":100,"description":"Link a bill from the user's bill folder (bill_folder) to the transaction it was paid with, after reading it with read_bill or yourself. KassenSturz stores only the link; the file stays where it is. For bills from the receipt inbox (inbox / read_bill with source inbox), use file_bills instead. Find the transaction by the bill's reference with search_transactions; a bill that matches nothing is not attached.","items":{"type":"object","properties":{"transaction_id":{"type":"string","description":"ID from search_transactions."},"file":{"type":"string","maxLength":1000,"description":"The bill's path inside the bill folder, or relative to it, e.g. 2026/RE-0042.pdf. A PDF, PNG, JPEG or TIFF file."},"title":{"type":"string","maxLength":200,"description":"What to call it, e.g. Invoice RE-0042. Default: its file name."}},"required":["transaction_id","file"],"additionalProperties":false}},"file_bills":{"type":"array","maxItems":50,"description":"File a bill from the user's receipt inbox (the inbox function lists it) with the transaction it was paid with, after reading it with read_bill or yourself. When the user confirms, KassenSturz moves the file from the inbox into the archive, in a folder of the transaction's account and category, and links it; you don't choose the place. Give the total the bill shows: KassenSturz compares it with what the bank booked, and a bill that doesn't match is only filed if the user ticks it.","items":{"type":"object","properties":{"transaction_id":{"type":"string","description":"ID from search_transactions."},"file":{"type":"string","maxLength":1000,"description":"The bill's file name in the inbox, as inbox lists it. A PDF, PNG, JPEG or TIFF file."},"title":{"type":"string","maxLength":200,"description":"What to call it, e.g. Invoice RE-0042; also the archived file's name. Default: its file name."},"bill_total":{"type":"string","maxLength":30,"description":"The total the bill shows, as exact decimal text with a point, e.g. 24.50. No sign."},"bill_currency":{"type":"string","maxLength":3,"description":"The bill's currency as an ISO 4217 code, e.g. EUR. Default: the transaction's."}},"required":["transaction_id","file"],"additionalProperties":false}},"categorize":{"type":"array","maxItems":100,"items":{"type":"object","properties":{"transaction_id":{"type":"string","description":"ID from search_transactions."},"category_id":{"type":"string","description":"ID from list_categories."},"category_name":{"type":"string","description":"Optional: its name from list_categories, checked against the ID."},"new_category":{"type":"string","description":"Or the key of a category in new_categories."}},"required":["transaction_id"],"additionalProperties":false}},"delete_categories":{"type":"array","maxItems":20,"items":{"type":"object","properties":{"category_id":{"type":"string","description":"An empty category to delete, ID from list_categories. It must have no transactions, no sub-categories and no Rule that books to it."},"category_name":{"type":"string","description":"Optional: its name from list_categories, checked against the ID."}},"required":["category_id"],"additionalProperties":false}},"new_accounts":{"type":"array","maxItems":10,"items":{"type":"object","properties":{"name":{"type":"string","maxLength":100},"type":{"type":"string","enum":["checking","savings","cash","credit_card"]},"currency":{"type":"string","description":"ISO 4217 code. Default: the one all the user's accounts use; needed when their accounts use more than one."}},"required":["name","type"],"additionalProperties":false}},"edit_accounts":{"type":"array","maxItems":10,"items":{"type":"object","properties":{"account_id":{"type":"string","description":"The account to change, ID from list_accounts."},"account_name":{"type":"string","description":"Optional: its name from list_accounts, checked against the ID."},"name":{"type":"string","maxLength":100,"description":"Its new name."},"closed":{"type":"boolean","description":"true closes it (its balance must be zero), false opens a closed one again."},"type":{"type":"string","enum":["checking","savings","cash","credit_card"],"description":"Its new type, e.g. savings for a savings account that came in as checking, or a type for one list_accounts calls other. Only the type changes: transactions and balance stay as they are. To or from credit_card, its balance counts as owed instead of had, or the other way round; net worth stays the same."}},"required":["account_id"],"additionalProperties":false}},"delete_views":{"type":"array","maxItems":20,"items":{"type":"object","properties":{"view_id":{"type":"string","description":"A chart the user saved under Statistics, ID from list_views. Undo brings it back."}},"required":["view_id"],"additionalProperties":false}},"new_budgets":{"type":"array","maxItems":50,"items":{"type":"object","properties":{"name":{"type":"string","maxLength":100,"description":"A name the user asked for, e.g. Holiday, on one line. Leave it out for none: the user then sees its categories."},"category_id":{"type":"string","description":"A spending category without a budget yet, ID from list_categories. The budget counts it with everything inside it."},"category_name":{"type":"string","description":"Optional: its name from list_categories, checked against the ID."},"category_ids":{"type":"array","maxItems":20,"items":{"type":"string"},"description":"Instead of category_id, for one budget over several spending categories from anywhere in the tree, IDs from list_categories, all in one currency. Each counts with everything inside it."},"account_ids":{"type":"array","maxItems":20,"items":{"type":"string"},"description":"Only count what was paid from these accounts of the user, IDs from list_accounts. Leave it out to count every account."},"every":{"type":"string","enum":["month","quarter","year","range"],"description":"How often the budget starts again. It starts with the current month, quarter or year. range: once, for the days the user named in first_day and last_day."},"salary_day":{"type":"integer","minimum":1,"maximum":31,"description":"Only with every month: the day each month starts, e.g. the payday 25. Default 1."},"first_day":{"type":"string","description":"Only with every range: the first day the user named, YYYY-MM-DD. Never pick the days yourself; ask the user."},"last_day":{"type":"string","description":"Only with every range: the last day the user named, YYYY-MM-DD, not before today."},"based_on":{"type":"string","enum":["last_period","average_3_periods","average_6_periods","average_12_periods"],"description":"Let KassenSturz compute the amount from what the category spent in the last full period, or on average in the last 3, 6 or 12 full periods. Use this whenever the user did not name an amount. Not with every range."},"round_to":{"type":"integer","enum":[1,5,10,50,100],"description":"Only with based_on: round the computed amount up to a multiple of this many whole units of the currency. Default 1."},"amount":{"type":"string","description":"Only for an amount the user named: exact decimal text with a dot, in the category's currency, above zero, e.g. 250.00. Never compute it yourself; use based_on instead."},"carry_over":{"type":"boolean","description":"Whether what is left at the end of a period, or spent too much, moves into the next one. Default false. Not with every range."}},"required":["every"],"additionalProperties":false}},"edit_budgets":{"type":"array","maxItems":50,"items":{"type":"object","properties":{"budget_id":{"type":"string","description":"The budget to change, ID from list_budgets. A change of the amount or carry over applies from the current period on; earlier periods stay as they were."},"name":{"type":"string","maxLength":100,"description":"Its new name, on one line; an empty text takes the name away. Leave it out to keep the name. A new name alone changes no amount."},"based_on":{"type":"string","enum":["last_period","average_3_periods","average_6_periods","average_12_periods"],"description":"Let KassenSturz compute the new amount from what the category spent in the last full period, or on average in the last 3, 6 or 12 full periods."},"round_to":{"type":"integer","enum":[1,5,10,50,100],"description":"Only with based_on: round the computed amount up to a multiple of this many whole units of the currency. Default 1."},"amount":{"type":"string","description":"Only for an amount the user named: exact decimal text with a dot, above zero. Never compute it yourself."},"carry_over":{"type":"boolean","description":"Whether what is left moves into the next period from now on."},"category_ids":{"type":"array","maxItems":20,"items":{"type":"string"},"description":"The whole new list of spending categories the budget counts from the current period on, IDs from list_categories, in the budget's currency. Earlier periods keep counting what they counted. Leave it out to keep the categories."},"account_ids":{"type":"array","maxItems":20,"items":{"type":"string"},"description":"The whole new list of the user's accounts it counts from the current period on, IDs from list_accounts; an empty list counts every account. Leave it out to keep the accounts."}},"required":["budget_id"],"additionalProperties":false}},"new_plans":{"type":"array","maxItems":20,"description":"Plans: money the user expects again and again, such as rent or salary, as list_plans shows them. forecast counts them.","items":{"type":"object","properties":{"name":{"type":"string","maxLength":60,"description":"What it is for, e.g. Rent, on one line."},"account_id":{"type":"string","description":"The user's account the money leaves or reaches, ID from list_accounts."},"account_name":{"type":"string","description":"Optional: its name from list_accounts, checked against the ID."},"direction":{"type":"string","enum":["out","in"],"description":"out: money the user pays, in: money the user gets."},"amount":{"type":"string","description":"Only an amount the user named: exact decimal text with a dot, above zero, no sign, e.g. 850.00. Never compute it yourself; use amount_from_transaction_id instead."},"amount_from_transaction_id":{"type":"string","description":"Or take the amount from this entry of the account, ID from search_transactions, e.g. the last rent paid. KassenSturz reads its amount."},"tolerance":{"type":"string","description":"Optional: how much an entry may differ from the amount and still count, e.g. 5.00, only as the user said. Default 0."},"category_id":{"type":"string","description":"Optional: the category a matching entry gets, ID from list_categories, in the account's currency."},"category_name":{"type":"string","description":"Optional: its name from list_categories, checked against the ID."},"every":{"type":"integer","minimum":1,"maximum":52,"description":"How many units from one due day to the next. Default 1."},"unit":{"type":"string","enum":["week","month","year"]},"first_due":{"type":"string","description":"The first day it is due, YYYY-MM-DD; the later ones follow from every and unit."},"ends":{"type":"string","description":"Optional: the last day it may be due, YYYY-MM-DD. Leave it out if it doesn't end."},"paid_to":{"type":"string","maxLength":140,"description":"Optional, only with direction out: who is paid, as the bank names them (other_party_name in search_transactions). Then only entries from them count."},"received_from":{"type":"string","maxLength":140,"description":"Optional, only with direction in: who pays, as the bank names them."}},"required":["name","account_id","direction","unit","first_due"],"additionalProperties":false}},"edit_plans":{"type":"array","maxItems":20,"description":"Change plans the user has, by plan_id from list_plans. Give only what changes.","items":{"type":"object","properties":{"plan_id":{"type":"string","description":"The plan to change, ID from list_plans, once per call."},"name":{"type":"string","maxLength":60,"description":"Its new name, on one line."},"amount":{"type":"string","description":"Only a new amount the user named: exact decimal text with a dot, above zero, no sign. Never compute it yourself."},"amount_from_transaction_id":{"type":"string","description":"Or take the new amount from this entry of the plan's account, ID from search_transactions."},"tolerance":{"type":"string","description":"How much an entry may differ, as the user said, e.g. 5.00; 0 for exactly."},"category_id":{"type":"string","description":"The category a matching entry gets, ID from list_categories."},"category_name":{"type":"string","description":"Optional: its name from list_categories, checked against the ID."},"every":{"type":"integer","minimum":1,"maximum":52},"unit":{"type":"string","enum":["week","month","year"]},"ends":{"type":"string","description":"The last day it may be due, YYYY-MM-DD; an empty text: it doesn't end."},"paused":{"type":"boolean","description":"true pauses it, so it is not expected or counted; false lets it go on."}},"required":["plan_id"],"additionalProperties":false}}
},"additionalProperties":false}"#,
};

/// The most changes one set may hold, so the user can still review it. A
/// set that overhauls fifty Rules, deleting and making each, is 100 changes
/// before anything else (M6-B191, D-627).
pub const MAX_CHANGES: usize = 200;

/// The most transactions one set may add, and the most it may remove (D-258).
const MAX_CASH_CHANGES: usize = 20;

/// The most charts one set may propose (D-282).
const MAX_NEW_VIEWS: usize = 3;

use budgets::MAX_BUDGETS;

/// The lists of [`PROPOSE_CHANGES`] and the permission each needs (D-239).
pub(crate) const SECTIONS: [(&str, Permission); 27] = [
    ("new_categories", Permission::NewCategories),
    ("edit_categories", Permission::EditCategories),
    ("new_rules", Permission::NewRules),
    ("edit_rules", Permission::EditRules),
    ("move_rules", Permission::EditRules),
    ("delete_rules", Permission::DeleteRules),
    ("categorize", Permission::SortTransactions),
    ("delete_categories", Permission::DeleteCategories),
    ("new_accounts", Permission::NewAccounts),
    ("edit_accounts", Permission::EditAccounts),
    ("edit_transactions", Permission::SortTransactions),
    ("new_transactions", Permission::NewTransactions),
    ("delete_transactions", Permission::DeleteTransactions),
    ("new_views", Permission::NewViews),
    ("edit_views", Permission::EditViews),
    ("delete_views", Permission::DeleteViews),
    ("new_budgets", Permission::NewBudgets),
    ("edit_budgets", Permission::EditBudgets),
    (planned::NEW_LIST, Permission::NewPlans),
    (planned::EDIT_LIST, Permission::EditPlans),
    (sort_rules::LIST, Permission::SortTransactions),
    (joins::LIST, Permission::JoinTransfers),
    (tags::NEW_LIST, Permission::NewTags),
    (tags::LIST, Permission::TagTransactions),
    (splits::LIST, Permission::SplitTransactions),
    (bills::LIST, Permission::AttachBills),
    (filing::LIST, Permission::FileBills),
];

/// [`PROPOSE_CHANGES`] as a model is offered it when the user allows only
/// some kinds of change (D-239): the lists of the others are left out, so
/// the model is never told about what it may not do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProposeSpec {
    /// Its name, that of [`PROPOSE_CHANGES`].
    pub name: &'static str,
    /// What it does, for the model.
    pub description: String,
    /// Its arguments as a JSON Schema object.
    pub parameters: String,
}

/// The fields of a transaction `edit_transactions` can change, with the
/// property of the call each one is (D-257). The category is changed by
/// `categorize`.
const EDITABLE_FIELDS: [(Field, &str); 5] = [
    (Field::Amount, "amount"),
    (Field::Date, "date"),
    (Field::Payee, "payee"),
    (Field::Account, "account_id"),
    (Field::Note, "note"),
];

/// Whether the AI may edit transactions under `allowed`: Transactions,
/// Change is on and at least one field isn't locked (D-257).
pub fn edits_allowed(allowed: Permissions) -> bool {
    allowed.allows(Permission::SortTransactions)
        && EDITABLE_FIELDS
            .iter()
            .any(|(field, _)| !allowed.locked(*field))
}

/// The properties of a new transaction the AI may write, with the field
/// each one is (D-258). Without the account, the day and the amount nothing
/// can be added, so a lock on one of them leaves the list out.
const NEW_TRANSACTION_FIELDS: [(Field, &str); 6] = [
    (Field::Account, "account_id"),
    (Field::Date, "date"),
    (Field::Amount, "amount"),
    (Field::Payee, "payee"),
    (Field::Note, "note"),
    (Field::Category, "category_id"),
];

/// Whether the AI may add transactions under `allowed`: Transactions, Add
/// is on and the account, the day and the amount aren't locked (D-258).
pub fn adds_allowed(allowed: Permissions) -> bool {
    allowed.allows(Permission::NewTransactions)
        && ![Field::Account, Field::Date, Field::Amount]
            .into_iter()
            .any(|field| allowed.locked(field))
}

/// Whether the list `name`, which needs `permission`, may be prepared under
/// `allowed`: its cell is on, and for sorting transactions the Category
/// field isn't locked, for editing them some field isn't (D-252, D-257).
fn section_allowed(allowed: Permissions, name: &str, permission: Permission) -> bool {
    match name {
        "categorize" | sort_rules::LIST => allowed.sorts(),
        "edit_transactions" => edits_allowed(allowed),
        "new_transactions" => adds_allowed(allowed),
        splits::LIST => splits_allowed(allowed),
        tags::NEW_LIST => new_tags_allowed(allowed),
        _ => allowed.allows(permission),
    }
}

/// Whether the AI may make new tags under `allowed`: its own cell is on,
/// and so is tagging, since a new tag is made only together with a
/// transaction it goes on (D-830).
fn new_tags_allowed(allowed: Permissions) -> bool {
    allowed.allows(Permission::NewTags) && allowed.allows(Permission::TagTransactions)
}

/// Whether the AI may break transactions into parts: its cell is on and the
/// Category field is unlocked (D-737, D-1010). Amount may stay locked because
/// the account split never changes and the parts must add up to its exact
/// minor units.
pub fn splits_allowed(allowed: Permissions) -> bool {
    allowed.allows(Permission::SplitTransactions) && !allowed.locked(Field::Category)
}

/// What a list of transactions says when the user locked some of its
/// fields: they are left out, and where the user unlocks them (D-676).
const LOCKED_NOTE: &str = "Fields the user locked against the AI in the settings are left \
    out; the user can unlock them under Settings › AI provider and privacy › What the AI may \
    do.";

/// What a model is offered for preparing changes under `allowed`, or
/// `None` when nothing may be prepared: then the function isn't offered
/// at all, and is refused if it is called (D-239).
pub fn propose_spec(allowed: Permissions) -> Option<ProposeSpec> {
    if !allowed.can_change() {
        return None;
    }
    let mut parameters: Value =
        serde_json::from_str(PROPOSE_CHANGES.parameters).expect("the parameters are JSON");
    let properties = parameters
        .get_mut("properties")
        .and_then(Value::as_object_mut)
        .expect("the parameters have properties");
    for (name, permission) in SECTIONS {
        if !section_allowed(allowed, name, permission) {
            properties.remove(name);
        }
    }
    // Charts have a function of their own (D-352): a user who allows only
    // them is offered `propose_view` and not this one.
    if properties.is_empty() {
        return None;
    }
    // A locked field is not offered either (D-257).
    if let Some(list) = properties.get_mut("edit_transactions") {
        let mut locked = false;
        if let Some(fields) = list
            .get_mut("items")
            .and_then(|items| items.get_mut("properties"))
            .and_then(Value::as_object_mut)
        {
            for (field, key) in EDITABLE_FIELDS {
                if allowed.locked(field) {
                    locked |= fields.remove(key).is_some();
                }
            }
            names::without_orphans(fields);
        }
        // Which setting leaves fields out, not which fields (D-676).
        if locked {
            list["description"] = json!(LOCKED_NOTE);
        }
    }
    if let Some(list) = properties.get_mut("new_transactions") {
        let mut locked = false;
        if let Some(fields) = list
            .get_mut("items")
            .and_then(|items| items.get_mut("properties"))
            .and_then(Value::as_object_mut)
        {
            for (field, key) in NEW_TRANSACTION_FIELDS {
                if allowed.locked(field) {
                    locked |= fields.remove(key).is_some();
                }
            }
            names::without_orphans(fields);
        }
        // Which setting leaves fields out, not which fields (D-676).
        if locked {
            list["description"] = json!(LOCKED_NOTE);
        }
    }
    // A part's name is its note: a locked Note leaves it out (D-737).
    if allowed.locked(Field::Note)
        && let Some(part) = properties
            .get_mut(splits::LIST)
            .and_then(|list| list.pointer_mut("/items/properties/parts/items/properties"))
            .and_then(Value::as_object_mut)
    {
        part.remove("name");
        properties[splits::LIST]["description"] = json!(format!(
            "{} {LOCKED_NOTE}",
            properties[splits::LIST]["description"]
                .as_str()
                .unwrap_or_default()
        ));
    }
    // Do not point `attach_bills` at `file_bills` when `file_bills` is not
    // offered in this schema (B-471, D-1010): keeps `propose_spec` with
    // FileBills off free of `file_bills` while matching `PROPOSE_CHANGES` when
    // everything is enabled.
    if properties.contains_key(bills::LIST) && !properties.contains_key(filing::LIST) {
        properties[bills::LIST]["description"] = json!(
            "Link a bill from the user's bill folder (bill_folder) to the transaction it was \
             paid with, after reading it with read_bill or yourself. KassenSturz stores only the \
             link; the file stays where it is. Find the transaction by the bill's reference with \
             search_transactions; a bill that matches nothing is not attached."
        );
    }
    // Nothing to point at without new tags: their keys (D-830).
    if !new_tags_allowed(allowed)
        && let Some(item) = properties
            .get_mut(tags::LIST)
            .and_then(|list| list.pointer_mut("/items/properties"))
            .and_then(Value::as_object_mut)
    {
        item.remove("add_new_tags");
        properties[tags::LIST]["description"] = json!(
            "Put tags on whole transactions or take them off. Only tags the user has, IDs from \
             list_tags; never make up a tag. A part's own tags stay. A transaction can be in \
             only one change of the call."
        );
    }
    if !allowed.allows(Permission::NewCategories) {
        // Nothing to point at: the keys of new categories.
        for list in properties.values_mut() {
            if let Some(item) = list
                .get_mut("items")
                .and_then(|items| items.get_mut("properties"))
                .and_then(Value::as_object_mut)
            {
                item.remove("new_category");
                item.remove("new_parent");
            }
        }
        if let Some(part) = properties
            .get_mut(splits::LIST)
            .and_then(|list| list.pointer_mut("/items/properties/parts/items/properties"))
            .and_then(Value::as_object_mut)
        {
            part.remove("new_category");
        }
    }
    let kinds: Vec<&str> = [
        (allowed.allows(Permission::NewCategories), "new categories"),
        (
            allowed.allows(Permission::EditCategories),
            "renaming or moving categories",
        ),
        (
            allowed.allows(Permission::NewRules),
            "new Rules that sort future transactions into a category",
        ),
        (
            allowed.allows(Permission::EditRules),
            "changing or moving existing Rules",
        ),
        (allowed.allows(Permission::DeleteRules), "deleting Rules"),
        (
            allowed.sorts(),
            "a category for transactions you found with search_transactions",
        ),
        (
            allowed.sorts(),
            // Short: the description is near the 4,000 characters some AI
            // tools still take whole (M6-B201); the list's schema says more.
            "sorting with Rules",
        ),
        (
            allowed.allows(Permission::DeleteCategories),
            "deleting categories that nothing uses",
        ),
        (allowed.allows(Permission::NewAccounts), "new accounts"),
        (
            allowed.allows(Permission::EditAccounts),
            // Short (M6-B231): edit_accounts' schema says what changes.
            "renaming, closing, reopening or retyping accounts",
        ),
        (
            edits_allowed(allowed),
            // Short (M6-B231): the IDs come from search_transactions, as
            // its schema says.
            "changing fields of transactions",
        ),
        (adds_allowed(allowed), "writing down purchases in cash"),
        (
            allowed.allows(Permission::DeleteTransactions),
            "removing cash entries the user made by hand",
        ),
        (
            allowed.allows(Permission::DeleteViews),
            "deleting saved charts",
        ),
        (allowed.allows(Permission::NewBudgets), "new budgets"),
        (
            allowed.allows(Permission::EditBudgets),
            // Short (M6-B231): edit_budgets' schema says from when.
            "changing budgets",
        ),
        // One entry for both, as for bills (M6-B231).
        match (
            allowed.allows(Permission::NewPlans),
            allowed.allows(Permission::EditPlans),
        ) {
            (true, true) => (true, "new or changed plans"),
            (true, false) => (true, "new plans"),
            (false, true) => (true, "changing plans"),
            (false, false) => (false, ""),
        },
        (
            allowed.allows(Permission::JoinTransfers),
            // Short, as "sorting with Rules": the list's schema says more.
            "joining Transfers",
        ),
        (
            allowed.allows(Permission::TagTransactions),
            // new_tags' own schema says what it makes: the description is
            // within a few characters of the 4,000 some AI tools take whole
            // (M6-B231, D-830).
            "tagging transactions",
        ),
        (splits_allowed(allowed), "splitting transactions"),
        // One entry for both, so the description stays short enough to
        // arrive whole (M6-B231).
        match (
            allowed.allows(Permission::AttachBills),
            allowed.allows(Permission::FileBills),
        ) {
            (true, true) => (true, "attaching and filing bills"),
            (true, false) => (true, "attaching bills"),
            (false, true) => (true, "filing bills"),
            (false, false) => (false, ""),
        },
    ]
    .into_iter()
    .filter(|(on, _)| *on)
    .map(|(_, text)| text)
    .collect();
    // One line per point, grouped by what it is about, so a model finds the
    // rule for a list without reading one long paragraph (B2 of the US1
    // tool review).
    let mut description = format!(
        "Prepares changes to the user's book for the user to review: {}, and nothing else; \
         the user has not allowed other kinds of change, so don't try them. Nothing changes \
         until the user confirms them in KassenSturz's window, and the user may refuse them.",
        kinds.join(", ")
    );
    let mut general: Vec<&str> = Vec::new();
    let mut transactions: Vec<&str> = Vec::new();
    let mut rules: Vec<&str> = Vec::new();
    let mut budgets: Vec<&str> = Vec::new();
    let mut accounts: Vec<&str> = Vec::new();
    general.push(
        "Categories, Rules and accounts are named by the IDs that list_categories, list_rules \
         and list_accounts give.",
    );
    general.push("Prepare everything that belongs together in one call.");
    if allowed.allows(Permission::NewCategories) {
        general.push(
            "A new category has a key of your choice, which the other lists use as \
             new_category (or new_parent).",
        );
    }
    if allowed.allows(Permission::DeleteRules) || allowed.allows(Permission::DeleteCategories) {
        general
            .push("A Rule or category that a call deletes can't also be changed or moved in it.");
    }
    if allowed.allows(Permission::EditViews) {
        // The IDs of delete_views are explained in its schema (D-681).
        general.push("A chart is prepared or changed (view_id) with propose_view, not here.");
    } else if allowed.allows(Permission::NewViews) {
        general.push("A chart is prepared with propose_view, not here.");
    }
    if allowed.sorts() {
        transactions.push(
            "categorize: only a transaction with one category, or none yet, can get another \
             one; a transfer between the user's own accounts can't.",
        );
    }
    if edits_allowed(allowed) {
        transactions.push(
            "edit_transactions: only the fields it offers can be changed, and the amount and \
             the account only of a plain transaction with one account and one category, never \
             of a transfer.",
        );
    }
    if adds_allowed(allowed) {
        transactions.push(
            "new_transactions: only the user's own purchases in cash, only in a cash account \
             (list_accounts gives each account's type).",
        );
    }
    if allowed.allows(Permission::DeleteTransactions) {
        transactions.push(
            "delete_transactions: only a transaction of a cash account that the user entered by \
             hand can be removed, never one a bank delivered.",
        );
    }
    if allowed.allows(Permission::NewRules) {
        rules.push(if allowed.allows(Permission::EditRules) {
            "Rules are checked in order and the first that matches wins, so a new Rule goes last \
             until you move it with move_rules."
        } else {
            "Rules are checked in order and the first that matches wins, so a new Rule goes last."
        });
        rules.push(
            "A condition tests the payee, other_party_name (what the bank named the other \
             party; search_transactions shows it when it differs from the payee) or bank_text, \
             or whether money came in or went out.",
        );
        rules.push(
            "A new Rule can sit inside another (parent_rule_id, or new_parent_rule with the key \
             of a Rule earlier in new_rules): a sub-Rule is checked only when its parent \
             matched.",
        );
        rules.push(
            "One Rule with a matches_pattern condition or many conditions is better than a \
             second Rule with a number in its name.",
        );
    }
    if allowed.allows(Permission::NewRules) && allowed.allows(Permission::DeleteRules) {
        rules.push(
            "A Rule's name is used once among Rules next to each other, ignoring capitals; to \
             replace a Rule by a new one of the same name, delete the old one in the same call.",
        );
    }
    if allowed.allows(Permission::EditRules) {
        rules.push(
            "edit_rules: conditions replace all of a Rule's conditions, so list every one to \
             keep, and only for a Rule that list_rules shows with \"conditions_complete\": true; \
             add_conditions and remove_conditions change single ones of any Rule.",
        );
        rules.push("One call can both change and move a Rule.");
    }
    if allowed.allows(Permission::NewBudgets) || allowed.allows(Permission::EditBudgets) {
        // Short: with every cell on and no field locked the description
        // reached 4,201 characters (M6-B231); each list's schema says more.
        budgets.push(
            "A budget is what the user plans to spend on spending categories each month, \
             quarter or year, optionally only from some of their accounts.",
        );
        budgets.push(
            "For its amount use based_on, so KassenSturz computes it; give amount only for a \
             figure the user named, never one you computed.",
        );
        budgets
            .push("Give a name only when the user asked for one. A budget is never deleted here.");
    }
    if allowed.allows(Permission::NewPlans) || allowed.allows(Permission::EditPlans) {
        // Short, as for budgets (M6-B231): each list's schema says more.
        general.push(
            "A plan's amount is one the user named or amount_from_transaction_id, never one \
             you computed.",
        );
    }
    if allowed.allows(Permission::NewAccounts) {
        accounts
            .push("A new account has only a name, a type and a currency; the user adds the rest.");
    }
    if allowed.allows(Permission::EditAccounts) {
        accounts
            .push("An account is never deleted, only closed, and only when its balance is zero.");
    }
    for (heading, lines) in [
        ("In general", general),
        ("Transactions", transactions),
        ("Rules", rules),
        ("Budgets", budgets),
        ("Accounts", accounts),
    ] {
        if lines.is_empty() {
            continue;
        }
        description.push_str(&format!("\n\n{heading}:"));
        for line in lines {
            description.push_str("\n- ");
            description.push_str(line);
        }
    }
    Some(ProposeSpec {
        name: PROPOSE_CHANGES.name,
        description,
        parameters: parameters.to_string(),
    })
}

/// The most characters of a name or a condition's text.
const MAX_NAME_CHARS: usize = 100;

/// The most characters of a new category's key.
const MAX_KEY_CHARS: usize = 40;

/// The most conditions of one Rule. The app sets no limit; this one keeps
/// the review readable, and a pattern condition replaces many others
/// (M6-B191, D-627).
const MAX_CONDITIONS: usize = 100;

/// The most characters of a pattern, against 100 for any other text.
pub(crate) const MAX_PATTERN_CHARS: usize = 1000;

/// The names of every argument [`PROPOSE_CHANGES`] takes, at any depth:
/// the keywords of `ai-tools.bad-argument` for it.
#[cfg(test)]
pub(crate) const ARGUMENTS: &[&str] = &[
    "edit_categories",
    "new_parent",
    "to_top",
    "edit_rules",
    "rule_id",
    "move_rules",
    "position",
    "delete_rules",
    "new_categories",
    "key",
    "name",
    "parent_rule_id",
    "new_parent_rule",
    "parent_id",
    "income",
    "currency",
    "new_rules",
    "match",
    "conditions",
    "add_conditions",
    "remove_conditions",
    "category_name",
    "parent_name",
    "account_name",
    "rule_name",
    "parent_rule_name",
    "field",
    "test",
    "text",
    "case_sensitive",
    "money_in",
    "money_out",
    "category_id",
    "new_category",
    "categorize",
    "transaction_id",
    "delete_categories",
    "new_accounts",
    "type",
    "edit_accounts",
    "account_id",
    "closed",
    "edit_transactions",
    "new_transactions",
    "delete_transactions",
    "date",
    "payee",
    "note",
    "amount",
    "account_id",
    "new_views",
    "edit_views",
    "delete_views",
    "view_id",
    "title",
    "dataset",
    "chart",
    "grouping",
    "measure",
    "compare",
    "period",
    "new_budgets",
    "edit_budgets",
    "budget_id",
    "category_ids",
    "account_ids",
    "every",
    "salary_day",
    "first_day",
    "last_day",
    "based_on",
    "round_to",
    "carry_over",
    "new_plans",
    "edit_plans",
    "plan_id",
    "direction",
    "amount_from_transaction_id",
    "tolerance",
    "unit",
    "first_due",
    "ends",
    "paid_to",
    "received_from",
    "paused",
    "sort_with_rules",
    "sort_again",
    "join_transfers",
    "other_transaction_id",
    "tag_transactions",
    "add_tag_ids",
    "add_new_tags",
    "new_tags",
    "remove_tag_ids",
    "split_transactions",
    "parts",
    "attach_bills",
    "file",
    "file_bills",
    "bill_total",
    "bill_currency",
];

/// One change of a set, as the user reviews it. Every text in it came from
/// the model or the book: shown as plain text (threat T-08).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProposedChange {
    /// A new category.
    NewCategory(NewCategory),
    /// A category renamed, moved or both.
    EditCategory(EditCategory),
    /// A new Rule, at the end of the list.
    NewRule(NewRule),
    /// An existing Rule changed.
    EditRule(EditRule),
    /// A top-level Rule moved to another place in the list.
    MoveRule(MoveRule),
    /// A Rule deleted.
    DeleteRule(DeleteRule),
    /// A transaction booked to another category, or to one for the first
    /// time.
    Categorize(Categorize),
    /// An empty category deleted.
    DeleteCategory(DeleteCategory),
    /// A new account.
    NewAccount(NewAccount),
    /// An account renamed, closed or opened again.
    EditAccount(EditAccount),
    /// A transaction with some fields changed (D-257).
    EditTransaction(EditTransaction),
    /// A payment in cash written down (D-258).
    NewTransaction(NewTransaction),
    /// A transaction of a cash account removed (D-258).
    DeleteTransaction(DeleteTransaction),
    /// A chart the user may save (M6a.9, D-282).
    NewView(NewView),
    /// A saved chart changed (D-681).
    EditView(EditView),
    /// A saved chart deleted (D-681).
    DeleteView(DeleteView),
    /// A new budget (M6c.11, D-358).
    NewBudget(NewBudget),
    /// A budget's amount or carry over changed from one period on
    /// (M6c.11, D-358).
    EditBudget(EditBudget),
    /// A new planned payment (US7, B-357, D-814).
    NewPlan(NewPlan),
    /// A planned payment changed (US7, B-357, D-814).
    EditPlan(EditPlan),
    /// The transactions already in the book sorted with the user's Rules
    /// (US2.9, D-682).
    SortWithRules(SortWithRules),
    /// Two sides of a move between the user's accounts joined as one
    /// Transfer (US3.3, D-693).
    JoinTransfer(JoinTransfer),
    /// Tags put on a whole transaction or taken off it (US5.2, D-744).
    TagTransaction(TagTransaction),
    /// A new tag for transactions of the set (D-830), made before they are
    /// tagged.
    NewTag(NewTag),
    /// A transaction broken into parts, or joined back into one (US5.1,
    /// D-737).
    SplitTransaction(SplitTransaction),
    /// A bill from the bill folder linked to a transaction (US5.13,
    /// D-739).
    AttachBill(AttachBill),
    /// A bill from the receipt inbox filed into the archive and linked to
    /// a transaction (US7, #333, D-752).
    FileBill(FileBill),
}

/// A new category.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewCategory {
    /// The ID it will have.
    pub id: AccountId,
    /// Its name, with the names of the categories above it first.
    pub path: Vec<String>,
    /// The category it goes inside, if any.
    pub parent: Option<AccountId>,
    /// An income category, or a spending one.
    pub income: bool,
    /// Its currency.
    pub currency: CurrencyCode,
}

/// A category renamed, moved or both. Its subcategories and transactions go
/// with it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EditCategory {
    /// The category.
    pub id: AccountId,
    /// Its path before: the names above it first, its own last.
    pub before: Vec<String>,
    /// Its path after.
    pub after: Vec<String>,
    /// Its new name, if it is renamed.
    name: Option<String>,
    /// Its new place, if it moves: the category it goes inside, `None` for
    /// the top level.
    parent: Option<Option<AccountId>>,
    /// The category as the user reviewed it: applying fails if it changed
    /// since.
    reviewed: Account,
}

/// An existing Rule changed. What it booked earlier stays as it is (Q-044).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EditRule {
    /// The Rule as it was.
    pub before: Rule,
    /// The category it booked to before, as a path, if it booked to one.
    pub before_category: Option<Vec<String>>,
    /// The Rule as it will be.
    pub rule: Rule,
    /// The category it books to, as a path, if it books to one.
    pub category: Option<Vec<String>>,
    /// The names of the tags it added before, in its order (D-827).
    pub before_tags: Vec<String>,
    /// The names of the tags it adds, in its order.
    pub tags: Vec<String>,
    /// The places, from 1 and in order, of the conditions of `before` that
    /// `remove_conditions` takes away (US3.5): `check_only` names these
    /// conditions as `list_rules` shows them.
    pub removed_conditions: Vec<usize>,
    /// How many transactions already in the book the changed Rule's
    /// conditions fit, as the Rule editor counts them (B-249).
    pub catches: usize,
}

/// A top-level Rule moved.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MoveRule {
    /// The Rule.
    pub id: RuleId,
    /// Its name.
    pub name: String,
    /// Its place before, counted from 1 among the top-level Rules.
    pub from: usize,
    /// Its place after.
    pub to: usize,
}

/// A Rule deleted. What it booked stays as it is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeleteRule {
    /// The Rule as it is, so the user sees what goes.
    pub rule: Rule,
    /// The category it books to, as a path, if it books to one.
    pub category: Option<Vec<String>>,
}

/// A new Rule.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewRule {
    /// The Rule, which books to a category, or only adds tags (D-827).
    pub rule: Rule,
    /// That category's path, new or not; `None` for a Rule that only adds
    /// tags.
    pub category: Option<Vec<String>>,
    /// The names of the tags it adds, in its order (D-827).
    pub tags: Vec<String>,
    /// The Rule it sits inside, if it is a sub-Rule: one of the book's, or a
    /// new one earlier in the set (M6-B191, D-628).
    pub parent: Option<RuleId>,
    /// That Rule's name, for the review.
    pub inside: Option<String>,
    /// How many transactions already in the book its conditions fit, as the
    /// Rule editor counts them (B-249).
    pub catches: usize,
}

/// A transaction that gets a category.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Categorize {
    /// The transaction.
    pub transaction: TransactionId,
    /// The day the user's account shows it.
    pub date: Date,
    /// Its payee, if any.
    pub payee: Option<String>,
    /// The user's account the money moved in or out of.
    pub account: String,
    /// What it did to that account, in the account's currency: positive
    /// for money in (D-065: the front end writes it as text).
    pub amount: Money,
    /// The category's path before, `None` for "no category yet".
    pub before: Option<Vec<String>>,
    /// The category's path after.
    pub after: Vec<String>,
    /// The category it gets.
    pub category: AccountId,
    /// The transaction as the user reviewed it: applying fails if it
    /// changed since.
    reviewed: Transaction,
    /// Its part that gets the category.
    part: SplitId,
}

/// The changes a model prepared, checked against the book. Only
/// [`propose`] makes one, and only [`ChangeSet::apply_on`] (or `apply`) changes
/// the book.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChangeSet {
    changes: Vec<ProposedChange>,
    /// The top-level Rules in the order the set was checked against: moving
    /// and deleting Rules applies only to a list in this order.
    rule_order: Vec<RuleId>,
    /// Where each change stands in the model's call, in the order of
    /// `changes` (D-297).
    slots: Vec<Slot>,
    /// The model's call and what the user changed in it (D-293).
    call: edits::Call,
}

/// The user's yes to one change set. Only the confirm button of the
/// KassenSturz window makes one (D-171): never the chat, the MCP server or
/// anything a model can reach, which M5.12 checks.
#[derive(Debug)]
pub struct Confirmed(());

impl Confirmed {
    /// The user pressed the confirm button for the set on the screen.
    pub fn by_the_user() -> Self {
        Self(())
    }
}

/// What the call prepared: the set for the user, and the answer for the
/// model, which says that it waits for the user.
#[derive(Clone, Debug, PartialEq)]
pub struct Proposal {
    /// The set to review.
    pub changes: ChangeSet,
    /// The model's answer to its call.
    pub output: Output,
}

/// Why a change set wasn't applied. Nothing of it was: the book is as it
/// was before.
#[derive(Debug)]
pub enum ChangeError {
    /// The book changed since the set was prepared: a transaction in it
    /// was changed or removed.
    OutOfDate,
    /// A budget in the set was changed or removed since it was prepared,
    /// or the period it was prepared in is over (M6-B224, #691): its own
    /// code, so the user is told about the budget, not a transaction.
    BudgetOutOfDate,
    /// The book refused a change, e.g. because the user added a category
    /// of the same name since.
    NotApplied(StoreError),
    /// The set holds a kind of change the user doesn't allow now: they
    /// turned it off after it was prepared (D-239).
    NotAllowed,
}

impl From<StoreError> for ChangeError {
    fn from(error: StoreError) -> Self {
        Self::NotApplied(error)
    }
}

impl core::fmt::Display for ChangeError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(self.report().code)
    }
}

impl std::error::Error for ChangeError {}

impl Report for ChangeError {
    fn report(&self) -> ErrorReport {
        match self {
            Self::OutOfDate => ErrorReport::new("ai-changes.out-of-date"),
            Self::BudgetOutOfDate => ErrorReport::new("ai-changes.budget-out-of-date"),
            Self::NotAllowed => ErrorReport::new("ai-changes.not-allowed"),
            Self::NotApplied(error) => {
                ErrorReport::new("ai-changes.not-applied").caused_by(error.report())
            }
        }
    }
}

impl ChangeSet {
    /// The changes, in the order they are applied: new categories, edited
    /// categories, new Rules, edited, deleted and moved Rules, then the
    /// transactions.
    pub fn changes(&self) -> &[ProposedChange] {
        &self.changes
    }

    /// Whether every change in the set is of a kind the user allows under
    /// `allowed`. The chat and the request files check this again when the
    /// user confirms, so turning a permission off also stops what was
    /// prepared earlier (D-239).
    pub fn check_allowed(&self, allowed: Permissions) -> Result<(), ChangeError> {
        let permitted = self.changes.iter().all(|change| match change {
            ProposedChange::NewCategory(_) => allowed.allows(Permission::NewCategories),
            ProposedChange::EditCategory(_) => allowed.allows(Permission::EditCategories),
            ProposedChange::NewRule(_) => allowed.allows(Permission::NewRules),
            ProposedChange::EditRule(_) | ProposedChange::MoveRule(_) => {
                allowed.allows(Permission::EditRules)
            }
            ProposedChange::DeleteRule(_) => allowed.allows(Permission::DeleteRules),
            ProposedChange::Categorize(_) => allowed.sorts(),
            ProposedChange::EditTransaction(edit) => {
                allowed.allows(Permission::SortTransactions)
                    && edit.fields().all(|field| !allowed.locked(field))
            }
            ProposedChange::DeleteCategory(_) => allowed.allows(Permission::DeleteCategories),
            ProposedChange::NewAccount(_) => allowed.allows(Permission::NewAccounts),
            ProposedChange::EditAccount(_) => allowed.allows(Permission::EditAccounts),
            // The payee, note and category locks too, as when it was
            // proposed: a set prepared before the user locked them stops
            // here (B-336, D-239).
            ProposedChange::NewTransaction(new) => {
                adds_allowed(allowed)
                    && !(new.payee.is_some() && allowed.locked(Field::Payee))
                    && !(new.note.is_some() && allowed.locked(Field::Note))
                    && !(new.category.is_some() && allowed.locked(Field::Category))
            }
            ProposedChange::DeleteTransaction(_) => allowed.allows(Permission::DeleteTransactions),
            // A description the AI wrote needs Chart descriptions too (D-729).
            ProposedChange::NewView(view) => {
                allowed.allows(Permission::NewViews)
                    && (view.description().is_none() || allowed.allows(Permission::CustomCharts))
            }
            ProposedChange::EditView(view) => {
                allowed.allows(Permission::EditViews)
                    && (!view.writes_description() || allowed.allows(Permission::CustomCharts))
            }
            ProposedChange::DeleteView(_) => allowed.allows(Permission::DeleteViews),
            ProposedChange::NewPlan(_) => allowed.allows(Permission::NewPlans),
            ProposedChange::EditPlan(_) => allowed.allows(Permission::EditPlans),
            ProposedChange::NewBudget(_) => allowed.allows(Permission::NewBudgets),
            ProposedChange::EditBudget(_) => allowed.allows(Permission::EditBudgets),
            ProposedChange::SortWithRules(sort) => sort.allowed(allowed),
            ProposedChange::JoinTransfer(_) => allowed.allows(Permission::JoinTransfers),
            ProposedChange::TagTransaction(tag) => {
                allowed.allows(Permission::TagTransactions)
                    && (tag.added_new.is_empty() || new_tags_allowed(allowed))
            }
            ProposedChange::NewTag(_) => new_tags_allowed(allowed),
            ProposedChange::SplitTransaction(split) => {
                splits_allowed(allowed)
                    && !(split.parts.iter().any(|part| part.name.is_some())
                        && allowed.locked(Field::Note))
            }
            ProposedChange::AttachBill(_) => allowed.allows(Permission::AttachBills),
            ProposedChange::FileBill(_) => allowed.allows(Permission::FileBills),
        });
        if permitted {
            Ok(())
        } else {
            Err(ChangeError::NotAllowed)
        }
    }

    /// The set in a line of plain words for the developer mode's log: what
    /// each change does, with the names and paths the user reads on the
    /// review page.
    pub fn summary(&self) -> String {
        let path = |path: &[String]| path.join(" › ");
        let book_to = |category: &Option<Vec<String>>| {
            category
                .as_deref()
                .map_or_else(String::new, |category| format!(" to {}", path(category)))
        };
        let tag_list = |tags: &[String]| {
            if tags.is_empty() {
                String::new()
            } else {
                format!(" with tags \"{}\"", tags.join("\", \""))
            }
        };
        let parts: Vec<String> = self
            .changes
            .iter()
            .map(|change| match change {
                ProposedChange::NewCategory(new) => {
                    let kind = if new.income { "income" } else { "spending" };
                    format!("new {kind} category \"{}\"", path(&new.path))
                }
                ProposedChange::EditCategory(edit) => format!(
                    "category \"{}\" becomes \"{}\"",
                    path(&edit.before),
                    path(&edit.after)
                ),
                ProposedChange::NewRule(new) => format!(
                    "new Rule \"{}\"{}{}{}",
                    new.rule.name,
                    new.inside
                        .as_ref()
                        .map_or_else(String::new, |inside| format!(" inside \"{inside}\"")),
                    new.category.as_ref().map_or_else(
                        || " only adding tags".to_owned(),
                        |category| format!(" booking to {}", path(category))
                    ),
                    tag_list(&new.tags)
                ),
                ProposedChange::EditRule(edit) => format!(
                    "Rule \"{}\" becomes \"{}\"{}{}",
                    edit.before.name,
                    edit.rule.name,
                    book_to(&edit.category),
                    tag_list(&edit.tags)
                ),
                ProposedChange::MoveRule(moved) => format!(
                    "Rule \"{}\" moves from place {} to {}",
                    moved.name, moved.from, moved.to
                ),
                ProposedChange::DeleteRule(delete) => {
                    format!("delete Rule \"{}\"", delete.rule.name)
                }
                ProposedChange::Categorize(change) => format!(
                    "transaction {} gets category \"{}\"",
                    change.transaction,
                    path(&change.after)
                ),
                ProposedChange::DeleteCategory(delete) => {
                    format!("delete category \"{}\"", path(&delete.path))
                }
                ProposedChange::NewAccount(new) => format!("new account \"{}\"", new.name),
                ProposedChange::EditAccount(edit) => {
                    let mut parts = Vec::new();
                    if edit.renames() {
                        parts.push(format!("becomes \"{}\"", edit.after));
                    }
                    if edit.closed != edit.was_closed {
                        parts.push(
                            if edit.closed {
                                "is closed"
                            } else {
                                "is opened again"
                            }
                            .to_owned(),
                        );
                    }
                    if edit.changes_type() {
                        let name = |t: Option<kassensturz_core::AccountType>| {
                            t.map_or("other", crate::read::account_type)
                        };
                        parts.push(format!(
                            "changes type from {} to {}{}",
                            name(edit.type_before),
                            name(edit.account_type),
                            if edit.changes_kind() {
                                " (its balance now counts as owed instead of had, or the \
                                 other way round; net worth stays the same)"
                            } else {
                                ""
                            }
                        ));
                    }
                    format!("account \"{}\" {}", edit.before, parts.join(" and "))
                }
                ProposedChange::EditTransaction(edit) => format!(
                    "transaction {} changes {}",
                    edit.transaction,
                    edit.fields()
                        .map(Field::name)
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
                ProposedChange::NewTransaction(new) => format!(
                    "new transaction {} in cash account \"{}\"",
                    new.transaction, new.account_name
                ),
                ProposedChange::DeleteTransaction(delete) => {
                    format!("transaction {} is removed", delete.transaction)
                }
                ProposedChange::NewView(new) => format!(
                    "new chart \"{}\" ({} of {}, {})",
                    new.title,
                    new.type_id(),
                    new.dataset_id(),
                    new.period
                ),
                ProposedChange::EditView(edit) => format!(
                    "chart \"{}\" changes to \"{}\" ({} of {}, {})",
                    edit.before,
                    edit.title,
                    edit.type_id(),
                    edit.dataset_id(),
                    edit.period
                ),
                ProposedChange::DeleteView(delete) => {
                    format!("chart \"{}\" is deleted", delete.name)
                }
                // A stretch of days names its last day too (D-688).
                ProposedChange::NewBudget(new) if !new.every.repeats() => format!(
                    "new budget{} for {} from {} to {}{}",
                    budgets::name_text(new.name.as_deref()),
                    budgets::paths_text(&new.paths),
                    new.first_day,
                    new.first_period_end,
                    budgets::accounts_text(&new.account_names)
                ),
                ProposedChange::NewBudget(new) => format!(
                    "new budget{} for {} every {} from {}{}",
                    budgets::name_text(new.name.as_deref()),
                    budgets::paths_text(&new.paths),
                    every_word(new.every),
                    new.first_day,
                    budgets::accounts_text(&new.account_names)
                ),
                ProposedChange::EditBudget(edit) => format!(
                    "budget{} for {} changes{}{}{}",
                    budgets::name_text(edit.name_before.as_deref()),
                    budgets::paths_text(&edit.paths),
                    match &edit.rename {
                        Some(Some(name)) => format!(" its name to \"{name}\""),
                        Some(None) => " to have no name".to_owned(),
                        None => String::new(),
                    },
                    edit.counts
                        .as_ref()
                        .map_or_else(String::new, |counts| format!(
                            " to count {}{}",
                            budgets::paths_text(&counts.paths),
                            if counts.account_names.is_empty() {
                                String::new()
                            } else {
                                format!(" (paid{})", budgets::accounts_text(&counts.account_names))
                            }
                        )),
                    if edit.changes_amount || edit.counts.is_some() {
                        format!(" from {}", edit.from_day)
                    } else {
                        String::new()
                    }
                ),
                ProposedChange::NewPlan(new) => format!(
                    "new plan \"{}\" ({}) in \"{}\" every {} {} from {}",
                    new.plan.name,
                    if new.plan.amount.is_negative() {
                        "out"
                    } else {
                        "in"
                    },
                    new.account_name,
                    new.plan.every,
                    new.plan.unit.word(),
                    new.plan.anchor
                ),
                ProposedChange::EditPlan(edit) => {
                    format!("plan \"{}\" changes", edit.before.name)
                }
                ProposedChange::SortWithRules(sort) => format!(
                    "sort {} transactions{} with {}{}",
                    sort.changes.len(),
                    if sort.tagged.is_empty() {
                        String::new()
                    } else {
                        format!(" and tag {}", sort.tagged.len())
                    },
                    sort.rule_name
                        .as_ref()
                        .map_or_else(|| "all Rules".to_owned(), |name| format!("Rule \"{name}\"")),
                    if sort.sort_again {
                        ", also again what Rules sorted before"
                    } else {
                        ""
                    }
                ),
                ProposedChange::JoinTransfer(join) => format!(
                    "transactions {} and {} become one Transfer",
                    join.transfer.outgoing.transaction, join.transfer.incoming.transaction
                ),
                ProposedChange::NewTag(new) => {
                    format!("new tag \"{}\" on {} transactions", new.name, new.uses)
                }
                ProposedChange::TagTransaction(tag) => format!(
                    "transaction {} tags{}{}{}",
                    tag.transaction,
                    if tag.added.is_empty() {
                        String::new()
                    } else {
                        format!(" + {}", tag.added.join(", "))
                    },
                    if tag.added_new.is_empty() {
                        String::new()
                    } else {
                        format!(" + new {}", tag.added_new.join(", "))
                    },
                    if tag.removed.is_empty() {
                        String::new()
                    } else {
                        format!(" - {}", tag.removed.join(", "))
                    }
                ),
                ProposedChange::SplitTransaction(split) => format!(
                    "transaction {} in {} parts",
                    split.transaction,
                    split.parts.len()
                ),
                ProposedChange::AttachBill(bill) => {
                    format!(
                        "bill {} on transaction {}",
                        bill.file_name, bill.transaction
                    )
                }
                ProposedChange::FileBill(bill) => {
                    format!(
                        "bill {} from the inbox filed with transaction {}",
                        bill.file_name, bill.transaction
                    )
                }
            })
            .collect();
        parts.join("; ")
    }

    /// Applies the set to `book` as [`ChangeSet::apply_on`] does, on the
    /// day each of its budget changes was prepared, so a budget's period
    /// never moved. For tests and the command line; the app's confirm
    /// button uses `apply_on` with the day of the confirm.
    pub fn apply(self, book: &mut Book, confirmed: Confirmed) -> Result<(), ChangeError> {
        self.apply_at(book, confirmed, None)
    }

    /// Applies the set to `book` as one user action, which one undo takes
    /// back (D-198), confirmed on `today`. Everything is applied or
    /// nothing: if the book changed since the set was prepared, or the
    /// book refuses one of the changes, the book stays as it was. A budget
    /// change prepared in a period that is over by `today` is out of date
    /// too (M6-B224): it would start in, or change, a period that is
    /// already over (D-689).
    pub fn apply_on(
        self,
        book: &mut Book,
        confirmed: Confirmed,
        today: Date,
    ) -> Result<(), ChangeError> {
        self.apply_at(book, confirmed, Some(today))
    }

    /// [`ChangeSet::apply_on`], or on the day of the proposal for `None`.
    fn apply_at(
        self,
        book: &mut Book,
        confirmed: Confirmed,
        today: Option<Date>,
    ) -> Result<(), ChangeError> {
        let Confirmed(()) = confirmed;
        // The user left every change out (D-293): nothing to make, and no
        // empty entry in the history.
        if self.changes.is_empty() {
            return Ok(());
        }
        let moves = self
            .changes
            .iter()
            .any(|change| matches!(change, ProposedChange::MoveRule(_)));
        if moves && top_level_rules(book)? != self.rule_order {
            return Err(ChangeError::OutOfDate);
        }
        // The user locked a transaction of the set since it was prepared
        // (D-1018): the set is out of date, and nothing of it is applied.
        if first_locked(book, &self.changes)?.is_some() {
            return Err(ChangeError::OutOfDate);
        }
        // A bill is linked to the transaction the user reviewed it with:
        // one changed since, e.g. another amount or payee, may no longer be
        // what the bill is for, so the set is out of date (B-338). Checked
        // before any change of the set is made, so the set's own changes to
        // the transaction don't count.
        for change in &self.changes {
            let (id, reviewed) = match change {
                ProposedChange::AttachBill(bill) => (bill.transaction, &bill.reviewed),
                ProposedChange::FileBill(bill) => (bill.transaction, &bill.reviewed),
                _ => continue,
            };
            match book.transaction(id) {
                Ok(stored) if stored == *reviewed => {}
                Ok(_) | Err(StoreError::UnknownTransaction(_)) => {
                    return Err(ChangeError::OutOfDate);
                }
                Err(error) => return Err(error.into()),
            }
        }
        // Saved charts' formulas keep naming what they named when the set
        // renames or moves a category or adds one of the same name (D-1021).
        kassensturz_report::keeping_formulas(book, Action::ApplyAiChanges, |book| {
            for change in &self.changes {
                match change {
                    ProposedChange::NewCategory(new) => {
                        book.use_currency(new.currency)?;
                        book.add_account(&Account {
                            id: new.id,
                            name: new.path.last().cloned().unwrap_or_default(),
                            kind: if new.income {
                                AccountKind::Income
                            } else {
                                AccountKind::Expense
                            },
                            currency: new.currency,
                            account_type: None,
                            parent: new.parent,
                            closed: false,
                            number: None,
                            notes: None,
                            institution: None,
                        })?;
                    }
                    ProposedChange::EditCategory(edit) => {
                        if book.account(edit.id)? != edit.reviewed {
                            return Err(ChangeError::OutOfDate);
                        }
                        if let Some(parent) = edit.parent {
                            book.move_category(edit.id, parent)?;
                        }
                        if let Some(name) = &edit.name {
                            book.rename_account(edit.id, name)?;
                        }
                    }
                    // A Rule the AI made or changed stays marked until the
                    // user opens it (B-249).
                    ProposedChange::NewRule(new) => {
                        book.add_rule(&new.rule, new.parent)?;
                        book.mark_rule_made_by_ai(new.rule.id)?;
                    }
                    ProposedChange::EditRule(edit) => {
                        if rule_in_book(book, edit.before.id)? != Some(edit.before.clone()) {
                            return Err(ChangeError::OutOfDate);
                        }
                        book.update_rule(&edit.rule)?;
                        book.mark_rule_made_by_ai(edit.rule.id)?;
                    }
                    ProposedChange::DeleteRule(delete) => {
                        if rule_in_book(book, delete.rule.id)? != Some(delete.rule.clone()) {
                            return Err(ChangeError::OutOfDate);
                        }
                        book.remove_rule(delete.rule.id)?;
                    }
                    ProposedChange::MoveRule(moved) => {
                        let order = top_level_rules(book)?;
                        if order.get(moved.from - 1) != Some(&moved.id) {
                            return Err(ChangeError::OutOfDate);
                        }
                        book.move_rule(moved.id, None, moved.to - 1)?;
                    }
                    ProposedChange::Categorize(change) => {
                        let stored = match book.transaction(change.transaction) {
                            Err(StoreError::UnknownTransaction(_)) => {
                                return Err(ChangeError::OutOfDate);
                            }
                            other => other?,
                        };
                        if stored != change.reviewed {
                            return Err(ChangeError::OutOfDate);
                        }
                        book.update_transaction(&recategorized(change)?)?;
                    }
                    ProposedChange::NewAccount(new) => accounts::apply_new_account(book, new)?,
                    ProposedChange::EditAccount(edit) => accounts::apply_edit_account(book, edit)?,
                    ProposedChange::DeleteCategory(delete) => {
                        accounts::apply_delete_category(book, delete)?;
                    }
                    ProposedChange::EditTransaction(edit) => {
                        let stored = match book.transaction(edit.transaction) {
                            Err(StoreError::UnknownTransaction(_)) => {
                                return Err(ChangeError::OutOfDate);
                            }
                            other => other?,
                        };
                        if stored != edit.reviewed {
                            return Err(ChangeError::OutOfDate);
                        }
                        book.update_transaction(&edit.edited)?;
                    }
                    ProposedChange::NewTransaction(new) => book.add_transaction(&new.built)?,
                    ProposedChange::DeleteTransaction(delete) => {
                        let stored = match book.transaction(delete.transaction) {
                            Err(StoreError::UnknownTransaction(_)) => {
                                return Err(ChangeError::OutOfDate);
                            }
                            other => other?,
                        };
                        if stored != delete.reviewed {
                            return Err(ChangeError::OutOfDate);
                        }
                        book.remove_transaction(delete.transaction)?;
                    }
                    ProposedChange::NewView(new) => {
                        book.add_view(&new.document)?;
                    }
                    ProposedChange::EditView(edit) => views::apply_edit_view(book, edit)?,
                    ProposedChange::DeleteView(delete) => views::apply_delete_view(book, delete)?,
                    ProposedChange::NewBudget(new) => {
                        budgets::apply_new_budget(book, new, today)?;
                    }
                    ProposedChange::EditBudget(edit) => {
                        budgets::apply_edit_budget(book, edit, today)?;
                    }
                    ProposedChange::NewPlan(new) => planned::apply_new(book, new)?,
                    ProposedChange::EditPlan(edit) => planned::apply_edit(book, edit)?,
                    ProposedChange::SortWithRules(sort) => sort_rules::apply(book, sort)?,
                    ProposedChange::JoinTransfer(join) => joins::apply(book, join)?,
                    ProposedChange::NewTag(new) => tags::apply_new(book, new)?,
                    ProposedChange::TagTransaction(tag) => tags::apply(book, tag)?,
                    ProposedChange::SplitTransaction(split) => splits::apply(book, split)?,
                    ProposedChange::AttachBill(bill) => bills::apply(book, bill)?,
                    ProposedChange::FileBill(bill) => filing::apply(book, bill)?,
                }
            }
            Ok(())
        })
    }
}

/// The IDs of the top-level Rules, in the user's order.
fn top_level_rules(book: &Book) -> Result<Vec<RuleId>, StoreError> {
    Ok(book.rules()?.into_iter().map(|node| node.rule.id).collect())
}

/// The Rule with this ID, if the book has it.
fn rule_in_book(book: &Book, id: RuleId) -> Result<Option<Rule>, StoreError> {
    match book.rule(id) {
        Err(StoreError::UnknownRule(_)) => Ok(None),
        other => other.map(Some),
    }
}

/// The reviewed transaction with the part booked to the new category.
/// The refusal for a transaction that another change of the same set
/// already changes (D-693, #718).
fn also_changed() -> ToolError {
    ToolError::NotChangeable {
        argument: "transaction_id",
        reason: "also-changed",
    }
}

fn recategorized(change: &Categorize) -> Result<Transaction, ChangeError> {
    let before = &change.reviewed;
    let splits = before
        .splits()
        .iter()
        .map(|split| {
            if split.id == change.part {
                Split {
                    account: Some(change.category),
                    // A category in the transaction's currency (checked when
                    // proposed) takes no amount in another one.
                    foreign: None,
                    ..split.clone()
                }
            } else {
                split.clone()
            }
        })
        .collect();
    Transaction::new(
        before.id(),
        before.booking_date(),
        before.payee().map(str::to_owned),
        splits,
    )
    .map(|transaction| transaction.with_details_of(before))
    .map_err(|_| ChangeError::OutOfDate)
}

/// Checks a model's call of [`PROPOSE_CHANGES`] against `book` and turns it
/// into a change set for the user to review. The book doesn't change. A
/// list of a kind the user doesn't allow under `allowed` is refused, not
/// left out (D-239). Charts are not among its lists since `propose_view`
/// replaced `new_views` (D-352), so a call with that list is refused.
pub fn propose(
    book: &Book,
    arguments: &Value,
    allowed: Permissions,
) -> Result<Proposal, ToolError> {
    refuse_views(arguments)?;
    propose_with(book, arguments, allowed, None, &Folders::default())
}

/// A model's call of [`PROPOSE_CHANGES`] may not name `new_views` or
/// `edit_views`: charts are prepared and changed with their own function
/// since M6c.8 (D-352, D-681).
fn refuse_views(arguments: &Value) -> Result<(), ToolError> {
    for argument in ["new_views", "edit_views"] {
        if arguments.get(argument).is_some() {
            return Err(ToolError::UnknownArgument {
                argument: Some(argument),
                allowed: Vec::new(),
            });
        }
    }
    Ok(())
}

/// [`propose`] on `today`, the day of this computer's clock: budgets
/// start with the period that contains it and are changed from it on, so
/// only a call that knows the day may prepare them (D-394).
pub fn propose_on(
    book: &Book,
    arguments: &Value,
    allowed: Permissions,
    today: Date,
) -> Result<Proposal, ToolError> {
    refuse_views(arguments)?;
    propose_with(book, arguments, allowed, Some(today), &Folders::default())
}

/// Checks a call of one of the two functions that prepare changes, by its
/// name: [`PROPOSE_CHANGES`] (on `today`) or `propose_view`. The MCP server
/// and the request files use it, since a request names its function
/// (D-352, D-393).
pub fn prepare_named(
    book: &Book,
    name: &str,
    arguments: &Value,
    allowed: Permissions,
    today: Date,
) -> Result<Proposal, ToolError> {
    prepare_named_with_bills(book, name, arguments, allowed, today, None)
}

/// [`prepare_named`] for the user's own AI tools, which may also attach
/// bills from the bill folder `bill_folder` (the user's choice, if any;
/// US5.13, D-739). The MCP server and the window's check of its requests
/// use it; the chat never does, so it never attaches a bill.
pub fn prepare_named_with_bills(
    book: &Book,
    name: &str,
    arguments: &Value,
    allowed: Permissions,
    today: Date,
    bill_folder: Option<&Path>,
) -> Result<Proposal, ToolError> {
    let folders = Folders {
        bills: bill_folder.map(Path::to_path_buf),
        ..Folders::default()
    };
    prepare_named_with_folders(book, name, arguments, allowed, today, &folders)
}

/// The folders on this computer that the user's own AI tools may take
/// bills from: the bill folder (D-739), and the receipt inbox with its
/// archive (US7, #333, D-752). The chat never gets any.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Folders {
    /// The bill folder, for `attach_bills`.
    pub bills: Option<PathBuf>,
    /// The receipt inbox, for `file_bills`.
    pub inbox: Option<PathBuf>,
    /// The archive the receipt inbox files into.
    pub archive: Option<PathBuf>,
}

/// [`prepare_named_with_bills`] with every folder the user chose for
/// bills: the MCP server and the window's check of its requests use it.
pub fn prepare_named_with_folders(
    book: &Book,
    name: &str,
    arguments: &Value,
    allowed: Permissions,
    today: Date,
    folders: &Folders,
) -> Result<Proposal, ToolError> {
    match name {
        _ if name == PROPOSE_CHANGES.name => {
            refuse_views(arguments)?;
            propose_with(book, arguments, allowed, Some(today), folders)
        }
        PROPOSE_VIEW_NAME => propose_view(book, arguments, allowed, today),
        _ => Err(ToolError::UnknownFunction),
    }
}

/// Prepares a change set from a call of the lists of [`build`] without a
/// day: the one `propose_view` makes of its call, with the chart in
/// `new_views`, and the tests of the lists.
fn prepare(book: &Book, arguments: &Value, allowed: Permissions) -> Result<Proposal, ToolError> {
    propose_with(book, arguments, allowed, None, &Folders::default())
}

fn propose_with(
    book: &Book,
    arguments: &Value,
    allowed: Permissions,
    today: Option<Date>,
    folders: &Folders,
) -> Result<Proposal, ToolError> {
    // The names next to IDs are checked here and taken out, so the set
    // keeps the call without them (D-675).
    let arguments = &names::take_names(book, arguments)?;
    let Built {
        changes,
        rule_order,
    } = build(book, arguments, allowed, today, folders)
        .map_err(|error| hide_spending(error, allowed))?;
    if changes.is_empty() {
        return Err(ToolError::BadArgument {
            argument: "arguments",
        });
    }
    if let Some(transaction) = first_locked(book, &changes)? {
        return Err(ToolError::TransactionLocked { transaction });
    }
    let mut figures = Figures::new();
    let total = u64::try_from(changes.len()).unwrap_or(u64::MAX);
    figures.add_count(total);
    let output = Output::new(
        json!({
            "prepared": total,
            "status": "waiting for the user's review; nothing is changed until the user confirms",
        }),
        figures,
    );
    let (slots, call) = edits::Call::first(arguments, &changes, today, folders.clone());
    Ok(Proposal {
        changes: ChangeSet {
            changes,
            rule_order,
            slots,
            call,
        },
        output,
    })
}

/// The transactions already in the book that `change` changes: the ones a
/// user's lock keeps it away from (D-1018). Sorting with the Rules is left
/// out, since the store's own Rule runs skip what is locked, and a bill is
/// only linked to a transaction, which stays as it is.
fn changed_transactions(change: &ProposedChange) -> Vec<TransactionId> {
    match change {
        ProposedChange::Categorize(change) => vec![change.transaction],
        ProposedChange::EditTransaction(change) => vec![change.transaction],
        ProposedChange::DeleteTransaction(change) => vec![change.transaction],
        ProposedChange::TagTransaction(change) => vec![change.transaction],
        ProposedChange::SplitTransaction(change) => vec![change.transaction],
        ProposedChange::JoinTransfer(join) => vec![
            join.transfer.outgoing.transaction,
            join.transfer.incoming.transaction,
        ],
        _ => Vec::new(),
    }
}

/// The first transaction of the book the user locked that one of `changes`
/// would change (#1518, D-1018).
fn first_locked(
    book: &Book,
    changes: &[ProposedChange],
) -> Result<Option<TransactionId>, StoreError> {
    let locked = book.locked_transactions()?;
    if locked.is_empty() {
        return Ok(None);
    }
    Ok(changes
        .iter()
        .flat_map(changed_transactions)
        .find(|id| locked.contains(id)))
}

/// `error`, or for a model the user doesn't let read what categories spent,
/// a refusal of an amount `based_on` spending that names neither the
/// reason nor the days (M6-B222, D-704): `nothing-spent` and
/// `book-too-short` would tell it about the spending.
fn hide_spending(error: ToolError, allowed: Permissions) -> ToolError {
    if check_only::spending_readable(allowed) {
        return error;
    }
    match error {
        ToolError::NothingToBaseOn { .. } => ToolError::SpendingNotShown,
        ToolError::InItem { list, item, cause } => ToolError::InItem {
            list,
            item,
            cause: Box::new(hide_spending(*cause, allowed)),
        },
        other => other,
    }
}

/// The changes a checked call makes, and the order of the top-level Rules
/// they were checked against.
struct Built {
    changes: Vec<ProposedChange>,
    rule_order: Vec<RuleId>,
}

/// Checks a call of [`PROPOSE_CHANGES`] against `book` and turns it into
/// changes, one for each item of its lists, in the order of
/// [`ChangeSet::changes`]: the model's call, and the same call as the user
/// edited it (D-293), go through these same checks. A call with no item is
/// not refused here, since the user may leave every change out.
fn build(
    book: &Book,
    arguments: &Value,
    allowed: Permissions,
    today: Option<Date>,
    folders: &Folders,
) -> Result<Built, ToolError> {
    let call = Object::read(
        arguments,
        &[
            "new_categories",
            "edit_categories",
            "new_rules",
            "edit_rules",
            "move_rules",
            "delete_rules",
            "categorize",
            "delete_categories",
            "new_accounts",
            "edit_accounts",
            "edit_transactions",
            "new_transactions",
            "delete_transactions",
            "new_views",
            "edit_views",
            "delete_views",
            "new_budgets",
            "edit_budgets",
            planned::NEW_LIST,
            planned::EDIT_LIST,
            sort_rules::LIST,
            joins::LIST,
            tags::NEW_LIST,
            tags::LIST,
            splits::LIST,
            bills::LIST,
            filing::LIST,
        ],
        "arguments",
    )?;
    // The limits per list the model is told, also for a call that ignores
    // them (B-247).
    limits::check(arguments)?;
    let categories = call.array("new_categories")?;
    let edited_categories = call.array("edit_categories")?;
    let rules = call.array("new_rules")?;
    let edited_rules = call.array("edit_rules")?;
    let moved_rules = call.array("move_rules")?;
    let deleted_rules = call.array("delete_rules")?;
    let transactions = call.array("categorize")?;
    let deleted_categories = call.array("delete_categories")?;
    let new_accounts = call.array("new_accounts")?;
    let edited_accounts = call.array("edit_accounts")?;
    let edited_transactions = call.array("edit_transactions")?;
    let new_transactions = call.array("new_transactions")?;
    let deleted_transactions = call.array("delete_transactions")?;
    let new_views = call.array("new_views")?;
    let edited_views = call.array("edit_views")?;
    let deleted_views = call.array("delete_views")?;
    let new_budgets = call.array("new_budgets")?;
    let edited_budgets = call.array("edit_budgets")?;
    let new_plans = call.array(planned::NEW_LIST)?;
    let edited_plans = call.array(planned::EDIT_LIST)?;
    let sorts = call.array(sort_rules::LIST)?;
    let joined = call.array(joins::LIST)?;
    let new_tags = call.array(tags::NEW_LIST)?;
    let tagged = call.array(tags::LIST)?;
    let split = call.array(splits::LIST)?;
    let bills = call.array(bills::LIST)?;
    let filed = call.array(filing::LIST)?;
    for (name, permission) in SECTIONS {
        if !section_allowed(allowed, name, permission) && !call.array(name)?.is_empty() {
            return Err(ToolError::NotAllowed { argument: name });
        }
    }
    let count = categories.len()
        + edited_categories.len()
        + rules.len()
        + edited_rules.len()
        + moved_rules.len()
        + deleted_rules.len()
        + transactions.len()
        + deleted_categories.len()
        + new_accounts.len()
        + edited_accounts.len()
        + edited_transactions.len()
        + new_transactions.len()
        + deleted_transactions.len()
        + new_views.len()
        + edited_views.len()
        + deleted_views.len()
        + new_budgets.len()
        + edited_budgets.len()
        + new_plans.len()
        + edited_plans.len()
        + joined.len()
        + new_tags.len()
        + tagged.len()
        + split.len()
        + bills.len()
        + filed.len();
    if count > MAX_CHANGES
        || new_budgets.len() + edited_budgets.len() > MAX_BUDGETS
        || new_plans.len() + edited_plans.len() > planned::MAX_PLANNED
        || joined.len() > joins::MAX_JOINS
        || tagged.len() > tags::MAX_TAGGED
        || new_tags.len() > tags::MAX_NEW_TAGS
        || split.len() > splits::MAX_SPLIT
        || bills.len() > bills::MAX_BILLS
        || filed.len() > filing::MAX_FILED
    {
        return Err(ToolError::TooManyChanges);
    }
    // One run of the Rules, alone: any other change of the set could make
    // it differ from the run the user reviews (D-682).
    if sorts.len() > 1 {
        return Err(ToolError::BadArgument {
            argument: sort_rules::LIST,
        });
    }
    if !sorts.is_empty() && count > 0 {
        return Err(ToolError::NotChangeable {
            argument: sort_rules::LIST,
            reason: "not-alone",
        });
    }

    let mut known = Known::read(book)?;
    let rule_order = known.rule_order.clone();
    let mut changes = Vec::with_capacity(count);
    for (index, category) in categories.iter().enumerate() {
        changes.push(ProposedChange::NewCategory(
            known
                .new_category(category)
                .map_err(|e| e.at("new_categories", index))?,
        ));
    }
    let mut edited = HashSet::new();
    for (index, item) in edited_categories.iter().enumerate() {
        let change = known
            .edit_category(item)
            .map_err(|e| e.at("edit_categories", index))?;
        if !edited.insert(change.id) {
            return Err(ToolError::BadArgument {
                argument: "category_id",
            }
            .at("edit_categories", index));
        }
        changes.push(ProposedChange::EditCategory(change));
    }
    // Changing and deleting Rules come before new ones, in the check and
    // when the set is applied: a Rule can be replaced by a new one of the
    // same name in one call (M6-B191, D-626).
    let mut touched = RuleTouches::default();
    for (index, item) in edited_rules.iter().enumerate() {
        changes.push(ProposedChange::EditRule(
            known
                .edit_rule(item, &mut touched)
                .map_err(|e| e.at("edit_rules", index))?,
        ));
    }
    for (index, item) in deleted_rules.iter().enumerate() {
        changes.push(ProposedChange::DeleteRule(
            known
                .delete_rule(item, &mut touched)
                .map_err(|e| e.at("delete_rules", index))?,
        ));
    }
    for (index, rule) in rules.iter().enumerate() {
        let new = known.new_rule(rule).map_err(|e| e.at("new_rules", index))?;
        if new.parent.is_none() {
            known.rule_order.push(new.rule.id);
        }
        changes.push(ProposedChange::NewRule(new));
    }
    for (index, item) in moved_rules.iter().enumerate() {
        changes.push(ProposedChange::MoveRule(
            known
                .move_rule(item, &mut touched)
                .map_err(|e| e.at("move_rules", index))?,
        ));
    }
    // One change per transaction, except that `categorize` and
    // `edit_transactions` may both name one: they set different fields, and
    // the edit is checked against the transaction as the category leaves it,
    // which is how the set applies them, in this order (#718).
    let mut seen = HashSet::new();
    let mut categorized = HashMap::new();
    for (index, item) in transactions.iter().enumerate() {
        let change = known
            .categorize(book, item)
            .map_err(|e| e.at("categorize", index))?;
        if !seen.insert(change.transaction) {
            return Err(also_changed().at("categorize", index));
        }
        let after = recategorized(&change).map_err(|_| ToolError::NotCategorizable)?;
        categorized.insert(change.transaction, after);
        changes.push(ProposedChange::Categorize(change));
    }
    // After the rest, so what the set moves or books away is seen as it
    // will be.
    for (index, item) in new_accounts.iter().enumerate() {
        changes.push(ProposedChange::NewAccount(
            known
                .new_account(item)
                .map_err(|e| e.at("new_accounts", index))?,
        ));
    }
    let mut edited_account_ids = HashSet::new();
    for (index, item) in edited_accounts.iter().enumerate() {
        changes.push(ProposedChange::EditAccount(
            known
                .edit_account(book, item, &mut edited_account_ids)
                .map_err(|e| e.at("edit_accounts", index))?,
        ));
    }
    let mut gone = HashSet::new();
    for (index, item) in deleted_categories.iter().enumerate() {
        let change = known
            .delete_category(book, item, &mut gone)
            .map_err(|e| e.at("delete_categories", index))?;
        // A category this set renames or moves isn't deleted by it too,
        // like a Rule (M6-B196): the review would show a change that never
        // lasts.
        if edited.contains(&change.id) {
            return Err(ToolError::NotChangeable {
                argument: "category_id",
                reason: "also-deleted",
            }
            .at("delete_categories", index));
        }
        changes.push(ProposedChange::DeleteCategory(change));
    }
    let mut edited_ids = HashSet::new();
    for (index, item) in edited_transactions.iter().enumerate() {
        let change = known
            .edit_transaction(book, item, allowed, &categorized)
            .map_err(|e| e.at("edit_transactions", index))?;
        let id = change.transaction;
        let first_edit = edited_ids.insert(id);
        if !first_edit || (!seen.insert(id) && !categorized.contains_key(&id)) {
            return Err(also_changed().at("edit_transactions", index));
        }
        changes.push(ProposedChange::EditTransaction(change));
    }
    if new_transactions.len() > MAX_CASH_CHANGES || deleted_transactions.len() > MAX_CASH_CHANGES {
        return Err(ToolError::TooManyChanges);
    }
    for (index, item) in new_transactions.iter().enumerate() {
        changes.push(ProposedChange::NewTransaction(
            known
                .new_transaction(book, item, allowed)
                .map_err(|e| e.at("new_transactions", index))?,
        ));
    }
    for (index, item) in deleted_transactions.iter().enumerate() {
        let change = known
            .delete_transaction(book, item)
            .map_err(|e| e.at("delete_transactions", index))?;
        if !seen.insert(change.transaction) {
            return Err(also_changed().at("delete_transactions", index));
        }
        changes.push(ProposedChange::DeleteTransaction(change));
    }
    // After every other change of a transaction, so a transaction that one
    // of them touches too is refused (D-693).
    for (index, item) in joined.iter().enumerate() {
        changes.push(ProposedChange::JoinTransfer(
            joins::join_transfers(book, item, &mut seen).map_err(|e| e.at(joins::LIST, index))?,
        ));
    }
    // New tags first, so the tag changes can name them by their keys, and
    // so the set makes them before it puts them on (D-830).
    let mut made_tags = tags::NewTags::default();
    let first_new_tag = changes.len();
    if !new_tags.is_empty() {
        let known_tags = book.tags()?;
        for (index, item) in new_tags.iter().enumerate() {
            changes.push(ProposedChange::NewTag(
                tags::new_tag(item, &known_tags, &mut made_tags)
                    .map_err(|e| e.at(tags::NEW_LIST, index))?,
            ));
        }
    }
    let may_add_tags = new_tags_allowed(allowed);
    for (index, item) in tagged.iter().enumerate() {
        changes.push(ProposedChange::TagTransaction(
            tags::tag_transaction(book, item, &mut seen, &mut made_tags, may_add_tags)
                .map_err(|e| e.at(tags::LIST, index))?,
        ));
    }
    // A new tag no transaction of the set gets would stay behind unused.
    for (index, change) in changes[first_new_tag..].iter_mut().enumerate() {
        let ProposedChange::NewTag(new) = change else {
            break;
        };
        new.uses = made_tags.uses(new.id);
        if new.uses == 0 {
            return Err(ToolError::NotChangeable {
                argument: "key",
                reason: "not-used",
            }
            .at(tags::NEW_LIST, index));
        }
    }
    for (index, item) in split.iter().enumerate() {
        let change = known
            .split_transaction(book, item, allowed)
            .map_err(|e| e.at(splits::LIST, index))?;
        if !seen.insert(change.transaction) {
            return Err(also_changed().at(splits::LIST, index));
        }
        changes.push(ProposedChange::SplitTransaction(change));
    }
    // After every other change, so a bill goes on a transaction as the set
    // leaves it: also on one it splits, never on one it removes or joins.
    let removed: HashSet<TransactionId> = changes
        .iter()
        .flat_map(|change| match change {
            ProposedChange::DeleteTransaction(delete) => vec![delete.transaction],
            ProposedChange::JoinTransfer(join) => vec![
                join.transfer.outgoing.transaction,
                join.transfer.incoming.transaction,
            ],
            _ => Vec::new(),
        })
        .collect();
    let inbox_for_hint = if allowed.allows(Permission::FileBills) && folders.archive.is_some() {
        folders.inbox.as_deref()
    } else {
        None
    };
    let mut linked = HashSet::new();
    for (index, item) in bills.iter().enumerate() {
        let change = known
            .attach_bill(
                book,
                item,
                folders.bills.as_deref(),
                inbox_for_hint,
                &mut linked,
            )
            .map_err(|e| e.at(bills::LIST, index))?;
        if removed.contains(&change.transaction) {
            return Err(also_changed().at(bills::LIST, index));
        }
        changes.push(ProposedChange::AttachBill(change));
    }
    let inbox_folders = filing::InboxFolders {
        inbox: folders.inbox.as_deref(),
        archive: folders.archive.as_deref(),
    };
    let mut filed_files = HashSet::new();
    let mut filed_bytes = 0;
    for (index, item) in filed.iter().enumerate() {
        let change = known
            .file_bill(
                book,
                item,
                inbox_folders,
                &mut filed_files,
                &mut filed_bytes,
            )
            .map_err(|e| e.at(filing::LIST, index))?;
        if removed.contains(&change.transaction) {
            return Err(also_changed().at(filing::LIST, index));
        }
        changes.push(ProposedChange::FileBill(change));
    }
    if new_views.len() + edited_views.len() > MAX_NEW_VIEWS {
        return Err(ToolError::TooManyChanges);
    }
    let mut view_names = HashSet::new();
    // A description the AI wrote needs Chart descriptions (D-729).
    let describes = allowed.allows(Permission::CustomCharts);
    let not_described = ToolError::NotAllowed {
        argument: "description",
    };
    for (index, item) in new_views.iter().enumerate() {
        let view =
            views::new_view(book, item, &mut view_names).map_err(|e| e.at("new_views", index))?;
        if view.description().is_some() && !describes {
            return Err(not_described);
        }
        changes.push(ProposedChange::NewView(view));
    }
    let mut touched_views = HashSet::new();
    for (index, item) in edited_views.iter().enumerate() {
        let view = views::edit_view(book, item, &mut view_names, &mut touched_views)
            .map_err(|e| e.at("edit_views", index))?;
        if view.writes_description() && !describes {
            return Err(not_described);
        }
        changes.push(ProposedChange::EditView(view));
    }
    for (index, item) in deleted_views.iter().enumerate() {
        changes.push(ProposedChange::DeleteView(
            views::delete_view(book, item, &mut touched_views)
                .map_err(|e| e.at("delete_views", index))?,
        ));
    }

    if !(new_budgets.is_empty() && edited_budgets.is_empty()) {
        // Budgets start with, and change from, the current period: only a
        // caller that knows the day may prepare them (D-394).
        let today = today.ok_or(ToolError::BadArgument {
            argument: if new_budgets.is_empty() {
                "edit_budgets"
            } else {
                "new_budgets"
            },
        })?;
        let stored = book.budgets()?;
        let mut prepared = Vec::new();
        for (index, item) in new_budgets.iter().enumerate() {
            changes.push(ProposedChange::NewBudget(
                budgets::new_budget(book, item, today, &stored, &mut prepared)
                    .map_err(|e| e.at("new_budgets", index))?,
            ));
        }
        let mut edited_ids = Vec::new();
        for (index, item) in edited_budgets.iter().enumerate() {
            changes.push(ProposedChange::EditBudget(
                budgets::edit_budget(book, item, today, &stored, &mut edited_ids)
                    .map_err(|e| e.at("edit_budgets", index))?,
            ));
        }
    }

    let mut planned_count = 0;
    for (index, item) in new_plans.iter().enumerate() {
        changes.push(ProposedChange::NewPlan(
            planned::new_plan(book, item, &mut planned_count)
                .map_err(|e| e.at(planned::NEW_LIST, index))?,
        ));
    }
    let mut edited_plan_ids = HashSet::new();
    for (index, item) in edited_plans.iter().enumerate() {
        changes.push(ProposedChange::EditPlan(
            planned::edit_plan(book, item, &mut edited_plan_ids)
                .map_err(|e| e.at(planned::EDIT_LIST, index))?,
        ));
    }

    for (index, item) in sorts.iter().enumerate() {
        changes.push(ProposedChange::SortWithRules(
            sort_rules::sort_with_rules(book, item, allowed)
                .map_err(|e| e.at(sort_rules::LIST, index))?,
        ));
    }

    // The paths the user reads are those after all the moves and renames.
    known.refresh_paths();
    for change in &mut changes {
        match change {
            ProposedChange::NewCategory(new) => new.path = known.path(new.id),
            ProposedChange::EditCategory(edit) => edit.after = known.path(edit.id),
            ProposedChange::NewRule(new) => {
                new.category = known.rule_category(&new.rule);
                new.catches = book.rule_preview(&new.rule)?.len();
            }
            ProposedChange::EditRule(edit) => {
                edit.category = known.rule_category(&edit.rule);
                edit.catches = book.rule_preview(&edit.rule)?.len();
            }
            _ => {}
        }
    }
    refuse_deleting_what_the_set_uses(&changes)?;
    Ok(Built {
        changes,
        rule_order,
    })
}

/// Fails if the set deletes a category that another of its changes books
/// into, sorts a Rule to or puts a category under (B-344). The delete is
/// checked against the book when it is prepared, so such a set would be
/// offered for review and then never apply.
fn refuse_deleting_what_the_set_uses(changes: &[ProposedChange]) -> Result<(), ToolError> {
    let books_into = |transaction: &Transaction, id: AccountId| {
        transaction
            .splits()
            .iter()
            .any(|part| part.account == Some(id))
    };
    let rule_to = |rule: &Rule, id: AccountId| rule.actions.book_to == Some(BookTo::Category(id));
    let deletes = changes.iter().filter_map(|change| match change {
        ProposedChange::DeleteCategory(delete) => Some(delete.id),
        _ => None,
    });
    for (index, id) in deletes.enumerate() {
        let used_by = changes.iter().find_map(|change| match change {
            ProposedChange::Categorize(sort) if sort.category == id => Some("transactions"),
            ProposedChange::NewTransaction(new) if books_into(&new.built, id) => {
                Some("transactions")
            }
            ProposedChange::EditTransaction(edit) if books_into(&edit.edited, id) => {
                Some("transactions")
            }
            ProposedChange::SplitTransaction(split) if split.books_into(id) => Some("transactions"),
            ProposedChange::NewRule(new) if rule_to(&new.rule, id) => Some("rules"),
            ProposedChange::EditRule(edit) if rule_to(&edit.rule, id) => Some("rules"),
            ProposedChange::NewCategory(new) if new.parent == Some(id) => Some("subcategories"),
            ProposedChange::EditCategory(edit) if edit.parent == Some(Some(id)) => {
                Some("subcategories")
            }
            _ => None,
        });
        if let Some(used_by) = used_by {
            return Err(ToolError::CategoryInUse { used_by }.at("delete_categories", index));
        }
    }
    Ok(())
}

/// What the checks need to know about the book, and the categories the set
/// adds so far.
struct Known {
    accounts: HashMap<AccountId, Account>,
    paths: HashMap<AccountId, Vec<String>>,
    /// The paths as the book has them, before any change of the set.
    original_paths: HashMap<AccountId, Vec<String>>,
    /// The new categories by their keys.
    keys: HashMap<String, AccountId>,
    /// The currency of the user's open accounts, if they all use one.
    usual_currency: Option<CurrencyCode>,
    /// Every Rule of the book.
    rules: HashMap<RuleId, RuleInfo>,
    /// The top-level Rules in order, as the set so far leaves them.
    rule_order: Vec<RuleId>,
    /// The names the Rules have, ignoring capitals, in each place (the top
    /// level or inside a Rule), as the set so far leaves them: a Rule the
    /// set deletes or renames frees its name for the next one (M6-B191).
    rule_names: HashMap<Option<RuleId>, HashSet<String>>,
    /// The new Rules by their keys: the Rule, its name and how deep it sits
    /// (M6-B191, D-628).
    rule_keys: HashMap<String, (RuleId, String, usize)>,
    /// The Rules the set deletes so far: nothing can go inside them.
    deleted_rules: HashSet<RuleId>,
    /// The book's tags, which a Rule may add (D-827).
    tags: Vec<kassensturz_core::Tag>,
}

/// A Rule of the book and where it sits.
struct RuleInfo {
    rule: Rule,
    parent: Option<RuleId>,
    sub_rules: usize,
}

/// What a change set does to an existing Rule.
#[derive(Clone, Copy)]
enum RuleTouch {
    Edit,
    Move,
    Delete,
}

/// The Rules a change set already changes, moves or deletes (M6-B196). A
/// Rule may be changed and moved in one set, but each only once, and a Rule
/// the set deletes can't be changed or moved by it too.
#[derive(Default)]
struct RuleTouches {
    edited: HashSet<RuleId>,
    moved: HashSet<RuleId>,
    deleted: HashSet<RuleId>,
}

impl RuleTouches {
    fn add(&mut self, id: RuleId, touch: RuleTouch) -> Result<(), ToolError> {
        let also_deleted = match touch {
            RuleTouch::Delete => self.edited.contains(&id) || self.moved.contains(&id),
            RuleTouch::Edit | RuleTouch::Move => self.deleted.contains(&id),
        };
        if also_deleted {
            return Err(ToolError::NotChangeable {
                argument: "rule_id",
                reason: "also-deleted",
            });
        }
        let own = match touch {
            RuleTouch::Edit => &mut self.edited,
            RuleTouch::Move => &mut self.moved,
            RuleTouch::Delete => &mut self.deleted,
        };
        if !own.insert(id) {
            return Err(ToolError::BadArgument {
                argument: "rule_id",
            });
        }
        Ok(())
    }
}

/// A Rule's name as the book compares names (D-782).
fn rule_name_key(name: &str) -> String {
    kassensturz_store::name_key(name)
}

fn collect_rules(nodes: &[RuleNode], parent: Option<RuleId>, into: &mut HashMap<RuleId, RuleInfo>) {
    for node in nodes {
        into.insert(
            node.rule.id,
            RuleInfo {
                rule: node.rule.clone(),
                parent,
                sub_rules: node.sub_rules.len(),
            },
        );
        collect_rules(&node.sub_rules, Some(node.rule.id), into);
    }
}

impl Known {
    fn read(book: &Book) -> Result<Self, StoreError> {
        let accounts: HashMap<_, _> = book
            .all_accounts()?
            .into_iter()
            .map(|account| (account.id, account))
            .collect();
        let paths: HashMap<AccountId, Vec<String>> = book
            .categories()?
            .into_iter()
            .map(|entry| (entry.category.id, entry.path))
            .collect();
        let mut currencies = accounts
            .values()
            .filter(|account| account.kind.is_account() && !account.closed)
            .map(|account| account.currency);
        let usual_currency = currencies
            .next()
            .filter(|first| currencies.all(|other| other == *first));
        let tree = book.rules()?;
        let mut rules = HashMap::new();
        collect_rules(&tree, None, &mut rules);
        let mut rule_names: HashMap<Option<RuleId>, HashSet<String>> = HashMap::new();
        for info in rules.values() {
            rule_names
                .entry(info.parent)
                .or_default()
                .insert(rule_name_key(&info.rule.name));
        }
        Ok(Self {
            accounts,
            original_paths: paths.clone(),
            paths,
            keys: HashMap::new(),
            usual_currency,
            rules,
            rule_order: tree.iter().map(|node| node.rule.id).collect(),
            rule_names,
            rule_keys: HashMap::new(),
            deleted_rules: HashSet::new(),
            tags: book.tags()?,
        })
    }

    /// Works out the path of every category again, after a rename or a move.
    fn refresh_paths(&mut self) {
        let mut paths = HashMap::new();
        for category in self.accounts.values().filter(|a| a.kind.is_category()) {
            let mut names = vec![category.name.clone()];
            let mut above = category.parent;
            // A loop can't be in a book that was read, and a move into itself
            // is refused, but a step limit keeps this safe regardless.
            let mut steps = 0;
            while let Some(id) = above {
                let Some(parent) = self.accounts.get(&id) else {
                    break;
                };
                names.push(parent.name.clone());
                above = parent.parent;
                steps += 1;
                if steps > self.accounts.len() {
                    break;
                }
            }
            names.reverse();
            paths.insert(category.id, names);
        }
        self.paths = paths;
    }

    /// The path of the category a Rule books to, if it books to one.
    fn rule_category(&self, rule: &Rule) -> Option<Vec<String>> {
        match rule.actions.book_to {
            Some(BookTo::Category(id)) => Some(self.path(id)),
            _ => None,
        }
    }

    /// An open category the set may book to: one of the book's, by
    /// `category_id`, or a new one, by `new_category`.
    /// The names of `tags`, in their order, for the review (D-827).
    fn tag_names(&self, tags: &[kassensturz_core::TagId]) -> Vec<String> {
        tags.iter()
            .filter_map(|id| self.tags.iter().find(|tag| tag.id == *id))
            .map(|tag| tag.name.clone())
            .collect()
    }

    fn target(&self, item: &Object<'_>) -> Result<AccountId, ToolError> {
        match (item.id("category_id")?, item.string("new_category")?) {
            (Some(id), None) => {
                let usable = self
                    .accounts
                    .get(&id)
                    .is_some_and(|category| category.kind.is_category() && !category.closed);
                if usable {
                    Ok(id)
                } else {
                    Err(ToolError::UnknownCategory)
                }
            }
            (None, Some(key)) => self.keys.get(key).copied().ok_or(ToolError::BadArgument {
                argument: "new_category",
            }),
            _ => Err(ToolError::BadArgument {
                argument: "category_id",
            }),
        }
    }

    fn path(&self, id: AccountId) -> Vec<String> {
        self.paths.get(&id).cloned().unwrap_or_default()
    }

    fn new_category(&mut self, value: &Value) -> Result<NewCategory, ToolError> {
        let item = Object::read(
            value,
            &["key", "name", "parent_id", "income", "currency"],
            "new_categories",
        )?;
        let key = item.required_string("key")?.trim();
        if key.is_empty() || key.chars().count() > MAX_KEY_CHARS || self.keys.contains_key(key) {
            return Err(ToolError::BadArgument { argument: "key" });
        }
        let name = plain_text(item.required_string("name")?, "name")?;
        let parent = match item.id("parent_id")? {
            Some(id) => Some(
                self.accounts
                    .get(&id)
                    .filter(|parent| parent.kind.is_category() && !parent.closed)
                    .ok_or(ToolError::UnknownCategory)?
                    .clone(),
            ),
            None => None,
        };
        // The kind is never taken from the parent silently: a model that
        // leaves `income` out asked for a spending category (the default),
        // and one inside an income category is refused, so that a new
        // spending category cannot end up under an income group.
        let income = item.boolean("income")?.unwrap_or(false);
        if let Some(parent) = &parent
            && (parent.kind == AccountKind::Income) != income
        {
            return Err(ToolError::BadArgument { argument: "income" });
        }
        let asked_currency = item
            .string("currency")?
            .map(|code| {
                CurrencyCode::new(code)
                    .ok()
                    .filter(|currency| {
                        currency.iso_minor_digits().is_some() && currency.withdrawn().is_none()
                    })
                    .ok_or(ToolError::BadArgument {
                        argument: "currency",
                    })
            })
            .transpose()?;
        let currency = match (&parent, asked_currency) {
            (Some(parent), Some(asked)) if asked != parent.currency => {
                return Err(ToolError::BadArgument {
                    argument: "currency",
                });
            }
            (Some(parent), _) => parent.currency,
            (None, Some(asked)) => asked,
            (None, None) => self.usual_currency.ok_or(ToolError::CurrencyNeeded)?,
        };
        let kind = if income {
            AccountKind::Income
        } else {
            AccountKind::Expense
        };
        let parent_id = parent.as_ref().map(|parent| parent.id);
        // Categories of one kind inside the same category have different
        // names, as the store checks when it adds one.
        let wanted = kassensturz_store::name_key(&name);
        if self.accounts.values().any(|other| {
            other.kind == kind
                && other.parent == parent_id
                && kassensturz_store::name_key(&other.name) == wanted
        }) {
            return Err(ToolError::NameTaken);
        }
        let id = AccountId::generate();
        let mut path = parent_id
            .map(|parent| self.path(parent))
            .unwrap_or_default();
        path.push(name.clone());
        self.accounts.insert(
            id,
            Account {
                id,
                name,
                kind,
                currency,
                account_type: None,
                parent: parent_id,
                closed: false,
                number: None,
                notes: None,
                institution: None,
            },
        );
        self.paths.insert(id, path.clone());
        self.keys.insert(key.to_owned(), id);
        Ok(NewCategory {
            id,
            path,
            parent: parent_id,
            income,
            currency,
        })
    }

    /// Renames or moves a category of the book, or both.
    fn edit_category(&mut self, value: &Value) -> Result<EditCategory, ToolError> {
        let item = Object::read(
            value,
            &["category_id", "name", "parent_id", "new_parent", "to_top"],
            "edit_categories",
        )?;
        let id = item.id("category_id")?.ok_or(ToolError::BadArgument {
            argument: "category_id",
        })?;
        let reviewed = self
            .accounts
            .get(&id)
            .filter(|category| category.kind.is_category() && !category.closed)
            .ok_or(ToolError::UnknownCategory)?
            .clone();
        // A category made by this set isn't in the book to edit.
        if self.keys.values().any(|&new| new == id) {
            return Err(ToolError::UnknownCategory);
        }
        let name = item
            .string("name")?
            .map(|name| plain_text(name, "name"))
            .transpose()?
            .filter(|name| *name != reviewed.name);
        let to_top = item.boolean("to_top")?.unwrap_or(false);
        let parent = match (item.id("parent_id")?, item.string("new_parent")?, to_top) {
            (None, None, false) => None,
            (None, None, true) => Some(None),
            (Some(parent), None, false) => Some(Some(parent)),
            (None, Some(key), false) => Some(Some(self.keys.get(key).copied().ok_or(
                ToolError::BadArgument {
                    argument: "new_parent",
                },
            )?)),
            _ => {
                return Err(ToolError::BadArgument {
                    argument: "parent_id",
                });
            }
        };
        if let Some(Some(parent_id)) = parent {
            let parent = self
                .accounts
                .get(&parent_id)
                .filter(|parent| parent.kind.is_category() && !parent.closed)
                .ok_or(ToolError::UnknownCategory)?;
            // Same kind and currency as the category, and not inside itself
            // or one of its own subcategories.
            if parent.kind != reviewed.kind || parent.currency != reviewed.currency {
                return Err(ToolError::BadArgument {
                    argument: "parent_id",
                });
            }
            let mut above = Some(parent_id);
            let mut steps = 0;
            while let Some(next) = above {
                if next == id || steps > self.accounts.len() {
                    // Its own parent gets its own reason (#860).
                    return Err(ToolError::BadArgumentWhy {
                        argument: "parent_id",
                        reason: if steps == 0 {
                            "own-parent"
                        } else {
                            "inside-itself"
                        },
                    });
                }
                steps += 1;
                above = self.accounts.get(&next).and_then(|a| a.parent);
            }
        }
        let parent = parent.filter(|parent| *parent != reviewed.parent);
        if name.is_none() && parent.is_none() {
            return Err(ToolError::BadArgument {
                argument: "category_id",
            });
        }
        let new_name = name.clone().unwrap_or_else(|| reviewed.name.clone());
        let new_parent = parent.unwrap_or(reviewed.parent);
        let wanted = new_name.to_lowercase();
        if self.accounts.values().any(|other| {
            other.id != id
                && other.kind == reviewed.kind
                && other.parent == new_parent
                && other.name.trim().to_lowercase() == wanted
        }) {
            return Err(ToolError::NameTaken);
        }
        let before = self.original_paths.get(&id).cloned().unwrap_or_default();
        if let Some(category) = self.accounts.get_mut(&id) {
            category.name = new_name;
            category.parent = new_parent;
        }
        self.refresh_paths();
        Ok(EditCategory {
            id,
            before,
            after: self.path(id),
            name,
            parent,
            reviewed,
        })
    }

    /// The refusal for an ID that is no Rule of the book: when it is a
    /// category's, it says so (#860).
    fn not_a_rule(&self, id: [u8; 16]) -> ToolError {
        if self
            .accounts
            .get(&AccountId::from_bytes(id))
            .is_some_and(|account| account.kind.is_category())
        {
            ToolError::CategoryNotRule
        } else {
            ToolError::UnknownRule
        }
    }

    /// A Rule of the book that the set doesn't touch yet.
    fn rule_to_change(
        &self,
        item: &Object<'_>,
        touched: &mut RuleTouches,
        touch: RuleTouch,
    ) -> Result<&RuleInfo, ToolError> {
        let id = item
            .uuid("rule_id")?
            .map(RuleId::from_bytes)
            .ok_or(ToolError::BadArgument {
                argument: "rule_id",
            })?;
        let info = self
            .rules
            .get(&id)
            .ok_or_else(|| self.not_a_rule(id.to_bytes()))?;
        touched.add(id, touch)?;
        Ok(info)
    }

    /// Changes an existing Rule: the name, whether all or any condition
    /// counts, the conditions and the category it books to. What isn't named
    /// stays.
    fn edit_rule(
        &mut self,
        value: &Value,
        touched: &mut RuleTouches,
    ) -> Result<EditRule, ToolError> {
        let item = Object::read(
            value,
            &[
                "rule_id",
                "name",
                "match",
                "conditions",
                "add_conditions",
                "remove_conditions",
                "category_id",
                "new_category",
                "add_tag_ids",
                "remove_tag_ids",
            ],
            "edit_rules",
        )?;
        let info = self.rule_to_change(&item, touched, RuleTouch::Edit)?;
        let before = info.rule.clone();
        let parent = info.parent;
        let mut rule = before.clone();
        if let Some(name) = item.string("name")? {
            let name = plain_text(name, "name")?;
            // Its old name is free for the next Rule of the set, its new
            // one is taken.
            let old = rule_name_key(&before.name);
            let wanted = rule_name_key(&name);
            if wanted != old {
                let names = self.rule_names.entry(parent).or_default();
                if names.contains(&wanted) {
                    return Err(ToolError::NameTaken);
                }
                names.remove(&old);
                names.insert(wanted);
            }
            rule.name = name;
        }
        match item.string("match")? {
            None => {}
            Some("all") => rule.match_mode = MatchMode::All,
            Some("any") => rule.match_mode = MatchMode::Any,
            Some(_) => return Err(ToolError::BadArgument { argument: "match" }),
        }
        if item.get("conditions").is_some() {
            // A Rule with an IBAN, a date, an amount or an account in it, or
            // a text list_rules shows cut, has conditions a model can't write
            // back, so it couldn't change them without dropping those
            // (list_rules says `conditions_complete: false`, M6-B200).
            if !before.conditions.iter().all(writable) {
                return Err(ToolError::NotChangeable {
                    argument: "conditions",
                    reason: "conditions-hidden",
                });
            }
            if item.get("add_conditions").is_some() || item.get("remove_conditions").is_some() {
                return Err(ToolError::BadArgument {
                    argument: "conditions",
                });
            }
            rule.conditions = conditions(item.array("conditions")?)?;
        }
        let mut removed_conditions = Vec::new();
        if item.get("remove_conditions").is_some() || item.get("add_conditions").is_some() {
            (rule.conditions, removed_conditions) = changed_conditions(
                &before.conditions,
                item.array("remove_conditions")?,
                item.array("add_conditions")?,
            )?;
        }
        if item.get("category_id").is_some() || item.get("new_category").is_some() {
            if matches!(before.actions.book_to, Some(BookTo::Transfer(_))) {
                return Err(ToolError::NotChangeable {
                    argument: "category_id",
                    reason: "makes-transfer",
                });
            }
            rule.actions.book_to = Some(BookTo::Category(self.target(&item)?));
        }
        // Tags it adds from now on (D-827): only the book's, never one it
        // already adds, and only ones it adds taken away.
        let add = tags::tag_ids(&item, "add_tag_ids", &self.tags)?;
        let remove = tags::tag_ids(&item, "remove_tag_ids", &self.tags)?;
        if add
            .iter()
            .any(|tag| rule.actions.tags.contains(tag) || remove.contains(tag))
        {
            return Err(ToolError::BadArgument {
                argument: "add_tag_ids",
            });
        }
        if remove.iter().any(|tag| !rule.actions.tags.contains(tag)) {
            return Err(ToolError::BadArgument {
                argument: "remove_tag_ids",
            });
        }
        rule.actions.tags.retain(|tag| !remove.contains(tag));
        rule.actions.tags.extend(add);
        if rule.actions.tags.len() > kassensturz_core::MAX_TAGS_ON_RULE {
            return Err(ToolError::NotChangeable {
                argument: "add_tag_ids",
                reason: "too-many-tags",
            });
        }
        if rule == before {
            return Err(ToolError::BadArgument {
                argument: "rule_id",
            });
        }
        rule.check().map_err(rule_refused)?;
        Ok(EditRule {
            before_category: self.rule_category(&before),
            category: self.rule_category(&rule),
            before_tags: self.tag_names(&before.actions.tags),
            tags: self.tag_names(&rule.actions.tags),
            before,
            rule,
            removed_conditions,
            catches: 0,
        })
    }

    /// Deletes a Rule that has no sub-Rules.
    fn delete_rule(
        &mut self,
        value: &Value,
        touched: &mut RuleTouches,
    ) -> Result<DeleteRule, ToolError> {
        let item = Object::read(value, &["rule_id"], "delete_rules")?;
        let info = self.rule_to_change(&item, touched, RuleTouch::Delete)?;
        if info.sub_rules > 0 {
            return Err(ToolError::NotChangeable {
                argument: "rule_id",
                reason: "has-sub-rules",
            });
        }
        let rule = info.rule.clone();
        let parent = info.parent;
        self.deleted_rules.insert(rule.id);
        self.rule_order.retain(|id| *id != rule.id);
        // Its name is free for a new Rule of the same call.
        if let Some(names) = self.rule_names.get_mut(&parent) {
            names.remove(&rule_name_key(&rule.name));
        }
        Ok(DeleteRule {
            category: self.rule_category(&rule),
            rule,
        })
    }

    /// Moves a top-level Rule to a place in the list as it stands after the
    /// changes before it in the set.
    fn move_rule(
        &mut self,
        value: &Value,
        touched: &mut RuleTouches,
    ) -> Result<MoveRule, ToolError> {
        let item = Object::read(value, &["rule_id", "position"], "move_rules")?;
        let info = self.rule_to_change(&item, touched, RuleTouch::Move)?;
        if info.parent.is_some() {
            return Err(ToolError::NotChangeable {
                argument: "rule_id",
                reason: "is-sub-rule",
            });
        }
        let rule = info.rule.clone();
        let to = item
            .get("position")
            .and_then(Value::as_u64)
            .and_then(|position| usize::try_from(position).ok())
            .filter(|position| (1..=self.rule_order.len()).contains(position))
            .ok_or(ToolError::BadArgument {
                argument: "position",
            })?;
        let from = self
            .rule_order
            .iter()
            .position(|id| *id == rule.id)
            .ok_or(ToolError::UnknownRule)?
            + 1;
        if from == to {
            return Err(ToolError::BadArgument {
                argument: "position",
            });
        }
        self.rule_order.remove(from - 1);
        self.rule_order.insert(to - 1, rule.id);
        Ok(MoveRule {
            id: rule.id,
            name: rule.name,
            from,
            to,
        })
    }

    fn new_rule(&mut self, value: &Value) -> Result<NewRule, ToolError> {
        let item = Object::read(
            value,
            &[
                "key",
                "name",
                "parent_rule_id",
                "new_parent_rule",
                "match",
                "conditions",
                "category_id",
                "new_category",
                "add_tag_ids",
            ],
            "new_rules",
        )?;
        let key = match item.string("key")? {
            None => None,
            Some(key) => {
                let key = key.trim();
                if key.is_empty()
                    || key.chars().count() > MAX_KEY_CHARS
                    || self.rule_keys.contains_key(key)
                {
                    return Err(ToolError::BadArgument { argument: "key" });
                }
                Some(key.to_owned())
            }
        };
        let name = plain_text(item.required_string("name")?, "name")?;
        // The Rule it sits inside, if any: one of the book's, or one earlier
        // in this list. Not one the set deletes, and not too deep.
        let (parent, inside, depth) = match (
            item.uuid("parent_rule_id")?.map(RuleId::from_bytes),
            item.string("new_parent_rule")?,
        ) {
            (None, None) => (None, None, 1),
            (Some(_), Some(_)) => {
                return Err(ToolError::BadArgument {
                    argument: "parent_rule_id",
                });
            }
            (Some(id), None) => {
                if self.deleted_rules.contains(&id) {
                    return Err(ToolError::UnknownRule);
                }
                let info = self
                    .rules
                    .get(&id)
                    .ok_or_else(|| self.not_a_rule(id.to_bytes()))?;
                let mut depth = 1;
                let mut above = info.parent;
                while let Some(rule) = above {
                    depth += 1;
                    above = self.rules.get(&rule).and_then(|info| info.parent);
                }
                (Some(id), Some(info.rule.name.clone()), depth + 1)
            }
            (None, Some(parent_key)) => {
                let (id, parent_name, depth) =
                    self.rule_keys
                        .get(parent_key.trim())
                        .ok_or(ToolError::BadArgument {
                            argument: "new_parent_rule",
                        })?;
                (Some(*id), Some(parent_name.clone()), depth + 1)
            }
        };
        if depth > MAX_RULE_DEPTH {
            return Err(ToolError::BadArgument {
                argument: if item.get("new_parent_rule").is_some() {
                    "new_parent_rule"
                } else {
                    "parent_rule_id"
                },
            });
        }
        // Against the Rules next to it as the changes and deletions before
        // it leave them, not only as the book has them now (M6-B191).
        if !self
            .rule_names
            .entry(parent)
            .or_default()
            .insert(rule_name_key(&name))
        {
            return Err(ToolError::NameTaken);
        }
        let match_mode = match item.string("match")? {
            None | Some("all") => MatchMode::All,
            Some("any") => MatchMode::Any,
            Some(_) => return Err(ToolError::BadArgument { argument: "match" }),
        };
        let conditions = conditions(item.array("conditions")?)?;
        // With tags and no category, the Rule only tags and leaves the
        // sorting to the other Rules (D-827).
        let tags = tags::tag_ids(&item, "add_tag_ids", &self.tags)?;
        if tags.len() > kassensturz_core::MAX_TAGS_ON_RULE {
            return Err(ToolError::NotChangeable {
                argument: "add_tag_ids",
                reason: "too-many-tags",
            });
        }
        let only_tags = !tags.is_empty()
            && item.get("category_id").is_none()
            && item.get("new_category").is_none();
        let category = if only_tags {
            None
        } else {
            Some(self.target(&item)?)
        };
        let rule = Rule {
            id: RuleId::generate(),
            name,
            match_mode,
            conditions,
            actions: Actions {
                book_to: category.map(BookTo::Category),
                payee: None,
                tags,
            },
        };
        rule.check().map_err(rule_refused)?;
        if let Some(key) = key {
            self.rule_keys
                .insert(key, (rule.id, rule.name.clone(), depth));
        }
        Ok(NewRule {
            category: category.map(|category| self.path(category)),
            tags: self.tag_names(&rule.actions.tags),
            rule,
            parent,
            inside,
            catches: 0,
        })
    }

    fn categorize(&self, book: &Book, value: &Value) -> Result<Categorize, ToolError> {
        let item = Object::read(
            value,
            &["transaction_id", "category_id", "new_category"],
            "categorize",
        )?;
        let id = item
            .uuid("transaction_id")?
            .map(TransactionId::from_bytes)
            .ok_or(ToolError::BadArgument {
                argument: "transaction_id",
            })?;
        let transaction = match book.transaction(id) {
            Err(StoreError::UnknownTransaction(_)) => return Err(ToolError::UnknownTransaction),
            other => other?,
        };
        let category = self.target(&item)?;
        // One part in one of the user's accounts, and one part booked to a
        // category or to none yet: anything else, such as a transfer, a
        // starting balance or a transaction split over several categories,
        // is the user's to change.
        let account_of = |split: &Split| split.account.and_then(|id| self.accounts.get(&id));
        let [first, second] = transaction.splits() else {
            return Err(ToolError::NotCategorizable);
        };
        let (own, part) = match (account_of(first), account_of(second)) {
            (Some(account), other) if account.kind.is_account() => (first, (second, other)),
            (other, Some(account)) if account.kind.is_account() => (second, (first, other)),
            _ => return Err(ToolError::NotCategorizable),
        };
        let (part, before) = part;
        let before = match before {
            None => None,
            Some(account) if account.kind.is_category() && !account.closed => Some(account),
            Some(_) => return Err(ToolError::NotCategorizable),
        };
        if before.is_some_and(|before| before.id == category) {
            return Err(ToolError::BadArgument {
                argument: "category_id",
            });
        }
        let target = &self.accounts[&category];
        if target.currency != transaction.currency() {
            return Err(ToolError::OtherCurrency);
        }
        let own_account = account_of(own).ok_or(ToolError::NotCategorizable)?;
        Ok(Categorize {
            transaction: id,
            date: transaction.date_of(own),
            payee: transaction.payee_of(own).map(str::to_owned),
            account: own_account.name.clone(),
            amount: own.account_amount(),
            before: before.map(|before| self.path(before.id)),
            after: self.path(category),
            category,
            part: part.id,
            reviewed: transaction,
        })
    }
}

/// Whether a model can write the condition back in a call: a text test or
/// a pattern on the payee, the other party's name or the bank's text, or
/// money in or out, whose text `list_rules` shows exactly as it is stored.
/// A text `list_rules` had to cut, or in which it left out an IBAN, would
/// come back changed (M6-B200).
pub(crate) fn writable(condition: &Condition) -> bool {
    match condition {
        Condition::Text {
            field,
            operator,
            value,
            ..
        } => {
            *field != TextField::OtherPartyIban
                && if *operator == TextOperator::Matches {
                    // A pattern is listed whole up to MAX_PATTERN_CHARS (#825).
                    value.chars().count() <= MAX_PATTERN_CHARS
                        && crate::text::cleaned_for_model(value) == *value
                } else {
                    for_model(value) == *value
                }
        }
        Condition::Amount(test) => matches!(test, AmountTest::MoneyIn | AmountTest::MoneyOut),
        _ => false,
    }
}

/// A Rule's conditions with single ones taken away and added (#570,
/// D-673): `remove` names conditions by their place in the Rule's list as
/// `list_rules` shows it, counted from 1, and `add` puts new ones at the end.
/// The conditions that stay are kept exactly as stored, so this also works
/// for a Rule whose conditions a model can't write back in full
/// (`conditions_complete: false`). An error about a removed condition names
/// its place in the Rule's list; one about an added condition names its place
/// in `add_conditions`.
fn changed_conditions(
    kept: &[Condition],
    remove: &[Value],
    add: &[Value],
) -> Result<(Vec<Condition>, Vec<usize>), ToolError> {
    let bad = |condition, reason| ToolError::BadCondition { condition, reason };
    let mut gone = HashSet::new();
    for value in remove {
        let place = value
            .as_u64()
            .and_then(|place| usize::try_from(place).ok())
            .ok_or(ToolError::BadArgument {
                argument: "remove_conditions",
            })?;
        if place == 0 || place > kept.len() {
            return Err(bad(Some(place), "not-there"));
        }
        if !gone.insert(place) {
            return Err(ToolError::BadArgument {
                argument: "remove_conditions",
            });
        }
    }
    let mut result: Vec<Condition> = kept
        .iter()
        .enumerate()
        .filter(|(index, _)| !gone.contains(&(index + 1)))
        .map(|(_, condition)| condition.clone())
        .collect();
    for (index, value) in add.iter().enumerate() {
        let new = condition(value).map_err(|reason| bad(Some(index + 1), reason))?;
        // The same condition twice changes nothing a Rule finds.
        if result.contains(&new) {
            return Err(bad(Some(index + 1), "duplicate"));
        }
        result.push(new);
    }
    if result.is_empty() {
        return Err(bad(None, "none"));
    }
    if result.len() > MAX_CONDITIONS {
        return Err(bad(None, "too-many"));
    }
    let mut removed: Vec<usize> = gone.into_iter().collect();
    removed.sort_unstable();
    Ok((result, removed))
}

/// The conditions of a Rule as a model wrote them: at least one, at most
/// [`MAX_CONDITIONS`]. An error names the condition by its place in the
/// list (M6-B191, D-626).
fn conditions(listed: &[Value]) -> Result<Vec<Condition>, ToolError> {
    let bad = |condition, reason| ToolError::BadCondition { condition, reason };
    if listed.is_empty() {
        return Err(bad(None, "none"));
    }
    if listed.len() > MAX_CONDITIONS {
        return Err(bad(None, "too-many"));
    }
    listed
        .iter()
        .enumerate()
        .map(|(index, value)| condition(value).map_err(|reason| bad(Some(index + 1), reason)))
        .collect()
}

/// One condition of a new Rule: a text test or a pattern on the payee, the
/// other party's name or the bank's text, or money in or out. No IBAN, since
/// a model never sees one (D-186). A pattern is the `regex` crate's, which
/// cannot hang (D-015; US1.6, D-627). The error is the fixed reason, as
/// `ai-tools.bad-condition` lists it.
fn condition(value: &Value) -> Result<Condition, &'static str> {
    let item = Object::read(
        value,
        &[
            "field",
            "test",
            "text",
            "case_sensitive",
            "money_in",
            "money_out",
        ],
        "conditions",
    )
    .map_err(|_| "shape")?;
    let money_in = item.boolean("money_in").map_err(|_| "shape")?;
    let money_out = item.boolean("money_out").map_err(|_| "shape")?;
    let field = item.string("field").map_err(|_| "field")?;
    match (field, money_in, money_out) {
        (None, Some(true), None) => Ok(Condition::Amount(AmountTest::MoneyIn)),
        (None, None, Some(true)) => Ok(Condition::Amount(AmountTest::MoneyOut)),
        (Some(field), None, None) => {
            let field = match field {
                "payee" => TextField::Payee,
                "other_party_name" => TextField::OtherPartyName,
                "bank_text" => TextField::RemittanceInformation,
                _ => return Err("field"),
            };
            let operator = match item.required_string("test").map_err(|_| "test")? {
                "contains" => TextOperator::Contains,
                "equals" => TextOperator::Equals,
                "starts_with" => TextOperator::StartsWith,
                "ends_with" => TextOperator::EndsWith,
                "matches_pattern" => TextOperator::Matches,
                _ => return Err("test"),
            };
            let text = item.required_string("text").map_err(|_| "text")?;
            Ok(Condition::Text {
                field,
                operator,
                value: if operator == TextOperator::Matches {
                    pattern_text(text)
                } else {
                    plain_text(text, "text")
                }
                .map_err(|_| "text")?,
                case_sensitive: item
                    .boolean("case_sensitive")
                    .map_err(|_| "shape")?
                    .unwrap_or(false),
            })
        }
        _ => Err("shape"),
    }
}

/// What a Rule the store would refuse tells the model: which condition and
/// why, from the Rule's own check.
fn rule_refused(error: RuleError) -> ToolError {
    let (condition, reason) = match error {
        RuleError::NoConditions(_) => (None, "none"),
        RuleError::EmptyText { condition, .. } => (Some(condition + 1), "text"),
        RuleError::BadPattern { condition, .. } => (Some(condition + 1), "bad-pattern"),
        RuleError::AmountRangeReversed { condition, .. }
        | RuleError::AmountRangeCurrencies { condition, .. }
        | RuleError::DateRangeReversed { condition, .. } => (Some(condition + 1), "invalid"),
        RuleError::EmptyPayee(_) => (None, "invalid"),
        // Checked against the tags' own arguments first (D-827).
        RuleError::TooManyTags(_) | RuleError::DuplicateTag(_) => {
            return ToolError::BadArgument {
                argument: "add_tag_ids",
            };
        }
    };
    ToolError::BadCondition { condition, reason }
}

/// A name or text a model wrote, as the book will keep it: trimmed, not
/// empty, not too long, without control characters or characters that
/// hide text (threat T-08), and without a word that mixes alphabets whose
/// letters look alike (B-250).
fn plain_text(text: &str, argument: &'static str) -> Result<String, ToolError> {
    let text = text.trim();
    let bad = text.is_empty()
        || text.chars().count() > MAX_NAME_CHARS
        || text.chars().any(|c| c.is_control() || hides_text(c))
        || mixes_alphabets(text);
    if bad {
        return Err(ToolError::BadArgument { argument });
    }
    Ok(text.to_owned())
}

/// A pattern a model wrote, as the book will keep it: as written, not
/// empty, not too long, without control characters or characters that
/// hide text (threat T-08), and without a word that mixes alphabets (B-250). It is compiled by the Rule's own check, with the
/// linear-time `regex` crate (D-015), so no pattern can hang the app.
fn pattern_text(text: &str) -> Result<String, ToolError> {
    let bad = text.trim().is_empty()
        || text.chars().count() > MAX_PATTERN_CHARS
        || text.chars().any(|c| c.is_control() || hides_text(c))
        || mixes_alphabets(text);
    if bad {
        return Err(ToolError::BadArgument { argument: "text" });
    }
    Ok(text.to_owned())
}

/// A JSON object of a call that has only the keys it may have.
struct Object<'a> {
    values: &'a Map<String, Value>,
}

impl<'a> Object<'a> {
    /// `value` as an object with only `keys`; `argument` names it when it
    /// isn't one, or when it has another key, which the answer doesn't
    /// repeat but lists `keys` for (M6-B201, X-8).
    fn read(
        value: &'a Value,
        keys: &'static [&'static str],
        argument: &'static str,
    ) -> Result<Self, ToolError> {
        let values = value.as_object().ok_or(ToolError::NotShaped {
            argument,
            expected: shape::OBJECT,
        })?;
        if !values.keys().all(|key| keys.contains(&key.as_str())) {
            return Err(ToolError::UnknownField {
                argument,
                allowed: keys,
            });
        }
        Ok(Self { values })
    }

    /// The value `name`, if given; null counts as not given.
    fn get(&self, name: &str) -> Option<&'a Value> {
        self.values.get(name).filter(|value| !value.is_null())
    }

    fn string(&self, name: &'static str) -> Result<Option<&'a str>, ToolError> {
        self.get(name)
            .map(|value| {
                value.as_str().ok_or(ToolError::NotShaped {
                    argument: name,
                    expected: shape::TEXT,
                })
            })
            .transpose()
    }

    fn required_string(&self, name: &'static str) -> Result<&'a str, ToolError> {
        self.string(name)?.ok_or(ToolError::NotShaped {
            argument: name,
            expected: shape::TEXT,
        })
    }

    fn boolean(&self, name: &'static str) -> Result<Option<bool>, ToolError> {
        self.get(name)
            .map(|value| {
                value.as_bool().ok_or(ToolError::NotShaped {
                    argument: name,
                    expected: shape::TRUE_OR_FALSE,
                })
            })
            .transpose()
    }

    /// A list; not given is an empty one.
    fn array(&self, name: &'static str) -> Result<&'a [Value], ToolError> {
        match self.get(name) {
            None => Ok(&[]),
            Some(Value::Array(items)) => Ok(items),
            Some(_) => Err(ToolError::NotShaped {
                argument: name,
                expected: shape::LIST_OF_OBJECTS,
            }),
        }
    }

    fn uuid(&self, name: &'static str) -> Result<Option<[u8; 16]>, ToolError> {
        self.string(name)?
            .map(|text| {
                uuid::Uuid::try_parse(text)
                    .map(uuid::Uuid::into_bytes)
                    .map_err(|_| ToolError::NotShaped {
                        argument: name,
                        expected: shape::ID,
                    })
            })
            .transpose()
    }

    fn id(&self, name: &'static str) -> Result<Option<AccountId>, ToolError> {
        Ok(self.uuid(name)?.map(AccountId::from_bytes))
    }
}

#[cfg(test)]
mod tests;
