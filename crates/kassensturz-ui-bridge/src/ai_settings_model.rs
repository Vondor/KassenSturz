// SPDX-FileCopyrightText: 2026 KassenSturz contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The AI settings and consent screens' object (M5.7, D-202 to D-205).
//!
//! Like the switch (`ai_switch_model.rs`), the object exists in every build
//! so the screens are the same, but in a build without AI (D-039) it holds
//! no AI code, is never `available` and answers every call with `ai.off`.
//! The screens that use it are hidden while the AI switch is off (D-013).
//! Everything reaches QML as text and plain objects (D-065); the screens
//! own every sentence (D-034). A key goes in once, from `SecretField`, and
//! nothing here ever hands it back.

use core::pin::Pin;

use cxx_qt::CxxQtType;
#[cfg(feature = "ai")]
use cxx_qt::Threading;
use cxx_qt_lib::{QString, QUrl, QVariant};

use crate::errors::ErrorText;
use crate::variant::{error_object, list, map, text};

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;

        include!("cxx-qt-lib/qvariant.h");
        type QVariant = cxx_qt_lib::QVariant;

        include!("cxx-qt-lib/qurl.h");
        type QUrl = cxx_qt_lib::QUrl;
    }

    extern "RustQt" {
        /// The provider the AI features talk to, how its key is kept, and
        /// the user's consent to what is sent to it.
        #[qobject]
        #[qml_element]
        #[qproperty(bool, available, READ, CONSTANT)]
        #[qproperty(bool, fake, READ, CONSTANT)]
        #[qproperty(bool, testing, READ, NOTIFY)]
        type AiSettings = super::AiSettingsRust;
    }

    impl cxx_qt::Threading for AiSettings {}

    extern "RustQt" {
        /// What the form shows: `address`, `model`, `keyUse` (`none`,
        /// `ask`, `remember` or `save`), `place` (`this`, `other` or empty
        /// when there is no usable address), `addressError` (a code or
        /// empty), `consent` (`notNeeded`, `given` or `missing`) and
        /// `consentDay` (the day agreed, as the user's locale writes it).
        #[qinvokable]
        fn load(self: &AiSettings) -> QVariant;

        /// Checks an address while it is typed: an object with `place`
        /// (`this` or `other`), `network` (`this`, `home` or `internet`)
        /// and `unencrypted` (whether it would send without encryption to
        /// another computer), or an error object. `allow_unencrypted` is
        /// the "Allow unencrypted connections" box (D-746).
        #[qinvokable]
        fn check(self: &AiSettings, address: &QString, allow_unencrypted: bool) -> QVariant;

        /// The address as typed, with `http://` put in front when it has
        /// no scheme, e.g. `localhost:1234/v1` (B-387, D-860); the field
        /// shows it so before it is checked or saved.
        #[qinvokable]
        #[cxx_name = "withScheme"]
        fn with_scheme(self: &AiSettings, address: &QString) -> QString;

        /// Saves the provider. `key` is what was typed into the key field,
        /// empty to leave the kept key as it is. Answers `saved`; with
        /// `saved` false and a `code`, the settings as typed can't be used;
        /// with `saved` true, `place`, `consentNeeded` and `keyError` (a
        /// code, empty when the key was kept as asked).
        /// `allow_unencrypted` is the "Allow unencrypted connections" box,
        /// saved with the provider (D-746).
        #[qinvokable]
        fn save(
            self: &AiSettings,
            address: &QString,
            model: &QString,
            key_use: &QString,
            key: &QString,
            allow_unencrypted: bool,
        ) -> QVariant;

        /// Removes the kept key of the saved provider: an object with
        /// `ok`, or an error object.
        #[qinvokable]
        #[cxx_name = "forgetKey"]
        fn forget_key(self: &AiSettings) -> QVariant;

        /// The words of what the consent statement covers, in order, e.g.
        /// `questions`. The screen has one sentence for each.
        #[qinvokable]
        fn statement(self: &AiSettings) -> QVariant;

        /// An example of the first request of a question, with `phrase`
        /// left out of it: an object with `text` and `replaced`, or an
        /// error object. Nothing is sent.
        #[qinvokable]
        fn sample(self: &AiSettings, phrase: &QString) -> QVariant;

        /// The user agrees to what the statement names, for the saved
        /// provider. Returns whether that was saved.
        #[qinvokable]
        #[cxx_name = "giveConsent"]
        fn give_consent(self: &AiSettings) -> bool;

        /// The user takes the consent back. Returns whether that was saved.
        #[qinvokable]
        #[cxx_name = "withdrawConsent"]
        fn withdraw_consent(self: &AiSettings) -> bool;

        /// The user chooses whether each request to the saved provider is
        /// shown before it goes (`off` is true: not any more; D-935,
        /// D-936). Returns whether it was saved; turning it off needs the
        /// agreement and a provider on another computer.
        #[qinvokable]
        #[cxx_name = "setReviewOff"]
        fn set_review_off(self: &AiSettings, off: bool) -> bool;

        /// The exact request the function test of "Test connection" sends
        /// to the saved model, as text, to show before it runs. Nothing is
        /// sent. Empty while no model is saved.
        #[qinvokable]
        #[cxx_name = "capabilityRequest"]
        fn capability_request(self: &AiSettings) -> QString;

        /// Asks the saved provider which models it offers, which also shows
        /// that the address and the key work, and what the saved model can
        /// do (calling functions, context size). `key` is a key typed for
        /// this test, empty to use the kept one. The answer comes with
        /// `testFinished`.
        #[qinvokable]
        #[cxx_name = "testConnection"]
        fn test_connection(self: Pin<&mut AiSettings>, key: &QString);

        /// What to do when the AI takes long: `timeout` (give up after a
        /// fixed time) or `warn` (keep waiting, with a Cancel button in the
        /// chat; D-246).
        #[qinvokable]
        #[cxx_name = "slowAnswer"]
        fn slow_answer(self: &AiSettings) -> QString;

        /// Keeps the choice for slow answers. Returns whether that was
        /// saved; a word that is not one of the two is not.
        #[qinvokable]
        #[cxx_name = "setSlowAnswer"]
        fn set_slow_answer(self: &AiSettings, word: &QString) -> bool;

        /// The kind of service (D-928): the ID of the chosen AI provider
        /// plugin, empty for OpenAI-compatible.
        #[qinvokable]
        #[cxx_name = "serviceKind"]
        fn service_kind(self: &AiSettings) -> QString;

        /// The AI provider plugins there are, sorted by name: each `{ id,
        /// name }`, the name being the plugin's own text. Empty in a build
        /// without AI, and while AI is off.
        #[qinvokable]
        #[cxx_name = "serviceKinds"]
        fn service_kinds(self: &AiSettings) -> QVariant;

        /// Chooses the AI provider plugin `id`, or OpenAI-compatible for an
        /// empty one. Returns whether that was saved; an ID no usable
        /// plugin has isn't.
        #[qinvokable]
        #[cxx_name = "setServiceKind"]
        fn set_service_kind(self: &AiSettings, id: &QString) -> bool;

        /// Whether the chat shows the notice `word` (`overview`, `cut` or
        /// `context`, D-324): on unless the user switched it off. True for
        /// an unknown word (a notice is never hidden by mistake); false in
        /// a build without AI.
        #[qinvokable]
        fn notice(self: &AiSettings, word: &QString) -> bool;

        /// Shows or hides the notice `word`. Returns whether that was
        /// saved; an unknown word is not.
        #[qinvokable]
        #[cxx_name = "setNotice"]
        fn set_notice(self: &AiSettings, word: &QString, shown: bool) -> bool;

        /// Whether the user's own AI tools may prepare changes through
        /// `kassensturz-mcp`, which the user then confirms in the window
        /// (D-035, D-219). Off until the user turns it on.
        #[qinvokable]
        #[cxx_name = "writeTools"]
        fn write_tools(self: &AiSettings) -> bool;

        /// Turns the write tools on or off. Returns whether that was
        /// saved.
        #[qinvokable]
        #[cxx_name = "setWriteTools"]
        fn set_write_tools(self: &AiSettings, on: bool) -> bool;

        /// Why the user's own AI tools can't hand their changes to the
        /// window on this computer (B-377): `none` when this system has no
        /// request folder yet, `unusable` when it can't be made or used,
        /// empty when it works and in a build without AI. Makes the folder
        /// if needed, as the app does once the write tools are on.
        #[qinvokable]
        #[cxx_name = "writeToolsProblem"]
        fn write_tools_problem(self: &AiSettings) -> QString;

        /// The user's "Notes for the AI" (US7, #808): text they wrote,
        /// empty for none; empty in a build without AI.
        #[qinvokable]
        fn notes(self: &AiSettings) -> QString;

        /// Saves the user's notes as typed. Returns whether that was
        /// saved; text longer than the limit is not.
        #[qinvokable]
        #[cxx_name = "setNotes"]
        fn set_notes(self: &AiSettings, text: &QString) -> bool;

        /// Adds one line the AI suggested, that the user just confirmed, to
        /// the notes (US7, #808). Returns `added`, `duplicate` (already
        /// there), `full` (it would pass the limit), `refused` (not one
        /// plain line) or `failed` (not saved).
        #[qinvokable]
        #[cxx_name = "addNote"]
        fn add_note(self: &AiSettings, line: &QString) -> QString;

        /// The most characters the notes may have.
        #[qinvokable]
        #[cxx_name = "notesLimit"]
        fn notes_limit(self: &AiSettings) -> i32;

        /// The folder the user chose for their bills (US5.13, D-739), as
        /// the system's folder chooser returned it; empty for none, and
        /// always in a build without AI.
        #[qinvokable]
        #[cxx_name = "billFolder"]
        fn bill_folder(self: &AiSettings) -> QString;

        /// Keeps the folder the chooser returned as `folder` as the bill
        /// folder. Returns an empty text when it is saved, or the code of why
        /// not: `folder.too-broad`, `folder.not-usable` or
        /// `settings.not-written` (B-465).
        #[qinvokable]
        #[cxx_name = "setBillFolder"]
        fn set_bill_folder(self: &AiSettings, folder: &QUrl) -> QString;

        /// Forgets the bill folder. The bills and the links to them stay.
        /// Returns whether that was saved.
        #[qinvokable]
        #[cxx_name = "removeBillFolder"]
        fn remove_bill_folder(self: &AiSettings) -> bool;

        /// The receipt inbox's folder `which` (`inbox` or `archive`, US7,
        /// #333) as the user knows it: its real path where the system says
        /// it (B-267); empty for none, and always in a build without AI.
        #[qinvokable]
        #[cxx_name = "receiptFolder"]
        fn receipt_folder(self: &AiSettings, which: &QString) -> QString;

        /// Keeps the folder the chooser returned as the receipt inbox's
        /// folder `which`. Returns an empty text when it is saved, or the
        /// code of why not: `folder.too-broad`, `folder.not-usable`,
        /// `settings.inbox-archive-nested` or `settings.not-written`.
        #[qinvokable]
        #[cxx_name = "setReceiptFolder"]
        fn set_receipt_folder(self: &AiSettings, which: &QString, folder: &QUrl) -> QString;

        /// Forgets the receipt inbox's folder `which`; its files stay.
        /// Returns whether that was saved.
        #[qinvokable]
        #[cxx_name = "removeReceiptFolder"]
        fn remove_receipt_folder(self: &AiSettings, which: &QString) -> bool;

        /// Whether the AI may prepare the kind of change whose settings key
        /// is `key` (`AllowNewRules` and so on, D-239): what the user chose,
        /// or the default if they never did. False for an unknown key, and
        /// always false in a build without AI.
        #[qinvokable]
        fn allows(self: &AiSettings, key: &QString) -> bool;

        /// Gives or takes away the permission `key`. Returns whether that
        /// was saved, and says so with `allowsChanged`.
        #[qinvokable]
        #[cxx_name = "setAllows"]
        fn set_allows(self: Pin<&mut AiSettings>, key: &QString, on: bool) -> bool;

        /// Whether the field of a transaction whose lock has the settings
        /// key `key` (`LockAmount` and so on, D-252) is locked against the
        /// AI: what the user chose, or the default if they never did. False
        /// for an unknown key, and always false in a build without AI.
        #[qinvokable]
        fn locked(self: &AiSettings, key: &QString) -> bool;

        /// Locks or unlocks the field `key`. Returns whether that was saved.
        #[qinvokable]
        #[cxx_name = "setLocked"]
        fn set_locked(self: &AiSettings, key: &QString, locked: bool) -> bool;

        /// Whether the built-in chat button `word` (`categories`, `month`,
        /// `rules`, `describe_chart`) is shown (US11.3, #1452, D-1013).
        /// Defaults to `true` when absent from `kassensturzrc`. Always
        /// `false` while AI is off (D-013) or in a build without AI (D-039).
        #[qinvokable]
        #[cxx_name = "builtinChatButton"]
        fn builtin_chat_button(self: &AiSettings, word: &QString) -> bool;

        /// Whether the example still has a row in Settings.
        #[qinvokable]
        #[cxx_name = "hasBuiltinChatButton"]
        fn has_builtin_chat_button(self: &AiSettings, word: &QString) -> bool;

        /// Removes the example from Settings and the conversation shortcuts.
        #[qinvokable]
        #[cxx_name = "removeBuiltinChatButton"]
        fn remove_builtin_chat_button(self: Pin<&mut AiSettings>, word: &QString) -> bool;

        /// Shows or hides the built-in chat button `word`. Returns whether
        /// that was saved, and emits `chatButtonsChanged`.
        #[qinvokable]
        #[cxx_name = "setBuiltinChatButton"]
        fn set_builtin_chat_button(self: Pin<&mut AiSettings>, word: &QString, shown: bool)
        -> bool;

        /// The user's custom chat quick-prompt buttons (US11.3, #1452,
        /// D-1013): a list of `{ id, label, prompt, enabled, insertOnly }`
        /// in display order. Empty while AI is off (D-013) or in a build
        /// without AI (D-039).
        #[qinvokable]
        #[cxx_name = "customChatButtons"]
        fn custom_chat_buttons(self: &AiSettings) -> QVariant;

        /// The validation limits for custom chat buttons:
        /// `{ maxCount, maxLabelChars, maxPromptChars }`.
        #[qinvokable]
        #[cxx_name = "chatButtonLimits"]
        fn chat_button_limits(self: &AiSettings) -> QVariant;

        /// Adds a custom chat quick-prompt button. Returns `{ ok: true, id }`
        /// on success or `{ ok: false, reason }` otherwise, and emits
        /// `chatButtonsChanged` when saved.
        #[qinvokable]
        #[cxx_name = "addCustomChatButton"]
        fn add_custom_chat_button(
            self: Pin<&mut AiSettings>,
            label: &QString,
            prompt: &QString,
            insert_only: bool,
        ) -> QVariant;

        /// Updates an existing custom chat quick-prompt button by `id`.
        /// Returns `{ ok: true, id }` or `{ ok: false, reason }`, and emits
        /// `chatButtonsChanged` when saved.
        #[qinvokable]
        #[cxx_name = "updateCustomChatButton"]
        fn update_custom_chat_button(
            self: Pin<&mut AiSettings>,
            id: &QString,
            label: &QString,
            prompt: &QString,
            enabled: bool,
            insert_only: bool,
        ) -> QVariant;

        /// Toggles whether custom chat button `id` is shown in the chat.
        /// Returns whether that was saved, and emits `chatButtonsChanged`.
        #[qinvokable]
        #[cxx_name = "setCustomChatButtonEnabled"]
        fn set_custom_chat_button_enabled(
            self: Pin<&mut AiSettings>,
            id: &QString,
            enabled: bool,
        ) -> bool;

        /// Moves custom chat button `id` up (`-1`) or down (`+1`). Returns
        /// whether the new order was saved, and emits `chatButtonsChanged`.
        #[qinvokable]
        #[cxx_name = "moveCustomChatButton"]
        fn move_custom_chat_button(self: Pin<&mut AiSettings>, id: &QString, delta: i32) -> bool;

        /// Removes custom chat button `id`. Returns whether that was saved,
        /// and emits `chatButtonsChanged`.
        #[qinvokable]
        #[cxx_name = "removeCustomChatButton"]
        fn remove_custom_chat_button(self: Pin<&mut AiSettings>, id: &QString) -> bool;

        /// The test ended: an object with `models` (a list of names),
        /// `modelOffered` (whether the saved model is one of them) and what
        /// the model can do: `functions` (`yes`, `no`, `no-model`,
        /// `no-consent` or `failed`, with the error object in
        /// `functionsFailure`), `contextTokens` (text, empty when the list
        /// doesn't say) and `contextSmall`; or an error object.
        #[qsignal]
        #[cxx_name = "testFinished"]
        fn test_finished(self: Pin<&mut AiSettings>, result: QVariant);

        /// A permission was saved: the chat panel shows the buttons it now
        /// allows without being closed and opened again (B-402).
        #[qsignal]
        #[cxx_name = "allowsChanged"]
        fn allows_changed(self: Pin<&mut AiSettings>);

        /// Built-in or custom chat buttons changed: the chat panel and
        /// settings view refresh immediately (US11.3, D-1013).
        #[qsignal]
        #[cxx_name = "chatButtonsChanged"]
        fn chat_buttons_changed(self: Pin<&mut AiSettings>);
    }

    impl cxx_qt::Initialize for AiSettings {}
}

/// The Rust side of [`qobject::AiSettings`].
#[derive(Default)]
pub struct AiSettingsRust {
    available: bool,
    fake: bool,
    testing: bool,
}

impl cxx_qt::Initialize for qobject::AiSettings {
    fn initialize(mut self: Pin<&mut Self>) {
        let mut state = self.as_mut().rust_mut();
        state.available = cfg!(feature = "ai");
        state.fake = is_fake();
    }
}

#[cfg(feature = "ai")]
fn is_fake() -> bool {
    crate::ai_settings::fake_model()
}

#[cfg(not(feature = "ai"))]
fn is_fake() -> bool {
    false
}

/// The most model names handed to the screen; a provider can list hundreds.
#[cfg(feature = "ai")]
const MAX_MODELS: usize = 100;

/// The calls of the screens in a build without AI: all answer `ai.off`.
#[cfg(not(feature = "ai"))]
mod engine {
    use super::*;

    fn off() -> QVariant {
        error_object(&ErrorText::plain("ai.off"))
    }

    pub(super) fn load() -> QVariant {
        off()
    }

    pub(super) fn check(_address: &str, _allow_unencrypted: bool) -> QVariant {
        off()
    }

    pub(super) fn with_scheme(address: &str) -> String {
        address.trim().to_owned()
    }

    pub(super) fn save(
        _address: &str,
        _model: &str,
        _key_use: &str,
        _key: &str,
        _allow_unencrypted: bool,
    ) -> QVariant {
        off()
    }

    pub(super) fn forget_key() -> QVariant {
        off()
    }

    pub(super) fn statement() -> QVariant {
        off()
    }

    pub(super) fn sample(_phrase: &str) -> QVariant {
        off()
    }

    pub(super) fn give_consent() -> bool {
        false
    }

    pub(super) fn withdraw_consent() -> bool {
        false
    }

    pub(super) fn set_review_off(_off: bool) -> bool {
        false
    }

    pub(super) fn capability_request() -> String {
        String::new()
    }

    /// Reports `ai.off` at once; there is nothing to wait for.
    pub(super) fn test(qobject: Pin<&mut qobject::AiSettings>, _key: &str) {
        qobject.test_finished(off());
    }
}

#[cfg(feature = "ai")]
mod engine {
    use kassensturz_ai::{
        AiError, KeyUse, Network, Place, ProviderKeys, SCRIPTED_ADDRESS, SCRIPTED_MODEL,
    };
    use kassensturz_core::{Date, Report};
    use kassensturz_platform::Secret;

    use super::*;
    use crate::ai_settings::{
        self, Capability, Consent, Found, Functions, Saved, Store, with_keys,
    };
    use crate::format::Locale;
    use crate::number_format::app_locale;

    /// An AI error as the screens get it: its code, and its parameters
    /// (the status of a provider's error) as text.
    pub(super) fn ai_error(error: &AiError) -> ErrorText {
        let report = error.report();
        ErrorText {
            code: report.code,
            params: report
                .params
                .iter()
                .map(|(name, param)| {
                    let text = match param {
                        kassensturz_core::ErrorParam::Number(number) => number.to_string(),
                        kassensturz_core::ErrorParam::Text(text) => text.clone(),
                        other => crate::errors::param_without_book(other),
                    };
                    (*name, text)
                })
                .collect(),
        }
    }

    pub(super) fn place_word(place: Place) -> &'static str {
        match place {
            Place::ThisComputer => "this",
            Place::AnotherComputer => "other",
        }
    }

    pub(super) fn network_word(network: Network) -> &'static str {
        match network {
            Network::ThisComputer => "this",
            Network::Home => "home",
            Network::Internet => "internet",
        }
    }

    pub(super) fn load() -> QVariant {
        load_in(&Store::user(), ai_settings::fake_model())
    }

    pub(super) fn with_scheme(address: &str) -> String {
        kassensturz_ai::ProviderAddress::with_scheme(address)
    }

    pub(super) fn check(address: &str, allow_unencrypted: bool) -> QVariant {
        match Store::check_address(address, allow_unencrypted) {
            Ok(checked) => map([
                ("place", text(place_word(checked.place))),
                ("network", text(network_word(checked.network))),
                ("unencrypted", QVariant::from(&checked.unencrypted)),
            ]),
            Err(error) => error_object(&ai_error(&error)),
        }
    }

    pub(super) fn save(
        address: &str,
        model: &str,
        key_use: &str,
        key: &str,
        allow_unencrypted: bool,
    ) -> QVariant {
        with_keys(|keys| {
            save_in(
                &Store::user(),
                keys,
                Typed {
                    address,
                    model,
                    key_use,
                    allow_unencrypted,
                },
                key,
            )
        })
    }

    /// The provider's settings as the user typed them, to save.
    pub(super) struct Typed<'a> {
        pub(super) address: &'a str,
        pub(super) model: &'a str,
        pub(super) key_use: &'a str,
        pub(super) allow_unencrypted: bool,
    }

    pub(super) fn forget_key() -> QVariant {
        with_keys(|keys| forget_key_in(&Store::user(), keys))
    }

    pub(super) fn give_consent() -> bool {
        let store = Store::user();
        let (given, seal_error) = store.give_consent_noting(app_locale().today());
        if given {
            crate::note!(ConsentGiven);
            // Why it holds only until KassenSturz closes, if it does: the
            // keychain's code, or none when secrets are saved nowhere
            // (B-324).
            if let Some(error) = seal_error {
                crate::note!(ConsentUntilClose, None, Some(error.report().code));
            } else if store.form().consent_until_close {
                crate::note!(ConsentUntilClose);
            }
        }
        given
    }

    pub(super) fn withdraw_consent() -> bool {
        let withdrawn = Store::user().withdraw_consent();
        if withdrawn {
            crate::note!(ConsentTakenBack);
        }
        withdrawn
    }

    pub(super) fn set_review_off(off: bool) -> bool {
        let saved = Store::user().set_review_off(off);
        if saved {
            if off {
                crate::note!(RequestReviewOff);
            } else {
                crate::note!(RequestReviewOn);
            }
        }
        saved
    }

    pub(super) fn statement() -> QVariant {
        list(ai_settings::statement_words().into_iter().map(text))
    }

    pub(super) fn sample(phrase: &str) -> QVariant {
        sample_in(&Store::user(), phrase, app_locale().today())
    }

    pub(super) fn capability_request() -> String {
        Store::user().capability_request()
    }

    /// The `functions` state of a kept result.
    fn kept_state(capability: &Capability) -> &'static str {
        match capability.functions {
            Some(true) => "yes",
            Some(false) => "no",
            None => "",
        }
    }

    /// What a test found about the model, as the fields the screen reads,
    /// the same for a fresh test and for the kept result: `functions` (the
    /// state, empty when not known), `contextTokens` (text) and
    /// `contextSmall`.
    pub(super) fn capability_fields(
        capability: &Capability,
        functions: &str,
    ) -> Vec<(&'static str, QVariant)> {
        vec![
            ("functions", text(functions)),
            (
                "contextTokens",
                text(
                    &capability
                        .context_tokens
                        .map(|tokens| tokens.to_string())
                        .unwrap_or_default(),
                ),
            ),
            ("contextSmall", QVariant::from(&capability.context_small())),
        ]
    }

    /// What the form shows, as an object. `fake` is whether the fake model
    /// is on, which adds the address and model its button fills in.
    pub(super) fn load_in(store: &Store, fake: bool) -> QVariant {
        let form = store.form();
        let (consent, day) = match &form.consent {
            Consent::NotNeeded => ("notNeeded", String::new()),
            Consent::Missing => ("missing", String::new()),
            Consent::Given(day) => ("given", app_locale().short_date(*day)),
        };
        let (test_address, test_model) = if fake {
            (SCRIPTED_ADDRESS, SCRIPTED_MODEL)
        } else {
            ("", "")
        };
        map([
            ("testAddress", text(test_address)),
            ("testModel", text(test_model)),
            ("address", text(&form.address)),
            ("model", text(&form.model)),
            ("keyUse", text(form.key_use.as_word())),
            ("place", text(form.place.map_or("", place_word))),
            ("network", text(form.network.map_or("", network_word))),
            ("allowUnencrypted", QVariant::from(&form.allow_unencrypted)),
            ("unencrypted", QVariant::from(&form.unencrypted)),
            (
                "addressError",
                text(form.address_error.as_ref().map_or("", |e| e.report().code)),
            ),
            ("consent", text(consent)),
            ("consentDay", text(&day)),
            // A consent that counts only until KassenSturz closes, and the
            // day of one in the file that can't be confirmed (B-324).
            (
                "consentUntilClose",
                QVariant::from(&form.consent_until_close),
            ),
            // Whether each request to this provider is no longer shown
            // before it goes (D-935).
            ("reviewOff", QVariant::from(&form.review_off)),
            (
                "consentKeychainUnreadable",
                QVariant::from(&form.consent_keychain_unreadable),
            ),
            (
                "consentUnconfirmedDay",
                text(
                    &form
                        .consent_unconfirmed
                        .map_or_else(String::new, |day| app_locale().short_date(day)),
                ),
            ),
            // What the last test found for this address and model, empty
            // when there is none (D-294).
            (
                "capability",
                form.capability.map_or_else(
                    || map(std::iter::empty()),
                    |c| map(capability_fields(&c, kept_state(&c))),
                ),
            ),
        ])
    }

    pub(super) fn save_in(
        store: &Store,
        keys: &mut ProviderKeys,
        typed: Typed<'_>,
        key: &str,
    ) -> QVariant {
        let key = (!key.is_empty()).then(|| Secret::new(key.to_owned()));
        match store.save_with(
            keys,
            typed.address,
            typed.model,
            KeyUse::from_word(typed.key_use),
            typed.allow_unencrypted,
            key,
        ) {
            Saved::Refused {
                error,
                unencrypted_off,
            } => {
                let error = ai_error(&error);
                crate::note!(ProviderRefused, None, Some(error.code));
                map([
                    ("saved", QVariant::from(&false)),
                    // The saved opt-in to plain http:// was turned off, so
                    // the page reads the form again (R2-4).
                    ("unencryptedOff", QVariant::from(&unencrypted_off)),
                ]
                .into_iter()
                .chain(error_fields(&error)))
            }
            Saved::NotWritten => map([("saved", QVariant::from(&false))]),
            Saved::Written {
                place,
                consent_needed,
                key_error,
            } => {
                crate::note!(ProviderSaved);
                map([
                    ("saved", QVariant::from(&true)),
                    ("place", text(place_word(place))),
                    ("consentNeeded", QVariant::from(&consent_needed)),
                    (
                        "keyError",
                        text(key_error.as_ref().map_or("", |e| e.report().code)),
                    ),
                ])
            }
        }
    }

    fn error_fields(error: &ErrorText) -> Vec<(&'static str, QVariant)> {
        std::iter::once(("code", text(error.code)))
            .chain(
                error
                    .params
                    .iter()
                    .map(|(name, value)| (*name, text(value))),
            )
            .collect()
    }

    pub(super) fn forget_key_in(store: &Store, keys: &mut ProviderKeys) -> QVariant {
        match store.forget_key(keys) {
            Ok(()) => map([("ok", QVariant::from(&true))]),
            Err(error) => error_object(&ai_error(&error)),
        }
    }

    pub(super) fn sample_in(store: &Store, phrase: &str, today: Date) -> QVariant {
        match store.sample(phrase, today) {
            Ok((request, replaced)) => map([
                ("text", text(&request)),
                ("replaced", text(&replaced.to_string())),
            ]),
            Err(error) => error_object(&ai_error(&error)),
        }
    }

    /// What a test found, as an object: the models (at most
    /// [`MAX_MODELS`], sorted), whether `model` is one of them and what the
    /// model can do, or the error.
    pub(super) fn test_object(result: Result<Found, AiError>, model: &str) -> QVariant {
        match result {
            Ok(found) => {
                let mut models = found.models.clone();
                let offered = models.iter().any(|name| name == model);
                models.sort();
                let (state, failure) = match &found.functions {
                    Functions::Yes => ("yes", None),
                    Functions::No => ("no", None),
                    Functions::NoModel => ("no-model", None),
                    Functions::NoConsent => ("no-consent", None),
                    Functions::Failed(error) => ("failed", Some(error_object(&ai_error(error)))),
                };
                let capability = Capability {
                    functions: match found.functions {
                        Functions::Yes => Some(true),
                        Functions::No => Some(false),
                        _ => None,
                    },
                    context_tokens: found.context_tokens,
                };
                let mut fields = vec![
                    (
                        "models",
                        list(models.iter().take(MAX_MODELS).map(|name| text(name))),
                    ),
                    ("modelOffered", QVariant::from(&offered)),
                ];
                fields.extend(capability_fields(&capability, state));
                if let Some(failure) = failure {
                    fields.push(("functionsFailure", failure));
                }
                map(fields)
            }
            Err(error) => error_object(&ai_error(&error)),
        }
    }

    /// Starts the test on a thread of its own, since a provider can take
    /// seconds to answer; its answer is queued back to the window thread.
    pub(super) fn test(mut qobject: Pin<&mut qobject::AiSettings>, typed: &str) {
        qobject.as_mut().rust_mut().testing = true;
        qobject.as_mut().testing_changed();
        let thread = qobject.qt_thread();
        let typed = (!typed.is_empty()).then(|| Secret::new(typed.to_owned()));
        std::thread::spawn(move || {
            let store = Store::user();
            // The key is looked up under the lock, the provider is asked
            // without it, so saving elsewhere never waits for a provider.
            let result = with_keys(|keys| store.key_for(keys, typed))
                .and_then(|key| store.test_connection(key, ai_settings::demo_model()));
            let model = store
                .config()
                .read()
                .provider()
                .map(|provider| provider.model.clone())
                .unwrap_or_default();
            match &result {
                Ok(_) => crate::note!(ModelsListed),
                Err(error) => crate::note!(ModelsFailed, None, Some(ai_error(error).code)),
            }
            let answer = test_object(result, &model);
            // A window that is closing has no one left to tell.
            let _ = thread.queue(move |mut qobject| {
                qobject.as_mut().rust_mut().testing = false;
                qobject.as_mut().testing_changed();
                qobject.test_finished(answer);
            });
        });
    }
}

impl qobject::AiSettings {
    fn load(&self) -> QVariant {
        engine::load()
    }

    fn check(&self, address: &QString, allow_unencrypted: bool) -> QVariant {
        engine::check(&address.to_string(), allow_unencrypted)
    }

    fn with_scheme(&self, address: &QString) -> QString {
        QString::from(&engine::with_scheme(&address.to_string()))
    }

    fn save(
        &self,
        address: &QString,
        model: &QString,
        key_use: &QString,
        key: &QString,
        allow_unencrypted: bool,
    ) -> QVariant {
        engine::save(
            &address.to_string(),
            &model.to_string(),
            &key_use.to_string(),
            &key.to_string(),
            allow_unencrypted,
        )
    }

    fn forget_key(&self) -> QVariant {
        engine::forget_key()
    }

    fn statement(&self) -> QVariant {
        engine::statement()
    }

    fn sample(&self, phrase: &QString) -> QVariant {
        engine::sample(&phrase.to_string())
    }

    fn give_consent(&self) -> bool {
        engine::give_consent()
    }

    fn withdraw_consent(&self) -> bool {
        engine::withdraw_consent()
    }

    fn set_review_off(&self, off: bool) -> bool {
        engine::set_review_off(off)
    }

    fn capability_request(&self) -> QString {
        QString::from(engine::capability_request())
    }

    fn test_connection(self: Pin<&mut Self>, key: &QString) {
        if self.testing {
            return;
        }
        engine::test(self, &key.to_string());
    }

    fn write_tools(&self) -> bool {
        write_tools_in(&crate::settings::Settings::user())
    }

    fn set_write_tools(&self, on: bool) -> bool {
        keep_write_tools(&crate::settings::Settings::user(), on)
    }

    fn write_tools_problem(&self) -> QString {
        QString::from(request_folder_problem(default_request_folder()))
    }

    fn notes(&self) -> QString {
        QString::from(notes_in(&crate::settings::Settings::user()).as_str())
    }

    fn set_notes(&self, text: &QString) -> bool {
        keep_notes(&crate::settings::Settings::user(), &text.to_string())
    }

    fn add_note(&self, line: &QString) -> QString {
        QString::from(add_note_in(
            &crate::settings::Settings::user(),
            &line.to_string(),
        ))
    }

    fn notes_limit(&self) -> i32 {
        notes_limit()
    }

    fn bill_folder(&self) -> QString {
        QString::from(bill_folder_in(&crate::settings::Settings::user()).as_str())
    }

    fn set_bill_folder(&self, folder: &QUrl) -> QString {
        let code = choose_and_keep_bill_folder(
            &crate::settings::Settings::user(),
            crate::book_session::local_path(folder).as_deref(),
            &own_folders(),
        );
        QString::from(code)
    }

    fn remove_bill_folder(&self) -> bool {
        forget_bill_folder(&crate::settings::Settings::user())
    }

    fn receipt_folder(&self, which: &QString) -> QString {
        QString::from(
            receipt_folder_in(&crate::settings::Settings::user(), &which.to_string()).as_str(),
        )
    }

    fn set_receipt_folder(&self, which: &QString, folder: &QUrl) -> QString {
        let code = match crate::book_session::local_path(folder) {
            None => "folder.not-usable",
            Some(path) => match crate::platform::choose_folder(&path, false) {
                Err(refused) => refused.code(),
                Ok(grant) => keep_receipt_folder(
                    &crate::settings::Settings::user(),
                    &which.to_string(),
                    &grant,
                    &own_folders(),
                ),
            },
        };
        QString::from(code)
    }

    fn remove_receipt_folder(&self, which: &QString) -> bool {
        forget_receipt_folder(&crate::settings::Settings::user(), &which.to_string())
    }

    fn slow_answer(&self) -> QString {
        QString::from(slow_answer_in(&crate::settings::Settings::user()))
    }

    fn set_slow_answer(&self, word: &QString) -> bool {
        keep_slow_answer(&crate::settings::Settings::user(), &word.to_string())
    }

    fn service_kind(&self) -> QString {
        QString::from(service_kind_in(&crate::settings::Settings::user()))
    }

    fn service_kinds(&self) -> QVariant {
        service_kinds_object(&available_service_kinds())
    }

    fn set_service_kind(&self, id: &QString) -> bool {
        keep_service_kind(
            &crate::settings::Settings::user(),
            &id.to_string(),
            &available_service_kinds(),
        )
    }

    fn notice(&self, word: &QString) -> bool {
        notice_in(&crate::settings::Settings::user(), &word.to_string())
    }

    fn set_notice(&self, word: &QString, shown: bool) -> bool {
        keep_notice(&crate::settings::Settings::user(), &word.to_string(), shown)
    }

    fn allows(&self, key: &QString) -> bool {
        allows_in(&crate::settings::Settings::user(), &key.to_string())
    }

    fn set_allows(self: Pin<&mut Self>, key: &QString, on: bool) -> bool {
        let saved = keep_allows(&crate::settings::Settings::user(), &key.to_string(), on);
        if saved {
            self.allows_changed();
        }
        saved
    }

    fn locked(&self, key: &QString) -> bool {
        locked_in(&crate::settings::Settings::user(), &key.to_string())
    }

    fn set_locked(&self, key: &QString, locked: bool) -> bool {
        keep_locked(&crate::settings::Settings::user(), &key.to_string(), locked)
    }

    fn builtin_chat_button(&self, word: &QString) -> bool {
        builtin_chat_button_in(&crate::settings::Settings::user(), &word.to_string())
    }

    fn has_builtin_chat_button(&self, word: &QString) -> bool {
        #[cfg(feature = "ai")]
        {
            crate::ai_chat_buttons::has_builtin_button(
                &crate::settings::Settings::user(),
                &word.to_string(),
            )
        }
        #[cfg(not(feature = "ai"))]
        {
            let _ = word;
            false
        }
    }

    fn remove_builtin_chat_button(self: Pin<&mut Self>, word: &QString) -> bool {
        #[cfg(feature = "ai")]
        {
            let saved =
                crate::ai_settings::Store::user().remove_builtin_chat_button(&word.to_string());
            if saved {
                self.chat_buttons_changed();
            }
            saved
        }
        #[cfg(not(feature = "ai"))]
        {
            let _ = word;
            false
        }
    }

    fn set_builtin_chat_button(self: Pin<&mut Self>, word: &QString, shown: bool) -> bool {
        let saved =
            keep_builtin_chat_button(&crate::settings::Settings::user(), &word.to_string(), shown);
        if saved {
            self.chat_buttons_changed();
        }
        saved
    }

    fn custom_chat_buttons(&self) -> QVariant {
        custom_chat_buttons_object(&crate::settings::Settings::user())
    }

    fn chat_button_limits(&self) -> QVariant {
        chat_button_limits_object()
    }

    fn add_custom_chat_button(
        self: Pin<&mut Self>,
        label: &QString,
        prompt: &QString,
        insert_only: bool,
    ) -> QVariant {
        let (saved, result) = add_custom_chat_button_object(
            &crate::settings::Settings::user(),
            &label.to_string(),
            &prompt.to_string(),
            insert_only,
        );
        if saved {
            self.chat_buttons_changed();
        }
        result
    }

    fn update_custom_chat_button(
        self: Pin<&mut Self>,
        id: &QString,
        label: &QString,
        prompt: &QString,
        enabled: bool,
        insert_only: bool,
    ) -> QVariant {
        let (saved, result) = update_custom_chat_button_object(
            &crate::settings::Settings::user(),
            &id.to_string(),
            &label.to_string(),
            &prompt.to_string(),
            enabled,
            insert_only,
        );
        if saved {
            self.chat_buttons_changed();
        }
        result
    }

    fn set_custom_chat_button_enabled(self: Pin<&mut Self>, id: &QString, enabled: bool) -> bool {
        let saved = keep_custom_chat_button_enabled(
            &crate::settings::Settings::user(),
            &id.to_string(),
            enabled,
        );
        if saved {
            self.chat_buttons_changed();
        }
        saved
    }

    fn move_custom_chat_button(self: Pin<&mut Self>, id: &QString, delta: i32) -> bool {
        let saved =
            reorder_custom_chat_button(&crate::settings::Settings::user(), &id.to_string(), delta);
        if saved {
            self.chat_buttons_changed();
        }
        saved
    }

    fn remove_custom_chat_button(self: Pin<&mut Self>, id: &QString) -> bool {
        let saved = delete_custom_chat_button(&crate::settings::Settings::user(), &id.to_string());
        if saved {
            self.chat_buttons_changed();
        }
        saved
    }
}

#[cfg(feature = "ai")]
fn builtin_chat_button_in(settings: &crate::settings::Settings, word: &str) -> bool {
    crate::ai_chat_buttons::builtin_chat_button_in(settings, word)
}

#[cfg(not(feature = "ai"))]
fn builtin_chat_button_in(_settings: &crate::settings::Settings, _word: &str) -> bool {
    false
}

#[cfg(feature = "ai")]
fn keep_builtin_chat_button(settings: &crate::settings::Settings, word: &str, shown: bool) -> bool {
    crate::ai_chat_buttons::set_builtin_chat_button_in(settings, word, shown)
}

#[cfg(not(feature = "ai"))]
fn keep_builtin_chat_button(
    _settings: &crate::settings::Settings,
    _word: &str,
    _shown: bool,
) -> bool {
    false
}

#[cfg(feature = "ai")]
fn custom_chat_buttons_object(settings: &crate::settings::Settings) -> QVariant {
    let buttons = crate::ai_chat_buttons::custom_chat_buttons_in(settings);
    list(buttons.iter().map(|button| {
        map([
            ("id", text(&button.id)),
            ("label", text(&button.label)),
            ("prompt", text(&button.prompt)),
            ("enabled", QVariant::from(&button.enabled)),
            ("insertOnly", QVariant::from(&button.insert_only)),
        ])
    }))
}

#[cfg(not(feature = "ai"))]
fn custom_chat_buttons_object(_settings: &crate::settings::Settings) -> QVariant {
    list(std::iter::empty())
}

#[cfg(feature = "ai")]
fn chat_button_limits_object() -> QVariant {
    use kassensturz_core::ai_switch::{
        MAX_CHAT_BUTTON_LABEL_CHARS, MAX_CHAT_BUTTON_PROMPT_CHARS, MAX_CUSTOM_CHAT_BUTTONS,
    };
    map([
        (
            "maxCount",
            QVariant::from(&i32::try_from(MAX_CUSTOM_CHAT_BUTTONS).unwrap_or(i32::MAX)),
        ),
        (
            "maxLabelChars",
            QVariant::from(&i32::try_from(MAX_CHAT_BUTTON_LABEL_CHARS).unwrap_or(i32::MAX)),
        ),
        (
            "maxPromptChars",
            QVariant::from(&i32::try_from(MAX_CHAT_BUTTON_PROMPT_CHARS).unwrap_or(i32::MAX)),
        ),
    ])
}

#[cfg(not(feature = "ai"))]
fn chat_button_limits_object() -> QVariant {
    map([
        ("maxCount", QVariant::from(&0i32)),
        ("maxLabelChars", QVariant::from(&0i32)),
        ("maxPromptChars", QVariant::from(&0i32)),
    ])
}

#[cfg(feature = "ai")]
fn save_button_result_object(result: crate::ai_chat_buttons::SaveButtonResult) -> (bool, QVariant) {
    match result {
        crate::ai_chat_buttons::SaveButtonResult::Saved(id) => (
            true,
            map([("ok", QVariant::from(&true)), ("id", text(&id))]),
        ),
        crate::ai_chat_buttons::SaveButtonResult::Failed(reason) => (
            false,
            map([("ok", QVariant::from(&false)), ("reason", text(reason))]),
        ),
    }
}

#[cfg(feature = "ai")]
fn add_custom_chat_button_object(
    settings: &crate::settings::Settings,
    label: &str,
    prompt: &str,
    insert_only: bool,
) -> (bool, QVariant) {
    save_button_result_object(crate::ai_chat_buttons::add_custom_chat_button_in(
        settings,
        label,
        prompt,
        insert_only,
    ))
}

#[cfg(not(feature = "ai"))]
fn add_custom_chat_button_object(
    _settings: &crate::settings::Settings,
    _label: &str,
    _prompt: &str,
    _insert_only: bool,
) -> (bool, QVariant) {
    (
        false,
        map([("ok", QVariant::from(&false)), ("reason", text("ai-off"))]),
    )
}

#[cfg(feature = "ai")]
fn update_custom_chat_button_object(
    settings: &crate::settings::Settings,
    id: &str,
    label: &str,
    prompt: &str,
    enabled: bool,
    insert_only: bool,
) -> (bool, QVariant) {
    save_button_result_object(crate::ai_chat_buttons::update_custom_chat_button_in(
        settings,
        id,
        label,
        prompt,
        enabled,
        insert_only,
    ))
}

#[cfg(not(feature = "ai"))]
fn update_custom_chat_button_object(
    _settings: &crate::settings::Settings,
    _id: &str,
    _label: &str,
    _prompt: &str,
    _enabled: bool,
    _insert_only: bool,
) -> (bool, QVariant) {
    (
        false,
        map([("ok", QVariant::from(&false)), ("reason", text("ai-off"))]),
    )
}

#[cfg(feature = "ai")]
fn keep_custom_chat_button_enabled(
    settings: &crate::settings::Settings,
    id: &str,
    enabled: bool,
) -> bool {
    crate::ai_chat_buttons::set_custom_chat_button_enabled_in(settings, id, enabled)
}

#[cfg(not(feature = "ai"))]
fn keep_custom_chat_button_enabled(
    _settings: &crate::settings::Settings,
    _id: &str,
    _enabled: bool,
) -> bool {
    false
}

#[cfg(feature = "ai")]
fn reorder_custom_chat_button(settings: &crate::settings::Settings, id: &str, delta: i32) -> bool {
    crate::ai_chat_buttons::move_custom_chat_button_in(settings, id, delta)
}

#[cfg(not(feature = "ai"))]
fn reorder_custom_chat_button(
    _settings: &crate::settings::Settings,
    _id: &str,
    _delta: i32,
) -> bool {
    false
}

#[cfg(feature = "ai")]
fn delete_custom_chat_button(settings: &crate::settings::Settings, id: &str) -> bool {
    crate::ai_chat_buttons::remove_custom_chat_button_in(settings, id)
}

#[cfg(not(feature = "ai"))]
fn delete_custom_chat_button(_settings: &crate::settings::Settings, _id: &str) -> bool {
    false
}

/// Whether `settings` lock the field with the settings key `key`: what the
/// user chose, else its default (D-252). A value that is not exactly `false`
/// counts as locked, as the readers of the file count it. An unknown key and
/// a build without AI give false.
#[cfg(feature = "ai")]
fn locked_in(settings: &crate::settings::Settings, key: &str) -> bool {
    use kassensturz_core::ai_switch::{Field, GROUP};
    let Some(field) = Field::ALL.into_iter().find(|f| f.key() == key) else {
        return false;
    };
    match settings.text(GROUP, key).as_str() {
        "" => field.locked_by_default(),
        value => value != "false",
    }
}

#[cfg(not(feature = "ai"))]
fn locked_in(_settings: &crate::settings::Settings, _key: &str) -> bool {
    false
}

/// Keeps the lock `key` in `settings`. Returns whether that was saved; an
/// unknown key is not.
#[cfg(feature = "ai")]
fn keep_locked(settings: &crate::settings::Settings, key: &str, locked: bool) -> bool {
    use kassensturz_core::ai_switch::{Field, GROUP};
    Field::ALL.into_iter().any(|f| f.key() == key)
        && settings.set_text(GROUP, key, if locked { "true" } else { "false" })
}

#[cfg(not(feature = "ai"))]
fn keep_locked(_settings: &crate::settings::Settings, _key: &str, _locked: bool) -> bool {
    false
}

/// Whether `settings` give the permission with the settings key `key`: what
/// the user chose, else its default, and for a Read cell also what a change
/// or a deletion in its row gives (D-239, D-252). An unknown key and a build
/// without AI give false. Whether AI itself is on is the other switch: the
/// chat and the MCP server read both.
#[cfg(feature = "ai")]
fn allows_in(settings: &crate::settings::Settings, key: &str) -> bool {
    use kassensturz_core::ai_switch::{GROUP, ON, Permission};
    let Some(permission) = Permission::ALL.into_iter().find(|p| p.key() == key) else {
        return false;
    };
    let chosen = |permission: Permission| match settings.text(GROUP, permission.key()).as_str() {
        "" => permission.on_by_default(),
        value => value == ON,
    };
    // A change or a deletion also gives the reading of its row (D-252).
    chosen(permission)
        || (permission.is_read()
            && Permission::ALL.into_iter().any(|other| {
                other.needs_read() && other.row() == permission.row() && chosen(other)
            }))
}

#[cfg(not(feature = "ai"))]
fn allows_in(_settings: &crate::settings::Settings, _key: &str) -> bool {
    false
}

/// Keeps the permission `key` in `settings`. Returns whether that was
/// saved; an unknown key is not.
#[cfg(feature = "ai")]
fn keep_allows(settings: &crate::settings::Settings, key: &str, on: bool) -> bool {
    use kassensturz_core::ai_switch::{GROUP, ON, Permission};
    Permission::ALL.into_iter().any(|p| p.key() == key)
        && settings.set_text(GROUP, key, if on { ON } else { "false" })
}

#[cfg(not(feature = "ai"))]
fn keep_allows(_settings: &crate::settings::Settings, _key: &str, _on: bool) -> bool {
    false
}

/// The ID of the chosen AI provider plugin, empty for OpenAI-compatible
/// (D-928); empty in a build without AI.
#[cfg(feature = "ai")]
fn service_kind_in(settings: &crate::settings::Settings) -> String {
    crate::ai_provider_plugins::chosen(settings).unwrap_or_default()
}

#[cfg(not(feature = "ai"))]
fn service_kind_in(_settings: &crate::settings::Settings) -> String {
    String::new()
}

/// The usable AI provider plugins as `(id, name)`, only while AI is on: an
/// AI plugin is never loaded while it is off (D-013).
#[cfg(feature = "ai")]
fn available_service_kinds() -> Vec<(String, String)> {
    let on = kassensturz_ai::ConfigFile::user().read().enabled();
    match crate::plugins::folder() {
        Some(folder) if on => crate::ai_provider_plugins::available(&folder),
        _ => Vec::new(),
    }
}

#[cfg(not(feature = "ai"))]
fn available_service_kinds() -> Vec<(String, String)> {
    Vec::new()
}

/// The AI provider plugins for QML: each `{ id, name }`.
fn service_kinds_object(kinds: &[(String, String)]) -> QVariant {
    crate::variant::list(kinds.iter().map(|(id, name)| {
        crate::variant::map([
            ("id", crate::variant::text(id)),
            ("name", crate::variant::text(name)),
        ])
    }))
}

/// Keeps the kind of service `id` (empty for OpenAI-compatible) if it is
/// one of `kinds`. Returns whether that was saved.
#[cfg(feature = "ai")]
fn keep_service_kind(
    settings: &crate::settings::Settings,
    id: &str,
    kinds: &[(String, String)],
) -> bool {
    if id.is_empty() {
        return crate::ai_provider_plugins::choose(settings, None);
    }
    kinds.iter().any(|(known, _)| known == id)
        && crate::ai_provider_plugins::choose(settings, Some(id))
}

#[cfg(not(feature = "ai"))]
fn keep_service_kind(
    _settings: &crate::settings::Settings,
    _id: &str,
    _kinds: &[(String, String)],
) -> bool {
    false
}

/// What the user chose for slow answers, as the word the settings file and
/// the screens use (D-246); `timeout` in a build without AI.
#[cfg(feature = "ai")]
fn slow_answer_in(settings: &crate::settings::Settings) -> &'static str {
    use kassensturz_ai::{SLOW_ANSWER_KEY, SlowAnswer};
    SlowAnswer::from_word(&settings.text(kassensturz_core::ai_switch::GROUP, SLOW_ANSWER_KEY))
        .as_word()
}

#[cfg(not(feature = "ai"))]
fn slow_answer_in(_settings: &crate::settings::Settings) -> &'static str {
    "timeout"
}

/// Keeps the choice for slow answers. Returns whether that was saved.
#[cfg(feature = "ai")]
fn keep_slow_answer(settings: &crate::settings::Settings, word: &str) -> bool {
    use kassensturz_ai::{SLOW_ANSWER_KEY, SlowAnswer};
    let choice = SlowAnswer::from_word(word);
    choice.as_word() == word
        && settings.set_text(
            kassensturz_core::ai_switch::GROUP,
            SLOW_ANSWER_KEY,
            choice.as_word(),
        )
}

#[cfg(not(feature = "ai"))]
fn keep_slow_answer(_settings: &crate::settings::Settings, _word: &str) -> bool {
    false
}

/// The notices of the chat that only inform and that the user may switch
/// off (D-324), by the word the screens use and the key it is kept under.
/// Warnings about numbers the AI made up and every error are not here: they
/// protect the user and are always shown.
#[cfg(feature = "ai")]
const NOTICES: [(&str, &str); 3] = [
    ("overview", "NoticeOverview"),
    ("cut", "NoticeCut"),
    ("context", "NoticeContext"),
];

/// Whether `settings` show the notice `word`: on unless the user chose
/// `false`, and for an unknown word, so that nothing is hidden by mistake.
#[cfg(feature = "ai")]
fn notice_in(settings: &crate::settings::Settings, word: &str) -> bool {
    NOTICES
        .iter()
        .find(|(name, _)| *name == word)
        .is_none_or(|(_, key)| settings.text(kassensturz_core::ai_switch::GROUP, key) != "false")
}

#[cfg(not(feature = "ai"))]
fn notice_in(_settings: &crate::settings::Settings, _word: &str) -> bool {
    false
}

/// Keeps whether the notice `word` is shown. Returns whether that was
/// saved; an unknown word is not.
#[cfg(feature = "ai")]
fn keep_notice(settings: &crate::settings::Settings, word: &str, shown: bool) -> bool {
    NOTICES
        .iter()
        .find(|(name, _)| *name == word)
        .is_some_and(|(_, key)| {
            settings.set_text(
                kassensturz_core::ai_switch::GROUP,
                key,
                if shown { "true" } else { "false" },
            )
        })
}

#[cfg(not(feature = "ai"))]
fn keep_notice(_settings: &crate::settings::Settings, _word: &str, _shown: bool) -> bool {
    false
}

/// Whether `settings` turn the MCP write tools on; always false in a build
/// without AI. AI itself is the other switch (D-013): the MCP server and
/// the window read both.
#[cfg(feature = "ai")]
fn write_tools_in(settings: &crate::settings::Settings) -> bool {
    use kassensturz_core::ai_switch::{GROUP, ON, WRITE_TOOLS_KEY};
    settings.text(GROUP, WRITE_TOOLS_KEY) == ON
}

#[cfg(not(feature = "ai"))]
fn write_tools_in(_settings: &crate::settings::Settings) -> bool {
    false
}

/// Keeps the write tools' toggle in `settings`. Returns whether that was
/// saved.
#[cfg(feature = "ai")]
fn keep_write_tools(settings: &crate::settings::Settings, on: bool) -> bool {
    use kassensturz_core::ai_switch::{GROUP, ON, WRITE_TOOLS_KEY};
    settings.set_text(GROUP, WRITE_TOOLS_KEY, if on { ON } else { "false" })
}

#[cfg(not(feature = "ai"))]
fn keep_write_tools(_settings: &crate::settings::Settings, _on: bool) -> bool {
    false
}

/// The request folder's place on this computer, `None` where there is none
/// (B-377).
#[cfg(feature = "ai")]
fn default_request_folder() -> Option<std::path::PathBuf> {
    kassensturz_ai_tools::requests::RequestFolder::default_place()
}

#[cfg(not(feature = "ai"))]
fn default_request_folder() -> Option<std::path::PathBuf> {
    None
}

/// Why the request folder at `place` can't carry the AI tools' changes:
/// `none` without a place, `unusable` when it can't be opened, empty when
/// it can (B-377). The same open the window's inbox makes.
#[cfg(feature = "ai")]
fn request_folder_problem(place: Option<std::path::PathBuf>) -> &'static str {
    match place {
        None => "none",
        Some(place) => match kassensturz_ai_tools::requests::RequestFolder::open(place) {
            Ok(_) => "",
            Err(_) => "unusable",
        },
    }
}

#[cfg(not(feature = "ai"))]
fn request_folder_problem(_place: Option<std::path::PathBuf>) -> &'static str {
    ""
}

/// The most characters the notes may have; none in a build without AI.
#[cfg(feature = "ai")]
fn notes_limit() -> i32 {
    i32::try_from(kassensturz_core::ai_switch::MAX_NOTES_CHARS).unwrap_or(i32::MAX)
}

#[cfg(not(feature = "ai"))]
fn notes_limit() -> i32 {
    0
}

/// The notes in `settings` (US7, #808): what the user wrote, cut at the
/// limit, empty for none and in a build without AI.
#[cfg(feature = "ai")]
fn notes_in(settings: &crate::settings::Settings) -> String {
    use kassensturz_core::ai_switch::{GROUP, MAX_NOTES_CHARS, NOTES_KEY};
    settings
        .text(GROUP, NOTES_KEY)
        .chars()
        .take(MAX_NOTES_CHARS)
        .collect()
}

#[cfg(not(feature = "ai"))]
fn notes_in(_settings: &crate::settings::Settings) -> String {
    String::new()
}

/// Keeps `text` as the notes in `settings`. Text over the limit is not
/// kept, so nothing the user typed is cut without their knowing.
#[cfg(feature = "ai")]
fn keep_notes(settings: &crate::settings::Settings, text: &str) -> bool {
    use kassensturz_core::ai_switch::{GROUP, MAX_NOTES_CHARS, NOTES_KEY};
    text.chars().count() <= MAX_NOTES_CHARS && settings.set_text(GROUP, NOTES_KEY, text.trim())
}

#[cfg(not(feature = "ai"))]
fn keep_notes(_settings: &crate::settings::Settings, _text: &str) -> bool {
    false
}

/// Adds `line`, a line the AI suggested and the user confirmed, to the
/// notes in `settings`, as the last line. The line is saved exactly as it
/// was shown: it is refused, not changed, when it is not one plain line.
#[cfg(feature = "ai")]
fn add_note_in(settings: &crate::settings::Settings, line: &str) -> &'static str {
    use kassensturz_core::ai_switch::MAX_NOTES_CHARS;
    let line = line.trim();
    if line.is_empty() || line.chars().any(char::is_control) {
        return "refused";
    }
    let current = notes_in(settings);
    if current.lines().any(|existing| existing.trim() == line) {
        return "duplicate";
    }
    let joined = if current.is_empty() {
        line.to_owned()
    } else {
        format!("{current}\n{line}")
    };
    if joined.chars().count() > MAX_NOTES_CHARS {
        return "full";
    }
    if keep_notes(settings, &joined) {
        "added"
    } else {
        "failed"
    }
}

#[cfg(not(feature = "ai"))]
fn add_note_in(_settings: &crate::settings::Settings, _line: &str) -> &'static str {
    "failed"
}

/// The bill folder in `settings` (D-739) as the user knows it: its real
/// path where the system said it when it was chosen (B-267), else as the
/// app opens it; empty for none, and in a build without AI.
#[cfg(feature = "ai")]
fn bill_folder_in(settings: &crate::settings::Settings) -> String {
    use crate::receipt_moves::BILL_SHOWN_KEY;
    use kassensturz_core::ai_switch::BILL_FOLDER_KEY;
    shown_or_path(settings, BILL_FOLDER_KEY, BILL_SHOWN_KEY)
}

#[cfg(not(feature = "ai"))]
fn bill_folder_in(_settings: &crate::settings::Settings) -> String {
    String::new()
}

/// The folder under `key` in `settings` as the user knows it: how it is
/// shown (`shown_key`), else its path; empty for none.
#[cfg(feature = "ai")]
fn shown_or_path(settings: &crate::settings::Settings, key: &str, shown_key: &str) -> String {
    use kassensturz_core::ai_switch::GROUP;
    let path = settings.text(GROUP, key);
    let shown = settings.text(GROUP, shown_key);
    if path.is_empty() || shown.is_empty() {
        path
    } else {
        shown
    }
}

/// KassenSturz's own folders that must not be chosen as a bill, inbox or
/// archive folder: the app's data folder and the open book's folder.
fn own_folders() -> Vec<std::path::PathBuf> {
    let book = crate::session::path();
    crate::platform::app_folder()
        .into_iter()
        .chain(
            book.as_deref()
                .and_then(std::path::Path::parent)
                .map(Into::into),
        )
        .collect()
}

/// Keeps `path` as the bill folder in `settings`, or none for an empty
/// one, shown as `shown` (display text only, empty: as its path). Returns
/// whether that was saved.
#[cfg(feature = "ai")]
fn keep_bill_folder(settings: &crate::settings::Settings, path: &str, shown: &str) -> bool {
    use crate::receipt_moves::BILL_SHOWN_KEY;
    use kassensturz_core::ai_switch::{BILL_FOLDER_KEY, GROUP};
    settings.set_text(GROUP, BILL_FOLDER_KEY, path)
        && settings.set_text(GROUP, BILL_SHOWN_KEY, shown)
}

#[cfg(not(feature = "ai"))]
fn keep_bill_folder(_settings: &crate::settings::Settings, _path: &str, _shown: &str) -> bool {
    false
}

/// Forgets the bill folder in `settings`.
fn forget_bill_folder(settings: &crate::settings::Settings) -> bool {
    keep_bill_folder(settings, "", "")
}

/// Validates and saves `path` as the bill folder in `settings` (B-465):
/// refuses overly broad folders (`$HOME`, `/`), non-folders, and KassenSturz's
/// `own` folders (app folder and open book's folder), with links resolved.
/// Returns an empty code when saved.
#[cfg(feature = "ai")]
fn choose_and_keep_bill_folder(
    settings: &crate::settings::Settings,
    path: Option<&std::path::Path>,
    own: &[std::path::PathBuf],
) -> &'static str {
    let Some(path) = path else {
        return "folder.not-usable";
    };
    let grant = match crate::platform::choose_folder(path, false) {
        Err(refused) => return refused.code(),
        Ok(grant) => grant,
    };
    keep_bill_folder_grant(settings, &grant, own)
}

#[cfg(not(feature = "ai"))]
fn choose_and_keep_bill_folder(
    _settings: &crate::settings::Settings,
    _path: Option<&std::path::Path>,
    _own: &[std::path::PathBuf],
) -> &'static str {
    "settings.not-written"
}

/// Keeps `grant` as the bill folder in `settings`, unless it is not a usable
/// directory, resolves to an overly broad folder, or is one of KassenSturz's
/// `own` folders, compared with links resolved (B-465). Returns an empty code
/// when saved.
#[cfg(feature = "ai")]
fn keep_bill_folder_grant(
    settings: &crate::settings::Settings,
    grant: &kassensturz_core::book_folder::FolderGrant,
    own: &[std::path::PathBuf],
) -> &'static str {
    if !grant.path.is_dir() {
        return "folder.not-usable";
    }
    let Some(path) = grant.path.to_str() else {
        return "folder.not-usable";
    };
    let real = |path: &std::path::Path| std::fs::canonicalize(path).unwrap_or_else(|_| path.into());
    let chosen = real(&grant.path);
    if chosen != grant.path
        && let Err(refused) = crate::platform::choose_folder(&chosen, false)
    {
        return refused.code();
    }
    if own.iter().any(|folder| real(folder) == chosen) {
        return "folder.not-usable";
    }
    if keep_bill_folder(settings, path, &grant.shown_as) {
        ""
    } else {
        "settings.not-written"
    }
}

/// The settings keys of the receipt inbox's folder `which` (`inbox` or
/// `archive`): its path, how it is shown, and the other folder's path.
#[cfg(feature = "ai")]
fn receipt_keys(which: &str) -> Option<(&'static str, &'static str, &'static str)> {
    use crate::receipt_moves::{ARCHIVE_SHOWN_KEY, INBOX_SHOWN_KEY};
    use kassensturz_core::ai_switch::{ARCHIVE_FOLDER_KEY, INBOX_FOLDER_KEY};
    match which {
        "inbox" => Some((INBOX_FOLDER_KEY, INBOX_SHOWN_KEY, ARCHIVE_FOLDER_KEY)),
        "archive" => Some((ARCHIVE_FOLDER_KEY, ARCHIVE_SHOWN_KEY, INBOX_FOLDER_KEY)),
        _ => None,
    }
}

/// The receipt inbox's folder `which` in `settings` as the user knows it,
/// empty for none or an unknown `which`.
#[cfg(feature = "ai")]
fn receipt_folder_in(settings: &crate::settings::Settings, which: &str) -> String {
    receipt_keys(which)
        .map(|(key, shown, _)| shown_or_path(settings, key, shown))
        .unwrap_or_default()
}

#[cfg(not(feature = "ai"))]
fn receipt_folder_in(_settings: &crate::settings::Settings, _which: &str) -> String {
    String::new()
}

/// Keeps `grant` as the receipt inbox's folder `which` in `settings`, unless
/// it and the other folder overlap, or it is one of KassenSturz's `own`
/// folders (`docs/RECEIPT_INBOX.md` §2), compared with their links
/// resolved. Returns an empty code when saved.
#[cfg(feature = "ai")]
fn keep_receipt_folder(
    settings: &crate::settings::Settings,
    which: &str,
    grant: &kassensturz_core::book_folder::FolderGrant,
    own: &[std::path::PathBuf],
) -> &'static str {
    use kassensturz_core::ai_switch::GROUP;
    use kassensturz_core::receipt_inbox::check_folders;
    let Some((key, shown_key, other_key)) = receipt_keys(which) else {
        return "settings.not-written";
    };
    let Some(path) = grant.path.to_str() else {
        return "folder.not-usable";
    };
    let real = |path: &std::path::Path| std::fs::canonicalize(path).unwrap_or_else(|_| path.into());
    let chosen = real(&grant.path);
    let own: Vec<std::path::PathBuf> = own.iter().map(|folder| real(folder)).collect();
    let own: Vec<&std::path::Path> = own.iter().map(std::path::PathBuf::as_path).collect();
    let other = settings.text(GROUP, other_key);
    // Without the other folder yet, only KassenSturz's own are checked.
    let nested = if other.is_empty() {
        own.contains(&chosen.as_path())
    } else {
        check_folders(&chosen, &real(std::path::Path::new(&other)), &own).is_err()
    };
    if nested {
        return "settings.inbox-archive-nested";
    }
    if settings.set_text(GROUP, key, path) && settings.set_text(GROUP, shown_key, &grant.shown_as) {
        ""
    } else {
        "settings.not-written"
    }
}

#[cfg(not(feature = "ai"))]
fn keep_receipt_folder(
    _settings: &crate::settings::Settings,
    _which: &str,
    _grant: &kassensturz_core::book_folder::FolderGrant,
    _own: &[std::path::PathBuf],
) -> &'static str {
    "settings.not-written"
}

/// Forgets the receipt inbox's folder `which` in `settings`.
#[cfg(feature = "ai")]
fn forget_receipt_folder(settings: &crate::settings::Settings, which: &str) -> bool {
    use kassensturz_core::ai_switch::GROUP;
    receipt_keys(which).is_some_and(|(key, shown, _)| {
        settings.set_text(GROUP, key, "") && settings.set_text(GROUP, shown, "")
    })
}

#[cfg(not(feature = "ai"))]
fn forget_receipt_folder(_settings: &crate::settings::Settings, _which: &str) -> bool {
    false
}

#[cfg(all(test, feature = "ai"))]
mod notes_tests {
    use super::*;
    use crate::settings::Settings;
    use crate::test_folder::TestFolder;
    use kassensturz_core::ai_switch::{self, MAX_NOTES_CHARS};

    #[test]
    fn notes_are_kept_and_read_back_by_the_chat_as_the_app_wrote_them() {
        let folder = TestFolder::new();
        let file = folder.join("kassensturzrc");
        let settings = Settings::at(&file);
        assert!(settings.set_text(ai_switch::GROUP, ai_switch::ENABLED_KEY, ai_switch::ON));
        assert_eq!(notes_in(&settings), "");
        let text = "Salary comes on the 28th.\nCorner Market is groceries. Ümlaut \\ ok";
        assert!(keep_notes(&settings, text));
        assert_eq!(notes_in(&settings), text);
        // The chat reads the very file KConfig wrote, with its escapes.
        let written = std::fs::read_to_string(&file).unwrap();
        assert_eq!(ai_switch::notes_in(&written), text);
        // Switching AI off hides them from the chat; they stay in the file.
        assert!(settings.set_text(ai_switch::GROUP, ai_switch::ENABLED_KEY, "false"));
        let written = std::fs::read_to_string(&file).unwrap();
        assert_eq!(ai_switch::notes_in(&written), "");
        assert_eq!(notes_in(&settings), text);
    }

    #[test]
    fn text_over_the_limit_is_not_kept_and_the_old_notes_stay() {
        let folder = TestFolder::new();
        let settings = Settings::at(&folder.join("kassensturzrc"));
        assert!(keep_notes(&settings, "first"));
        assert!(!keep_notes(&settings, &"x".repeat(MAX_NOTES_CHARS + 1)));
        assert_eq!(notes_in(&settings), "first");
        assert!(keep_notes(&settings, &"x".repeat(MAX_NOTES_CHARS)));
    }

    #[test]
    fn a_confirmed_line_is_added_once_as_the_last_line() {
        let folder = TestFolder::new();
        let settings = Settings::at(&folder.join("kassensturzrc"));
        assert_eq!(add_note_in(&settings, "Salary comes on the 28th."), "added");
        assert_eq!(
            add_note_in(&settings, "Corner Market is groceries."),
            "added"
        );
        assert_eq!(
            notes_in(&settings),
            "Salary comes on the 28th.\nCorner Market is groceries."
        );
        assert_eq!(
            add_note_in(&settings, "Salary comes on the 28th."),
            "duplicate"
        );
        assert_eq!(add_note_in(&settings, "two\nlines"), "refused");
        assert_eq!(add_note_in(&settings, "  "), "refused");
        assert_eq!(add_note_in(&settings, &"y".repeat(MAX_NOTES_CHARS)), "full");
        assert_eq!(
            notes_in(&settings),
            "Salary comes on the 28th.\nCorner Market is groceries.",
            "a refused line changes nothing"
        );
    }
}

#[cfg(all(test, feature = "ai"))]
mod notice_tests {
    use super::*;
    use crate::settings::Settings;
    use crate::test_folder::TestFolder;

    #[test]
    fn notices_are_shown_until_the_user_switches_one_off() {
        let folder = TestFolder::new();
        let file = folder.join("kassensturzrc");
        let settings = Settings::at(&file);
        for word in ["overview", "cut", "context"] {
            assert!(notice_in(&settings, word), "{word} is shown by default");
        }
        assert!(keep_notice(&settings, "overview", false));
        assert!(!notice_in(&settings, "overview"));
        assert!(notice_in(&settings, "cut"), "the others stay as they were");
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(text.contains("NoticeOverview=false"), "{text}");
        assert!(keep_notice(&settings, "overview", true));
        assert!(notice_in(&settings, "overview"));
        // Only a plain "false" hides one, and a word that is none of the
        // notices neither hides nor writes anything.
        assert!(settings.set_text(kassensturz_core::ai_switch::GROUP, "NoticeCut", "odd"));
        assert!(notice_in(&settings, "cut"));
        assert!(!keep_notice(&settings, "numbers", false));
        assert!(notice_in(&settings, "numbers"));
    }
}

#[cfg(all(test, feature = "ai"))]
mod address_check_tests {
    use cxx_qt_lib::{QMap, QMapPair_QString_QVariant, QString, QVariant};

    fn text_of(value: &QVariant, key: &str) -> Option<String> {
        value
            .value::<QMap<QMapPair_QString_QVariant>>()
            .expect("an object")
            .get(&QString::from(key))
            .and_then(|value| value.value::<QString>())
            .map(|value| value.to_string())
    }

    /// The page reads `code` for an address no server can have, and
    /// `place` for one it can use (B-392, D-867).
    #[test]
    fn the_typed_address_check_is_read_back_as_the_page_reads_it() {
        for typed in [
            "https://-address/v1",
            "https:/ai.example.test/v1",
            "https://ai .example.test",
        ] {
            let checked = super::engine::check(&super::engine::with_scheme(typed), false);
            assert_eq!(
                text_of(&checked, "code").as_deref(),
                Some("ai.bad-address"),
                "{typed}"
            );
            assert_eq!(text_of(&checked, "place"), None, "{typed}");
        }
        let checked = super::engine::check("https://ai.example.test/v1", false);
        assert_eq!(text_of(&checked, "code"), None);
        assert_eq!(text_of(&checked, "place").as_deref(), Some("other"));
        let local = super::engine::check(&super::engine::with_scheme("localhost:1234/v1"), false);
        assert_eq!(text_of(&local, "place").as_deref(), Some("this"));
    }
}

#[cfg(all(test, feature = "ai"))]
mod bill_folder_tests {
    use std::path::PathBuf;

    use kassensturz_core::ai_switch::{ENABLED_KEY, GROUP, ON, bill_folder_in as read_by_tools};

    use super::*;
    use crate::settings::Settings;
    use crate::test_folder::TestFolder;

    /// The seam (D-739): the folder as KConfig writes it is the folder the
    /// MCP server and the window read without Qt.
    #[test]
    fn the_bill_folder_kconfig_writes_is_the_one_the_ai_tools_read() {
        let folder = TestFolder::new();
        let file = folder.join("kassensturzrc");
        let settings = Settings::at(&file);
        assert!(settings.set_text(GROUP, ENABLED_KEY, ON));
        assert_eq!(bill_folder_in(&settings), "");
        for path in [
            "/home/sam/Bills",
            "/home/sam/Rechnungen 2026, Belege",
            " /home/sam/lead and trail ",
            "/home/sam/Grüße/€uro",
            "/home/sam/back\\slash/[brackets]=equals;semi",
            "/run/user/1000/doc/1a2b3c4d/Bills",
        ] {
            assert!(keep_bill_folder(&settings, path, ""), "{path}");
            assert_eq!(bill_folder_in(&settings), path);
            let text = std::fs::read_to_string(&file).unwrap();
            let expected = path.starts_with('/').then(|| PathBuf::from(path));
            assert_eq!(read_by_tools(&text), expected, "{path}: {text}");
        }
        assert!(keep_bill_folder(&settings, "", ""));
        assert_eq!(bill_folder_in(&settings), "");
        let text = std::fs::read_to_string(&file).unwrap();
        assert_eq!(read_by_tools(&text), None);
    }

    /// B-267: in the Flatpak and the snap the folder is opened through the
    /// sandbox's path, but shown by the real one the system named.
    #[test]
    fn the_bill_folder_is_shown_by_its_real_path_and_opened_by_the_sandboxs() {
        let folder = TestFolder::new();
        let file = folder.join("kassensturzrc");
        let settings = Settings::at(&file);
        assert!(settings.set_text(GROUP, ENABLED_KEY, ON));
        let opened = "/run/user/1000/doc/1a2b3c4d/Bills";
        assert!(keep_bill_folder(&settings, opened, "/home/sam/Bills"));
        assert_eq!(bill_folder_in(&settings), "/home/sam/Bills");
        let text = std::fs::read_to_string(&file).unwrap();
        assert_eq!(read_by_tools(&text), Some(PathBuf::from(opened)));
        assert_eq!(
            crate::receipt_moves::shown_in(&settings, &PathBuf::from(opened).join("RE-1.pdf")),
            "/home/sam/Bills/RE-1.pdf"
        );
        assert!(keep_bill_folder(&settings, "", ""));
        assert_eq!(bill_folder_in(&settings), "");
    }

    /// B-465 (#1433): `set_bill_folder` refuses `$HOME`, `/`, symlinks to
    /// overly broad folders, non-folders, and KassenSturz's own app and book
    /// folders without saving.
    #[test]
    fn too_broad_and_kassensturzs_own_folders_are_refused_as_bill_folder() {
        let folder = TestFolder::new();
        let file = folder.join("kassensturzrc");
        let settings = Settings::at(&file);
        assert!(settings.set_text(GROUP, ENABLED_KEY, ON));
        let app_dir = folder.join("KassenSturz");
        let book_dir = folder.join("Book");
        let bills = folder.join("Bills");
        for dir in [&app_dir, &book_dir, &bills] {
            std::fs::create_dir_all(dir).unwrap();
        }
        let own = [app_dir.clone(), book_dir.clone()];

        // Root and home are refused as too broad.
        assert_eq!(
            choose_and_keep_bill_folder(&settings, Some(std::path::Path::new("/")), &own),
            "folder.too-broad"
        );
        assert_eq!(bill_folder_in(&settings), "");
        if let Some(home) = crate::platform::home_dir() {
            assert_eq!(
                choose_and_keep_bill_folder(&settings, Some(&home), &own),
                "folder.too-broad"
            );
            assert_eq!(bill_folder_in(&settings), "");
        }

        // KassenSturz's own app folder and book folder are refused.
        for refused in [&app_dir, &book_dir] {
            assert_eq!(
                choose_and_keep_bill_folder(&settings, Some(refused), &own),
                "folder.not-usable",
                "{}",
                refused.display()
            );
            assert_eq!(bill_folder_in(&settings), "");
        }

        // Non-folder and missing path are refused.
        let regular_file = folder.join("not-a-folder");
        std::fs::write(&regular_file, b"x").unwrap();
        assert_eq!(
            choose_and_keep_bill_folder(&settings, Some(&regular_file), &own),
            "folder.not-usable"
        );
        assert_eq!(
            choose_and_keep_bill_folder(&settings, None, &own),
            "folder.not-usable"
        );

        #[cfg(unix)]
        {
            let link_to_own = folder.join("LinkToBook");
            std::os::unix::fs::symlink(&book_dir, &link_to_own).unwrap();
            assert_eq!(
                choose_and_keep_bill_folder(&settings, Some(&link_to_own), &own),
                "folder.not-usable"
            );
            let link_to_root = folder.join("LinkToRoot");
            std::os::unix::fs::symlink(std::path::Path::new("/"), &link_to_root).unwrap();
            assert_eq!(
                choose_and_keep_bill_folder(&settings, Some(&link_to_root), &own),
                "folder.too-broad"
            );
        }

        // A dedicated bills folder is accepted and saved.
        assert_eq!(
            choose_and_keep_bill_folder(&settings, Some(&bills), &own),
            ""
        );
        assert_eq!(bill_folder_in(&settings), bills.to_str().unwrap());
        let text = std::fs::read_to_string(&file).unwrap();
        assert_eq!(read_by_tools(&text), Some(bills));
    }
}

#[cfg(all(test, feature = "ai"))]
mod receipt_folder_tests {
    use std::path::{Path, PathBuf};

    use kassensturz_core::ai_switch::{ENABLED_KEY, GROUP, ON, archive_folder_in, inbox_folder_in};
    use kassensturz_core::book_folder::FolderGrant;

    use super::*;
    use crate::settings::Settings;
    use crate::test_folder::TestFolder;

    /// Both folders as the tools read them, as `ai_switch::inbox_folders`.
    fn inbox_folders_in(text: &str) -> Option<(PathBuf, PathBuf)> {
        inbox_folder_in(text).zip(archive_folder_in(text))
    }

    fn grant(path: &Path, shown: &str) -> FolderGrant {
        FolderGrant {
            path: path.to_path_buf(),
            shown_as: shown.to_owned(),
            shown_is_real_path: true,
        }
    }

    /// The seam (#333): both folders as KConfig writes them are the ones the
    /// MCP server and the window read without Qt, and only as a pair.
    #[test]
    fn the_inbox_and_archive_kconfig_writes_are_the_ones_the_ai_tools_read() {
        let folder = TestFolder::new();
        let file = folder.join("kassensturzrc");
        let settings = Settings::at(&file);
        assert!(settings.set_text(GROUP, ENABLED_KEY, ON));
        let inbox = folder.join("Inbox, neue Belege");
        let archive = folder.join("Archiv €");
        std::fs::create_dir_all(&inbox).unwrap();
        std::fs::create_dir_all(&archive).unwrap();
        assert_eq!(receipt_folder_in(&settings, "inbox"), "");

        assert_eq!(
            keep_receipt_folder(&settings, "inbox", &grant(&inbox, "/home/sam/Inbox"), &[]),
            ""
        );
        let text = std::fs::read_to_string(&file).unwrap();
        assert_eq!(inbox_folders_in(&text), None, "only both folders count");
        assert_eq!(receipt_folder_in(&settings, "inbox"), "/home/sam/Inbox");

        assert_eq!(
            keep_receipt_folder(&settings, "archive", &grant(&archive, ""), &[]),
            ""
        );
        assert_eq!(
            receipt_folder_in(&settings, "archive"),
            archive.to_str().unwrap()
        );
        let text = std::fs::read_to_string(&file).unwrap();
        assert_eq!(
            inbox_folders_in(&text),
            Some((inbox.clone(), archive.clone()))
        );

        assert!(forget_receipt_folder(&settings, "archive"));
        assert_eq!(receipt_folder_in(&settings, "archive"), "");
        let text = std::fs::read_to_string(&file).unwrap();
        assert_eq!(inbox_folders_in(&text), None);
        assert!(!forget_receipt_folder(&settings, "elsewhere"));
        assert_eq!(receipt_folder_in(&settings, "elsewhere"), "");
    }

    /// §2: the same folder, one inside the other, or KassenSturz's own
    /// folder is refused, with links resolved, and nothing is saved.
    #[test]
    fn nested_folders_and_kassensturzs_own_are_refused() {
        let folder = TestFolder::new();
        let settings = Settings::at(&folder.join("kassensturzrc"));
        let inbox = folder.join("Inbox");
        let inside = inbox.join("Filed");
        let own = folder.join("KassenSturz");
        for made in [&inside, &own] {
            std::fs::create_dir_all(made).unwrap();
        }
        let through_link = folder.join("Link to inbox");
        std::os::unix::fs::symlink(&inbox, &through_link).unwrap();
        let own_folders = [own.clone()];

        assert_eq!(
            keep_receipt_folder(&settings, "inbox", &grant(&own, ""), &own_folders),
            "settings.inbox-archive-nested"
        );
        assert_eq!(
            keep_receipt_folder(&settings, "inbox", &grant(&inbox, ""), &own_folders),
            ""
        );
        let parent = folder.join("");
        for refused in [&inbox, &inside, &through_link, &parent, &own] {
            assert_eq!(
                keep_receipt_folder(&settings, "archive", &grant(refused, ""), &own_folders),
                "settings.inbox-archive-nested",
                "{}",
                refused.display()
            );
            assert_eq!(receipt_folder_in(&settings, "archive"), "");
        }
        let archive: PathBuf = folder.join("Archive");
        std::fs::create_dir_all(&archive).unwrap();
        assert_eq!(
            keep_receipt_folder(&settings, "archive", &grant(&archive, ""), &own_folders),
            ""
        );
    }
}

#[cfg(all(test, feature = "ai"))]
mod slow_answer_tests {
    use super::*;
    use crate::settings::Settings;
    use crate::test_folder::TestFolder;

    #[test]
    fn the_choice_for_slow_answers_is_kept_and_the_adapter_reads_it() {
        let folder = TestFolder::new();
        let file = folder.join("kassensturzrc");
        let settings = Settings::at(&file);
        assert_eq!(slow_answer_in(&settings), "timeout");
        assert!(keep_slow_answer(&settings, "warn"));
        assert_eq!(slow_answer_in(&settings), "warn");
        let text = std::fs::read_to_string(&file).unwrap();
        assert_eq!(
            kassensturz_ai::AiConfig::from_text(&text).slow_answer(),
            kassensturz_ai::SlowAnswer::Warn
        );
        assert!(!keep_slow_answer(&settings, "never"));
        assert!(keep_slow_answer(&settings, "timeout"));
        assert_eq!(slow_answer_in(&settings), "timeout");
    }
}

#[cfg(test)]
mod write_tools_tests {
    use super::*;
    use crate::settings::Settings;
    use crate::test_folder::TestFolder;

    #[cfg(feature = "ai")]
    #[test]
    fn the_settings_page_says_when_the_request_folder_cant_be_used() {
        let scratch = TestFolder::new();
        // A usable place: no problem, and the folder is there afterwards.
        let place = scratch.join("data").join("mcp-requests");
        assert_eq!(request_folder_problem(Some(place.clone())), "");
        assert!(place.is_dir());
        // No place on this system (macOS until its packaging, B-377).
        assert_eq!(request_folder_problem(None), "none");
        // A file where the folder should be: it can't be used.
        let file = scratch.join("a-file");
        std::fs::write(&file, b"x").expect("file written");
        assert_eq!(request_folder_problem(Some(file)), "unusable");
        // Linux and Windows have a place now; only other systems have none.
        assert_eq!(
            default_request_folder().is_some(),
            cfg!(any(target_os = "linux", windows))
        );
    }

    #[cfg(feature = "ai")]
    #[test]
    fn the_write_tools_are_off_until_turned_on_and_the_mcp_server_reads_them() {
        use kassensturz_core::ai_switch::write_tools_in as server_reads;
        let folder = TestFolder::new();
        let file = folder.join("kassensturzrc");
        let settings = Settings::at(&file);
        assert!(!write_tools_in(&settings));
        assert!(settings.set_text("AI", "Enabled", "true"));

        assert!(keep_write_tools(&settings, true));
        assert!(write_tools_in(&Settings::at(&file)));
        // `kassensturz-mcp` and the window's check read the file KConfig
        // wrote, with no Qt.
        let written = std::fs::read_to_string(&file).expect("settings file written");
        assert!(server_reads(&written), "{written}");

        assert!(keep_write_tools(&settings, false));
        assert!(!write_tools_in(&settings));
        let written = std::fs::read_to_string(&file).expect("settings file written");
        assert!(!server_reads(&written), "{written}");
    }

    #[cfg(feature = "ai")]
    #[test]
    fn the_permissions_read_back_as_the_chat_and_the_mcp_server_read_them() {
        use kassensturz_core::ai_switch::{Field, Permission, permissions_in};
        let folder = TestFolder::new();
        let file = folder.join("kassensturzrc");
        let settings = Settings::at(&file);
        assert!(settings.set_text("AI", "Enabled", "true"));
        // Never chosen: the defaults.
        for permission in Permission::ALL {
            assert_eq!(
                allows_in(&settings, permission.key()),
                permission.on_by_default(),
                "{permission:?}"
            );
        }
        // Each choice is read back by the page and by the file readers.
        for permission in Permission::ALL {
            for on in [true, false] {
                assert!(keep_allows(&settings, permission.key(), on));
                assert_eq!(allows_in(&Settings::at(&file), permission.key()), on);
                let written = std::fs::read_to_string(&file).expect("settings file written");
                assert_eq!(
                    permissions_in(&written).allows(permission),
                    on,
                    "{permission:?} {written}"
                );
            }
        }
        // The locks read back the same way, and start as the defaults.
        for field in Field::ALL {
            let fresh = Settings::at(&folder.join("locks"));
            assert_eq!(locked_in(&fresh, field.key()), field.locked_by_default());
            for locked in [true, false] {
                assert!(keep_locked(&settings, field.key(), locked));
                assert_eq!(locked_in(&Settings::at(&file), field.key()), locked);
                let written = std::fs::read_to_string(&file).expect("settings file written");
                assert_eq!(
                    permissions_in(&written).locked(field),
                    locked,
                    "{field:?} {written}"
                );
            }
        }
        assert!(!keep_locked(&settings, "Enabled", true));
        assert!(!locked_in(&settings, "AllowNewRules"));
        // A key that is no permission is neither read nor written.
        assert!(!keep_allows(&settings, "Enabled", false));
        assert!(!allows_in(&settings, "Enabled"));
        assert!(!keep_allows(&settings, "AllowEverything", true));
    }

    #[cfg(not(feature = "ai"))]
    #[test]
    fn a_build_without_ai_never_turns_the_write_tools_on() {
        let folder = TestFolder::new();
        let file = folder.join("kassensturzrc");
        let settings = Settings::at(&file);
        assert!(!keep_write_tools(&settings, true));
        assert!(!write_tools_in(&settings));
        assert!(!file.exists());
        // No AI, so no message about the request folder either.
        assert_eq!(request_folder_problem(None), "");
    }
}

#[cfg(all(test, feature = "ai"))]
mod tests {
    use std::sync::Arc;

    use cxx_qt_lib::QVariant;
    use kassensturz_ai::{AiError, ProviderKeys};
    use kassensturz_core::{Date, ai_switch};
    use kassensturz_platform::{Keychain, KeychainError, MemoryKeychain, Secret, SecretKey};

    use super::engine::{
        Typed, forget_key_in, load_in, sample_in, save_in, statement, test_object,
    };
    use crate::ai_settings::Store;
    use crate::ai_settings::{Found, Functions};
    use crate::test_folder::TestFolder;
    use crate::variant::read_back::{elements, flag_of, keys, list_of, object, text_of};
    use kassensturz_ai_chat::DemoModel;

    const TODAY: Date = Date::constant(2026, 10, 25);

    struct Shared(Arc<MemoryKeychain>);

    impl Keychain for Shared {
        fn store(&self, key: &SecretKey, secret: &Secret) -> Result<(), KeychainError> {
            self.0.store(key, secret)
        }
        fn read(&self, key: &SecretKey) -> Result<Option<Secret>, KeychainError> {
            self.0.read(key)
        }
        fn delete(&self, key: &SecretKey) -> Result<(), KeychainError> {
            self.0.delete(key)
        }
    }

    #[test]
    fn an_address_without_a_scheme_gets_http() {
        // The completed address is what the settings page then checks and
        // saves (B-387, D-860).
        assert_eq!(
            super::engine::with_scheme(" localhost:1234/v1 "),
            "http://localhost:1234/v1"
        );
        assert_eq!(
            super::engine::with_scheme("https://api.example.com/v1"),
            "https://api.example.com/v1"
        );
        assert_eq!(super::engine::with_scheme(""), "");
    }

    /// The settings as typed, plain `http://` elsewhere not allowed.
    fn typed<'a>(address: &'a str, model: &'a str, key_use: &'a str) -> Typed<'a> {
        Typed {
            address,
            model,
            key_use,
            allow_unencrypted: false,
        }
    }

    fn setup() -> (TestFolder, Store, Arc<MemoryKeychain>, ProviderKeys) {
        let folder = TestFolder::new();
        let store = Store::at(&folder.join("kassensturzrc"));
        let memory = Arc::new(MemoryKeychain::new());
        let keys = ProviderKeys::new(Some(Box::new(Shared(memory.clone()))));
        (folder, store, memory, keys)
    }

    /// Every text in an object, the way QML would read each property.
    fn all_texts(value: &QVariant) -> Vec<String> {
        keys(value)
            .into_iter()
            .filter_map(|key| {
                object(value)
                    .get(&cxx_qt_lib::QString::from(key.as_str()))
                    .and_then(|v| v.value::<cxx_qt_lib::QString>())
                    .map(|t| t.to_string())
            })
            .collect()
    }

    #[test]
    fn the_form_reads_back_as_qml_reads_it() {
        let (_folder, store, _memory, mut kept) = setup();
        let empty = load_in(&store, false);
        assert_eq!(
            keys(&empty),
            [
                "address",
                "addressError",
                "allowUnencrypted",
                "capability",
                "consent",
                "consentDay",
                "consentKeychainUnreadable",
                "consentUnconfirmedDay",
                "consentUntilClose",
                "keyUse",
                "model",
                "network",
                "place",
                "reviewOff",
                "testAddress",
                "testModel",
                "unencrypted"
            ]
        );
        assert_eq!(text_of(&empty, "address"), "");
        assert_eq!(text_of(&empty, "place"), "");
        assert_eq!(text_of(&empty, "consent"), "notNeeded");
        assert_eq!(text_of(&empty, "keyUse"), "none");
        assert_eq!(text_of(&empty, "testAddress"), "");

        save_in(
            &store,
            &mut kept,
            typed("https://api.example.com/v1", "big", "save"),
            "",
        );
        let form = load_in(&store, true);
        assert_eq!(text_of(&form, "address"), "https://api.example.com/v1");
        assert_eq!(text_of(&form, "model"), "big");
        assert_eq!(text_of(&form, "keyUse"), "save");
        assert_eq!(text_of(&form, "place"), "other");
        assert_eq!(text_of(&form, "consent"), "missing");
        assert_eq!(text_of(&form, "consentDay"), "");
        assert_eq!(text_of(&form, "testModel"), "kassensturz-scripted-model");
        assert!(text_of(&form, "testAddress").starts_with("http://localhost"));

        assert!(store.give_consent(TODAY));
        let form = load_in(&store, false);
        assert_eq!(text_of(&form, "consent"), "given");
        // `Store::at` has nowhere to save secrets, so the seal is kept only
        // in memory and the form says the consent lasts until KassenSturz
        // closes (B-324). The saved case is tested in `ai_settings`.
        assert!(flag_of(&form, "consentUntilClose"));
        assert_eq!(text_of(&form, "consentUnconfirmedDay"), "");
        assert!(
            text_of(&form, "consentDay").contains("25"),
            "the day, as the locale writes it"
        );

        // Each request is shown until the user chooses otherwise (D-935).
        assert!(!flag_of(&form, "reviewOff"));
        assert!(store.set_review_off(true));
        assert!(flag_of(&load_in(&store, false), "reviewOff"));
        assert!(store.set_review_off(false));
        assert!(!flag_of(&load_in(&store, false), "reviewOff"));

        // An address that was saved by hand and can't be used.
        assert!(store.put(kassensturz_ai::ADDRESS_KEY, "http://192.168.1.2:1/v1"));
        let odd = load_in(&store, false);
        assert_eq!(text_of(&odd, "addressError"), "ai.plain-http");
        assert_eq!(text_of(&odd, "place"), "");
    }

    #[test]
    fn saving_reads_back_as_qml_reads_it_and_hands_no_key_back() {
        let (_folder, store, memory, mut kept) = setup();
        let key = "test-key-ui-9";
        let done = save_in(
            &store,
            &mut kept,
            typed("https://api.example.com/v1", "big", "save"),
            key,
        );
        assert_eq!(keys(&done), ["consentNeeded", "keyError", "place", "saved"]);
        assert!(flag_of(&done, "saved"));
        assert!(flag_of(&done, "consentNeeded"));
        assert_eq!(text_of(&done, "place"), "other");
        assert_eq!(text_of(&done, "keyError"), "");
        assert_eq!(memory.len(), 1);

        let refused = save_in(
            &store,
            &mut kept,
            typed("http://192.168.1.2:1/v1", "big", "none"),
            "",
        );
        assert_eq!(keys(&refused), ["code", "saved", "unencryptedOff"]);
        assert!(!flag_of(&refused, "unencryptedOff"));
        assert!(!flag_of(&refused, "saved"));
        assert_eq!(text_of(&refused, "code"), "ai.plain-http");

        memory.fail_with(Some(KeychainError::Unavailable));
        let failed = save_in(
            &store,
            &mut kept,
            typed("https://api.example.com/v1", "big", "save"),
            key,
        );
        assert!(flag_of(&failed, "saved"));
        assert_eq!(text_of(&failed, "keyError"), "ai.keychain");
        memory.fail_with(None);

        // No object the screens get holds the key.
        let everything = [
            done,
            refused,
            failed,
            load_in(&store, true),
            forget_key_in(&store, &mut kept),
            sample_in(&store, "", TODAY),
            test_object(Err(AiError::KeyRejected), "big"),
        ];
        for object in &everything {
            for text in all_texts(object) {
                assert!(!text.contains(key), "{text}");
            }
        }
        let file = std::fs::read_to_string(_folder.join("kassensturzrc")).unwrap();
        assert!(!file.contains(key));
    }

    #[test]
    fn an_allowed_unencrypted_address_reads_back_as_qml_reads_it() {
        let (_folder, store, _memory, mut kept) = setup();
        let home = "http://192.168.1.2:1234/v1";
        let allowed = Typed {
            allow_unencrypted: true,
            ..typed(home, "m", "none")
        };
        let done = save_in(&store, &mut kept, allowed, "");
        assert!(flag_of(&done, "saved"));
        assert!(flag_of(&done, "consentNeeded"));
        assert_eq!(text_of(&done, "place"), "other");
        let form = load_in(&store, false);
        assert_eq!(text_of(&form, "address"), home);
        assert!(flag_of(&form, "allowUnencrypted"));
        assert!(flag_of(&form, "unencrypted"));
        assert_eq!(text_of(&form, "network"), "home");
        assert_eq!(text_of(&form, "addressError"), "");
        assert_eq!(text_of(&form, "consent"), "missing");
        assert!(store.give_consent(TODAY));
        assert_eq!(text_of(&load_in(&store, false), "consent"), "given");

        // Unticking it refuses the address but turns plain http:// off, so
        // the box the page reads back is what is in force (R2-4).
        let refused = save_in(&store, &mut kept, typed(home, "m", "none"), "");
        assert_eq!(text_of(&refused, "code"), "ai.plain-http");
        assert!(flag_of(&refused, "unencryptedOff"));
        let off = load_in(&store, false);
        assert!(!flag_of(&off, "allowUnencrypted"));
        assert!(!flag_of(&off, "unencrypted"));
        assert_eq!(text_of(&off, "address"), home);
        assert_eq!(text_of(&off, "addressError"), "ai.plain-http");

        // An https:// address saves the box as unticked.
        save_in(
            &store,
            &mut kept,
            typed("https://api.example.com/v1", "m", "none"),
            "",
        );
        let secure = load_in(&store, false);
        assert!(!flag_of(&secure, "allowUnencrypted"));
        assert!(!flag_of(&secure, "unencrypted"));
        assert_eq!(text_of(&secure, "network"), "internet");
    }

    #[test]
    fn removing_a_key_and_the_other_answers_read_back() {
        let (_folder, store, memory, mut kept) = setup();
        save_in(
            &store,
            &mut kept,
            typed("https://api.example.com/v1", "big", "save"),
            "test-key-ui-10",
        );
        let removed = forget_key_in(&store, &mut kept);
        assert!(flag_of(&removed, "ok"));
        assert_eq!(memory.len(), 0);

        let empty = Store::at(&_folder.join("nothing"));
        let none = forget_key_in(&empty, &mut kept);
        assert_eq!(text_of(&none, "code"), "ai.no-provider");

        let words: Vec<String> = elements(&statement())
            .expect("a list")
            .iter()
            .map(|word| word.value::<cxx_qt_lib::QString>().unwrap().to_string())
            .collect();
        assert_eq!(
            words,
            [
                "questions",
                "book-data",
                "bills",
                "notes",
                "instructions",
                "key"
            ]
        );
    }

    #[test]
    fn the_example_request_and_the_test_result_read_back() {
        let (_folder, store, _memory, mut kept) = setup();
        assert!(store.put(ai_switch::ENABLED_KEY, ai_switch::ON));
        let off = sample_in(&Store::at(&_folder.join("nothing")), "", TODAY);
        assert_eq!(text_of(&off, "code"), "ai.off");

        save_in(
            &store,
            &mut kept,
            typed("https://api.example.com/v1", "big", "none"),
            "",
        );
        let example = sample_in(&store, "", TODAY);
        assert_eq!(keys(&example), ["replaced", "text"]);
        assert_eq!(text_of(&example, "replaced"), "0");
        assert!(text_of(&example, "text").contains("How much did I spend on food"));
        let redacted = sample_in(&store, "food", TODAY);
        assert!(text_of(&redacted, "replaced").parse::<u32>().unwrap() >= 1);
        assert!(!text_of(&redacted, "text").contains("food"));

        let found_in = |models: Vec<String>, context_tokens, functions| Found {
            models,
            context_tokens,
            functions,
        };
        let found = test_object(
            Ok(found_in(
                vec!["b".into(), "big".into(), "a".into()],
                Some(4096),
                Functions::Yes,
            )),
            "big",
        );
        assert_eq!(
            keys(&found),
            [
                "contextSmall",
                "contextTokens",
                "functions",
                "modelOffered",
                "models"
            ]
        );
        assert!(flag_of(&found, "modelOffered"));
        assert_eq!(text_of(&found, "functions"), "yes");
        assert_eq!(text_of(&found, "contextTokens"), "4096");
        assert!(flag_of(&found, "contextSmall"), "below 8192");
        let models: Vec<String> = list_of(&found, "models")
            .iter()
            .map(|name| name.value::<cxx_qt_lib::QString>().unwrap().to_string())
            .collect();
        assert_eq!(models, ["a", "b", "big"], "sorted");
        let missing = test_object(
            Ok(found_in(vec!["a".into()], None, Functions::NoModel)),
            "big",
        );
        assert!(!flag_of(&missing, "modelOffered"));
        assert_eq!(text_of(&missing, "functions"), "no-model");
        assert_eq!(text_of(&missing, "contextTokens"), "", "not known");
        assert!(!flag_of(&missing, "contextSmall"));

        // Every state of the function test reads back as a word.
        for (functions, word) in [(Functions::No, "no"), (Functions::NoConsent, "no-consent")] {
            let answer = test_object(Ok(found_in(vec![], Some(8192), functions)), "big");
            assert_eq!(text_of(&answer, "functions"), word);
            assert!(!flag_of(&answer, "contextSmall"), "8192 is enough");
            assert!(
                object(&answer)
                    .get(&cxx_qt_lib::QString::from("functionsFailure"))
                    .is_none()
            );
        }
        let broke = test_object(
            Ok(found_in(
                vec![],
                None,
                Functions::Failed(AiError::ProviderFailed { status: 503 }),
            )),
            "big",
        );
        assert_eq!(text_of(&broke, "functions"), "failed");
        let failure = object(&broke)
            .get(&cxx_qt_lib::QString::from("functionsFailure"))
            .expect("the error object");
        assert_eq!(text_of(&failure, "code"), "ai.provider-failed");
        assert_eq!(text_of(&failure, "status"), "503");

        let many: Vec<String> = (0..300).map(|n| format!("model-{n:03}")).collect();
        assert_eq!(
            list_of(
                &test_object(Ok(found_in(many, None, Functions::NoModel)), "x"),
                "models"
            )
            .len(),
            100
        );

        let failed = test_object(Err(AiError::ProviderFailed { status: 503 }), "big");
        assert_eq!(text_of(&failed, "code"), "ai.provider-failed");
        assert_eq!(text_of(&failed, "status"), "503");
        let plain = test_object(Err(AiError::Unreachable), "big");
        assert_eq!(keys(&plain), ["code"]);
    }

    #[test]
    fn the_kept_result_reads_back_as_the_test_result_does() {
        let (_folder, store, _memory, mut kept) = setup();
        assert!(store.put(ai_switch::ENABLED_KEY, ai_switch::ON));
        let scripted = kassensturz_ai::SCRIPTED_ADDRESS;
        let model = kassensturz_ai::SCRIPTED_MODEL;
        save_in(&store, &mut kept, typed(scripted, model, "none"), "");
        let none = load_in(&store, true);
        let nothing = object(&none)
            .get(&cxx_qt_lib::QString::from("capability"))
            .expect("the field is always there");
        assert!(keys(&nothing).is_empty(), "no test yet, so no result");

        // The fake model's real answer, kept by the real test.
        store
            .test_connection(None, Some(DemoModel::NoFunctions))
            .unwrap();
        let form = load_in(&store, true);
        let capability = object(&form)
            .get(&cxx_qt_lib::QString::from("capability"))
            .expect("the kept result");
        assert_eq!(
            keys(&capability),
            ["contextSmall", "contextTokens", "functions"],
            "the same fields as the test result"
        );
        assert_eq!(text_of(&capability, "functions"), "no");
        assert_eq!(text_of(&capability, "contextTokens"), "");
        assert!(!flag_of(&capability, "contextSmall"));
    }
}

#[cfg(test)]
mod service_kind_tests {
    use super::*;
    use crate::variant::read_back::{elements, text_of};

    #[test]
    fn the_service_kinds_read_back_the_way_qml_reads_them() {
        let object = service_kinds_object(&[("org.example.messages".into(), "Messages".into())]);
        let items = elements(&object).unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(text_of(&items[0], "id"), "org.example.messages");
        assert_eq!(text_of(&items[0], "name"), "Messages");
    }

    #[cfg(feature = "ai")]
    #[test]
    fn only_a_usable_plugin_or_openai_compatible_is_kept() {
        let folder = crate::test_folder::TestFolder::new();
        let settings = crate::settings::Settings::at(&folder.join("kassensturzrc"));
        let kinds = [("org.example.messages".to_owned(), "Messages".to_owned())];
        assert!(!keep_service_kind(&settings, "org.example.gone", &kinds));
        assert_eq!(service_kind_in(&settings), "");
        assert!(keep_service_kind(&settings, "org.example.messages", &kinds));
        assert_eq!(service_kind_in(&settings), "org.example.messages");
        assert!(keep_service_kind(&settings, "", &kinds));
        assert_eq!(service_kind_in(&settings), "");
    }
}
