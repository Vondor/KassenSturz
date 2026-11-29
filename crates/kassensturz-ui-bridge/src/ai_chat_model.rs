// SPDX-FileCopyrightText: 2026 KassenSturz contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The chat panel's and the change-set review's object (M5.8, D-210 to
//! D-213).
//!
//! Like the switch and the settings (`ai_switch_model.rs`,
//! `ai_settings_model.rs`) the object exists in every build, but in a build
//! without AI (D-039) it holds no AI code, is never `available` and answers
//! every call with `ai.off`. The screens that use it are hidden while the AI
//! switch is off (D-013). Everything reaches QML as text and plain objects
//! (D-065); the screens own every sentence (D-034), and every text a model
//! wrote is shown as plain text (T-34). The model's answer arrives with
//! `finished`, the lines of the tool-call log with `logged`, a request that
//! waits for the user's look with `reviewing`. Sets the user's own AI tools
//! prepare through `kassensturz-mcp` arrive with `requested` (M5.10,
//! D-218) and are then the same as the chat's.

use core::pin::Pin;

use cxx_qt::CxxQtType;
#[cfg(feature = "ai")]
use cxx_qt::Threading;
use cxx_qt_lib::{QString, QVariant};

use crate::errors::ErrorText;
use crate::variant::error_object;
#[cfg(feature = "ai")]
use crate::variant::{list, map, text};

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;

        include!("cxx-qt-lib/qvariant.h");
        type QVariant = cxx_qt_lib::QVariant;
    }

    extern "RustQt" {
        /// The conversation with the AI about the open book, and the
        /// changes it prepares for the user to confirm.
        #[qobject]
        #[qml_element]
        #[qproperty(bool, available, READ, CONSTANT)]
        #[qproperty(bool, busy, READ, NOTIFY)]
        type AiChat = super::AiChatRust;
    }

    impl cxx_qt::Threading for AiChat {}

    extern "RustQt" {
        /// Asks a question. `key` is the key typed for it, empty to use
        /// the kept one. Answers `started` (an object); with `started`
        /// false and a `code`, the question can't be asked; without a
        /// `code` there was nothing to ask or one is running already. The
        /// answer comes with `finished`.
        #[qinvokable]
        fn ask(self: Pin<&mut AiChat>, question: &QString, key: &QString) -> QVariant;

        /// Asks the question of a built-in feature (M5.9, D-222):
        /// `feature` is `categories`, `month` or `rules`, `account_id` the
        /// account the category suggestions are for, empty for all of
        /// them. Answers like `ask`; an unknown feature or a wrong ID
        /// answers `started` false without a `code`.
        #[qinvokable]
        #[cxx_name = "askFeature"]
        fn ask_feature(
            self: Pin<&mut AiChat>,
            feature: &QString,
            account_id: &QString,
            key: &QString,
        ) -> QVariant;

        /// Stops the question that runs, also when it waits for the user's
        /// look at a request.
        #[qinvokable]
        fn stop(self: &AiChat);

        /// The user lets the request they look at go as it is shown.
        #[qinvokable]
        #[cxx_name = "reviewSend"]
        fn review_send(self: &AiChat);

        /// The user lets it go, and chose not to be shown the requests to
        /// this provider any more (D-935, D-936): the choice is kept, and
        /// the rest of this question goes without being shown too.
        #[qinvokable]
        #[cxx_name = "reviewSendAndStopAsking"]
        fn review_send_and_stop_asking(self: &AiChat);

        /// The user does not let it go: the question ends.
        #[qinvokable]
        #[cxx_name = "reviewStop"]
        fn review_stop(self: &AiChat);

        /// The user leaves a word or phrase out of the request; it is
        /// shown again with `reviewing`.
        #[qinvokable]
        #[cxx_name = "reviewLeaveOut"]
        fn review_leave_out(self: &AiChat, phrase: &QString);

        /// The changes of the set `id` for the review screen: an array of
        /// objects with a `kind` (`newCategory`, `editCategory`, `newRule`,
        /// `editRule`, `moveRule`, `deleteRule`, `categorize`, `deleteCategory`,
        /// `newAccount` or `editAccount`)
        /// and its fields, each with the `slot` that names it, whether the
        /// user `edited` it or left it out (`leftOut`), the `fields` they may
        /// edit and the `form` (JSON text) an edit starts from (D-293), or an
        /// error object.
        #[qinvokable]
        fn changes(self: &AiChat, id: &QString) -> QVariant;

        /// What the set `id` takes away, for the review's danger line
        /// (B-248): an object with `textsLost`, `touched` and `caught`, or
        /// an empty object when the set is small and takes nothing away.
        #[qinvokable]
        fn danger(self: &AiChat, id: &QString) -> QVariant;

        /// Whether one of the user's own AI tools prepared the set `id`
        /// through `kassensturz-mcp`, not the chat: the review then doesn't
        /// speak of what the user wrote (B-371).
        #[qinvokable]
        #[cxx_name = "isFromOwnTool"]
        fn is_from_own_tool(self: &AiChat, id: &QString) -> bool;

        /// The user corrects the change `slot` of the set `id` before
        /// confirming it (D-293): `fields` is a JSON object of the fields
        /// that change, in the words of `propose_changes`. The set's changes
        /// as `changes` gives them, or an error object; the set stays as it
        /// was then. Nothing of it goes to the AI.
        #[qinvokable]
        #[cxx_name = "editChange"]
        fn edit_change(
            self: Pin<&mut AiChat>,
            id: &QString,
            slot: &QString,
            fields: &QString,
        ) -> QVariant;

        /// The user leaves the change `slot` out of the set `id`; answers
        /// like `editChange`.
        #[qinvokable]
        #[cxx_name = "leaveOutChange"]
        fn leave_out_change(self: Pin<&mut AiChat>, id: &QString, slot: &QString) -> QVariant;

        /// The user takes the AI's version of the change `slot` of the set
        /// `id` again; answers like `editChange`.
        #[qinvokable]
        #[cxx_name = "backToAi"]
        fn back_to_ai(self: Pin<&mut AiChat>, id: &QString, slot: &QString) -> QVariant;

        /// The categories a change of the set `id` may be given: objects
        /// with `id` (one of the book's) or `key` (a new one of the set),
        /// `path`, `income` and `currency`, or an error object.
        #[qinvokable]
        #[cxx_name = "changeChoices"]
        fn change_choices(self: &AiChat, id: &QString) -> QVariant;

        /// The user confirms the set `id` on the review screen: it is
        /// applied as one change that undo takes back. An object with
        /// `ok`, or an error object; nothing is applied then.
        #[qinvokable]
        fn confirm(self: Pin<&mut AiChat>, id: &QString) -> QVariant;

        /// The user throws the set `id` away.
        #[qinvokable]
        fn discard(self: Pin<&mut AiChat>, id: &QString);

        /// The user throws the set `id` away for `reasons`, a JSON array of
        /// the keywords of the reasons they picked (D-678). Only those
        /// keywords reach the AI; anything else in it is left out.
        #[qinvokable]
        #[cxx_name = "discardBecause"]
        fn discard_because(self: Pin<&mut AiChat>, id: &QString, reasons: &QString);

        /// The user took the changes they confirmed back with Undo: the
        /// model hears it with the next question.
        #[qinvokable]
        #[cxx_name = "changesUndone"]
        fn changes_undone(self: Pin<&mut AiChat>);

        /// Starts a new conversation: forgets this one and every set that
        /// waits, and stops a question that runs.
        #[qinvokable]
        fn reset(self: Pin<&mut AiChat>);

        /// Looks for changes the user's own AI tools prepared for the open
        /// book (D-218). Does nothing unless AI and the MCP write tools are
        /// both on. New sets arrive with `requested`.
        #[qinvokable]
        #[cxx_name = "checkRequests"]
        fn check_requests(self: Pin<&mut AiChat>);

        /// The user did something with an issue draft (D-228): `opened`
        /// the prefilled page or `copied` its text. Noted in the developer
        /// mode's log (D-227); nothing else happens here, since the page
        /// opens in the user's own browser.
        #[qinvokable]
        #[cxx_name = "issueUsed"]
        fn issue_used(self: &AiChat, how: &QString);

        /// Names the archive's folder for bills whose transaction has no
        /// category, in the user's language (US7, #333): the window says it
        /// once, since the bridge writes no text (D-034).
        #[qinvokable]
        #[cxx_name = "nameUnsortedFolder"]
        fn name_unsorted_folder(self: &AiChat, name: &QString);
    }

    extern "RustQt" {
        /// A new line of the tool-call log: an object with a `kind` and
        /// its fields (see `entry_object`).
        #[qsignal]
        fn logged(self: Pin<&mut AiChat>, entry: QVariant);

        /// A request waits for the user's look: an object with `address`,
        /// `model`, `body` and `leftOut` (in how many places the phrase
        /// just left out was found).
        #[qsignal]
        fn reviewing(self: Pin<&mut AiChat>, request: QVariant);

        /// The question ended: an object with `text`, `unverified` (the
        /// numbers no function produced), `finish`, `overview`, `sets`
        /// (objects with an `id` and a `count`) and, when the AI prepared
        /// one, `issue` (`title`, `body`, `link`, `wholeInLink`), `page`
        /// (`name` and `id`) when the AI asked to open a page of the app, or
        /// an error object.
        #[qsignal]
        fn finished(self: Pin<&mut AiChat>, result: QVariant);

        /// A confirmed set changed the book: every screen reads it again.
        #[qsignal]
        fn changed(self: Pin<&mut AiChat>);

        /// The user's own AI tools prepared sets: a list of objects with an
        /// `id` and a `count`, as in `finished`.
        #[qsignal]
        fn requested(self: Pin<&mut AiChat>, sets: QVariant);
    }

    impl cxx_qt::Initialize for AiChat {}
}

/// The Rust side of [`qobject::AiChat`].
#[derive(Default)]
pub struct AiChatRust {
    available: bool,
    busy: bool,
    #[cfg(feature = "ai")]
    state: engine::State,
}

impl cxx_qt::Initialize for qobject::AiChat {
    fn initialize(mut self: Pin<&mut Self>) {
        self.as_mut().rust_mut().available = cfg!(feature = "ai");
    }
}

/// The calls of the screens in a build without AI: all answer `ai.off`.
#[cfg(not(feature = "ai"))]
mod engine {
    use super::*;

    pub(super) fn off() -> QVariant {
        error_object(&ErrorText::plain("ai.off"))
    }

    pub(super) fn ask(_chat: Pin<&mut qobject::AiChat>, _question: &str, _key: &str) -> QVariant {
        off()
    }

    pub(super) fn ask_feature(
        _chat: Pin<&mut qobject::AiChat>,
        _feature: &str,
        _account_id: &str,
        _key: &str,
    ) -> QVariant {
        off()
    }

    pub(super) fn changes(_chat: &qobject::AiChat, _id: &str) -> QVariant {
        off()
    }

    pub(super) fn danger(_chat: &qobject::AiChat, _id: &str) -> QVariant {
        off()
    }

    pub(super) fn is_from_own_tool(_chat: &qobject::AiChat, _id: &str) -> bool {
        false
    }

    pub(super) fn confirm(_chat: Pin<&mut qobject::AiChat>, _id: &str) -> QVariant {
        off()
    }
}

#[cfg(feature = "ai")]
pub(crate) mod engine {
    use kassensturz_ai::{Finish, Place};
    use kassensturz_ai_chat::{
        Answer, BuildInfo, ChatError, ChatSession, Feature, LogEntry, Mode, Outcome,
    };
    use kassensturz_ai_tools::refusal::RefusalReasons;
    use kassensturz_ai_tools::requests::RequestFolder;
    use kassensturz_ai_tools::{
        ChangeError, ChangeSet, EditError, IssueDraft, NoteSuggestion, PageTarget, ProposedChange,
        ToolError,
    };
    use kassensturz_core::{Date, Report};
    use kassensturz_platform::Secret;
    use kassensturz_store::StoreError;

    use super::*;
    use crate::ai_chat::{
        BasisView, CategoryChoice, ChangeRow, ChangeView, Command, Controls, Correction, Filing,
        FilterView, Review, Screen, Sets, Waiting, answer_from, category_choices, code_text,
        confirm_with_bills_in, corrected, hooks, outcome_of, rows_of,
    };
    use crate::ai_requests::{Arrived, take_requests, tell_confirmed, tell_declined, tell_dropped};
    use crate::ai_settings::{self, Consent, Store};
    use crate::book_session::app_version;
    use crate::format::Locale;
    use crate::number_format::app_locale;
    use crate::overview_model::latest_row_object;
    use crate::register_model::suggestion_fields;
    use crate::rules_model::condition_object;
    use crate::session;

    /// What the object keeps between calls: the conversation, the buttons
    /// of the question that runs, the sets that wait for the user, a count
    /// that tells a late answer it was given up on (a new book, a new
    /// conversation or AI switched off), and the way requests from the
    /// user's own AI tools come in, once it was needed.
    #[derive(Default)]
    pub(crate) struct State {
        session: Option<ChatSession>,
        controls: Option<Controls>,
        sets: Sets,
        generation: u64,
        inbox: Option<RequestFolder>,
        /// What the user did with prepared changes while a question ran.
        news: Vec<Outcome>,
    }

    impl State {
        /// Forgets every set that waits, and tells the AI tools that sent
        /// some of them.
        fn forget_sets(&mut self) {
            let dropped = self.sets.clear();
            if let Some(inbox) = self.inbox.as_mut() {
                for from in &dropped {
                    tell_dropped(inbox, from);
                }
            }
        }
    }

    impl State {
        /// Tells the conversation what the user did with a set it prepared
        /// (D-229). While a question runs the conversation is on its
        /// thread, so the news waits and goes in when it comes back.
        fn tell_chat(&mut self, outcome: Outcome) {
            match self.session.as_mut() {
                Some(session) => session.note_outcome(outcome),
                None => self.news.push(outcome),
            }
        }
    }

    // No `Drop` that tells the AI tools: when the app closes, a set an AI
    // tool sent stays waiting in the request folder, and the next start
    // with the same book shows it again (B-258). A new conversation,
    // another book or AI switched off still drop it ([`State::forget_sets`]).

    /// The window as the thread of a question sees it: every call is queued
    /// to the window's thread, and a window that is closing has no one left
    /// to tell.
    struct Window(cxx_qt::CxxQtThread<qobject::AiChat>);

    impl Screen for Window {
        fn logged(&self, entry: LogEntry) {
            let _ = self.0.queue(move |chat| chat.logged(entry_object(&entry)));
        }

        fn reviewing(&self, review: Review) {
            let _ = self
                .0
                .queue(move |chat| chat.reviewing(review_object(&review)));
        }
    }

    fn whole(count: usize) -> QVariant {
        QVariant::from(&i32::try_from(count).unwrap_or(i32::MAX))
    }

    /// A line of the tool-call log as QML reads it (D-192). The texts in it
    /// come from the user, the book or the model: plain text only (T-34).
    pub(crate) fn entry_object(entry: &LogEntry) -> QVariant {
        match entry {
            LogEntry::Asked { question } => {
                map([("kind", text("asked")), ("question", text(question))])
            }
            LogEntry::Sent { round, body } => map([
                ("kind", text("sent")),
                ("round", whole(*round)),
                ("body", text(body)),
            ]),
            LogEntry::Called {
                function,
                arguments,
                result,
                error,
            } => map([
                ("kind", text("called")),
                ("function", text(function)),
                ("arguments", text(arguments)),
                ("result", text(result)),
                ("error", text(error.unwrap_or(""))),
            ]),
            LogEntry::NotOffered { calls } => {
                map([("kind", text("notOffered")), ("calls", whole(*calls))])
            }
            LogEntry::Overview => map([("kind", text("overview"))]),
            LogEntry::Answered { unverified } => map([
                ("kind", text("answered")),
                ("unverified", whole(*unverified)),
            ]),
            LogEntry::Failed { code } => map([("kind", text("failed")), ("code", text(code))]),
        }
    }

    /// A request that waits for the user's look as QML reads it.
    pub(crate) fn review_object(review: &Review) -> QVariant {
        map([
            ("address", text(&review.address)),
            ("model", text(&review.model)),
            ("body", text(&review.body)),
            ("leftOut", whole(review.left_out)),
            ("error", text(review.error.unwrap_or_default())),
            // What the request holds, for the short summary (D-935).
            ("questions", whole(review.summary.questions)),
            ("bookAnswers", whole(review.summary.book_answers)),
            ("functions", whole(review.summary.functions)),
            ("canStopAsking", QVariant::from(&review.can_stop_asking)),
        ])
    }

    /// A chart the model prepared, which waits in the chat as a preview card
    /// with *Keep*, *Change…* and *Leave out* (M6c.9, D-355, D-402).
    pub(crate) struct ChartSet {
        /// The set's ID: `AiChat.changes` gives its chart, `confirm` keeps
        /// it and `discard` leaves it out.
        pub(crate) id: u64,
        /// The numbers in its title that no function produced (D-188).
        pub(crate) unverified: Vec<String>,
    }

    /// Whether `set` is one new chart and nothing else, which the chat shows
    /// as a preview card instead of a line that leads to the review page
    /// (D-402).
    pub(crate) fn is_chart(set: &ChangeSet) -> bool {
        matches!(set.changes(), [ProposedChange::NewView(_)])
    }

    /// What the figures of an answer that came from code are in the book
    /// (D-952), as QML reads them: a list of `number` (the text the answer
    /// wrote) with its `labels`, each `kind` (a fixed code), `name`, `from`
    /// and `to` (ISO dates, empty for none). The names come from the book:
    /// plain text only (T-34).
    fn labelled_object(labelled: &[kassensturz_ai_tools::Labelled]) -> QVariant {
        list(labelled.iter().map(|figure| {
            map([
                ("number", text(&figure.text)),
                (
                    "labels",
                    list(figure.labels.iter().map(|label| {
                        map([
                            ("kind", text(label.kind.code())),
                            ("name", text(&label.name)),
                            ("from", text(&label.from)),
                            ("to", text(&label.to)),
                        ])
                    })),
                ),
            ])
        }))
    }

    /// The model's answer as QML reads it: its text (untrusted, shown as
    /// plain text and labelled as AI, T-34), the numbers no function
    /// produced (D-188, T-26), the sets that wait for the user, the charts
    /// that wait for the user's look, the chart the model gave up on and the
    /// issue draft the user reads before opening its page (D-228).
    pub(crate) fn finished_object(
        answer: &Answer,
        sets: &[(u64, usize)],
        charts: &[ChartSet],
    ) -> QVariant {
        let finish = match answer.finish {
            Finish::Length => "length",
            Finish::Other => "other",
            _ => "done",
        };
        let mut fields = vec![
            ("text", text(&answer.text)),
            (
                "unverified",
                list(answer.unverified.iter().map(|number| text(&number.text))),
            ),
            ("finish", text(finish)),
            ("labelled", labelled_object(&answer.labelled)),
            ("overview", QVariant::from(&(answer.mode == Mode::Overview))),
            ("contextCut", QVariant::from(&answer.context_cut)),
            ("sets", sets_object(sets)),
            ("charts", charts_object(charts)),
        ];
        if let Some(failed) = &answer.chart_failed {
            // The dataset it understood is one of the catalog's own ids,
            // empty when it named none the AI may use (D-402).
            fields.push((
                "chartFailed",
                map([("dataset", text(failed.dataset.unwrap_or_default()))]),
            ));
        }
        if answer.no_change {
            // The model's last attempt at a change was refused and nothing
            // waits: the chat says so in its own words (D-595).
            fields.push(("noChange", QVariant::from(&true)));
            if let Some(report) = &answer.change_error {
                fields.push(("changeError", error_object(&code_text(report))));
            }
        }
        if !answer.notes.is_empty() {
            // Fixed notes under the answer, by key; the page writes their
            // words (#848, #849, #862).
            fields.push((
                "notes",
                list(answer.notes.iter().map(|note| text(note.key()))),
            ));
        }
        if let Some(issue) = &answer.issue {
            fields.push(("issue", issue_object(issue)));
        }
        if let Some(page) = &answer.page {
            fields.push(("page", page_object(page)));
        }
        if let Some(note) = &answer.note {
            fields.push(("noteSuggestion", note_object(note)));
        }
        map(fields)
    }

    /// An issue draft as QML reads it. The link is KassenSturz's own issue
    /// page with the draft in it; the text is shown as plain text.
    pub(crate) fn issue_object(issue: &IssueDraft) -> QVariant {
        map([
            ("title", text(&issue.title)),
            ("body", text(&issue.body)),
            ("link", text(&issue.link)),
            ("wholeInLink", QVariant::from(&issue.whole_in_link)),
        ])
    }

    /// A page the AI asked to open as QML reads it: its fixed `name` and the
    /// `id` of the account or Rule it is about, empty when there is none
    /// (D-265).
    pub(crate) fn page_object(page: &PageTarget) -> QVariant {
        map([
            ("name", text(page.name())),
            ("id", text(page.id().unwrap_or_default())),
        ])
    }

    /// A line the AI suggested for the user's notes as QML reads it: its
    /// `line`, word for word (US7, #808).
    pub(crate) fn note_object(note: &NoteSuggestion) -> QVariant {
        map([("line", text(&note.line))])
    }

    /// Charts that wait in the chat as QML reads them: each with an `id` and
    /// the `unverified` numbers of its title.
    pub(crate) fn charts_object(charts: &[ChartSet]) -> QVariant {
        list(charts.iter().map(|chart| {
            map([
                ("id", text(&chart.id.to_string())),
                (
                    "unverified",
                    list(chart.unverified.iter().map(|number| text(number))),
                ),
            ])
        }))
    }

    /// Sets that wait for the user as QML reads them: each with an `id`
    /// and a `count`.
    pub(crate) fn sets_object(sets: &[(u64, usize)]) -> QVariant {
        list(
            sets.iter()
                .map(|(id, count)| map([("id", text(&id.to_string())), ("count", whole(*count))])),
        )
    }

    /// The changes of a set as QML reads them: each change's own fields,
    /// and what the user did with it (D-293).
    pub(crate) fn changes_object(rows: &[ChangeRow]) -> QVariant {
        list(rows.iter().map(|row| {
            let mut entries = view_entries(&row.view);
            entries.extend([
                ("slot", text(&row.slot)),
                ("edited", QVariant::from(&row.edited)),
                ("leftOut", QVariant::from(&row.left_out)),
                ("fields", list(row.fields.iter().map(|field| text(field)))),
                ("form", text(&row.form)),
            ]);
            map(entries)
        }))
    }

    /// A set's danger line as QML reads it (B-248): empty without one.
    pub(crate) fn danger_object(danger: Option<kassensturz_ai_tools::Danger>) -> QVariant {
        match danger {
            Some(danger) => map([
                ("textsLost", whole(danger.texts_lost)),
                ("touched", whole(danger.touched)),
                ("caught", whole(danger.caught)),
            ]),
            None => map([]),
        }
    }

    /// The categories a change may be given as QML reads them.
    pub(crate) fn choices_object(choices: &[CategoryChoice]) -> QVariant {
        list(choices.iter().map(|choice| {
            map([
                ("id", text(&choice.id)),
                ("key", text(&choice.key)),
                ("path", text(&choice.path)),
                ("income", QVariant::from(&choice.income)),
                ("currency", text(&choice.currency)),
            ])
        }))
    }

    /// The filters of a chart description as QML reads them: each with
    /// its field, its test, its values (already written for the user) and
    /// whether the values are the words yes and no (D-729).
    pub(crate) fn filter_list(filters: &[FilterView]) -> QVariant {
        list(filters.iter().map(|filter| {
            map([
                ("field", text(filter.field)),
                ("test", text(filter.test)),
                (
                    "values",
                    list(filter.values.iter().map(|value| text(value))),
                ),
                ("yesNo", QVariant::from(&filter.yes_no)),
            ])
        }))
    }

    /// A plan as the review card reads it (US7, B-357, D-814).
    fn plan_object(plan: &crate::ai_chat::PlanView) -> QVariant {
        map([
            ("name", text(&plan.name)),
            ("account", text(&plan.account)),
            ("outgoing", QVariant::from(&plan.outgoing)),
            ("amount", text(&plan.amount)),
            ("unit", text(plan.unit)),
            ("every", QVariant::from(&plan.every)),
            ("firstDue", text(&plan.first_due)),
            ("ends", text(&plan.ends)),
            ("tolerance", text(&plan.tolerance)),
            ("category", text(&plan.category)),
            ("party", text(&plan.party)),
            ("paused", QVariant::from(&plan.paused)),
            ("next", list(plan.next.iter().map(|day| text(day)))),
            ("fromEntry", QVariant::from(&plan.from_entry)),
        ])
    }

    /// One change's own fields.
    fn view_entries(view: &ChangeView) -> Vec<(&'static str, QVariant)> {
        match view {
            ChangeView::NewCategory {
                name,
                path,
                income,
                currency,
            } => vec![
                ("kind", text("newCategory")),
                ("name", text(name)),
                ("path", text(path)),
                ("income", QVariant::from(income)),
                ("currency", text(currency)),
            ],
            ChangeView::NewRule {
                name,
                book_to,
                match_all,
                conditions,
                inside,
                tags,
                catches,
            } => vec![
                ("kind", text("newRule")),
                ("name", text(name)),
                ("bookTo", text(book_to)),
                ("matchAll", QVariant::from(match_all)),
                ("conditions", list(conditions.iter().map(condition_object))),
                ("inside", text(inside)),
                ("tags", list(tags.iter().map(|tag| text(tag)))),
                ("catches", whole(*catches)),
            ],
            ChangeView::EditCategory { before, after } => vec![
                ("kind", text("editCategory")),
                ("before", text(before)),
                ("after", text(after)),
            ],
            ChangeView::EditRule {
                before_name,
                name,
                before_book_to,
                book_to,
                match_all,
                conditions,
                before_tags,
                tags,
                catches,
            } => vec![
                ("kind", text("editRule")),
                ("beforeName", text(before_name)),
                ("name", text(name)),
                ("beforeBookTo", text(before_book_to)),
                ("bookTo", text(book_to)),
                ("matchAll", QVariant::from(match_all)),
                ("conditions", list(conditions.iter().map(condition_object))),
                ("beforeTags", list(before_tags.iter().map(|tag| text(tag)))),
                ("tags", list(tags.iter().map(|tag| text(tag)))),
                ("catches", whole(*catches)),
            ],
            ChangeView::MoveRule { name, from, to } => vec![
                ("kind", text("moveRule")),
                ("name", text(name)),
                ("from", text(from)),
                ("to", text(to)),
            ],
            ChangeView::DeleteRule {
                name,
                book_to,
                match_all,
                conditions,
            } => vec![
                ("kind", text("deleteRule")),
                ("name", text(name)),
                ("bookTo", text(book_to)),
                ("matchAll", QVariant::from(match_all)),
                ("conditions", list(conditions.iter().map(condition_object))),
            ],
            ChangeView::Categorize {
                date,
                payee,
                account,
                amount,
                before,
                after,
                currency,
            } => vec![
                ("kind", text("categorize")),
                ("date", text(date)),
                ("payee", text(payee)),
                ("account", text(account)),
                ("amount", text(amount)),
                ("before", text(before)),
                ("after", text(after)),
                ("currency", text(currency)),
            ],
            ChangeView::DeleteCategory { path } => {
                vec![("kind", text("deleteCategory")), ("path", text(path))]
            }
            ChangeView::NewAccount {
                name,
                account_type,
                currency,
            } => vec![
                ("kind", text("newAccount")),
                ("name", text(name)),
                ("accountType", text(account_type)),
                ("currency", text(currency)),
            ],
            ChangeView::EditAccount {
                before,
                after,
                was_closed,
                closed,
                type_before,
                account_type,
                kind_changes,
            } => vec![
                ("kind", text("editAccount")),
                ("before", text(before)),
                ("after", text(after)),
                ("wasClosed", QVariant::from(was_closed)),
                ("closed", QVariant::from(closed)),
                ("typeBefore", text(type_before)),
                ("accountType", text(account_type)),
                ("kindChanges", QVariant::from(kind_changes)),
            ],
            ChangeView::EditTransaction {
                date,
                payee,
                note,
                account,
                amount,
                lines,
            } => vec![
                ("kind", text("editTransaction")),
                ("date", text(date)),
                ("payee", text(payee)),
                ("note", text(note)),
                ("account", text(account)),
                ("amount", text(amount)),
                (
                    "lines",
                    list(lines.iter().map(|line| {
                        map([
                            ("field", text(line.field)),
                            ("before", text(&line.before)),
                            ("after", text(&line.after)),
                        ])
                    })),
                ),
            ],
            ChangeView::NewTransaction {
                date,
                payee,
                account,
                amount,
                category,
                note,
            } => vec![
                ("kind", text("newTransaction")),
                ("date", text(date)),
                ("payee", text(payee)),
                ("account", text(account)),
                ("amount", text(amount)),
                ("category", text(category)),
                ("note", text(note)),
            ],
            ChangeView::DeleteTransaction {
                date,
                payee,
                account,
                amount,
                category,
            } => vec![
                ("kind", text("deleteTransaction")),
                ("date", text(date)),
                ("payee", text(payee)),
                ("account", text(account)),
                ("amount", text(amount)),
                ("category", text(category)),
            ],
            ChangeView::NewView {
                title,
                period,
                component,
                charts,
                filters,
                title_numbers,
            } => vec![
                ("kind", text("newView")),
                ("title", text(title)),
                ("period", text(period)),
                ("component", text(component)),
                ("charts", list(charts.iter().map(|chart| text(chart)))),
                ("filters", filter_list(filters)),
                (
                    "titleNumbers",
                    list(title_numbers.iter().map(|number| text(number))),
                ),
            ],
            ChangeView::EditView {
                before,
                title,
                period,
                component,
                filters,
                title_numbers,
            } => vec![
                ("kind", text("editView")),
                ("before", text(before)),
                ("title", text(title)),
                ("period", text(period)),
                ("component", text(component)),
                ("filters", filter_list(filters)),
                (
                    "titleNumbers",
                    list(title_numbers.iter().map(|number| text(number))),
                ),
            ],
            ChangeView::DeleteView { name } => {
                vec![("kind", text("deleteView")), ("name", text(name))]
            }
            ChangeView::NewBudget {
                name,
                category,
                accounts,
                every,
                salary_day,
                from,
                to,
                amount,
                carry_over,
                basis,
            } => {
                let mut fields = vec![
                    ("kind", text("newBudget")),
                    ("name", text(name)),
                    ("category", text(category)),
                    ("accounts", text(accounts)),
                    ("every", text(every)),
                    ("salaryDay", QVariant::from(salary_day)),
                    ("from", text(from)),
                    ("to", text(to)),
                    ("amount", text(amount)),
                    ("carryOver", QVariant::from(carry_over)),
                ];
                fields.extend(basis_fields(basis.as_ref()));
                fields
            }
            ChangeView::EditBudget {
                name,
                renames,
                new_name,
                changes_amount,
                changes_counts,
                category,
                accounts,
                new_category,
                new_accounts,
                every,
                salary_day,
                from,
                to,
                before,
                amount,
                carried_over,
                carry_over,
                basis,
            } => {
                let mut fields = vec![
                    ("kind", text("editBudget")),
                    ("name", text(name)),
                    ("renames", QVariant::from(renames)),
                    ("newName", text(new_name)),
                    ("changesAmount", QVariant::from(changes_amount)),
                    ("changesCounts", QVariant::from(changes_counts)),
                    ("category", text(category)),
                    ("accounts", text(accounts)),
                    ("newCategory", text(new_category)),
                    ("newAccounts", text(new_accounts)),
                    ("every", text(every)),
                    ("salaryDay", QVariant::from(salary_day)),
                    ("from", text(from)),
                    ("to", text(to)),
                    ("before", text(before)),
                    ("amount", text(amount)),
                    ("carriedOver", QVariant::from(carried_over)),
                    ("carryOver", QVariant::from(carry_over)),
                ];
                fields.extend(basis_fields(basis.as_ref()));
                fields
            }
            ChangeView::SortWithRules {
                rule_name,
                sort_again,
                applied,
            } => vec![
                ("kind", text("sortWithRules")),
                ("ruleName", text(rule_name)),
                ("sortAgain", QVariant::from(sort_again)),
                ("changed", whole(applied.changed)),
                ("tagged", whole(applied.tagged)),
                ("transfers", whole(applied.transfers)),
                ("noRate", whole(applied.no_rate)),
                ("closed", whole(applied.closed)),
                ("other", whole(applied.other)),
                (
                    "examples",
                    list(applied.examples.iter().map(latest_row_object)),
                ),
            ],
            ChangeView::JoinTransfer { transfer } => {
                let mut entries = vec![("kind", text("joinTransfer"))];
                entries.extend(suggestion_fields(transfer));
                entries
            }
            ChangeView::TagTransaction {
                date,
                payee,
                account,
                amount,
                added,
                added_new,
                removed,
            } => vec![
                ("kind", text("tagTransaction")),
                ("date", text(date)),
                ("payee", text(payee)),
                ("account", text(account)),
                ("amount", text(amount)),
                ("added", list(added.iter().map(|name| text(name)))),
                ("addedNew", list(added_new.iter().map(|name| text(name)))),
                ("removed", list(removed.iter().map(|name| text(name)))),
            ],
            ChangeView::NewTag { name, uses } => vec![
                ("kind", text("newTag")),
                ("name", text(name)),
                ("uses", whole(*uses)),
            ],
            ChangeView::SplitTransaction {
                date,
                payee,
                account,
                total,
                currency,
                note_unlocked,
                before,
                parts,
            } => {
                let parts_of = |parts: &[crate::ai_chat::PartView]| {
                    list(parts.iter().map(|part| {
                        map([
                            ("category", text(&part.category)),
                            ("amount", text(&part.amount)),
                            ("name", text(&part.name)),
                        ])
                    }))
                };
                vec![
                    ("kind", text("splitTransaction")),
                    ("date", text(date)),
                    ("payee", text(payee)),
                    ("account", text(account)),
                    ("total", text(total)),
                    ("currency", text(currency)),
                    ("noteUnlocked", QVariant::from(note_unlocked)),
                    ("before", parts_of(before)),
                    ("parts", parts_of(parts)),
                ]
            }
            ChangeView::AttachBill {
                date,
                payee,
                account,
                file,
                title,
            } => vec![
                ("kind", text("attachBill")),
                ("date", text(date)),
                ("payee", text(payee)),
                ("account", text(account)),
                ("file", text(file)),
                ("title", text(title)),
            ],
            ChangeView::NewPlan { plan } => {
                vec![("kind", text("newPlan")), ("plan", plan_object(plan))]
            }
            ChangeView::EditPlan { before, after } => vec![
                ("kind", text("editPlan")),
                ("before", plan_object(before)),
                ("after", plan_object(after)),
            ],
            ChangeView::FileBill {
                date,
                payee,
                account,
                file,
                title,
                goes_to,
                booked,
                bill_total,
                check,
            } => vec![
                ("kind", text("fileBill")),
                ("date", text(date)),
                ("payee", text(payee)),
                ("account", text(account)),
                ("file", text(file)),
                ("title", text(title)),
                ("goesTo", text(goes_to)),
                ("booked", text(booked)),
                ("billTotal", text(bill_total)),
                ("check", text(check)),
            ],
        }
    }

    /// How a budget's amount was computed, as fields of its change object:
    /// `basisPeriods` is 0 for an amount the user named, and the texts are
    /// then empty (D-395).
    fn basis_fields(basis: Option<&BasisView>) -> [(&'static str, QVariant); 8] {
        let none = String::new();
        let texts = basis.map_or([&none; 7], |basis| {
            [
                &basis.from,
                &basis.to,
                &basis.spent,
                &basis.average,
                &basis.step,
                &basis.left_out_from,
                &basis.left_out_to,
            ]
        });
        [
            (
                "basisPeriods",
                QVariant::from(&i32::from(basis.map_or(0, |basis| basis.periods))),
            ),
            ("basisFrom", text(texts[0])),
            ("basisTo", text(texts[1])),
            ("basisSpent", text(texts[2])),
            ("basisAverage", text(texts[3])),
            ("basisStep", text(texts[4])),
            ("basisLeftOutFrom", text(texts[5])),
            ("basisLeftOutTo", text(texts[6])),
        ]
    }

    fn error(error: &ErrorText) -> QVariant {
        error_object(error)
    }

    fn book_unreadable(cause: StoreError) -> ErrorText {
        code_text(&ChatError::Book(ToolError::Store(cause)).report())
    }

    pub(super) fn ask(mut chat: Pin<&mut qobject::AiChat>, question: &str, key: &str) -> QVariant {
        let not_started = || map([("started", QVariant::from(&false))]);
        // Use trimmed text only to reject blank drafts. Keep the submitted line breaks.
        if chat.busy || question.trim().is_empty() {
            return not_started();
        }
        let store = Store::user();
        if !store.config().read().enabled() {
            return error(&ErrorText::plain("ai.off"));
        }
        // AI is on here but off in the other copy on this computer, which
        // counts: say so, not nothing (B-449).
        if kassensturz_core::ai_switch::off_in_other_copy() {
            return error(&ErrorText::plain("ai.off-other-copy"));
        }
        let Some(path) = session::path() else {
            return error(&ErrorText::plain("ai-chat.book-unreadable"));
        };
        // The fake model stands for a provider on another computer, so the
        // review of each request can be tried with it (D-210).
        let demo = ai_settings::demo_model();
        let form = store.form();
        // Without consent nothing can go to a provider on another computer:
        // say so before the review of the request, not after it (B-324).
        // The chat then shows what would be sent (B-314).
        if demo.is_none() && form.consent == Consent::Missing {
            return error(&ErrorText::plain("ai.no-consent"));
        }
        // A provider the user chose not to be asked about any more (D-935,
        // D-936) goes without the look, as long as the agreement holds; the
        // fake model always shows it.
        let ask_first = demo.is_some()
            || (form.place == Some(Place::AnotherComputer) && !store.review_skipped());
        let today = app_locale().today();
        let typed = (!key.is_empty()).then(|| Secret::new(key.to_owned()));
        let question = question.to_owned();
        let (controls, hooks) = hooks(Box::new(Window(chat.qt_thread())), ask_first);
        let mut hooks = if demo.is_none() {
            hooks.offering_to_stop_asking()
        } else {
            hooks
        };
        let (earlier, generation) = {
            let mut rust = chat.as_mut().rust_mut();
            rust.state.controls = Some(controls);
            rust.busy = true;
            (rust.state.session.take(), rust.state.generation)
        };
        let mut conversation = earlier.unwrap_or_else(new_conversation);
        conversation.set_screen(crate::developer_mode::current_screen());
        chat.as_mut().busy_changed();
        let thread = chat.qt_thread();
        std::thread::spawn(move || {
            // Read on this thread, from a second, read-only connection to
            // the book (D-195); the window's own book is never touched.
            let store = Store::user();
            let result = answer_from(
                &path,
                &mut conversation,
                &store,
                demo,
                typed,
                &question,
                today,
                &mut hooks,
            );
            let _ = thread.queue(move |chat| finish(chat, generation, conversation, result));
        });
        map([("started", QVariant::from(&true))])
    }

    /// The bill folders currently configured in the user's settings (D-990,
    /// D-997), shared by the built-in chat and MCP request validation.
    fn configured_folders() -> kassensturz_ai_tools::Folders {
        let (inbox, archive) = kassensturz_core::ai_switch::inbox_folders().unzip();
        kassensturz_ai_tools::Folders {
            bills: kassensturz_core::ai_switch::bill_folder(),
            inbox,
            archive,
        }
    }

    /// A new conversation in this build, writing to the developer mode's
    /// log while it runs (D-227). Leaves `folders` unset so `ChatSession`
    /// re-reads live settings between tool rounds.
    fn new_conversation() -> ChatSession {
        let conversation =
            ChatSession::new(BuildInfo::new(app_version(), ai_settings::build_commit()));
        #[cfg(feature = "debug-log")]
        let conversation = conversation.with_debug_log(crate::developer_mode::log().clone());
        conversation
    }

    /// The question for the feature a screen names, if it names one and
    /// the account is empty or an ID.
    pub(crate) fn feature_question(feature: &str, account_id: &str, today: Date) -> Option<String> {
        Feature::from_key(feature)?.question_in(
            today,
            Some(account_id),
            crate::language::at_start().answer_language(),
        )
    }

    /// Asks the question of the built-in feature `feature` (M5.9, D-222),
    /// the way a typed one is asked.
    pub(super) fn ask_feature(
        chat: Pin<&mut qobject::AiChat>,
        feature: &str,
        account_id: &str,
        key: &str,
    ) -> QVariant {
        match feature_question(feature, account_id, app_locale().today()) {
            Some(question) => ask(chat, &question, key),
            None => map([("started", QVariant::from(&false))]),
        }
    }

    /// The question ended on its thread: keeps the conversation and the
    /// sets it prepared, and tells the screens.
    fn finish(
        mut chat: Pin<&mut qobject::AiChat>,
        generation: u64,
        conversation: ChatSession,
        result: Result<Answer, ChatError>,
    ) {
        if chat.state.generation != generation {
            // A new book, a new conversation or AI off meanwhile: the
            // answer is thrown away.
            return;
        }
        let outcome = {
            let mut rust = chat.as_mut().rust_mut();
            let state = &mut rust.state;
            state.session = Some(conversation);
            for outcome in std::mem::take(&mut state.news) {
                state.tell_chat(outcome);
            }
            state.controls = None;
            let outcome = match result {
                Ok(mut answer) => {
                    let numbers = std::mem::take(&mut answer.title_numbers);
                    let mut sets = Vec::new();
                    let mut charts = Vec::new();
                    for (index, set) in answer.changes.drain(..).enumerate() {
                        if is_chart(&set) {
                            // A number the chat could not check is marked,
                            // never left unmarked (D-188, D-402).
                            let unverified = numbers.get(index).map_or_else(
                                || vec!["?".to_owned()],
                                |found| found.iter().map(|number| number.text.clone()).collect(),
                            );
                            charts.push(ChartSet {
                                id: state.sets.add(set),
                                unverified,
                            });
                        } else {
                            let count = set.changes().len();
                            sets.push((state.sets.add(set), count));
                        }
                    }
                    finished_object(&answer, &sets, &charts)
                }
                Err(failure) => error(&code_text(&failure.report())),
            };
            rust.busy = false;
            outcome
        };
        chat.as_mut().busy_changed();
        chat.finished(outcome);
    }

    pub(super) fn command(chat: &qobject::AiChat, command: Command) {
        if let Some(controls) = &chat.state.controls {
            controls.command(command);
        }
    }

    pub(super) fn stop(chat: &qobject::AiChat) {
        if let Some(controls) = &chat.state.controls {
            controls.stop();
        }
    }

    fn id_of(id: &str) -> Option<u64> {
        id.parse().ok()
    }

    pub(super) fn is_from_own_tool(chat: &qobject::AiChat, id: &str) -> bool {
        id_of(id).is_some_and(|id| chat.state.sets.is_from_own_tool(id))
    }

    pub(super) fn danger(chat: &qobject::AiChat, id: &str) -> QVariant {
        let danger = id_of(id)
            .and_then(|id| chat.state.sets.get(id))
            .and_then(ChangeSet::danger);
        danger_object(danger)
    }

    pub(super) fn changes(chat: &qobject::AiChat, id: &str) -> QVariant {
        let Some(set) = id_of(id).and_then(|id| chat.state.sets.get(id)) else {
            return error(&ErrorText::plain("ai-changes.out-of-date"));
        };
        let allowed = kassensturz_core::ai_switch::permissions();
        match session::with_book(|book| rows_of(book, set, allowed, &app_locale())) {
            Some(Ok(rows)) => changes_object(&rows),
            Some(Err(cause)) => error(&book_unreadable(cause)),
            None => error(&ErrorText::plain("ai-changes.out-of-date")),
        }
    }

    pub(super) fn confirm(mut chat: Pin<&mut qobject::AiChat>, id: &str) -> QVariant {
        let waiting = id_of(id).and_then(|id| chat.as_mut().rust_mut().state.sets.take(id));
        let Some(Waiting { set, from }) = waiting else {
            return error(&ErrorText::plain("ai-changes.out-of-date"));
        };
        // A set one of the user's own AI tools prepared belongs to no
        // question of the chat (M5-B20).
        let say = |kind: &'static str, fields: &[(&'static str, &str)]| {
            if from.is_some() {
                crate::developer_mode::transcribe_in("mcp", kind, fields);
            } else {
                crate::developer_mode::transcribe(kind, fields);
            }
        };
        say("changes-confirmed", &[("set", &set.summary())]);
        // The chat hears that the user corrected the set, never how (D-298).
        let corrected = set.corrected();
        // The only call that applies a set: the confirm button's (D-200).
        // No book open any more means the set is out of date.
        let today = app_locale().today();
        // Bills from the receipt inbox are filed with the set (US7, #333).
        let journal = crate::receipt_moves::journal();
        let disk = crate::receipt_moves::disk();
        let folders = kassensturz_core::ai_switch::inbox_folders();
        let confirmed = session::with_book_mut(|book| {
            let filing = journal
                .as_ref()
                .zip(folders)
                .map(|(journal, (inbox, archive))| Filing {
                    inbox,
                    archive,
                    mover: crate::receipt_moves::Mover {
                        disk: &disk,
                        journal,
                    },
                });
            confirm_with_bills_in(
                book,
                set,
                kassensturz_core::ai_switch::permissions(),
                today,
                filing.as_ref(),
            )
        })
        .unwrap_or(Err(ChangeError::OutOfDate));
        let (result, moved) = match confirmed {
            Ok(moved) => (Ok(()), moved),
            Err(error) => (Err(error), crate::receipt_moves::Moved::default()),
        };
        if let Some(from) = &from
            && let Some(inbox) = chat.as_mut().rust_mut().state.inbox.as_mut()
        {
            tell_confirmed(inbox, from, &result);
        }
        if from.is_none() {
            let outcome = outcome_of(&result, corrected);
            chat.as_mut().rust_mut().state.tell_chat(outcome);
        }
        match result {
            Ok(()) => {
                say("changes-applied", &[]);
                crate::note!(ChangesApplied);
                chat.as_mut().changed();
                filed_object(&moved)
            }
            Err(failure) => {
                let report = failure.report();
                say("changes-failed", &[("code", report.code)]);
                crate::note!(ChangesFailed, None, Some(report.code));
                error(&code_text(&report))
            }
        }
    }

    /// A confirmed set as the review page reads it: `ok`, how many bills
    /// were `filed`, the bills that `stayed` in the inbox (`file`, its name,
    /// and `reason`), and the old copies left behind (`copiesLeft`, shown
    /// paths) (US7, #333).
    pub(super) fn filed_object(moved: &crate::receipt_moves::Moved) -> QVariant {
        let count = |n: usize| QVariant::from(&i32::try_from(n).unwrap_or(i32::MAX));
        map([
            ("ok", QVariant::from(&true)),
            ("made", QVariant::from(&moved.made)),
            ("filed", count(moved.moved)),
            (
                "stayed",
                list(moved.stayed.iter().map(|bill| {
                    map([
                        (
                            "file",
                            text(&bill.file.file_name().unwrap_or_default().to_string_lossy()),
                        ),
                        ("reason", text(bill.reason)),
                    ])
                })),
            ),
            (
                "copiesLeft",
                list(
                    moved
                        .copies_left
                        .iter()
                        .map(|path| text(&crate::receipt_moves::shown(path))),
                ),
            ),
        ])
    }

    /// Corrects one change of a waiting set (D-293): the user's version is
    /// checked like the AI's and replaces the set only when it passes.
    pub(super) fn correct(
        mut chat: Pin<&mut qobject::AiChat>,
        id: &str,
        slot: &str,
        correction: Correction,
    ) -> QVariant {
        let out_of_date = || error(&ErrorText::plain("ai-changes.out-of-date"));
        let Some(id) = id_of(id) else {
            return out_of_date();
        };
        let Some(set) = chat.state.sets.get(id) else {
            return out_of_date();
        };
        let checked = session::with_book(|book| {
            let allowed = kassensturz_core::ai_switch::permissions();
            let set = corrected(book, set, slot, &correction, allowed)?;
            let rows = rows_of(book, &set, allowed, &app_locale())
                .map_err(|cause| EditError::Refused(ToolError::Store(cause)))?;
            Ok::<_, EditError>((set, rows))
        });
        let how = match correction {
            Correction::Edit(_) => "edited",
            Correction::LeaveOut => "left out",
            Correction::BackToAi => "back to the AI's version",
        };
        match checked {
            None => out_of_date(),
            Some(Err(failure)) => {
                let report = failure.report();
                crate::developer_mode::transcribe(
                    "changes-edit-refused",
                    &[("slot", slot), ("code", report.code)],
                );
                error(&code_text(&report))
            }
            Some(Ok((set, rows))) => {
                crate::developer_mode::transcribe(
                    "changes-edited",
                    &[("slot", slot), ("how", how), ("set", &set.summary())],
                );
                chat.as_mut().rust_mut().state.sets.replace(id, set);
                changes_object(&rows)
            }
        }
    }

    pub(super) fn change_choices(chat: &qobject::AiChat, id: &str) -> QVariant {
        let Some(set) = id_of(id).and_then(|id| chat.state.sets.get(id)) else {
            return error(&ErrorText::plain("ai-changes.out-of-date"));
        };
        match session::with_book(|book| category_choices(book, set)) {
            Some(Ok(choices)) => choices_object(&choices),
            Some(Err(cause)) => error(&book_unreadable(cause)),
            None => error(&ErrorText::plain("ai-changes.out-of-date")),
        }
    }

    pub(super) fn discard(mut chat: Pin<&mut qobject::AiChat>, id: &str, reasons: RefusalReasons) {
        crate::note!(ChangesDeclined);
        let mut rust = chat.as_mut().rust_mut();
        let state = &mut rust.state;
        let Some(Waiting { set, from }) = id_of(id).and_then(|id| state.sets.take(id)) else {
            return;
        };
        let summary = set.summary();
        let fields = [("set", summary.as_str())];
        if from.is_some() {
            crate::developer_mode::transcribe_in("mcp", "changes-declined", &fields);
        } else {
            crate::developer_mode::transcribe("changes-declined", &fields);
        }
        match from {
            Some(from) => {
                if let Some(inbox) = state.inbox.as_mut() {
                    tell_declined(inbox, &from, reasons);
                }
            }
            None => state.tell_chat(Outcome::Declined(reasons)),
        }
    }

    pub(super) fn changes_undone(mut chat: Pin<&mut qobject::AiChat>) {
        chat.as_mut().rust_mut().state.tell_chat(Outcome::Undone);
    }

    pub(super) fn check_requests(mut chat: Pin<&mut qobject::AiChat>) {
        // The folder is looked at only while AI and the write tools are
        // both on (D-175, D-218), and only with a book open.
        if !kassensturz_core::ai_switch::write_tools_enabled() {
            return;
        }
        let Some(path) = session::path() else {
            return;
        };
        let arrived: Vec<Arrived> = {
            let mut rust = chat.as_mut().rust_mut();
            let State { sets, inbox, .. } = &mut rust.state;
            if inbox.is_none() {
                *inbox = RequestFolder::default_place()
                    .and_then(|place| RequestFolder::open(place).ok());
            }
            let Some(inbox) = inbox.as_mut() else {
                return;
            };
            let folders = configured_folders();
            session::with_book(|book| {
                take_requests(
                    inbox,
                    &path,
                    book,
                    sets,
                    kassensturz_core::ai_switch::permissions(),
                    app_locale().today(),
                    &folders,
                )
            })
            .unwrap_or_default()
        };
        if !arrived.is_empty() {
            let sets: Vec<(u64, usize)> = arrived.iter().map(|set| (set.id, set.count)).collect();
            chat.requested(sets_object(&sets));
        }
    }

    pub(super) fn reset(mut chat: Pin<&mut qobject::AiChat>) {
        let was_busy = {
            let mut rust = chat.as_mut().rust_mut();
            rust.state.generation += 1;
            if let Some(controls) = rust.state.controls.take() {
                controls.stop();
            }
            rust.state.session = None;
            rust.state.forget_sets();
            std::mem::replace(&mut rust.busy, false)
        };
        if was_busy {
            chat.as_mut().busy_changed();
        }
    }

    /// Keeps the choice not to be shown this provider's requests, and lets
    /// the one on the screen go. A choice that can't be kept (the file can't
    /// be copied or written) only means the next question asks again, which
    /// is the safe side.
    pub(super) fn send_and_stop_asking(chat: &qobject::AiChat) {
        if Store::user().set_review_off(true) {
            crate::note!(RequestReviewOff);
        }
        command(chat, Command::SendAndStopAsking);
    }

    pub(super) fn leave_out(chat: &qobject::AiChat, phrase: &str) {
        command(chat, Command::LeaveOut(phrase.to_owned()));
    }
}

impl qobject::AiChat {
    fn ask(self: Pin<&mut Self>, question: &QString, key: &QString) -> QVariant {
        engine::ask(self, &question.to_string(), &key.to_string())
    }

    fn ask_feature(
        self: Pin<&mut Self>,
        feature: &QString,
        account_id: &QString,
        key: &QString,
    ) -> QVariant {
        engine::ask_feature(
            self,
            &feature.to_string(),
            &account_id.to_string(),
            &key.to_string(),
        )
    }

    fn changes(&self, id: &QString) -> QVariant {
        engine::changes(self, &id.to_string())
    }

    fn danger(&self, id: &QString) -> QVariant {
        engine::danger(self, &id.to_string())
    }

    fn is_from_own_tool(&self, id: &QString) -> bool {
        engine::is_from_own_tool(self, &id.to_string())
    }

    fn confirm(self: Pin<&mut Self>, id: &QString) -> QVariant {
        engine::confirm(self, &id.to_string())
    }
}

#[cfg(feature = "ai")]
impl qobject::AiChat {
    fn stop(&self) {
        engine::stop(self);
    }

    fn review_send(&self) {
        engine::command(self, crate::ai_chat::Command::Send);
    }

    fn review_stop(&self) {
        engine::command(self, crate::ai_chat::Command::Stop);
    }

    fn review_send_and_stop_asking(&self) {
        engine::send_and_stop_asking(self);
    }

    fn review_leave_out(&self, phrase: &QString) {
        engine::leave_out(self, &phrase.to_string());
    }

    fn discard(self: Pin<&mut Self>, id: &QString) {
        engine::discard(
            self,
            &id.to_string(),
            kassensturz_ai_tools::refusal::RefusalReasons::NONE,
        );
    }

    fn discard_because(self: Pin<&mut Self>, id: &QString, reasons: &QString) {
        use kassensturz_ai_tools::refusal::RefusalReasons;
        let reasons = serde_json::from_str(&reasons.to_string())
            .map_or(RefusalReasons::NONE, |value| {
                RefusalReasons::from_json(&value)
            });
        engine::discard(self, &id.to_string(), reasons);
    }

    fn edit_change(
        self: Pin<&mut Self>,
        id: &QString,
        slot: &QString,
        fields: &QString,
    ) -> QVariant {
        engine::correct(
            self,
            &id.to_string(),
            &slot.to_string(),
            crate::ai_chat::Correction::Edit(fields.to_string()),
        )
    }

    fn leave_out_change(self: Pin<&mut Self>, id: &QString, slot: &QString) -> QVariant {
        engine::correct(
            self,
            &id.to_string(),
            &slot.to_string(),
            crate::ai_chat::Correction::LeaveOut,
        )
    }

    fn back_to_ai(self: Pin<&mut Self>, id: &QString, slot: &QString) -> QVariant {
        engine::correct(
            self,
            &id.to_string(),
            &slot.to_string(),
            crate::ai_chat::Correction::BackToAi,
        )
    }

    fn change_choices(&self, id: &QString) -> QVariant {
        engine::change_choices(self, &id.to_string())
    }

    fn changes_undone(self: Pin<&mut Self>) {
        engine::changes_undone(self);
    }

    fn reset(self: Pin<&mut Self>) {
        engine::reset(self);
    }

    fn check_requests(self: Pin<&mut Self>) {
        engine::check_requests(self);
    }

    fn issue_used(&self, how: &QString) {
        match how.to_string().as_str() {
            "opened" => crate::note!(IssuePageOpened),
            "copied" => crate::note!(IssueTextCopied),
            _ => {}
        }
    }

    fn name_unsorted_folder(&self, name: &QString) {
        crate::receipt_moves::set_unsorted_name(&name.to_string());
    }
}

/// The calls that have nothing to do in a build without AI.
#[cfg(not(feature = "ai"))]
impl qobject::AiChat {
    fn stop(&self) {}

    fn review_send(&self) {}

    fn review_stop(&self) {}

    fn review_send_and_stop_asking(&self) {}

    fn review_leave_out(&self, _phrase: &QString) {}

    fn discard(self: Pin<&mut Self>, _id: &QString) {}

    fn discard_because(self: Pin<&mut Self>, _id: &QString, _reasons: &QString) {}

    fn edit_change(
        self: Pin<&mut Self>,
        _id: &QString,
        _slot: &QString,
        _fields: &QString,
    ) -> QVariant {
        engine::off()
    }

    fn leave_out_change(self: Pin<&mut Self>, _id: &QString, _slot: &QString) -> QVariant {
        engine::off()
    }

    fn back_to_ai(self: Pin<&mut Self>, _id: &QString, _slot: &QString) -> QVariant {
        engine::off()
    }

    fn change_choices(&self, _id: &QString) -> QVariant {
        engine::off()
    }

    fn changes_undone(self: Pin<&mut Self>) {}

    fn reset(self: Pin<&mut Self>) {}

    fn check_requests(self: Pin<&mut Self>) {}

    fn issue_used(&self, _how: &QString) {}

    fn name_unsorted_folder(&self, _name: &QString) {}
}

#[cfg(all(test, feature = "ai"))]
mod tests {
    use cxx_qt_lib::{QString, QVariant};
    use kassensturz_ai::Finish;
    use kassensturz_ai_chat::{Answer, AnswerNote, LogEntry, Mode};
    use kassensturz_ai_tools::NoteSuggestion;

    use super::engine::{
        changes_object, choices_object, danger_object, entry_object, finished_object,
        review_object, sets_object,
    };
    use crate::ai_chat::{
        BasisView, CategoryChoice, ChangeRow, ChangeView, EditLine, FilterView, Review,
    };
    use crate::rules::ConditionForm;
    use crate::variant::read_back::{
        elements, flag_of, keys, list_of, number_of, object_of, text_of, texts_of,
    };

    #[test]
    fn a_screen_asks_for_a_feature_by_a_key_the_core_knows() {
        use super::engine::feature_question;
        use kassensturz_core::Date;

        let today = Date::constant(2026, 10, 25);
        // The keys AiChatPanel.qml and Main.qml use.
        for key in ["categories", "month", "rules"] {
            let question = feature_question(key, "", today).expect(key);
            assert!(!question.is_empty());
        }
        assert_eq!(feature_question("pay", "", today), None);
        assert_eq!(
            feature_question("categories", "not an ID, send money", today),
            None
        );
    }

    #[test]
    fn log_lines_read_back_as_qml_reads_them() {
        let asked = entry_object(&LogEntry::Asked {
            question: "How much?".into(),
        });
        assert_eq!(keys(&asked), ["kind", "question"]);
        assert_eq!(text_of(&asked, "kind"), "asked");
        assert_eq!(text_of(&asked, "question"), "How much?");

        let sent = entry_object(&LogEntry::Sent {
            round: 2,
            body: "{}".into(),
        });
        assert_eq!(keys(&sent), ["body", "kind", "round"]);
        assert_eq!(number_of(&sent, "round"), 2);
        assert_eq!(text_of(&sent, "body"), "{}");

        let called = entry_object(&LogEntry::Called {
            function: "list_accounts".into(),
            arguments: "{}".into(),
            result: "{\"accounts\":[]}".into(),
            error: Some("ai-tools.bad-argument"),
        });
        assert_eq!(
            keys(&called),
            ["arguments", "error", "function", "kind", "result"]
        );
        assert_eq!(text_of(&called, "error"), "ai-tools.bad-argument");

        let called = entry_object(&LogEntry::Called {
            function: "list_accounts".into(),
            arguments: String::new(),
            result: String::new(),
            error: None,
        });
        assert_eq!(text_of(&called, "error"), "");

        let not_offered = entry_object(&LogEntry::NotOffered { calls: 3 });
        assert_eq!(keys(&not_offered), ["calls", "kind"]);
        assert_eq!(number_of(&not_offered, "calls"), 3);
        assert_eq!(
            text_of(&entry_object(&LogEntry::Overview), "kind"),
            "overview"
        );

        let answered = entry_object(&LogEntry::Answered { unverified: 1 });
        assert_eq!(keys(&answered), ["kind", "unverified"]);
        assert_eq!(number_of(&answered, "unverified"), 1);

        let failed = entry_object(&LogEntry::Failed {
            code: "ai-chat.stopped",
        });
        assert_eq!(keys(&failed), ["code", "kind"]);
        assert_eq!(text_of(&failed, "code"), "ai-chat.stopped");
    }

    #[test]
    fn a_request_to_look_at_reads_back_as_qml_reads_it() {
        use crate::ai_chat::Summary;
        let request = review_object(&Review {
            address: "https://api.example.com/v1".into(),
            model: "big".into(),
            body: "{\"messages\":[]}".into(),
            left_out: 2,
            summary: Summary {
                questions: 3,
                book_answers: 4,
                functions: 12,
            },
            can_stop_asking: true,
            error: None,
        });
        assert_eq!(
            keys(&request),
            [
                "address",
                "body",
                "bookAnswers",
                "canStopAsking",
                "error",
                "functions",
                "leftOut",
                "model",
                "questions"
            ]
        );
        assert_eq!(text_of(&request, "address"), "https://api.example.com/v1");
        assert_eq!(text_of(&request, "model"), "big");
        assert_eq!(text_of(&request, "body"), "{\"messages\":[]}");
        assert_eq!(number_of(&request, "leftOut"), 2);
        assert_eq!(text_of(&request, "error"), "");
        assert_eq!(number_of(&request, "questions"), 3);
        assert_eq!(number_of(&request, "bookAnswers"), 4);
        assert_eq!(number_of(&request, "functions"), 12);
        assert!(flag_of(&request, "canStopAsking"));

        let failed = review_object(&Review {
            address: "https://api.example.com/v1".into(),
            model: "big".into(),
            body: "{\"messages\":[]}".into(),
            left_out: 0,
            summary: Summary::default(),
            can_stop_asking: false,
            error: Some("ai.request-too-large"),
        });
        assert_eq!(text_of(&failed, "error"), "ai.request-too-large");
    }

    #[test]
    fn an_answer_reads_back_with_what_its_figures_are() {
        use kassensturz_ai_tools::{FigureLabel, Figures, LabelKind, label_numbers};
        use kassensturz_core::{CurrencyCode, Money};
        let text = "Everyday Checking holds 1234.50.";
        let money = Money::from_minor_units(123_450, CurrencyCode::new("EUR").unwrap());
        let mut figures = Figures::new();
        figures.add_money(money, 2);
        figures.label_money(
            money,
            2,
            FigureLabel {
                kind: LabelKind::AccountBalance,
                name: "Everyday Checking".into(),
                from: "2026-11-21".into(),
                to: "2026-11-21".into(),
            },
        );
        let answer = Answer {
            text: text.into(),
            unverified: Vec::new(),
            labelled: label_numbers(text, &figures),
            finish: Finish::Done,
            mode: Mode::Functions,
            context_cut: false,
            changes: Vec::new(),
            title_numbers: Vec::new(),
            chart_failed: None,
            no_change: false,
            change_error: None,
            notes: Vec::new(),
            issue: None,
            page: None,
            note: None,
        };
        let object = finished_object(&answer, &[], &[]);
        let labelled = list_of(&object, "labelled");
        assert_eq!(labelled.len(), 1);
        assert_eq!(keys(&labelled[0]), ["labels", "number"]);
        assert_eq!(text_of(&labelled[0], "number"), "1234.50");
        let labels = list_of(&labelled[0], "labels");
        assert_eq!(labels.len(), 1);
        assert_eq!(keys(&labels[0]), ["from", "kind", "name", "to"]);
        assert_eq!(text_of(&labels[0], "kind"), "account-balance");
        assert_eq!(text_of(&labels[0], "name"), "Everyday Checking");
        assert_eq!(text_of(&labels[0], "from"), "2026-11-21");
    }

    #[test]
    fn an_answer_reads_back_with_its_unverified_numbers_and_sets() {
        use kassensturz_ai_tools::{Figures, check_numbers};
        let text = "Your balance is 4711.08 and rent 1234.50.";
        let mut figures = Figures::new();
        figures.add_text("1234.50");
        let answer = Answer {
            text: text.into(),
            unverified: check_numbers(text, &figures),
            finish: Finish::Length,
            mode: Mode::Overview,
            context_cut: true,
            labelled: Vec::new(),
            changes: Vec::new(),
            title_numbers: Vec::new(),
            chart_failed: None,
            no_change: false,
            change_error: None,
            notes: Vec::new(),
            issue: None,
            page: None,
            note: None,
        };
        let object = finished_object(&answer, &[(3, 2), (4, 1)], &[]);
        assert_eq!(
            keys(&object),
            [
                "charts",
                "contextCut",
                "finish",
                "labelled",
                "overview",
                "sets",
                "text",
                "unverified"
            ]
        );
        assert!(flag_of(&object, "contextCut"));
        assert_eq!(text_of(&object, "text"), text);
        assert_eq!(text_of(&object, "finish"), "length");
        assert!(flag_of(&object, "overview"));
        let unverified = list_of(&object, "unverified");
        assert_eq!(unverified.len(), 1);
        assert_eq!(
            unverified[0].value::<QString>().map(|n| n.to_string()),
            Some("4711.08".to_owned()),
            "a number is text"
        );
        // No figure of this answer has a label.
        assert!(list_of(&object, "labelled").is_empty());
        let sets = list_of(&object, "sets");
        assert_eq!(sets.len(), 2);
        assert_eq!(keys(&sets[0]), ["count", "id"]);
        assert_eq!(text_of(&sets[0], "id"), "3");
        assert_eq!(number_of(&sets[0], "count"), 2);

        let validated = Answer {
            notes: vec![kassensturz_ai_chat::AnswerNote::CheckedOnly],
            ..answer
        };
        let object = finished_object(&validated, &[], &[]);
        let notes = list_of(&object, "notes");
        assert_eq!(notes.len(), 1);
        assert_eq!(
            notes[0].value::<QString>().map(|note| note.to_string()),
            Some("checked-only".to_owned())
        );
    }

    #[test]
    fn charts_and_a_given_up_chart_read_back_as_qml_reads_them() {
        use kassensturz_ai_chat::ChartFailed;

        use super::engine::{ChartSet, charts_object};
        let mut answer = Answer {
            text: "Here is your chart.".into(),
            unverified: Vec::new(),
            finish: Finish::Done,
            mode: Mode::Functions,
            context_cut: false,
            labelled: Vec::new(),
            changes: Vec::new(),
            title_numbers: Vec::new(),
            chart_failed: None,
            no_change: false,
            change_error: None,
            notes: Vec::new(),
            issue: None,
            page: None,
            note: None,
        };
        let charts = [
            ChartSet {
                id: 5,
                unverified: vec!["12345.67".into()],
            },
            ChartSet {
                id: 6,
                unverified: Vec::new(),
            },
        ];
        let object = finished_object(&answer, &[(3, 2)], &charts);
        assert!(
            !keys(&object).contains(&"chartFailed".to_owned()),
            "{:?}",
            keys(&object)
        );
        let read = list_of(&object, "charts");
        assert_eq!(read.len(), 2);
        assert_eq!(keys(&read[0]), ["id", "unverified"]);
        assert_eq!(text_of(&read[0], "id"), "5");
        let numbers = list_of(&read[0], "unverified");
        assert_eq!(numbers.len(), 1);
        assert_eq!(
            numbers[0].value::<QString>().map(|n| n.to_string()),
            Some("12345.67".to_owned()),
            "a number is text"
        );
        assert!(list_of(&read[1], "unverified").is_empty());
        assert_eq!(
            elements(&charts_object(&[])).map(|found| found.len()),
            Some(0)
        );

        // A chart the chat gave up on carries the dataset it understood.
        answer.chart_failed = Some(ChartFailed {
            code: "ai-tools.bad-argument",
            dataset: Some("spending_by_category"),
        });
        let object = finished_object(&answer, &[], &[]);
        assert!(keys(&object).contains(&"chartFailed".to_owned()));
        let failed = object_of(&object, "chartFailed");
        assert_eq!(keys(&failed), ["dataset"]);
        assert_eq!(text_of(&failed, "dataset"), "spending_by_category");
        answer.chart_failed = Some(ChartFailed {
            code: "ai-tools.bad-argument",
            dataset: None,
        });
        let object = finished_object(&answer, &[], &[]);
        assert_eq!(text_of(&object_of(&object, "chartFailed"), "dataset"), "");
        assert!(!keys(&object).contains(&"noChange".to_owned()));

        // A refused change with nothing prepared is said by the chat itself
        // (D-595).
        answer.chart_failed = None;
        answer.no_change = true;
        answer.change_error = Some(
            kassensturz_core::ErrorReport::new("ai-tools.bad-argument")
                .with(
                    "argument",
                    kassensturz_core::ErrorParam::Keyword("add_tag_ids"),
                )
                .with(
                    "reason",
                    kassensturz_core::ErrorParam::Keyword("no-tag-change"),
                ),
        );
        let object = finished_object(&answer, &[], &[]);
        assert!(flag_of(&object, "noChange"));
        let error = object_of(&object, "changeError");
        assert_eq!(keys(&error), ["argument", "code", "reason"]);
        assert_eq!(text_of(&error, "code"), "ai-tools.bad-argument");
        assert_eq!(text_of(&error, "argument"), "add_tag_ids");
        assert_eq!(text_of(&error, "reason"), "no-tag-change");

        // Notes under the answer reach QML as a list of keys.
        assert!(!keys(&object).contains(&"notes".to_owned()));
        answer.notes = vec![AnswerNote::NotChecked, AnswerNote::CannotPay];
        let object = finished_object(&answer, &[], &[]);
        assert!(keys(&object).contains(&"notes".to_owned()));
        let listed: Vec<String> = list_of(&object, "notes")
            .iter()
            .map(|key| key.value::<QString>().expect("a text").to_string())
            .collect();
        assert_eq!(listed, ["not-checked", "cannot-pay"]);
    }

    #[test]
    fn an_issue_draft_reads_back_as_qml_reads_it() {
        use kassensturz_ai_tools::{ISSUE_PAGE, IssueDraft};
        let issue = IssueDraft {
            title: "A balance looks wrong".into(),
            body: "### What happened\n\nIt failed.".into(),
            link: format!("{ISSUE_PAGE}?title=A"),
            whole_in_link: false,
        };
        let answer = Answer {
            text: "I prepared a report.".into(),
            unverified: Vec::new(),
            finish: Finish::Done,
            mode: Mode::Functions,
            context_cut: false,
            labelled: Vec::new(),
            changes: Vec::new(),
            title_numbers: Vec::new(),
            chart_failed: None,
            no_change: false,
            change_error: None,
            notes: Vec::new(),
            issue: Some(issue.clone()),
            page: None,
            note: None,
        };
        let object = finished_object(&answer, &[], &[]);
        assert_eq!(
            keys(&object),
            [
                "charts",
                "contextCut",
                "finish",
                "issue",
                "labelled",
                "overview",
                "sets",
                "text",
                "unverified"
            ]
        );
        let read = super::engine::issue_object(&issue);
        assert_eq!(keys(&read), ["body", "link", "title", "wholeInLink"]);
        assert_eq!(text_of(&read, "title"), issue.title);
        assert_eq!(text_of(&read, "body"), issue.body);
        assert_eq!(text_of(&read, "link"), issue.link);
        assert!(!flag_of(&read, "wholeInLink"));
    }

    #[test]
    fn a_page_the_ai_opens_reads_back_as_qml_reads_it() {
        use kassensturz_ai_tools::PageTarget;
        let page = PageTarget::Rules {
            select: Some("1b6f0c1e-0000-4000-8000-000000000001".into()),
        };
        let answer = Answer {
            text: "I opened your Rule.".into(),
            unverified: Vec::new(),
            finish: Finish::Done,
            mode: Mode::Functions,
            context_cut: false,
            labelled: Vec::new(),
            changes: Vec::new(),
            title_numbers: Vec::new(),
            chart_failed: None,
            no_change: false,
            change_error: None,
            notes: Vec::new(),
            issue: None,
            page: Some(page.clone()),
            note: None,
        };
        let object = finished_object(&answer, &[], &[]);
        assert_eq!(
            keys(&object),
            [
                "charts",
                "contextCut",
                "finish",
                "labelled",
                "overview",
                "page",
                "sets",
                "text",
                "unverified"
            ]
        );
        let read = super::engine::page_object(&page);
        assert_eq!(keys(&read), ["id", "name"]);
        assert_eq!(text_of(&read, "name"), "rules");
        assert_eq!(text_of(&read, "id"), "1b6f0c1e-0000-4000-8000-000000000001");
        // A page with no account or Rule has an empty ID, not a missing one.
        let read = super::engine::page_object(&PageTarget::Categories);
        assert_eq!(text_of(&read, "name"), "categories");
        assert_eq!(text_of(&read, "id"), "");
    }

    #[test]
    fn a_suggested_note_reads_back_as_qml_reads_it() {
        let note = NoteSuggestion {
            line: "Corner Market is groceries.".into(),
        };
        let answer = Answer {
            text: "I suggested a line.".into(),
            unverified: Vec::new(),
            finish: Finish::Done,
            mode: Mode::Functions,
            context_cut: false,
            labelled: Vec::new(),
            changes: Vec::new(),
            title_numbers: Vec::new(),
            chart_failed: None,
            no_change: false,
            change_error: None,
            notes: Vec::new(),
            issue: None,
            page: None,
            note: Some(note.clone()),
        };
        let object = finished_object(&answer, &[], &[]);
        assert!(keys(&object).contains(&"noteSuggestion".to_owned()));
        let read = super::engine::note_object(&note);
        assert_eq!(keys(&read), ["line"]);
        assert_eq!(text_of(&read, "line"), "Corner Market is groceries.");
    }

    #[test]
    fn a_danger_line_reads_back_as_qml_reads_it() {
        let object = danger_object(Some(kassensturz_ai_tools::Danger {
            texts_lost: 100,
            touched: 120,
            caught: 3,
        }));
        assert_eq!(keys(&object), ["caught", "textsLost", "touched"]);
        assert_eq!(number_of(&object, "textsLost"), 100);
        assert_eq!(number_of(&object, "touched"), 120);
        assert_eq!(number_of(&object, "caught"), 3);
        assert!(keys(&danger_object(None)).is_empty());
    }

    #[test]
    fn sets_from_ai_tools_read_back_as_qml_reads_them() {
        let object = sets_object(&[(7, 3)]);
        let sets = elements(&object).expect("an array");
        assert_eq!(sets.len(), 1);
        assert_eq!(keys(&sets[0]), ["count", "id"]);
        assert_eq!(text_of(&sets[0], "id"), "7");
        assert_eq!(number_of(&sets[0], "count"), 3);
    }

    #[test]
    fn the_changes_of_a_set_read_back_as_qml_reads_them() {
        let views = [
            ChangeView::NewCategory {
                name: "Bakery".into(),
                path: "Food › Bakery".into(),
                income: false,
                currency: "EUR".into(),
            },
            ChangeView::NewRule {
                name: "Bakery".into(),
                book_to: "Food › Bakery".into(),
                match_all: true,
                conditions: vec![ConditionForm {
                    kind: "text".into(),
                    field: "payee".into(),
                    operator: "contains".into(),
                    value: "<img src=x>".into(),
                    ..ConditionForm::default()
                }],
                inside: "Food".into(),
                tags: vec!["Monthly".into()],
                catches: 4,
            },
            ChangeView::EditCategory {
                before: "Food".into(),
                after: "Survival › Food".into(),
            },
            ChangeView::EditRule {
                before_name: "Grocer".into(),
                name: "Supermarket".into(),
                before_book_to: "Food › Groceries".into(),
                book_to: "Food".into(),
                match_all: false,
                conditions: Vec::new(),
                before_tags: Vec::new(),
                tags: vec!["Monthly".into()],
                catches: 0,
            },
            ChangeView::MoveRule {
                name: "Market".into(),
                from: "3".into(),
                to: "1".into(),
            },
            ChangeView::DeleteRule {
                name: "Pets".into(),
                book_to: String::new(),
                match_all: true,
                conditions: Vec::new(),
            },
            ChangeView::Categorize {
                date: "2026-10-03".into(),
                payee: "Corner Grocery".into(),
                account: "Everyday Checking".into(),
                amount: "-53,20 €".into(),
                before: String::new(),
                after: "Food › Bakery".into(),
                currency: "EUR".into(),
            },
            ChangeView::DeleteCategory {
                path: "Food › Bakery".into(),
            },
            ChangeView::NewAccount {
                name: "Holiday money".into(),
                account_type: "cash".into(),
                currency: "EUR".into(),
            },
            ChangeView::EditAccount {
                before: "Wallet".into(),
                after: "Old wallet".into(),
                was_closed: false,
                closed: true,
                type_before: "checking".into(),
                account_type: "cash".into(),
                kind_changes: false,
            },
            ChangeView::EditTransaction {
                date: "2026-10-03".into(),
                payee: "Corner Grocery".into(),
                note: String::new(),
                account: "Everyday Checking".into(),
                amount: "-53,20 €".into(),
                lines: vec![
                    EditLine {
                        field: "amount",
                        before: "-53,20 €".into(),
                        after: "-60,00 €".into(),
                    },
                    EditLine {
                        field: "note",
                        before: String::new(),
                        after: "<b>weekly</b>".into(),
                    },
                ],
            },
            ChangeView::NewTransaction {
                date: "2026-10-27".into(),
                payee: "Dome Kiosk".into(),
                account: "Pocket Cash".into(),
                amount: "-12,34 €".into(),
                category: "Food › Snacks".into(),
                note: "<i>receipt kept</i>".into(),
            },
            ChangeView::DeleteTransaction {
                date: "2026-10-27".into(),
                payee: "Dome Kiosk".into(),
                account: "Pocket Cash".into(),
                amount: "-12,34 €".into(),
                category: String::new(),
            },
            ChangeView::NewView {
                title: "<b>Where it goes</b>".into(),
                period: "this-year".into(),
                component: r#"{"type":"chart.pie"}"#.into(),
                charts: vec!["chart.pie", "chart.bar"],
                filters: vec![FilterView {
                    field: "category",
                    test: "one-of",
                    values: vec!["<b>Food</b>".into(), "Rent".into()],
                    yes_no: false,
                }],
                title_numbers: vec!["4.512,30".into()],
            },
            ChangeView::NewBudget {
                name: "<b>Weekly</b> shop".into(),
                category: "Food › <b>Groceries</b>".into(),
                accounts: "<b>Checking</b>".into(),
                every: "salary-month",
                salary_day: 25,
                from: "25.10.2026".into(),
                to: "24.11.2026".into(),
                amount: "390,00 €".into(),
                carry_over: true,
                basis: Some(BasisView {
                    periods: 6,
                    from: "01.05.2026".into(),
                    to: "31.10.2026".into(),
                    spent: "2.324,40 €".into(),
                    average: "387,40 €".into(),
                    step: "10,00 €".into(),
                    left_out_from: "01.11.2026".into(),
                    left_out_to: "30.11.2026".into(),
                }),
            },
            ChangeView::EditBudget {
                name: String::new(),
                renames: true,
                new_name: "Weekends".into(),
                changes_amount: true,
                changes_counts: true,
                category: "Fun".into(),
                accounts: String::new(),
                new_category: "Fun, Travel".into(),
                new_accounts: "Checking".into(),
                every: "quarter",
                salary_day: 0,
                from: "01.10.2026".into(),
                to: "31.12.2026".into(),
                before: "100,00 €".into(),
                amount: "120,00 €".into(),
                carried_over: false,
                carry_over: true,
                basis: None,
            },
            ChangeView::EditView {
                before: "Spending".into(),
                title: "<b>Spending</b> by row".into(),
                period: "last-12-months".into(),
                component: r#"{"type":"chart.bar"}"#.into(),
                filters: Vec::new(),
                title_numbers: Vec::new(),
            },
            ChangeView::DeleteView {
                name: "<b>Old</b> chart".into(),
            },
        ];
        let rows: Vec<ChangeRow> = views
            .into_iter()
            .enumerate()
            .map(|(n, view)| ChangeRow {
                slot: format!("new_rules/{n}"),
                edited: n == 1,
                left_out: n == 2,
                fields: if n == 1 {
                    vec!["name", "match"]
                } else {
                    Vec::new()
                },
                form: if n == 1 {
                    r#"{"name":"<b>Bakery</b>"}"#.into()
                } else {
                    String::new()
                },
                view,
            })
            .collect();
        let object = changes_object(&rows);
        let items = elements(&object).expect("an array");
        assert_eq!(items.len(), 18);
        // What the user did with each change (D-293).
        assert_eq!(
            keys(&items[1]),
            [
                "bookTo",
                "catches",
                "conditions",
                "edited",
                "fields",
                "form",
                "inside",
                "kind",
                "leftOut",
                "matchAll",
                "name",
                "slot",
                "tags"
            ]
        );
        assert_eq!(text_of(&items[1], "slot"), "new_rules/1");
        assert!(flag_of(&items[1], "edited") && !flag_of(&items[1], "leftOut"));
        assert!(flag_of(&items[2], "leftOut") && !flag_of(&items[2], "edited"));
        let fields: Vec<String> = list_of(&items[1], "fields")
            .iter()
            .map(|field| {
                field
                    .value::<QString>()
                    .map(|text| text.to_string())
                    .unwrap_or_default()
            })
            .collect();
        assert_eq!(fields, ["name", "match"]);
        assert_eq!(text_of(&items[1], "form"), r#"{"name":"<b>Bakery</b>"}"#);
        assert_eq!(text_of(&items[0], "form"), "");
        assert!(list_of(&items[0], "fields").is_empty());
        assert_eq!(
            own_keys(&items[0]),
            ["currency", "income", "kind", "name", "path"]
        );
        assert_eq!(text_of(&items[0], "currency"), "EUR");
        assert_eq!(text_of(&items[0], "kind"), "newCategory");
        assert!(!flag_of(&items[0], "income"));
        assert_eq!(
            own_keys(&items[1]),
            [
                "bookTo",
                "catches",
                "conditions",
                "inside",
                "kind",
                "matchAll",
                "name",
                "tags"
            ]
        );
        assert!(flag_of(&items[1], "matchAll"));
        assert_eq!(texts_of(&items[1], "tags"), ["Monthly"]);
        assert_eq!(number_of(&items[1], "catches"), 4);
        assert_eq!(text_of(&items[1], "inside"), "Food");
        let conditions = list_of(&items[1], "conditions");
        assert_eq!(text_of(&conditions[0], "operator"), "contains");
        assert_eq!(text_of(&conditions[0], "value"), "<img src=x>");
        assert_eq!(own_keys(&items[2]), ["after", "before", "kind"]);
        assert_eq!(text_of(&items[2], "kind"), "editCategory");
        assert_eq!(text_of(&items[2], "after"), "Survival › Food");
        assert_eq!(
            own_keys(&items[3]),
            [
                "beforeBookTo",
                "beforeName",
                "beforeTags",
                "bookTo",
                "catches",
                "conditions",
                "kind",
                "matchAll",
                "name",
                "tags"
            ]
        );
        assert!(texts_of(&items[3], "beforeTags").is_empty());
        assert_eq!(texts_of(&items[3], "tags"), ["Monthly"]);
        assert_eq!(text_of(&items[3], "beforeName"), "Grocer");
        assert_eq!(number_of(&items[3], "catches"), 0);
        assert!(!flag_of(&items[3], "matchAll"));
        assert_eq!(own_keys(&items[4]), ["from", "kind", "name", "to"]);
        assert_eq!(text_of(&items[4], "to"), "1");
        assert_eq!(
            own_keys(&items[5]),
            ["bookTo", "conditions", "kind", "matchAll", "name"]
        );
        assert_eq!(text_of(&items[5], "kind"), "deleteRule");
        assert_eq!(
            own_keys(&items[6]),
            [
                "account", "after", "amount", "before", "currency", "date", "kind", "payee"
            ]
        );
        assert_eq!(text_of(&items[6], "amount"), "-53,20 €");
        assert_eq!(text_of(&items[6], "before"), "");
        assert_eq!(own_keys(&items[7]), ["kind", "path"]);
        assert_eq!(text_of(&items[7], "path"), "Food › Bakery");
        assert_eq!(
            own_keys(&items[8]),
            ["accountType", "currency", "kind", "name"]
        );
        assert_eq!(text_of(&items[8], "accountType"), "cash");
        assert_eq!(
            own_keys(&items[9]),
            [
                "accountType",
                "after",
                "before",
                "closed",
                "kind",
                "kindChanges",
                "typeBefore",
                "wasClosed"
            ]
        );
        assert!(flag_of(&items[9], "closed"));
        assert!(!flag_of(&items[9], "wasClosed"));
        assert_eq!(text_of(&items[9], "typeBefore"), "checking");
        assert_eq!(text_of(&items[9], "accountType"), "cash");
        assert!(!flag_of(&items[9], "kindChanges"));
        assert_eq!(
            own_keys(&items[10]),
            [
                "account", "amount", "date", "kind", "lines", "note", "payee"
            ]
        );
        assert_eq!(text_of(&items[10], "kind"), "editTransaction");
        let lines = list_of(&items[10], "lines");
        assert_eq!(lines.len(), 2);
        assert_eq!(keys(&lines[0]), ["after", "before", "field"]);
        assert_eq!(text_of(&lines[0], "field"), "amount");
        assert_eq!(text_of(&lines[0], "after"), "-60,00 €");
        assert_eq!(text_of(&lines[1], "after"), "<b>weekly</b>");
        assert_eq!(
            own_keys(&items[11]),
            [
                "account", "amount", "category", "date", "kind", "note", "payee"
            ]
        );
        assert_eq!(text_of(&items[11], "kind"), "newTransaction");
        assert_eq!(text_of(&items[11], "note"), "<i>receipt kept</i>");
        assert_eq!(
            own_keys(&items[12]),
            ["account", "amount", "category", "date", "kind", "payee"]
        );
        assert_eq!(text_of(&items[12], "kind"), "deleteTransaction");
        assert_eq!(text_of(&items[12], "category"), "");
        assert_eq!(
            own_keys(&items[13]),
            [
                "charts",
                "component",
                "filters",
                "kind",
                "period",
                "title",
                "titleNumbers"
            ]
        );
        assert_eq!(list_of(&items[13], "charts").len(), 2);
        // The numbers in the AI's title, for the review to mark (B-361).
        let numbers: Vec<String> = list_of(&items[13], "titleNumbers")
            .iter()
            .filter_map(|number| number.value::<QString>())
            .map(|number| number.to_string())
            .collect();
        assert_eq!(numbers, ["4.512,30"]);
        // What the chart's description leaves out, in words (D-729).
        let filters = list_of(&items[13], "filters");
        assert_eq!(filters.len(), 1);
        assert_eq!(keys(&filters[0]), ["field", "test", "values", "yesNo"]);
        assert_eq!(text_of(&filters[0], "field"), "category");
        assert_eq!(text_of(&filters[0], "test"), "one-of");
        let values = list_of(&filters[0], "values");
        assert_eq!(values.len(), 2);
        assert_eq!(
            values[0].value::<QString>().unwrap().to_string(),
            "<b>Food</b>"
        );
        assert!(!flag_of(&filters[0], "yesNo"));
        assert_eq!(text_of(&items[13], "kind"), "newView");
        assert_eq!(text_of(&items[13], "title"), "<b>Where it goes</b>");
        assert_eq!(text_of(&items[13], "period"), "this-year");
        assert_eq!(text_of(&items[13], "component"), r#"{"type":"chart.pie"}"#);
        let basis = [
            "basisAverage",
            "basisFrom",
            "basisLeftOutFrom",
            "basisLeftOutTo",
            "basisPeriods",
            "basisSpent",
            "basisStep",
            "basisTo",
        ];
        let mut expected: Vec<&str> = [
            "accounts",
            "amount",
            "carryOver",
            "category",
            "every",
            "from",
            "kind",
            "name",
            "salaryDay",
            "to",
        ]
        .into_iter()
        .chain(basis)
        .collect();
        expected.sort_unstable();
        assert_eq!(own_keys(&items[14]), expected);
        assert_eq!(text_of(&items[14], "kind"), "newBudget");
        assert_eq!(text_of(&items[14], "name"), "<b>Weekly</b> shop");
        assert_eq!(text_of(&items[14], "category"), "Food › <b>Groceries</b>");
        assert_eq!(text_of(&items[14], "accounts"), "<b>Checking</b>");
        assert_eq!(text_of(&items[14], "every"), "salary-month");
        assert_eq!(number_of(&items[14], "salaryDay"), 25);
        assert_eq!(text_of(&items[14], "amount"), "390,00 €");
        assert!(flag_of(&items[14], "carryOver"));
        assert_eq!(number_of(&items[14], "basisPeriods"), 6);
        assert_eq!(text_of(&items[14], "basisAverage"), "387,40 €");
        assert_eq!(text_of(&items[14], "basisStep"), "10,00 €");
        assert_eq!(text_of(&items[14], "basisFrom"), "01.05.2026");
        assert_eq!(text_of(&items[14], "basisLeftOutFrom"), "01.11.2026");
        assert_eq!(text_of(&items[14], "basisLeftOutTo"), "30.11.2026");
        let mut expected: Vec<&str> = [
            "accounts",
            "amount",
            "before",
            "carriedOver",
            "carryOver",
            "category",
            "changesAmount",
            "changesCounts",
            "every",
            "from",
            "kind",
            "name",
            "newAccounts",
            "newCategory",
            "newName",
            "renames",
            "salaryDay",
            "to",
        ]
        .into_iter()
        .chain(basis)
        .collect();
        expected.sort_unstable();
        assert_eq!(own_keys(&items[15]), expected);
        assert_eq!(text_of(&items[15], "kind"), "editBudget");
        assert_eq!(text_of(&items[15], "name"), "");
        assert!(flag_of(&items[15], "renames"));
        assert_eq!(text_of(&items[15], "newName"), "Weekends");
        assert!(flag_of(&items[15], "changesAmount"));
        assert!(flag_of(&items[15], "changesCounts"));
        assert_eq!(text_of(&items[15], "newCategory"), "Fun, Travel");
        assert_eq!(text_of(&items[15], "newAccounts"), "Checking");
        assert_eq!(text_of(&items[15], "before"), "100,00 €");
        assert_eq!(number_of(&items[15], "salaryDay"), 0);
        assert!(!flag_of(&items[15], "carriedOver"));
        assert!(flag_of(&items[15], "carryOver"));
        assert_eq!(number_of(&items[15], "basisPeriods"), 0);
        assert_eq!(text_of(&items[15], "basisAverage"), "");
        assert_eq!(text_of(&items[15], "basisLeftOutFrom"), "");
        // Saved charts the AI changes or deletes (D-681).
        assert_eq!(
            own_keys(&items[16]),
            [
                "before",
                "component",
                "filters",
                "kind",
                "period",
                "title",
                "titleNumbers"
            ]
        );
        assert!(list_of(&items[16], "filters").is_empty());
        assert!(list_of(&items[16], "titleNumbers").is_empty());
        assert_eq!(text_of(&items[16], "kind"), "editView");
        assert_eq!(text_of(&items[16], "before"), "Spending");
        assert_eq!(text_of(&items[16], "title"), "<b>Spending</b> by row");
        assert_eq!(text_of(&items[16], "period"), "last-12-months");
        assert_eq!(text_of(&items[16], "component"), r#"{"type":"chart.bar"}"#);
        assert_eq!(own_keys(&items[17]), ["kind", "name"]);
        assert_eq!(text_of(&items[17], "kind"), "deleteView");
        assert_eq!(text_of(&items[17], "name"), "<b>Old</b> chart");
    }

    /// The keys of a change object without those every change has.
    fn own_keys(item: &QVariant) -> Vec<String> {
        keys(item)
            .into_iter()
            .filter(|key| !["edited", "fields", "form", "leftOut", "slot"].contains(&key.as_str()))
            .collect()
    }

    #[test]
    fn category_choices_read_back_as_qml_reads_them() {
        let object = choices_object(&[
            CategoryChoice {
                id: "1b0c".into(),
                key: String::new(),
                path: "Food › <b>Bakery</b>".into(),
                income: false,
                currency: "EUR".into(),
            },
            CategoryChoice {
                id: String::new(),
                key: "pets".into(),
                path: "Pets".into(),
                income: true,
                currency: "USD".into(),
            },
        ]);
        let items = elements(&object).expect("an array");
        assert_eq!(items.len(), 2);
        assert_eq!(keys(&items[0]), ["currency", "id", "income", "key", "path"]);
        assert_eq!(text_of(&items[0], "id"), "1b0c");
        assert_eq!(text_of(&items[0], "path"), "Food › <b>Bakery</b>");
        assert_eq!(text_of(&items[1], "key"), "pets");
        assert!(flag_of(&items[1], "income"));
        assert_eq!(text_of(&items[1], "currency"), "USD");
    }

    #[test]
    fn a_sort_with_the_rules_reads_back_as_qml_reads_it() {
        // US2.9, D-682: through the real proposal and the review's rows, so
        // a field the card reads can't go missing between Rust and QML.
        use kassensturz_ai_tools::propose;
        use kassensturz_core::ai_switch::Permissions;
        use kassensturz_core::{
            Account, AccountKind, AccountType, Actions, BookTo, Condition, CurrencyCode, Date,
            MatchMode, Money, Rule, RuleId, Split, TextField, TextOperator, Transaction,
            TransactionId,
        };
        use kassensturz_store::Book;

        use crate::ai_chat::rows_of;
        use crate::register::tests::TestLocale;

        let eur = CurrencyCode::new("EUR").unwrap();
        let mut book = Book::create_in_memory().unwrap();
        book.use_currency(eur).unwrap();
        let account = |name: &str, kind: AccountKind| Account {
            id: kassensturz_core::AccountId::generate(),
            name: name.into(),
            kind,
            currency: eur,
            account_type: kind.is_account().then_some(AccountType::Checking),
            parent: None,
            closed: false,
            number: None,
            notes: None,
            institution: None,
        };
        let checking = account("Checking", AccountKind::Asset);
        let pets = account("Pets", AccountKind::Expense);
        book.add_account(&checking).unwrap();
        book.add_account(&pets).unwrap();
        let shop = Transaction::new(
            TransactionId::generate(),
            Date::constant(2026, 10, 5),
            Some("Pet <b>Shop</b>".into()),
            vec![
                Split::new(checking.id, Money::from_minor_units(-1999, eur)),
                Split::uncategorized(Money::from_minor_units(1999, eur)),
            ],
        )
        .unwrap();
        book.add_transaction(&shop).unwrap();
        book.add_rule(
            &Rule {
                id: RuleId::generate(),
                name: "Pet food".into(),
                match_mode: MatchMode::All,
                conditions: vec![Condition::Text {
                    field: TextField::Payee,
                    operator: TextOperator::Contains,
                    value: "pet".into(),
                    case_sensitive: false,
                }],
                actions: Actions {
                    book_to: Some(BookTo::Category(pets.id)),
                    payee: None,
                    tags: Vec::new(),
                },
            },
            None,
        )
        .unwrap();

        let proposal = propose(
            &book,
            &serde_json::json!({"sort_with_rules": [{}]}),
            Permissions::all(),
        )
        .unwrap();
        let rows = rows_of(&book, &proposal.changes, Permissions::all(), &TestLocale).unwrap();
        let object = changes_object(&rows);
        let items = elements(&object).expect("an array");
        assert_eq!(items.len(), 1);
        let sort = &items[0];
        assert_eq!(
            own_keys(sort),
            [
                "changed",
                "closed",
                "examples",
                "kind",
                "noRate",
                "other",
                "ruleName",
                "sortAgain",
                "tagged",
                "transfers"
            ]
        );
        assert_eq!(number_of(sort, "tagged"), 0);
        assert_eq!(text_of(sort, "kind"), "sortWithRules");
        assert_eq!(text_of(sort, "slot"), "sort_with_rules/0");
        assert_eq!(text_of(sort, "ruleName"), "");
        assert!(!flag_of(sort, "sortAgain"));
        assert_eq!(number_of(sort, "changed"), 1);
        assert_eq!(number_of(sort, "transfers"), 0);
        // The user's one correction is the switch (D-293).
        let fields: Vec<String> = list_of(sort, "fields")
            .iter()
            .map(|field| field.value::<QString>().unwrap().to_string())
            .collect();
        assert_eq!(fields, ["sort_again"]);
        let examples = list_of(sort, "examples");
        assert_eq!(examples.len(), 1);
        assert_eq!(text_of(&examples[0], "otherParty"), "Pet <b>Shop</b>");
        assert_eq!(text_of(&examples[0], "category"), "Pets");
        assert_eq!(text_of(&examples[0], "kind"), "simple");
        assert_eq!(text_of(&examples[0], "account"), "Checking");
        assert!(!text_of(&examples[0], "exactAmount").is_empty());
    }

    #[test]
    fn a_join_of_two_sides_reads_back_as_qml_reads_it() {
        // US3.3, D-693: through the real proposal and the review's rows, as
        // the app's own Transfer prompt shows the pair (D-692).
        use kassensturz_ai_tools::propose;
        use kassensturz_core::ai_switch::Permissions;
        use kassensturz_core::{
            Account, AccountKind, AccountType, CurrencyCode, Date, Money, Split, Transaction,
            TransactionId,
        };
        use kassensturz_store::Book;

        use crate::ai_chat::rows_of;
        use crate::register::tests::TestLocale;
        use crate::variant::read_back::object_of;

        let eur = CurrencyCode::new("EUR").unwrap();
        let mut book = Book::create_in_memory().unwrap();
        book.use_currency(eur).unwrap();
        let account = |name: &str, kind: AccountKind| Account {
            id: kassensturz_core::AccountId::generate(),
            name: name.into(),
            kind,
            currency: eur,
            account_type: kind.is_account().then_some(AccountType::Checking),
            parent: None,
            closed: false,
            number: None,
            notes: None,
            institution: None,
        };
        let checking = account("Checking", AccountKind::Asset);
        let savings = account("Savings", AccountKind::Asset);
        let food = account("Food", AccountKind::Expense);
        for account in [&checking, &savings, &food] {
            book.add_account(account).unwrap();
        }
        let eur = |cents| Money::from_minor_units(cents, eur);
        let mut entry = |payee: &str, splits| {
            let transaction = Transaction::new(
                TransactionId::generate(),
                Date::constant(2026, 10, 5),
                Some(payee.into()),
                splits,
            )
            .unwrap();
            book.add_transaction(&transaction).unwrap();
            transaction.id()
        };
        // The user put the outgoing side into Food by hand.
        let out = entry(
            "To <b>savings</b>",
            vec![
                Split::new(checking.id, eur(-5000)),
                Split::new(food.id, eur(5000)),
            ],
        );
        let into = entry(
            "From checking",
            vec![
                Split::new(savings.id, eur(5000)),
                Split::uncategorized(eur(-5000)),
            ],
        );

        let proposal = propose(
            &book,
            &serde_json::json!({"join_transfers": [{
                "transaction_id": into.to_string(),
                "other_transaction_id": out.to_string(),
            }]}),
            Permissions::all(),
        )
        .unwrap();
        let rows = rows_of(&book, &proposal.changes, Permissions::all(), &TestLocale).unwrap();
        let object = changes_object(&rows);
        let items = elements(&object).expect("an array");
        assert_eq!(items.len(), 1);
        let join = &items[0];
        assert_eq!(
            own_keys(join),
            [
                "amount",
                "businessDays",
                "exactAmount",
                "incoming",
                "kind",
                "outgoing"
            ]
        );
        assert_eq!(text_of(join, "kind"), "joinTransfer");
        assert_eq!(text_of(join, "slot"), "join_transfers/0");
        assert!(!text_of(join, "exactAmount").is_empty());
        assert_eq!(number_of(join, "businessDays"), 0);
        // Nothing of a pair can be edited, only left out (D-293).
        assert!(list_of(join, "fields").is_empty());
        let outgoing = object_of(join, "outgoing");
        assert_eq!(
            keys(&outgoing),
            [
                "account",
                "category",
                "date",
                "id",
                "movesNote",
                "otherParty",
                "rule",
                "sortedBy"
            ]
        );
        assert_eq!(text_of(&outgoing, "id"), out.to_string());
        assert_eq!(text_of(&outgoing, "account"), "Checking");
        assert_eq!(text_of(&outgoing, "otherParty"), "To <b>savings</b>");
        assert_eq!(text_of(&outgoing, "category"), "Food");
        assert_eq!(text_of(&outgoing, "sortedBy"), "hand");
        let incoming = object_of(join, "incoming");
        assert_eq!(text_of(&incoming, "id"), into.to_string());
        assert_eq!(text_of(&incoming, "account"), "Savings");
        assert_eq!(text_of(&incoming, "category"), "");
        assert_eq!(text_of(&incoming, "sortedBy"), "");
    }

    #[test]
    fn a_plan_change_reads_back_as_qml_reads_it() {
        // US7, B-357, D-814: through the real proposal and the review's rows.
        use kassensturz_ai_tools::propose;
        use kassensturz_core::ai_switch::{Permission, Permissions};
        use kassensturz_core::{
            Account, AccountKind, AccountType, CurrencyCode, Date, Money, ScheduleUnit,
        };
        use kassensturz_store::{Book, NewSchedule};

        use crate::ai_chat::rows_of;
        use crate::register::tests::TestLocale;

        let eur = CurrencyCode::new("EUR").unwrap();
        let mut book = Book::create_in_memory().unwrap();
        book.use_currency(eur).unwrap();
        let account = |name: &str, kind: AccountKind| Account {
            id: kassensturz_core::AccountId::generate(),
            name: name.into(),
            kind,
            currency: eur,
            account_type: kind.is_account().then_some(AccountType::Checking),
            parent: None,
            closed: false,
            number: None,
            notes: None,
            institution: None,
        };
        let checking = account("Checking", AccountKind::Asset);
        let rent = account("Rent", AccountKind::Expense);
        for account in [&checking, &rent] {
            book.add_account(account).unwrap();
        }
        let gym = book
            .add_schedule(&NewSchedule {
                name: "<b>Gym</b>".into(),
                account: checking.id,
                amount: Money::from_minor_units(-2_500, eur),
                tolerance: Money::zero(eur),
                category: None,
                party_iban: None,
                party_name: None,
                unit: ScheduleUnit::Month,
                every: 1,
                anchor: Date::constant(2026, 1, 5),
                track_from: Date::constant(2026, 1, 5),
                ends_on: None,
            })
            .unwrap();
        let allowed = Permissions::NONE
            .with(Permission::NewPlans, true)
            .with(Permission::EditPlans, true);
        let proposal = propose(
            &book,
            &serde_json::json!({
                "new_plans": [{
                    "name": "Rent",
                    "account_id": checking.id.to_string(),
                    "direction": "out",
                    "amount": "850.00",
                    "tolerance": "5.00",
                    "category_id": rent.id.to_string(),
                    "unit": "month",
                    "first_due": "2026-11-01",
                    "ends": "2027-10-31",
                    "paid_to": "Habitat Ring",
                }],
                "edit_plans": [{"plan_id": gym.to_string(), "every": 3, "paused": true}],
            }),
            allowed,
        )
        .unwrap();
        let rows = rows_of(&book, &proposal.changes, Permissions::all(), &TestLocale).unwrap();
        let object = changes_object(&rows);
        let items = elements(&object).expect("an array");
        assert_eq!(items.len(), 2);
        let plan_keys = [
            "account",
            "amount",
            "category",
            "ends",
            "every",
            "firstDue",
            "fromEntry",
            "name",
            "next",
            "outgoing",
            "party",
            "paused",
            "tolerance",
            "unit",
        ];
        let new = &items[0];
        assert_eq!(own_keys(new), ["kind", "plan"]);
        assert_eq!(text_of(new, "kind"), "newPlan");
        assert_eq!(text_of(new, "slot"), "new_plans/0");
        let plan = object_of(new, "plan");
        assert_eq!(keys(&plan), plan_keys);
        assert_eq!(text_of(&plan, "name"), "Rent");
        assert_eq!(text_of(&plan, "account"), "Checking");
        assert!(flag_of(&plan, "outgoing"));
        // No sign: the card says "out of".
        assert!(!text_of(&plan, "amount").contains('-'));
        assert!(text_of(&plan, "amount").contains("850"));
        assert!(text_of(&plan, "tolerance").contains('5'));
        assert_eq!(text_of(&plan, "unit"), "month");
        assert_eq!(number_of(&plan, "every"), 1);
        assert!(!text_of(&plan, "firstDue").is_empty());
        assert!(!text_of(&plan, "ends").is_empty());
        assert_eq!(text_of(&plan, "category"), "Rent");
        assert_eq!(text_of(&plan, "party"), "Habitat Ring");
        assert!(!flag_of(&plan, "paused"));
        assert!(!flag_of(&plan, "fromEntry"));
        assert!(list_of(&plan, "next").len() <= 3);

        let edit = &items[1];
        assert_eq!(own_keys(edit), ["after", "before", "kind"]);
        assert_eq!(text_of(edit, "kind"), "editPlan");
        assert_eq!(text_of(edit, "slot"), "edit_plans/0");
        let before = object_of(edit, "before");
        let after = object_of(edit, "after");
        assert_eq!(keys(&before), plan_keys);
        assert_eq!(keys(&after), plan_keys);
        assert_eq!(text_of(&before, "name"), "<b>Gym</b>");
        assert_eq!(number_of(&before, "every"), 1);
        assert_eq!(number_of(&after, "every"), 3);
        assert!(!flag_of(&before, "paused"));
        assert!(flag_of(&after, "paused"));
        assert_eq!(text_of(&before, "ends"), "");
        assert_eq!(text_of(&before, "category"), "");
    }

    #[test]
    fn a_tag_change_reads_back_as_qml_reads_it() {
        // US5.2, D-744: through the real proposal and the review's rows.
        use kassensturz_ai_tools::propose;
        use kassensturz_core::ai_switch::Permissions;
        use kassensturz_core::{
            Account, AccountKind, AccountType, CurrencyCode, Date, Money, Split, Tag, TagId,
            Transaction, TransactionId,
        };
        use kassensturz_store::Book;

        use crate::ai_chat::rows_of;
        use crate::register::tests::TestLocale;

        let eur = CurrencyCode::new("EUR").unwrap();
        let mut book = Book::create_in_memory().unwrap();
        book.use_currency(eur).unwrap();
        let account = |name: &str, kind: AccountKind| Account {
            id: kassensturz_core::AccountId::generate(),
            name: name.into(),
            kind,
            currency: eur,
            account_type: kind.is_account().then_some(AccountType::Checking),
            parent: None,
            closed: false,
            number: None,
            notes: None,
            institution: None,
        };
        let checking = account("Checking", AccountKind::Asset);
        let food = account("Food", AccountKind::Expense);
        for account in [&checking, &food] {
            book.add_account(account).unwrap();
        }
        let tag = |book: &mut Book, name: &str| {
            let id = TagId::generate();
            book.add_tag(&Tag {
                id,
                name: name.into(),
            })
            .unwrap();
            id
        };
        let holiday = tag(&mut book, "<b>Holiday</b>");
        let tax = tag(&mut book, "Tax");
        let transaction = Transaction::new(
            TransactionId::generate(),
            Date::constant(2026, 10, 5),
            Some("Crater Lodge".into()),
            vec![
                Split::new(checking.id, Money::from_minor_units(-2500, eur)),
                Split::new(food.id, Money::from_minor_units(2500, eur)),
            ],
        )
        .unwrap()
        .with_tags(vec![tax]);
        book.add_transaction(&transaction).unwrap();

        let proposal = propose(
            &book,
            &serde_json::json!({"tag_transactions": [{
                "transaction_id": transaction.id().to_string(),
                "add_tag_ids": [holiday.to_string()],
                "remove_tag_ids": [tax.to_string()],
            }]}),
            Permissions::all(),
        )
        .unwrap();
        let rows = rows_of(&book, &proposal.changes, Permissions::all(), &TestLocale).unwrap();
        let object = changes_object(&rows);
        let items = elements(&object).expect("an array");
        assert_eq!(items.len(), 1);
        let change = &items[0];
        assert_eq!(
            own_keys(change),
            [
                "account", "added", "addedNew", "amount", "date", "kind", "payee", "removed"
            ]
        );
        assert_eq!(text_of(change, "kind"), "tagTransaction");
        assert_eq!(text_of(change, "slot"), "tag_transactions/0");
        assert_eq!(text_of(change, "account"), "Checking");
        assert_eq!(text_of(change, "payee"), "Crater Lodge");
        assert!(!text_of(change, "amount").is_empty());
        assert!(!text_of(change, "date").is_empty());
        let added = list_of(change, "added");
        assert_eq!(added.len(), 1);
        assert_eq!(
            added[0].value::<QString>().unwrap().to_string(),
            "<b>Holiday</b>"
        );
        let removed = list_of(change, "removed");
        assert_eq!(removed.len(), 1);
        assert_eq!(removed[0].value::<QString>().unwrap().to_string(), "Tax");
        // Nothing of it can be edited, only left out.
        assert!(list_of(change, "fields").is_empty());
    }

    #[test]
    fn a_new_tag_and_its_use_read_back_as_qml_reads_them() {
        // D-830: through the real proposal and the review's rows.
        use kassensturz_ai_tools::propose;
        use kassensturz_core::ai_switch::Permissions;
        use kassensturz_core::{
            Account, AccountKind, AccountType, CurrencyCode, Date, Money, Split, Transaction,
            TransactionId,
        };
        use kassensturz_store::Book;

        use crate::ai_chat::rows_of;
        use crate::register::tests::TestLocale;

        let eur = CurrencyCode::new("EUR").unwrap();
        let mut book = Book::create_in_memory().unwrap();
        book.use_currency(eur).unwrap();
        let account = |name: &str, kind: AccountKind| Account {
            id: kassensturz_core::AccountId::generate(),
            name: name.into(),
            kind,
            currency: eur,
            account_type: kind.is_account().then_some(AccountType::Checking),
            parent: None,
            closed: false,
            number: None,
            notes: None,
            institution: None,
        };
        let checking = account("Checking", AccountKind::Asset);
        let fees = account("Bank fees", AccountKind::Expense);
        for account in [&checking, &fees] {
            book.add_account(account).unwrap();
        }
        let transaction = Transaction::new(
            TransactionId::generate(),
            Date::constant(2026, 9, 30),
            Some("Example Bank".into()),
            vec![
                Split::new(checking.id, Money::from_minor_units(-990, eur)),
                Split::new(fees.id, Money::from_minor_units(990, eur)),
            ],
        )
        .unwrap();
        book.add_transaction(&transaction).unwrap();

        let proposal = propose(
            &book,
            &serde_json::json!({
                "new_tags": [{"key": "tax", "name": "<b>Tax relevant</b>"}],
                "tag_transactions": [{
                    "transaction_id": transaction.id().to_string(),
                    "add_new_tags": ["tax"],
                }],
            }),
            Permissions::all(),
        )
        .unwrap();
        let rows = rows_of(&book, &proposal.changes, Permissions::all(), &TestLocale).unwrap();
        let object = changes_object(&rows);
        let items = elements(&object).expect("an array");
        assert_eq!(items.len(), 2);
        let new = &items[0];
        assert_eq!(own_keys(new), ["kind", "name", "uses"]);
        assert_eq!(text_of(new, "kind"), "newTag");
        assert_eq!(text_of(new, "slot"), "new_tags/0");
        assert_eq!(text_of(new, "name"), "<b>Tax relevant</b>");
        assert_eq!(number_of(new, "uses"), 1);
        // A new tag can only be left out, not edited.
        assert!(list_of(new, "fields").is_empty());
        let tagged = &items[1];
        assert_eq!(text_of(tagged, "kind"), "tagTransaction");
        assert!(list_of(tagged, "added").is_empty());
        let added = list_of(tagged, "addedNew");
        assert_eq!(added.len(), 1);
        assert_eq!(
            added[0].value::<QString>().unwrap().to_string(),
            "<b>Tax relevant</b>"
        );
    }

    #[test]
    fn a_split_reads_back_as_qml_reads_it() {
        // US5.1, D-737: through the real proposal and the review's rows.
        use kassensturz_ai_tools::propose;
        use kassensturz_core::ai_switch::{Field, Permissions};
        use kassensturz_core::{
            Account, AccountKind, AccountType, CurrencyCode, Date, Money, Split, Transaction,
            TransactionId,
        };
        use kassensturz_store::Book;

        use crate::ai_chat::rows_of;
        use crate::register::tests::TestLocale;

        let eur = CurrencyCode::new("EUR").unwrap();
        let mut book = Book::create_in_memory().unwrap();
        book.use_currency(eur).unwrap();
        let account = |name: &str, kind: AccountKind| Account {
            id: kassensturz_core::AccountId::generate(),
            name: name.into(),
            kind,
            currency: eur,
            account_type: kind.is_account().then_some(AccountType::Checking),
            parent: None,
            closed: false,
            number: None,
            notes: None,
            institution: None,
        };
        let checking = account("Checking", AccountKind::Asset);
        let office = account("<b>Office</b>", AccountKind::Expense);
        for account in [&checking, &office] {
            book.add_account(account).unwrap();
        }
        let transaction = Transaction::new(
            TransactionId::generate(),
            Date::constant(2026, 11, 3),
            Some("Papierladen Nord".into()),
            vec![
                Split::new(checking.id, Money::from_minor_units(-1999, eur)),
                Split::uncategorized(Money::from_minor_units(1999, eur)),
            ],
        )
        .unwrap();
        book.add_transaction(&transaction).unwrap();

        let unlocked = Field::ALL
            .into_iter()
            .fold(Permissions::all(), |permissions, field| {
                permissions.with_lock(field, false)
            });
        let proposal = propose(
            &book,
            &serde_json::json!({"split_transactions": [{
                "transaction_id": transaction.id().to_string(),
                "parts": [
                    {"category_id": office.id.to_string(), "amount": "-12.50", "name": "Invoice RE-0042"},
                    {"amount": "-7.49"}
                ],
            }]}),
            unlocked,
        )
        .unwrap();
        let rows = rows_of(&book, &proposal.changes, unlocked, &TestLocale).unwrap();
        let object = changes_object(&rows);
        let items = elements(&object).expect("an array");
        assert_eq!(items.len(), 1);
        let change = &items[0];
        assert_eq!(
            own_keys(change),
            [
                "account",
                "before",
                "currency",
                "date",
                "kind",
                "noteUnlocked",
                "parts",
                "payee",
                "total"
            ]
        );
        assert_eq!(text_of(change, "kind"), "splitTransaction");
        assert_eq!(text_of(change, "slot"), "split_transactions/0");
        assert_eq!(text_of(change, "account"), "Checking");
        assert_eq!(text_of(change, "payee"), "Papierladen Nord");
        assert_eq!(text_of(change, "currency"), "EUR");
        assert!(flag_of(change, "noteUnlocked"));
        assert!(!text_of(change, "total").is_empty());
        assert!(!text_of(change, "date").is_empty());
        let before = list_of(change, "before");
        assert_eq!(before.len(), 1);
        assert_eq!(text_of(&before[0], "category"), "", "not sorted yet");
        let parts = list_of(change, "parts");
        assert_eq!(parts.len(), 2);
        assert_eq!(own_keys(&parts[0]), ["amount", "category", "name"]);
        assert_eq!(text_of(&parts[0], "category"), "<b>Office</b>");
        assert_eq!(text_of(&parts[0], "name"), "Invoice RE-0042");
        assert!(!text_of(&parts[0], "amount").is_empty());
        assert_eq!(text_of(&parts[1], "category"), "");
        assert_eq!(text_of(&parts[1], "name"), "");
        let fields: Vec<String> = list_of(change, "fields")
            .iter()
            .map(|value| value.value::<QString>().unwrap().to_string())
            .collect();
        assert_eq!(fields, ["parts"]);

        // B-472 / D-1011: a split part pointing at a new_category in the same
        // call renders the new category's full path on the check card.
        let with_new = propose(
            &book,
            &serde_json::json!({
                "new_categories": [{
                    "key": "paper",
                    "name": "Printer paper",
                    "parent_id": office.id.to_string(),
                }],
                "split_transactions": [{
                    "transaction_id": transaction.id().to_string(),
                    "parts": [
                        {"new_category": "paper", "amount": "-12.50", "name": "Invoice RE-0042"},
                        {"amount": "-7.49"},
                    ],
                }],
            }),
            unlocked,
        )
        .unwrap();
        let rows = rows_of(&book, &with_new.changes, unlocked, &TestLocale).unwrap();
        let object = changes_object(&rows);
        let items = elements(&object).expect("an array");
        assert_eq!(items.len(), 2);
        let split_card = &items[1];
        assert_eq!(text_of(split_card, "kind"), "splitTransaction");
        let split_parts = list_of(split_card, "parts");
        assert_eq!(split_parts.len(), 2);
        assert_eq!(
            text_of(&split_parts[0], "category"),
            "<b>Office</b> › Printer paper"
        );
    }

    #[test]
    fn a_bill_reads_back_as_qml_reads_it() {
        // US5.13, D-739: through the real proposal of the MCP way in and
        // the review's rows.
        use kassensturz_ai_tools::{PROPOSE_CHANGES, prepare_named_with_bills};
        use kassensturz_core::ai_switch::Permissions;
        use kassensturz_core::{
            Account, AccountKind, AccountType, CurrencyCode, Date, Money, Split, Transaction,
            TransactionId,
        };
        use kassensturz_store::Book;

        use crate::ai_chat::rows_of;
        use crate::register::tests::TestLocale;

        let eur = CurrencyCode::new("EUR").unwrap();
        let mut book = Book::create_in_memory().unwrap();
        book.use_currency(eur).unwrap();
        let checking = Account {
            id: kassensturz_core::AccountId::generate(),
            name: "Checking".into(),
            kind: AccountKind::Asset,
            currency: eur,
            account_type: Some(AccountType::Checking),
            parent: None,
            closed: false,
            number: None,
            notes: None,
            institution: None,
        };
        book.add_account(&checking).unwrap();
        let transaction = Transaction::new(
            TransactionId::generate(),
            Date::constant(2026, 11, 3),
            Some("Papierladen Nord".into()),
            vec![
                Split::new(checking.id, Money::from_minor_units(-1999, eur)),
                Split::uncategorized(Money::from_minor_units(1999, eur)),
            ],
        )
        .unwrap();
        book.add_transaction(&transaction).unwrap();
        let folder = crate::test_folder::TestFolder::new();
        std::fs::write(folder.join("RE-0042.pdf"), b"synthetic").unwrap();

        let proposal = prepare_named_with_bills(
            &book,
            PROPOSE_CHANGES.name,
            &serde_json::json!({"attach_bills": [{
                "transaction_id": transaction.id().to_string(),
                "file": "RE-0042.pdf",
                "title": "<b>Invoice</b>",
            }]}),
            Permissions::all(),
            Date::constant(2026, 11, 12),
            Some(&folder.join("")),
        )
        .unwrap();
        let rows = rows_of(&book, &proposal.changes, Permissions::all(), &TestLocale).unwrap();
        let object = changes_object(&rows);
        let items = elements(&object).expect("an array");
        assert_eq!(items.len(), 1);
        let change = &items[0];
        assert_eq!(
            own_keys(change),
            ["account", "date", "file", "kind", "payee", "title"]
        );
        assert_eq!(text_of(change, "kind"), "attachBill");
        assert_eq!(text_of(change, "slot"), "attach_bills/0");
        assert_eq!(text_of(change, "file"), "RE-0042.pdf");
        assert_eq!(text_of(change, "title"), "<b>Invoice</b>");
        assert_eq!(text_of(change, "account"), "Checking");
        assert_eq!(text_of(change, "payee"), "Papierladen Nord");
        assert!(!text_of(change, "date").is_empty());
    }
    /// US7, #333: a bill from the receipt inbox through the real proposal
    /// of the MCP way in, the window's leaving out of a differing total
    /// (D-751) and the review's rows, read back as QML reads them; then
    /// the confirm's answer.
    #[test]
    fn a_bill_to_file_reads_back_with_its_place_and_its_checked_total() {
        use kassensturz_ai_tools::{Folders, PROPOSE_CHANGES, prepare_named_with_folders};
        use kassensturz_core::ai_switch::Permissions;
        use kassensturz_core::{
            Account, AccountKind, AccountType, CurrencyCode, Date, Money, Split, Transaction,
            TransactionId,
        };
        use kassensturz_store::Book;

        use super::engine::filed_object;
        use crate::ai_chat::rows_of;
        use crate::receipt_moves::{Moved, Stayed};
        use crate::register::tests::TestLocale;

        let eur = CurrencyCode::new("EUR").unwrap();
        let mut book = Book::create_in_memory().unwrap();
        book.use_currency(eur).unwrap();
        let checking = Account {
            id: kassensturz_core::AccountId::generate(),
            name: "Checking".into(),
            kind: AccountKind::Asset,
            currency: eur,
            account_type: Some(AccountType::Checking),
            parent: None,
            closed: false,
            number: None,
            notes: None,
            institution: None,
        };
        book.add_account(&checking).unwrap();
        let paid = |payee: &str| {
            Transaction::new(
                TransactionId::generate(),
                Date::constant(2026, 11, 5),
                Some(payee.into()),
                vec![
                    Split::new(checking.id, Money::from_minor_units(-2450, eur)),
                    Split::uncategorized(Money::from_minor_units(2450, eur)),
                ],
            )
            .unwrap()
        };
        let (right, wrong) = (paid("Papierladen Nord"), paid("Bäckerei Süd"));
        book.add_transaction(&right).unwrap();
        book.add_transaction(&wrong).unwrap();
        let folder = crate::test_folder::TestFolder::new();
        let inbox = folder.join("Inbox");
        std::fs::create_dir_all(&inbox).unwrap();
        std::fs::write(inbox.join("RE-0042.pdf"), b"synthetic").unwrap();
        std::fs::write(inbox.join("RE-0043.pdf"), b"synthetic too").unwrap();

        let proposal = prepare_named_with_folders(
            &book,
            PROPOSE_CHANGES.name,
            &serde_json::json!({"file_bills": [
                {"transaction_id": right.id().to_string(), "file": "RE-0042.pdf",
                 "bill_total": "24.50", "bill_currency": "EUR"},
                {"transaction_id": wrong.id().to_string(), "file": "RE-0043.pdf",
                 "title": "Brot", "bill_total": "23.50"},
            ]}),
            Permissions::all(),
            Date::constant(2026, 11, 12),
            &Folders {
                bills: None,
                inbox: Some(inbox.clone()),
                archive: Some(folder.join("Archive")),
            },
        )
        .unwrap();
        let set = proposal
            .changes
            .leave_out_differing_bills(&book, Permissions::all())
            .unwrap();
        let rows = rows_of(&book, &set, Permissions::all(), &TestLocale).unwrap();
        let items = elements(&changes_object(&rows)).expect("an array");
        assert_eq!(items.len(), 2);
        let (kept, left) = (&items[0], &items[1]);
        assert_eq!(
            own_keys(kept),
            [
                "account",
                "billTotal",
                "booked",
                "check",
                "date",
                "file",
                "goesTo",
                "kind",
                "payee",
                "title"
            ]
        );
        assert_eq!(text_of(kept, "kind"), "fileBill");
        assert_eq!(text_of(kept, "slot"), "file_bills/0");
        assert!(!flag_of(kept, "leftOut"));
        assert_eq!(text_of(kept, "check"), "matches");
        assert_eq!(text_of(kept, "file"), "RE-0042.pdf");
        assert_eq!(text_of(kept, "account"), "Checking");
        assert_eq!(text_of(kept, "booked"), text_of(kept, "billTotal"));
        assert!(
            text_of(kept, "booked").contains("24"),
            "{}",
            text_of(kept, "booked")
        );
        // No archive chosen: no place to show.
        assert_eq!(text_of(kept, "goesTo"), "");
        crate::receipt_moves::choose_archive_for_test(Some(folder.join("Archive")));
        let rows = rows_of(&book, &set, Permissions::all(), &TestLocale).unwrap();
        crate::receipt_moves::choose_archive_for_test(None);
        let items = elements(&changes_object(&rows)).expect("an array");
        assert_eq!(
            text_of(&items[0], "goesTo"),
            [
                "Archive",
                "Checking",
                "Not sorted yet",
                "261105_RE-0042.pdf"
            ]
            .iter()
            .collect::<std::path::PathBuf>()
            .to_string_lossy()
        );
        assert_eq!(
            text_of(&items[1], "goesTo"),
            ["Archive", "Checking", "Not sorted yet", "261105_Brot.pdf"]
                .iter()
                .collect::<std::path::PathBuf>()
                .to_string_lossy()
        );
        assert_eq!(text_of(left, "slot"), "file_bills/1");
        assert!(
            flag_of(left, "leftOut"),
            "a differing total starts left out"
        );
        assert_eq!(text_of(left, "check"), "differs");
        assert_eq!(text_of(left, "title"), "Brot");
        assert_ne!(text_of(left, "booked"), text_of(left, "billTotal"));

        let answer = filed_object(&Moved {
            moved: 1,
            stayed: vec![Stayed {
                file: inbox.join("RE-0043.pdf"),
                reason: "changed",
            }],
            copies_left: vec![inbox.join("RE-0042.pdf")],
            left_in_archive: Vec::new(),
            made: true,
        });
        assert_eq!(
            keys(&answer),
            ["copiesLeft", "filed", "made", "ok", "stayed"]
        );
        assert!(flag_of(&answer, "ok"));
        assert!(flag_of(&answer, "made"));
        assert_eq!(number_of(&answer, "filed"), 1);
        let stayed = list_of(&answer, "stayed");
        assert_eq!(keys(&stayed[0]), ["file", "reason"]);
        assert_eq!(text_of(&stayed[0], "file"), "RE-0043.pdf");
        assert_eq!(text_of(&stayed[0], "reason"), "changed");
        let copies = list_of(&answer, "copiesLeft");
        assert_eq!(
            copies[0].value::<QString>().unwrap().to_string(),
            inbox.join("RE-0042.pdf").to_string_lossy()
        );
    }

    #[test]
    fn edit_and_split_review_cards_expose_locked_fields_and_roundtrip_edits() {
        // US11.2, D-1016: inline Change on editTransaction (respecting Payee/Note
        // locks) and splitTransaction (swapping off a proposed new_category so
        // leave_out succeeds cleanly, plus noteUnlocked gating).
        use kassensturz_ai_tools::propose;
        use kassensturz_core::ai_switch::{Field, Permissions};
        use kassensturz_core::{
            Account, AccountKind, AccountType, CurrencyCode, Date, Money, Split, Transaction,
            TransactionId,
        };
        use kassensturz_store::Book;

        use crate::ai_chat::{Correction, corrected, rows_of};
        use crate::register::tests::TestLocale;

        let eur = CurrencyCode::new("EUR").unwrap();
        let mut book = Book::create_in_memory().unwrap();
        book.use_currency(eur).unwrap();
        let make = |name: &str, kind: AccountKind| Account {
            id: kassensturz_core::AccountId::generate(),
            name: name.into(),
            kind,
            currency: eur,
            account_type: kind.is_account().then_some(AccountType::Checking),
            parent: None,
            closed: false,
            number: None,
            notes: None,
            institution: None,
        };
        let checking = make("Checking", AccountKind::Asset);
        let office = make("Office supplies", AccountKind::Expense);
        for account in [&checking, &office] {
            book.add_account(account).unwrap();
        }
        let tx_edit = Transaction::new(
            TransactionId::generate(),
            Date::constant(2026, 11, 4),
            Some("Stationery Shop".into()),
            vec![
                Split::new(checking.id, Money::from_minor_units(-950, eur)),
                Split::new(office.id, Money::from_minor_units(950, eur)),
            ],
        )
        .unwrap()
        .with_note(Some("Order 104".into()));
        let tx_split = Transaction::new(
            TransactionId::generate(),
            Date::constant(2026, 11, 5),
            Some("General Store".into()),
            vec![
                Split::new(checking.id, Money::from_minor_units(-1999, eur)),
                Split::uncategorized(Money::from_minor_units(1999, eur)),
            ],
        )
        .unwrap();
        book.add_transaction(&tx_edit).unwrap();
        book.add_transaction(&tx_split).unwrap();

        let all_unlocked = Field::ALL
            .into_iter()
            .fold(Permissions::all(), |p, field| p.with_lock(field, false));
        let proposal = propose(
            &book,
            &serde_json::json!({
                "new_categories": [{"key": "gadgets", "name": "Gadgets"}],
                "edit_transactions": [{
                    "transaction_id": tx_edit.id().to_string(),
                    "note": "Order 104 · Pens",
                }],
                "split_transactions": [{
                    "transaction_id": tx_split.id().to_string(),
                    "parts": [
                        {"new_category": "gadgets", "amount": "-12.50", "name": "Mouse"},
                        {"amount": "-7.49", "name": "Notebook"},
                    ],
                }],
            }),
            all_unlocked,
        )
        .unwrap();

        // 1. With default Permissions::all() (Payee locked, Note unlocked),
        // editTransaction offers only ["note"], and splitTransaction has noteUnlocked=true.
        let default_rows =
            rows_of(&book, &proposal.changes, Permissions::all(), &TestLocale).unwrap();
        let default_items = elements(&changes_object(&default_rows)).unwrap();
        assert_eq!(default_items.len(), 3);
        let edit_card = &default_items[1];
        assert_eq!(text_of(edit_card, "kind"), "editTransaction");
        assert_eq!(text_of(edit_card, "note"), "Order 104");
        let edit_fields: Vec<String> = list_of(edit_card, "fields")
            .iter()
            .map(|v| v.value::<QString>().unwrap().to_string())
            .collect();
        assert_eq!(edit_fields, ["note"]);

        // With both Payee and Note unlocked, both are offered.
        let unlocked_rows = rows_of(&book, &proposal.changes, all_unlocked, &TestLocale).unwrap();
        let unlocked_items = elements(&changes_object(&unlocked_rows)).unwrap();
        let unlocked_edit_fields: Vec<String> = list_of(&unlocked_items[1], "fields")
            .iter()
            .map(|v| v.value::<QString>().unwrap().to_string())
            .collect();
        assert_eq!(unlocked_edit_fields, ["payee", "note"]);

        // With Note locked, editTransaction offers no fields (when Payee is also locked)
        // and splitTransaction sets noteUnlocked=false while still allowing category edits.
        let note_locked = Permissions::all().with_lock(Field::Note, true);
        let locked_rows = rows_of(&book, &proposal.changes, note_locked, &TestLocale).unwrap();
        let locked_items = elements(&changes_object(&locked_rows)).unwrap();
        assert!(list_of(&locked_items[1], "fields").is_empty());
        assert_eq!(text_of(&locked_items[1], "form"), "");
        assert!(!flag_of(&locked_items[2], "noteUnlocked"));
        let locked_split_fields: Vec<String> = list_of(&locked_items[2], "fields")
            .iter()
            .map(|v| v.value::<QString>().unwrap().to_string())
            .collect();
        assert_eq!(locked_split_fields, ["parts"]);

        // 2. Swap split part 0 off "gadgets" to existing Office supplies, then
        // leave out new_categories/0 cleanly without EditError::InUse.
        let swapped = corrected(
            &book,
            &proposal.changes,
            "split_transactions/0",
            &Correction::Edit(
                serde_json::json!({
                    "parts": [
                        {"category_id": office.id.to_string(), "amount": "-12.50", "name": "USB Mouse"},
                        {"amount": "-7.49", "name": "Notebook"},
                    ]
                })
                .to_string(),
            ),
            all_unlocked,
        )
        .expect("split edited");
        let without_new = corrected(
            &book,
            &swapped,
            "new_categories/0",
            &Correction::LeaveOut,
            all_unlocked,
        )
        .expect("new category left out cleanly after swapping split part");
        let after_rows = rows_of(&book, &without_new, all_unlocked, &TestLocale).unwrap();
        let after_items = elements(&changes_object(&after_rows)).unwrap();
        let split_card = after_items
            .iter()
            .find(|item| text_of(item, "kind") == "splitTransaction")
            .expect("split card");
        assert!(flag_of(split_card, "edited"));
        let split_parts = list_of(split_card, "parts");
        assert_eq!(text_of(&split_parts[0], "category"), "Office supplies");
        assert_eq!(text_of(&split_parts[0], "name"), "USB Mouse");
    }
}
